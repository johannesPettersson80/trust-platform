// Where the Web IDE's Hardware graph draws its nodes and links on the page, for tests that click them
// as a user does (checklist G521).
//
// Hardware draws the graph as soon as it has read the configuration, but the graph takes its canvas's
// size, and is fitted to it, only in a pass 260 ms after the next frame (ide-hardware.js,
// hwScheduleCanvasRelayout). Until that pass the graph keeps the size that the canvas had before it was
// shown, and a click there misses what it aims at. Since the IDE stopped waiting for the browser's
// analysis engine as it starts (checklist G505, 7 December 2026), the tests' clicks came in that window:
// Edit Link never showed and the inspector stayed closed. The canvas is also taller than the window
// (ide-07.css, --hw-canvas-height), so the graph's lowest node is drawn partly below it.

/** In the page: the point of the fabric node (`kind` "node") or link (`kind` "link") whose details
 * have the type `type`, and the runtime ID `runtimeId` where one is given, and whether the graph has
 * settled. A node's point is the middle of the part of it that the window shows; a link's is its
 * middle. */
function graphPoint({ kind, type, runtimeId }) {
  const cy = hwState.cy;
  const container = cy.container();
  const settled =
    !hwState.hydrating &&
    hwCanvasRelayoutFrame === null &&
    Math.round(cy.width()) === container.clientWidth &&
    Math.round(cy.height()) === container.clientHeight;
  const box = container.getBoundingClientRect();
  const shown = {
    left: Math.max(box.left, 0),
    top: Math.max(box.top, 0),
    right: Math.min(box.right, window.innerWidth),
    bottom: Math.min(box.bottom, window.innerHeight),
  };
  if (kind === "corner") {
    return { settled, x: box.left + 24, y: box.top + 24, visible: true };
  }
  const details = kind === "node" ? hwState.fabricNodeMeta : hwState.fabricEdgeMeta;
  const [id] =
    [...details.entries()].find(([, meta]) => meta.type === type && (!runtimeId || meta.runtimeId === runtimeId)) ||
    [];
  if (!id) {
    return { settled: false, x: 0, y: 0, visible: false };
  }
  const element = cy.getElementById(id);
  if (kind === "node") {
    const node = element.renderedBoundingBox({ includeLabels: false, includeOverlays: false });
    const left = Math.max(box.left + node.x1, shown.left);
    const right = Math.min(box.left + node.x2, shown.right);
    const top = Math.max(box.top + node.y1, shown.top);
    const bottom = Math.min(box.top + node.y2, shown.bottom);
    return {
      settled,
      x: (left + right) / 2,
      y: (top + bottom) / 2,
      visible: right - left > 16 && bottom - top > 16,
    };
  }
  const middle = element.renderedMidpoint();
  const x = box.left + middle.x;
  const y = box.top + middle.y;
  return {
    settled,
    x,
    y,
    visible: x > shown.left && x < shown.right && y > shown.top && y < shown.bottom,
  };
}

/** The point that `graphPoint` gives for `target` once the graph has settled: Hardware is not reading
 * the configuration, no fit waits for a frame, the graph has its canvas's size, and two reads 400 ms
 * apart agree. */
async function settledPoint(page, target, what) {
  let last = null;
  for (let attempt = 0; attempt < 25; attempt += 1) {
    const next = await page.evaluate(graphPoint, target);
    if (next.settled && last && Math.abs(next.x - last.x) < 0.5 && Math.abs(next.y - last.y) < 0.5) {
      if (!next.visible) {
        throw new Error(`the Hardware graph draws ${what} outside the window`);
      }
      return { x: next.x, y: next.y };
    }
    last = next.settled ? next : null;
    await page.waitForTimeout(400);
  }
  throw new Error(`the Hardware graph did not settle within 10 s to show ${what}`);
}

/** Where the settled graph shows the first node whose details have the type `type`. */
export function settledNodePoint(page, type) {
  return settledPoint(page, { kind: "node", type }, `the ${type} node`);
}

/** Where the settled graph shows the node of the runtime `runtimeId`, one of a workspace's runtimes. */
export function settledRuntimePoint(page, runtimeId) {
  return settledPoint(page, { kind: "node", type: "runtime", runtimeId }, `runtime ${runtimeId}'s node`);
}

/** Where the settled graph shows the middle of the first link whose details have the type `type`. */
export function settledLinkPoint(page, type) {
  return settledPoint(page, { kind: "link", type }, `the ${type} link`);
}

/** A point in the settled graph's empty top-left corner, where a click clears the selection. */
export function settledCornerPoint(page) {
  return settledPoint(page, { kind: "corner" }, "its corner");
}
