// Touch targets on a phone display (specification 39, §4 item 5, "Phone display"): which objects
// the display counts as touch targets, the touch area each has, and which of several overlapping
// areas a press goes to.

import { CONTROLS, TOUCH } from "./adaptiveShared";
import type { HmiObjectModel } from "./model";

/** What a click on an object opens: its own click, else, for equipment that names its panel, that
 * panel (§21.1). A placed panel opens nothing. */
export function opens(object: HmiObjectModel): [string, string] | undefined {
  const own = object.click ? Object.entries(object.click).find(([key]) => key !== "instance") : undefined;
  return own ?? (object.type !== "faceplate" && object.faceplate ? ["faceplate", object.faceplate] : undefined);
}

/** Whether the display counts an object as a touch target: a control, a page button (one of the
 * controls), or an object with a click or a panel to open. */
export function isTouchTarget(object: HmiObjectModel): boolean {
  return CONTROLS.has(object.type) || opens(object) !== undefined;
}

/** The box an object is drawn in, in page pixels: a quarter turn, any rotation that is not a
 * multiple of 180, swaps its width and height about its centre. */
export function drawnBox(object: HmiObjectModel): { x: number; y: number; width: number; height: number } {
  const [x, y] = object.at;
  const [width, height] = object.size;
  if (object.rotation % 180 === 0) return { x, y, width, height };
  return { x: x + width / 2 - height / 2, y: y + height / 2 - width / 2, width: height, height: width };
}

/** The size of an object's touch area before it is turned: at least 44 × 44 px about the centre. */
export function touchSize(object: HmiObjectModel): [number, number] {
  return [Math.max(TOUCH, object.size[0]), Math.max(TOUCH, object.size[1])];
}

/** An object's touch area in page pixels, as the object lies in the layout: its drawn box made
 * larger about its centre to at least 44 × 44 px. */
export function touchArea(object: HmiObjectModel): [number, number, number, number] {
  const [width, height] = touchSize(object);
  const box = drawnBox(object);
  const [across, down] = object.rotation % 180 === 0 ? [width, height] : [height, width];
  return [box.x + box.width / 2 - across / 2, box.y + box.height / 2 - down / 2, across, down];
}

/**
 * The object a press at a point goes to: of the objects whose touch area holds the point, the one
 * whose drawing is nearest to it (the distance from the point to the drawn box, 0 inside it); the
 * object later in the page on a tie. Nothing when no area holds the point.
 */
export function pressedObject(objects: HmiObjectModel[], x: number, y: number): string | undefined {
  let found: string | undefined;
  let nearest = Infinity;
  for (const object of objects) {
    if (!object.touch) continue;
    const [left, top, width, height] = object.touch;
    if (x < left || x > left + width || y < top || y > top + height) continue;
    const box = drawnBox(object);
    const distance = Math.hypot(
      Math.max(box.x - x, 0, x - (box.x + box.width)),
      Math.max(box.y - y, 0, y - (box.y + box.height)),
    );
    if (distance <= nearest) {
      found = object.id;
      nearest = distance;
    }
  }
  return found;
}
