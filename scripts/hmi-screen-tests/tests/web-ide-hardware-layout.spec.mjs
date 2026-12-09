// The Web IDE's Hardware tab fits the window (specification 11, "Unified Web IDE hardware and settings
// interaction contract"), on a tank-level runtime of its own (serve-example.mjs, fixture web-ide) that
// serves the IDE itself. The tests change no file.
import { expect, test } from "@playwright/test";
import { settledCornerPoint, settledNodePoint } from "./hardware-graph.mjs";

const PORT = Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488);
const BASE = `http://127.0.0.1:${PORT}`;

/** In the page, from its first frame on: each frame in which Hardware draws its graph, with the
 * canvas's size, the size that the graph was laid out at, and the box that the graph is drawn in, in
 * the canvas's pixels. */
function recordGraphFrames() {
  window.hardwareFrames = [];
  const frame = () => {
    const cy = typeof hwState === "object" && hwState ? hwState.cy : null;
    if (cy && cy.nodes().length > 0 && getComputedStyle(cy.container()).display !== "none") {
      const canvas = cy.container();
      const graph = cy.elements().renderedBoundingBox({ includeLabels: true });
      window.hardwareFrames.push({
        canvas: [canvas.clientWidth, canvas.clientHeight],
        laidOut: [Math.round(cy.width()), Math.round(cy.height())],
        graph: [graph.x1, graph.y1, graph.x2, graph.y2].map(Math.round),
      });
    }
    if (window.hardwareFrames.length < 600) requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}

/** Opens the Hardware tab in a window of `width` by `height` pixels, recording the graph's frames,
 * and waits until the graph shows the runtime and has settled. */
async function openHardware(page, width, height) {
  await page.setViewportSize({ width, height });
  await page.addInitScript(recordGraphFrames);
  await page.goto(`${BASE}/ide/hardware`, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
  await page.waitForFunction(
    () =>
      typeof hwState === "object" &&
      hwState.cy &&
      [...hwState.fabricNodeMeta.values()].some((meta) => meta.type === "runtime"),
    null,
    { timeout: 60_000 },
  );
  await settledCornerPoint(page);
}

/** Where the canvas, the status bar, the list of components, the inspector and each node of the
 * graph are, in the window's pixels. */
function layoutOf(page) {
  return page.evaluate(() => {
    const box = (selector) => {
      const rect = document.querySelector(selector).getBoundingClientRect();
      return { top: rect.top, bottom: rect.bottom, left: rect.left, right: rect.right };
    };
    const canvas = box("#hwCanvas");
    const container = hwState.cy.container();
    const left = canvas.left + container.clientLeft;
    const top = canvas.top + container.clientTop;
    return {
      canvas,
      status: box(".ide-unified-statusbar"),
      components: box("#hardwarePalette"),
      inspector: box("#hwPropertyPanel"),
      nodes: hwState.cy
        .nodes()
        .filter((node) => node.visible())
        .map((node) => {
          const drawn = node.renderedBoundingBox({ includeLabels: true });
          return {
            name: String(node.data("label") || node.id()).split("\n")[0],
            top: top + drawn.y1,
            bottom: top + drawn.y2,
            left: left + drawn.x1,
            right: left + drawn.x2,
          };
        }),
    };
  });
}

/** Expects every node of the graph inside the canvas. */
function expectNodesInCanvas(layout) {
  expect(layout.nodes.length).toBeGreaterThan(0);
  for (const node of layout.nodes) {
    expect(node.top, `the top of ${node.name}`).toBeGreaterThanOrEqual(layout.canvas.top - 1);
    expect(node.bottom, `the bottom of ${node.name}`).toBeLessThanOrEqual(layout.canvas.bottom + 1);
    expect(node.left, `the left of ${node.name}`).toBeGreaterThanOrEqual(layout.canvas.left - 1);
    expect(node.right, `the right of ${node.name}`).toBeLessThanOrEqual(layout.canvas.right + 1);
  }
}

/** Opens the inspector as a user does, with a double-click on the runtime, and waits until it has
 * opened with the runtime's details and the graph has been fitted again beside or above it. */
async function openInspectorOnRuntime(page) {
  const runtime = await settledNodePoint(page, "runtime");
  await page.mouse.dblclick(runtime.x, runtime.y);
  const inspector = page.locator("#hwPropertyPanel");
  await expect(inspector).toBeVisible();
  await expect(inspector).toContainText("Cpu");
  await expect
    .poll(() => inspector.evaluate((panel) => panel.getBoundingClientRect().width))
    .toBeGreaterThanOrEqual(320);
  // The runtime where the graph has been fitted again to the canvas, two reads 400 ms apart.
  await settledNodePoint(page, "runtime");
}

// Wrong behaviour caught: a canvas at least 980 pixels tall, and a list of components that made the
// page about 1,240 pixels tall, so that the graph's runtime and the status bar were below the window
// (checklist G523); and a graph laid out at the 0 by 0 pixels of its hidden canvas, drawn partly
// outside the canvas for about half a second.
for (const [width, height] of [
  [1280, 800],
  [1920, 1080],
]) {
  test(`in a window of ${width} by ${height} pixels the graph fills the tab and is in view from its first frame`, async ({
    page,
  }) => {
    await openHardware(page, width, height);
    const layout = await layoutOf(page);

    expect(layout.status.bottom, "the bottom of the status bar").toBeLessThanOrEqual(height);
    expect(layout.components.bottom, "the end of the list of components").toBeLessThanOrEqual(height);
    expect(layout.canvas.bottom, "the canvas ends above the status bar").toBeLessThanOrEqual(layout.status.top);
    expect(layout.status.top - layout.canvas.bottom, "the canvas fills the tab").toBeLessThan(40);
    expectNodesInCanvas(layout);

    const frames = await page.evaluate(() => window.hardwareFrames);
    expect(frames.length).toBeGreaterThan(0);
    for (const [index, frame] of frames.entries()) {
      expect(frame.laidOut, `frame ${index}: the size that the graph was laid out at`).toEqual(frame.canvas);
      const [x1, y1, x2, y2] = frame.graph;
      expect(
        x1 >= 0 && y1 >= 0 && x2 <= frame.canvas[0] && y2 <= frame.canvas[1],
        `frame ${index}: the graph at ${frame.graph} inside the canvas of ${frame.canvas}`,
      ).toBe(true);
    }
    await page.screenshot({ path: test.info().outputPath(`hardware-${width}x${height}.png`) });
  });
}

// Wrong behaviour caught: an inspector that opened below the graph in a window up to 1,320 pixels
// wide, so that the graph had a strip too low to show it (checklist G523).
test("in a window of 1280 by 800 pixels the inspector opens beside the graph, which stays in view", async ({ page }) => {
  await openHardware(page, 1280, 800);
  await openInspectorOnRuntime(page);
  const layout = await layoutOf(page);

  expect(layout.inspector.left, "the inspector is right of the canvas").toBeGreaterThanOrEqual(layout.canvas.right);
  expect(layout.inspector.top, "the inspector is beside the canvas").toBeLessThan(layout.canvas.bottom);
  expect(layout.inspector.bottom, "the inspector ends above the status bar").toBeLessThanOrEqual(layout.status.top);
  expectNodesInCanvas(layout);
  await page.screenshot({ path: test.info().outputPath("hardware-1280x800-inspector.png") });
});

// Wrong behaviour caught: in a window narrower than 1,161 pixels, where the page scrolls, a canvas
// that shrinks to its 320 pixels below the window's height, or an inspector that opens beside a
// graph with too little width left.
test("in a window 1,100 pixels wide the inspector opens below the graph, whose canvas keeps two thirds of the window's height", async ({
  page,
}) => {
  await openHardware(page, 1100, 800);
  let layout = await layoutOf(page);
  expect(layout.canvas.bottom - layout.canvas.top, "the canvas's height").toBeGreaterThanOrEqual(0.68 * 800 - 1);
  expectNodesInCanvas(layout);

  await openInspectorOnRuntime(page);
  layout = await layoutOf(page);
  expect(layout.inspector.top, "the inspector is below the canvas").toBeGreaterThanOrEqual(layout.canvas.bottom);
  expectNodesInCanvas(layout);
  await page.screenshot({ path: test.info().outputPath("hardware-1100x800-inspector.png"), fullPage: true });
});
