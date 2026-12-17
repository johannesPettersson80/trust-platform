//! The adaptive layout of a page for an area smaller than its design size (specification 39, §4
//! item 5): at its design size when the area is at least that large, else laid out again in blocks
//! at the area's width, each block at scale 1 or scaled, and arranged containers rearranged. A phone
//! display (§4 item 11) lays the page out by the rules of `adaptive_phone.rs`.
//!
//! Port of `editors/vscode/src/hmiBuilder/drawing/adaptive.ts`: `adaptPage` and the layout it calls.
//! Its drawing is not ported. The adapted page keeps its pipes, whose bends move with the process
//! graphic as the `TypeScript` moves them.

use std::collections::HashMap;

use trust_runtime::hmi::page_files::HmiPage;

use super::adaptive_phone::adapt_phone;
use super::adaptive_shared::{
    arranged, blocks_of, drawn_placed, flatten, move_clear, reading_order, scale_for, scaled,
    shrunk_piece, unchanged, whole, whole_size, AdaptedPage, Block, Laid, Placed, Relative,
};
use super::geometry::{coord, drawn_box, Rect};

/// The page as it is laid out for an area of `area` pixels, where `design` is its design size
/// (`adaptPage`). An area at least the design size keeps the design, scaled to fit; a narrower area
/// lays the blocks out again at its width, by the phone rules when `phone` is set.
#[must_use]
pub(super) fn adapt_page(
    page: &HmiPage,
    design: [u32; 2],
    area: [u32; 2],
    phone: bool,
) -> AdaptedPage {
    let design_size = [f64::from(design[0]), f64::from(design[1])];
    let fits = area[0] >= design[0] && area[1] >= design[1];
    // Shared regions reserve real screen space: their authored layout is kept and scrolls when
    // needed, since blocks cannot move a page object into its shared sidebar.
    if !page.regions.is_empty() || fits {
        return unchanged(page, design_size, fits);
    }
    if area[0] >= design[0] {
        return unchanged(page, design_size, false);
    }
    if phone {
        return adapt_phone(page, area);
    }
    laid_out_at_width(page, area)
}

/// The page laid out again at the width of the area, its blocks placed in reading order, and as
/// tall as they need (the layout part of `adaptPage`).
fn laid_out_at_width(page: &HmiPage, area: [u32; 2]) -> AdaptedPage {
    let width = f64::from(area[0]);
    let height = f64::from(area[1]);
    let blocks = blocks_of(page);
    if blocks.is_empty() {
        return unchanged(page, [width, height], false);
    }
    let margin = blocks
        .iter()
        .map(|block| block.rect.x)
        .fold(f64::INFINITY, f64::min)
        .max(0.0);
    let top = blocks
        .iter()
        .map(|block| block.rect.y)
        .fold(f64::INFINITY, f64::min)
        .max(0.0);
    let mut placed: Vec<Rect> = Vec::new();
    let mut objects: HashMap<String, Placed> = HashMap::new();
    // The process graphic's bends move with it: its relative mapping and the corner it was placed at.
    let mut graphic_frame: Option<(Relative, [f64; 2])> = None;
    for index in reading_order(&blocks) {
        let block = &blocks[index];
        let laid = layout(block, width - 2.0 * margin);
        let mut x = block.rect.x;
        if x + laid.width > width - margin {
            x = margin.max(width - margin - laid.width);
        }
        let mut rect = Rect {
            x,
            y: block.rect.y,
            width: laid.width,
            height: laid.height,
        };
        move_clear(&mut rect, &placed, margin);
        placed.push(rect);
        let relative = laid.relative;
        for (id, where_) in laid.objects {
            objects.insert(
                id,
                Placed::new([rect.x + where_.at[0], rect.y + where_.at[1]], where_.size),
            );
        }
        if block.graphic {
            graphic_frame = Some((relative, [rect.x, rect.y]));
        }
    }
    let right = placed
        .iter()
        .map(|rect| rect.x + rect.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = placed
        .iter()
        .map(|rect| rect.y + rect.height)
        .fold(f64::NEG_INFINITY, f64::max);

    let size = [width.max(right + margin), height.max(bottom + top)];
    adapted_page(page, &objects, graphic_frame, size)
}

/// The adapted page: each object at its laid place with its drawn box, and the pipes' bends moved
/// with the process graphic (the end of `adaptPage`).
fn adapted_page(
    page: &HmiPage,
    objects: &HashMap<String, Placed>,
    graphic_frame: Option<(Relative, [f64; 2])>,
    size: [f64; 2],
) -> AdaptedPage {
    let mut adapted = page.clone();
    let mut boxes = Vec::with_capacity(page.objects.len());
    for (object, adapted_object) in page.objects.iter().zip(adapted.objects.iter_mut()) {
        match objects.get(&object.id) {
            Some(placement) => {
                adapted_object.at = [whole(placement.at[0]), whole(placement.at[1])];
                adapted_object.size =
                    [whole_size(placement.size[0]), whole_size(placement.size[1])];
                boxes.push(drawn_placed(placement, object.rotation));
            }
            None => boxes.push(drawn_box(object)),
        }
    }
    if let Some((relative, corner)) = graphic_frame {
        for pipe in &mut adapted.pipes {
            for waypoint in &mut pipe.waypoints {
                let [x, y] = relative.apply([coord(waypoint[0]), coord(waypoint[1])]);
                *waypoint = [whole(x + corner[0]), whole(y + corner[1])];
            }
        }
    }
    let count = page.objects.len();
    AdaptedPage {
        page: adapted,
        size,
        fit: false,
        boxes,
        touch: vec![None; count],
        captions: vec![Vec::new(); count],
    }
}

/// A block at the width between the margins: as designed when it fits; else an arranged container
/// rearranges its objects, and any other block scales uniformly (`layOut`).
fn layout(block: &Block<'_>, inner: f64) -> Laid {
    let objects: Vec<_> = match &block.container {
        Some(container) => flatten(container),
        None => block.items.iter().flat_map(flatten).collect(),
    };
    if block.rect.width <= inner {
        return scaled(&objects, block.rect, 1.0);
    }
    if let Some(container) = block
        .container
        .as_ref()
        .filter(|container| container.object.arrange.is_some())
    {
        return arranged(container, inner, &shrunk_piece);
    }
    scaled(
        &objects,
        block.rect,
        scale_for(&objects, inner / block.rect.width),
    )
}

#[cfg(test)]
#[path = "adaptive_tests.rs"]
mod tests;
