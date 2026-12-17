// Adaptive display (specification 39, §4 item 5): a page laid out for a page area smaller than
// its design size, at scale 1, so its texts and touch targets keep their sizes. The page is
// divided into blocks, each top-level panel or group with what lies inside it and the rest of
// the page as the process graphic; blocks that do not fit move, and a block too wide scales or,
// arranged, rearranges its objects. A phone display lays the page out by the rules of
// `adaptivePhone.ts`.

import {
  add,
  AdaptedPage,
  arranged,
  Block,
  blocksOf,
  Box,
  flatten,
  Laid,
  overlap,
  readingOrder,
  scaled,
  scaleFor,
  SPACE,
} from "./adaptiveShared";
import { adaptPhone, PhoneOptions } from "./adaptivePhone";
import type { DrawFrame, HmiPageModel } from "./model";
import { withSpeech } from "./speech";

export type { AdaptedPage };

/** What a layout may need besides the page and the areas. */
export interface AdaptOptions extends PhoneOptions {
  /** The area is a phone display's (§4 item 11): the page is laid out by §4 item 5's phone rules. */
  phone?: boolean;
  /** The language the page is measured in; the display's own when left out. */
  speech?: Pick<DrawFrame, "texts" | "language" | "longest">;
}

/** The page laid out for a page area of `area` pixels; `design` is its design size. */
export function adaptPage(
  page: HmiPageModel,
  design: [number, number],
  area: [number, number],
  options: AdaptOptions = {},
): AdaptedPage {
  // Shared regions reserve real screen space. Keep their authored layout and scroll when
  // needed; automatic block reflow cannot move a page object into its shared sidebar.
  if (page.regions?.length) return { page, size: design, fit: area[0] >= design[0] && area[1] >= design[1] };
  if (area[0] >= design[0] && area[1] >= design[1]) return { page, size: design, fit: true };
  if (area[0] >= design[0]) return { page, size: design, fit: false };
  if (options.phone) {
    const phone = (): AdaptedPage => adaptPhone(page, area, options);
    return options.speech ? withSpeech(options.speech, phone) : phone();
  }
  const width = area[0];
  const blocks = blocksOf(page);
  if (blocks.length === 0) return { page, size: [width, area[1]], fit: false };
  const margin = Math.max(0, Math.min(...blocks.map((block) => block.box.x)));
  const top = Math.max(0, Math.min(...blocks.map((block) => block.box.y)));
  const placed: Box[] = [];
  const objects = new Map<string, { at: [number, number]; size: [number, number] }>();
  let pipePoint: ((point: [number, number]) => [number, number]) | undefined;
  for (const block of readingOrder(blocks)) {
    const laid = layOut(block, width - 2 * margin);
    let x = block.box.x;
    if (x + laid.width > width - margin) x = Math.max(margin, width - margin - laid.width);
    const box: Box = { x, y: block.box.y, width: laid.width, height: laid.height };
    // A block that would overlap where it fits starts a new row at the left margin.
    if (placed.some((other) => overlap(box, other))) box.x = margin;
    for (
      let blocking = placed.filter((other) => overlap(box, other));
      blocking.length > 0;
      blocking = placed.filter((other) => overlap(box, other))
    ) {
      box.y = Math.max(...blocking.map((other) => other.y + other.height)) + SPACE;
    }
    placed.push(box);
    for (const [id, where] of laid.objects)
      objects.set(id, { at: [box.x + where.at[0], box.y + where.at[1]], size: where.size });
    if (block.graphic) pipePoint = (point) => add(laid.point(point), [box.x, box.y]);
  }
  const right = Math.max(...placed.map((box) => box.x + box.width));
  const bottom = Math.max(...placed.map((box) => box.y + box.height));
  return {
    page: {
      ...page,
      object: page.object.map((object) => {
        const where = objects.get(object.id);
        return where ? { ...object, at: where.at, size: where.size } : object;
      }),
      pipe: page.pipe.map((pipe) =>
        pipe.waypoints && pipePoint ? { ...pipe, waypoints: pipe.waypoints.map(pipePoint) } : pipe,
      ),
    },
    size: [Math.max(width, right + margin), Math.max(area[1], bottom + top)],
    fit: false,
  };
}

/** A block at the width between the margins: as designed when it fits; else an arranged
 * container rearranges its objects and any other block scales uniformly. */
function layOut(block: Block, inner: number): Laid {
  const items = block.container ? [block.container] : block.items;
  const all = items.flatMap(flatten);
  if (block.box.width <= inner) return scaled(all, block.box, 1);
  const container = block.container?.object;
  if (block.container && container?.arrange) return arranged(block.container, inner);
  return scaled(all, block.box, scaleFor(all, inner / block.box.width));
}
