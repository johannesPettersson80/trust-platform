//! The adaptive layout of a page on a phone display (specification 39, §4 item 5, "Phone display"):
//! the page laid out again at the width of its page area so that nothing scrolls sideways. The
//! margin is 16 px, tables, trends, texts, panels and groups take the width, a control gets
//! narrower and keeps its height, the process graphic scales uniformly as a whole, and every touch
//! target gets a touch area of at least 44 × 44 px. The blocks are those of a tablet's layout,
//! placed in the same reading order.
//!
//! Port of `editors/vscode/src/hmiBuilder/drawing/adaptivePhone.ts`. The words are measured as
//! written, since the language server does not know the language the display is shown in, and a
//! panel placed on the page keeps its design height, since the layout does not load its faceplate
//! (specification 43).

use std::collections::{HashMap, HashSet};

use trust_runtime::hmi::page_files::{HmiObject, HmiPage, PLACED_FACEPLATE};

use super::adaptive_shared::{
    arranged, blocks_of, box_of, drawn_placed, flatten, is_container, move_clear, reading_order,
    scaled, unchanged, whole, whole_size, AdaptedPage, Block, Item, Laid, Placed, Relative,
    CONTROLS,
};
use super::control_labels::{control_size, TOUCH};
use super::geometry::{coord, drawn_box, js_round, Rect};
use super::text_measure::wrap_lines;
use super::touch::{is_touch_target, touch_area};

/// A display narrower than this, in pixels, is a phone display (`PHONE_BELOW`, §4 item 11).
const PHONE_BELOW: u32 = 600;
/// A display lower than this is a phone display too: a phone turned sideways (`PHONE_SHORTER`).
const PHONE_SHORTER: u32 = 480;
/// The margin at every side of the page (`MARGIN`).
const MARGIN: f64 = 16.0;
/// The kinds that take the width of the page area, and of a container's room (`WIDE`).
const WIDE: [&str; 6] = [
    "table",
    "trend",
    "event-log",
    "alarm-list",
    "text",
    PLACED_FACEPLATE,
];

/// Whether a display of this size, a window or a viewport, is a phone display (`isPhoneSize`).
#[must_use]
pub(super) fn is_phone(area: [u32; 2]) -> bool {
    area[0] < PHONE_BELOW || area[1] < PHONE_SHORTER
}

/// Where the process graphic went: the objects it holds, how its design points moved into the
/// block, and the block's corner on the page.
struct Process {
    /// The ids of the objects the process graphic holds.
    ids: HashSet<String>,
    /// How a design point moved inside the block.
    relative: Relative,
    /// The block's corner on the page.
    corner: [f64; 2],
}

/// The page laid out for a phone display whose page area is `area` wide and high (`adaptPhone`).
#[must_use]
pub(super) fn adapt_phone(page: &HmiPage, area: [u32; 2]) -> AdaptedPage {
    let width = f64::from(area[0]);
    let inner = width - 2.0 * MARGIN;
    let blocks = joined(page, blocks_of(page));
    if blocks.is_empty() {
        return unchanged(page, [width, f64::from(area[1])], false);
    }
    let mut placed: Vec<Rect> = Vec::new();
    let mut objects: HashMap<String, Placed> = HashMap::new();
    let mut processes: Vec<Process> = Vec::new();
    for index in reading_order(&blocks) {
        let block = &blocks[index];
        let laid = lay_out_block(block, inner);
        let left = if block.rect.x + laid.width > width - MARGIN {
            width - MARGIN - laid.width
        } else {
            block.rect.x
        };
        // Each block starts at the top margin and moves down until it overlaps none.
        let mut rect = Rect {
            x: left.max(MARGIN),
            y: MARGIN,
            width: laid.width,
            height: laid.height,
        };
        move_clear(&mut rect, &placed, MARGIN);
        placed.push(rect);
        if block.graphic {
            processes.push(Process {
                ids: ids_of(&block.items),
                relative: laid.relative,
                corner: [rect.x, rect.y],
            });
        }
        for (id, place) in laid.objects {
            objects.insert(
                id,
                Placed {
                    at: [rect.x + place.at[0], rect.y + place.at[1]],
                    ..place
                },
            );
        }
    }
    let bottom = placed
        .iter()
        .map(|rect| rect.y + rect.height)
        .fold(f64::NEG_INFINITY, f64::max);
    let size = [width, f64::from(area[1]).max(bottom + MARGIN)];
    phone_page(page, &objects, &processes, size)
}

/// The adapted page: each object at its laid place with its drawn box, caption and touch area, and
/// the bends of the pipes moved with the process graphic they start in (the end of `adaptPhone`).
fn phone_page(
    page: &HmiPage,
    objects: &HashMap<String, Placed>,
    processes: &[Process],
    size: [f64; 2],
) -> AdaptedPage {
    let mut adapted = page.clone();
    let mut boxes = Vec::with_capacity(page.objects.len());
    let mut captions = Vec::with_capacity(page.objects.len());
    let mut touch = Vec::with_capacity(page.objects.len());
    for (object, adapted_object) in page.objects.iter().zip(adapted.objects.iter_mut()) {
        let Some(place) = objects.get(&object.id) else {
            boxes.push(drawn_box(object));
            captions.push(Vec::new());
            touch.push(None);
            continue;
        };
        adapted_object.at = [whole(place.at[0]), whole(place.at[1])];
        adapted_object.size = [whole_size(place.size[0]), whole_size(place.size[1])];
        boxes.push(drawn_placed(place, object.rotation));
        captions.push(place.caption.clone());
        touch.push(
            is_touch_target(object).then(|| touch_area(place.at, place.size, object.rotation)),
        );
    }
    for pipe in &mut adapted.pipes {
        let start = end_of(&pipe.from);
        let Some(process) = processes.iter().find(|process| process.ids.contains(start)) else {
            continue;
        };
        for waypoint in &mut pipe.waypoints {
            let [x, y] = process
                .relative
                .apply([coord(waypoint[0]), coord(waypoint[1])]);
            *waypoint = [whole(x + process.corner[0]), whole(y + process.corner[1])];
        }
    }
    AdaptedPage {
        page: adapted,
        size,
        fit: false,
        boxes,
        touch,
        captions,
    }
}

/// The object a pipe's port names: `<object id>.<port>` (§6).
fn end_of(port: &str) -> &str {
    port.split('.').next().unwrap_or(port)
}

/// The items of a block: its container, or the objects of a block that is not one (`itemsOf`).
fn items_of<'b, 'a>(block: &'b Block<'a>) -> Vec<&'b Item<'a>> {
    match &block.container {
        Some(container) => vec![container],
        None => block.items.iter().collect(),
    }
}

/// The ids of the objects the items hold, with what lies inside them.
fn ids_of(items: &[Item<'_>]) -> HashSet<String> {
    items
        .iter()
        .flat_map(flatten)
        .map(|object| object.id.clone())
        .collect()
}

/// The links of the process graphic: the ends of every pipe, and each instrument with what it is
/// attached to, measures or acts on (`links` of `joined`). A link to `pipe:<n>` is to the object
/// the pipe starts at.
fn links_of(page: &HmiPage) -> Vec<(&str, &str)> {
    let mut links: Vec<(&str, &str)> = page
        .pipes
        .iter()
        .map(|pipe| (end_of(&pipe.from), end_of(&pipe.to)))
        .collect();
    for object in &page.objects {
        for target in [&object.attach, &object.measures, &object.acts_on]
            .into_iter()
            .flatten()
        {
            match target.strip_prefix("pipe:") {
                None => links.push((object.id.as_str(), target.as_str())),
                Some(index) => {
                    let pipe = index
                        .parse::<usize>()
                        .ok()
                        .and_then(|number| page.pipes.get(number));
                    if let Some(pipe) = pipe {
                        links.push((object.id.as_str(), end_of(&pipe.from)));
                    }
                }
            }
        }
    }
    links
}

/// The root of a block's set in a union-find forest, the path to it shortened (`find`).
fn find(parent: &mut [usize], index: usize) -> usize {
    let above = parent[index];
    if above == index {
        return index;
    }
    let root = find(parent, above);
    parent[index] = root;
    root
}

/// The blocks with the process graphic made whole (`joined`): a panel or group that holds an object
/// a pipe ends at, or an instrument (`attach`, `measures`, `acts_on`) or what it is joined to, is
/// part of the process graphic, and so is every block joined to it by a pipe or an instrument. They
/// become one block, whose box holds the bends of the pipes that start in it, so that their objects
/// are not moved against each other and no pipe is cut.
fn joined<'a>(page: &'a HmiPage, blocks: Vec<Block<'a>>) -> Vec<Block<'a>> {
    let links = links_of(page);
    let linked: HashSet<&str> = links
        .iter()
        .flat_map(|(first, second)| [*first, *second])
        .collect();
    let mut owner: HashMap<&str, usize> = HashMap::new();
    for (index, block) in blocks.iter().enumerate() {
        for object in items_of(block).into_iter().flat_map(flatten) {
            owner.insert(object.id.as_str(), index);
        }
    }
    let process: Vec<bool> = blocks
        .iter()
        .map(|block| {
            block.graphic
                || block.container.as_ref().is_some_and(|container| {
                    flatten(container)
                        .iter()
                        .any(|object| linked.contains(object.id.as_str()))
                })
        })
        .collect();
    let mut parent: Vec<usize> = (0..blocks.len()).collect();
    for (first, second) in &links {
        let (Some(&one), Some(&other)) = (owner.get(first), owner.get(second)) else {
            continue;
        };
        if process[one] && process[other] {
            let (root_one, root_other) = (find(&mut parent, one), find(&mut parent, other));
            parent[root_one] = root_other;
        }
    }
    let mut wholes: HashMap<usize, usize> = HashMap::new();
    let mut result: Vec<Block<'a>> = Vec::new();
    for (index, block) in blocks.into_iter().enumerate() {
        if !process[index] {
            result.push(block);
            continue;
        }
        let rect = block.rect;
        let items = match block.container {
            Some(container) => vec![container],
            None => block.items,
        };
        let root = find(&mut parent, index);
        if let Some(&at) = wholes.get(&root) {
            result[at].items.extend(items);
        } else {
            wholes.insert(root, result.len());
            result.push(Block {
                container: None,
                items,
                rect,
                graphic: true,
            });
        }
    }
    for at in wholes.into_values() {
        result[at].rect = whole_rect(page, &result[at].items);
    }
    result
}

/// The box of a joined process graphic: the corners of its items and the bends of the pipes that
/// start in it.
fn whole_rect(page: &HmiPage, items: &[Item<'_>]) -> Rect {
    let ids = ids_of(items);
    let mut points: Vec<[f64; 2]> = Vec::new();
    for item in items {
        let rect = box_of(item.object);
        points.push([rect.x, rect.y]);
        points.push([rect.x + rect.width, rect.y + rect.height]);
    }
    for pipe in &page.pipes {
        if ids.contains(end_of(&pipe.from)) {
            points.extend(
                pipe.waypoints
                    .iter()
                    .map(|point| [coord(point[0]), coord(point[1])]),
            );
        }
    }
    let least = |axis: usize| {
        points
            .iter()
            .map(|point| point[axis])
            .fold(f64::INFINITY, f64::min)
    };
    let most = |axis: usize| {
        points
            .iter()
            .map(|point| point[axis])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    Rect {
        x: least(0),
        y: least(1),
        width: most(0) - least(0),
        height: most(1) - least(1),
    }
}

/// A block at the inner width of the page (`layOutBlock`).
fn lay_out_block(block: &Block<'_>, inner: f64) -> Laid {
    if block.graphic {
        let objects: Vec<&HmiObject> = block.items.iter().flat_map(flatten).collect();
        let factor = if block.rect.width > inner {
            inner / block.rect.width
        } else {
            1.0
        };
        return scaled(&objects, block.rect, factor);
    }
    if let Some(container) = &block.container {
        return arranged(container, inner, &piece_of);
    }
    match block.items.first() {
        Some(item) => leaf(
            item.object,
            inner,
            WIDE.contains(&item.object.kind.as_str()),
        ),
        None => Laid {
            width: 0.0,
            height: 0.0,
            objects: HashMap::new(),
            relative: Relative::Shifted { corner: [0.0, 0.0] },
        },
    }
}

/// One item of a container, laid out in the room the container leaves it (`pieceOf`).
fn piece_of(item: &Item<'_>, room: f64) -> Laid {
    if is_container(&item.object.kind) {
        let width = f64::from(item.object.size[0]).min(room);
        return arranged(item, width, &piece_of);
    }
    leaf(item.object, room, false)
}

/// A single object laid out in the room it has: a control narrower and as high as its label needs,
/// a wide object the room wide when it `takes` it and no wider otherwise, anything else scaled
/// uniformly when wider (`leaf`).
fn leaf(object: &HmiObject, room: f64, takes: bool) -> Laid {
    let design = [f64::from(object.size[0]), f64::from(object.size[1])];
    let kind = object.kind.as_str();
    let (width, height, caption) = if CONTROLS.contains(&kind) {
        let width = TOUCH.max(design[0].min(room));
        let sized = control_size(object, width);
        (width, sized.height, sized.caption)
    } else if WIDE.contains(&kind) {
        let width = if takes { room } else { design[0].min(room) };
        let height = if kind == "text" {
            text_height(object, width)
        } else {
            design[1]
        };
        (width, height, Vec::new())
    } else {
        let factor = if design[0] > room {
            room / design[0]
        } else {
            1.0
        };
        (
            js_round(design[0] * factor),
            js_round(design[1] * factor),
            Vec::new(),
        )
    };
    Laid {
        width,
        height,
        objects: HashMap::from([(
            object.id.clone(),
            Placed {
                at: [0.0, 0.0],
                size: [width, height],
                caption,
            },
        )]),
        relative: Relative::Shifted {
            corner: [coord(object.at[0]), coord(object.at[1])],
        },
    }
}

/// A text variant's size, weight and line height (`TEXT_VARIANTS`): body unless it names another.
fn text_variant(variant: Option<&str>) -> (f64, u32, f64) {
    match variant {
        Some("heading") => (26.0, 650, 34.0),
        Some("caption") => (14.0, 500, 20.0),
        _ => (18.0, 500, 24.0),
    }
}

/// A text's height in a width: its design height, or its lines' when they need more. A bound text
/// keeps one line, since the layout does not depend on values (`textHeight`).
fn text_height(object: &HmiObject, width: f64) -> f64 {
    let design = f64::from(object.size[1]);
    if object.bind.contains_key("text") {
        return design;
    }
    let (size, weight, line) = text_variant(object.variant.as_deref());
    let lines = wrap_lines(object.text.as_deref().unwrap_or(""), width, size, weight);
    design.max(count(lines.len()) * line)
}

/// A count of lines as a float.
#[allow(clippy::cast_precision_loss)] // A text has far fewer lines than 2^53.
fn count(lines: usize) -> f64 {
    lines as f64
}

#[cfg(test)]
#[path = "adaptive_phone_tests.rs"]
mod tests;
