// Adaptive display on a phone display (specification 39, §4 item 5, "Phone display"): a page laid
// out again at the width of its page area so that nothing scrolls sideways. The margin is 16 px,
// lists, trends, texts, panels and groups take the width, a control gets narrower and keeps its
// height, the process graphic scales uniformly, and every touch target gets a touch area of at
// least 44 × 44 px. Blocks are the same as for a tablet and are placed in the same reading order.

import {
  add,
  AdaptedPage,
  arranged,
  Block,
  blocksOf,
  Box,
  boxOf,
  CONTAINERS,
  CONTROLS,
  flatten,
  Item,
  Laid,
  overlap,
  PLACED_FACEPLATE,
  PLACED_HEADER,
  Placing,
  readingOrder,
  scaled,
  SPACE,
} from "./adaptiveShared";
import { controlSize, TOUCH } from "./controlLabels";
import type { HmiObjectModel, HmiPageModel } from "./model";
import { translate } from "./speech";
import { textVariant } from "./textStyle";
import { isTouchTarget, touchArea } from "./touch";
import { wrapLines } from "./wrap";

/** The margin at every side of the page. */
const MARGIN = 16;
/** The blocks that take the width of the page area, and the objects that take a container's. */
const WIDE = new Set(["table", "trend", "event-log", "alarm-list", "text", PLACED_FACEPLATE]);

/** What the layout needs besides the page: the faceplates placed on it, by object id, whose
 * objects it lays out at their placement's width; `null` where the project lacks one. */
export interface PhoneOptions {
  placed?: Record<string, HmiPageModel | null | undefined>;
}

/** The page laid out for a phone display whose page area is `area` wide and high. */
export function adaptPhone(page: HmiPageModel, area: [number, number], options: PhoneOptions = {}): AdaptedPage {
  const width = area[0];
  const inner = width - 2 * MARGIN;
  const models = options.placed ?? {};
  const blocks = joined(page, blocksOf(page));
  if (blocks.length === 0) return { page, size: [width, area[1]], fit: false };
  const placed: Box[] = [];
  const objects = new Map<string, Placing>();
  // The blocks whose pipes' bends move with them: the objects each holds and where it went.
  const processes: Array<{ ids: Set<string>; point: Laid["point"]; corner: [number, number] }> = [];
  for (const block of readingOrder(blocks)) {
    const laid = layOutBlock(block, inner, models);
    const x = block.box.x + laid.width > width - MARGIN ? width - MARGIN - laid.width : block.box.x;
    // Each block starts at the top margin and moves down until it overlaps none.
    const box: Box = { x: Math.max(MARGIN, x), y: MARGIN, width: laid.width, height: laid.height };
    if (placed.some((other) => overlap(box, other))) box.x = MARGIN;
    for (
      let blocking = placed.filter((other) => overlap(box, other));
      blocking.length > 0;
      blocking = placed.filter((other) => overlap(box, other))
    ) {
      box.y = Math.max(...blocking.map((other) => other.y + other.height)) + SPACE;
    }
    placed.push(box);
    for (const [id, where] of laid.objects) objects.set(id, { ...where, at: add(where.at, [box.x, box.y]) });
    if (block.graphic)
      processes.push({
        ids: new Set(
          itemsOf(block)
            .flatMap(flatten)
            .map((object) => object.id),
        ),
        point: laid.point,
        corner: [box.x, box.y],
      });
  }
  const bottom = Math.max(...placed.map((box) => box.y + box.height));
  return {
    page: {
      ...page,
      object: page.object.map((object) => adaptedObject(object, objects.get(object.id))),
      pipe: page.pipe.map((pipe) => {
        const frame = processes.find((process) => process.ids.has(endOf(pipe.from)));
        return frame && pipe.waypoints
          ? { ...pipe, waypoints: pipe.waypoints.map((point) => add(frame.point(point), frame.corner)) }
          : pipe;
      }),
    },
    size: [width, Math.max(area[1], bottom + MARGIN)],
    fit: false,
  };
}

/** The faceplate's content in a placement `width` wide on a phone display: at its design size when
 * it fits, else laid out again at that width (§4 item 5). Its objects start under the header. */
export function placedContent(model: HmiPageModel, width: number): AdaptedPage {
  const design = model.size ?? [width, 0];
  return design[0] <= width ? { page: model, size: design, fit: false } : adaptPhone(model, [width, 0]);
}

/** An object at its laid place, with its touch area when it is a touch target. */
function adaptedObject(object: HmiObjectModel, where: Placing | undefined): HmiObjectModel {
  if (!where) return object;
  const moved: HmiObjectModel = { ...object, at: where.at, size: where.size };
  if (where.caption) moved.caption = where.caption;
  return isTouchTarget(moved) ? { ...moved, touch: touchArea(moved) } : moved;
}

function itemsOf(block: Block): Item[] {
  return block.container ? [block.container] : block.items;
}

/** The object a pipe's port names (`<object id>.<port>`, §6). */
function endOf(port: string): string {
  return port.split(".")[0];
}

/**
 * The blocks with the process graphic made whole (§4 item 5): a panel or group that holds an
 * object a pipe ends at, or an instrument (`attach`, `measures`, `acts_on`) or what it is joined
 * to, is part of the process graphic, and so is every block joined to it by a pipe or an
 * instrument. They become one block, whose box holds the bends of the pipes that start in it.
 */
function joined(page: HmiPageModel, blocks: Block[]): Block[] {
  const owner = new Map<string, number>();
  blocks.forEach((block, index) =>
    itemsOf(block)
      .flatMap(flatten)
      .forEach((object) => owner.set(object.id, index)),
  );
  const links: Array<[string, string]> = page.pipe.map((pipe) => [endOf(pipe.from), endOf(pipe.to)]);
  for (const object of page.object) {
    for (const target of [object.attach, object.measures, object.acts_on]) {
      if (!target) continue;
      if (!target.startsWith("pipe:")) links.push([object.id, target]);
      else if (page.pipe[Number(target.slice(5))])
        links.push([object.id, endOf(page.pipe[Number(target.slice(5))].from)]);
    }
  }
  const linked = new Set(links.flat());
  const process = new Set<number>();
  blocks.forEach((block, index) => {
    if (block.graphic || (block.container && flatten(block.container).some((object) => linked.has(object.id))))
      process.add(index);
  });
  const parent = blocks.map((_block, index) => index);
  const find = (index: number): number => (parent[index] === index ? index : (parent[index] = find(parent[index])));
  for (const [first, second] of links) {
    const [a, b] = [owner.get(first), owner.get(second)];
    if (a !== undefined && b !== undefined && process.has(a) && process.has(b)) parent[find(a)] = find(b);
  }
  const wholes = new Map<number, Block>();
  const result: Block[] = [];
  blocks.forEach((block, index) => {
    if (!process.has(index)) {
      result.push(block);
      return;
    }
    const root = find(index);
    const whole = wholes.get(root);
    if (whole) whole.items.push(...itemsOf(block));
    else {
      const made: Block = { items: [...itemsOf(block)], box: block.box, graphic: true };
      wholes.set(root, made);
      result.push(made);
    }
  });
  for (const whole of wholes.values()) {
    const ids = new Set(whole.items.flatMap(flatten).map((object) => object.id));
    const corners = whole.items.flatMap((item) => [boxOf(item.object)]).flatMap(cornersOf);
    const bends = page.pipe.filter((pipe) => ids.has(endOf(pipe.from))).flatMap((pipe) => pipe.waypoints ?? []);
    const points = [...corners, ...bends];
    const [left, upper] = [Math.min(...points.map((point) => point[0])), Math.min(...points.map((point) => point[1]))];
    whole.box = {
      x: left,
      y: upper,
      width: Math.max(...points.map((point) => point[0])) - left,
      height: Math.max(...points.map((point) => point[1])) - upper,
    };
  }
  return result;
}

function cornersOf(box: Box): Array<[number, number]> {
  return [
    [box.x, box.y],
    [box.x + box.width, box.y + box.height],
  ];
}

/** A block at the inner width of the page. */
function layOutBlock(block: Block, inner: number, models: NonNullable<PhoneOptions["placed"]>): Laid {
  if (block.graphic) {
    const all = block.items.flatMap(flatten);
    return scaled(all, block.box, block.box.width > inner ? inner / block.box.width : 1);
  }
  if (block.container) return arranged(block.container, inner, (item, room) => pieceOf(item, room, models));
  const object = block.items[0].object;
  return leaf(object, inner, WIDE.has(object.type), models);
}

/** One item of a container, laid out in the room the container leaves it. */
function pieceOf(item: Item, room: number, models: NonNullable<PhoneOptions["placed"]>): Laid {
  const object = item.object;
  if (CONTAINERS.has(object.type))
    return arranged(item, Math.min(object.size[0], room), (inside, space) => pieceOf(inside, space, models));
  return leaf(object, room, false, models);
}

/** A single object laid out in the room it has: a control narrower and as high as its label needs,
 * a wide object the room wide when it `takes` it and no wider otherwise, anything else scaled
 * uniformly when wider. */
function leaf(object: HmiObjectModel, room: number, takes: boolean, models: NonNullable<PhoneOptions["placed"]>): Laid {
  const [designWidth, designHeight] = object.size;
  let width: number;
  let height = designHeight;
  let caption: string[] | undefined;
  if (CONTROLS.has(object.type)) {
    width = Math.max(TOUCH, Math.min(designWidth, room));
    const sized = controlSize(object, width);
    height = sized.height;
    caption = sized.caption;
  } else if (WIDE.has(object.type)) {
    width = takes ? room : Math.min(designWidth, room);
    if (object.type === "text") height = textHeight(object, width);
    else if (object.type === PLACED_FACEPLATE) {
      const model = models[object.id];
      if (model) height = PLACED_HEADER + placedContent(model, width).size[1];
    }
  } else {
    const k = designWidth > room ? room / designWidth : 1;
    width = Math.round(designWidth * k);
    height = Math.round(designHeight * k);
  }
  const where: Placing = { at: [0, 0], size: [width, height], ...(caption ? { caption } : {}) };
  return {
    width,
    height,
    objects: new Map([[object.id, where]]),
    point: (point) => [point[0] - object.at[0], point[1] - object.at[1]],
  };
}

/** A text's height in a width: its design height, or its lines' when they need more. A bound text
 * keeps one line, since the layout does not depend on values. */
function textHeight(object: HmiObjectModel, width: number): number {
  if (object.bind.text) return object.size[1];
  const style = textVariant(object.variant);
  const lines = wrapLines(translate(object.text ?? ""), width, style.size, style.weight);
  return Math.max(object.size[1], lines.length * style.line);
}
