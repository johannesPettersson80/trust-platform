// The Web IDE's Hardware inspector (specification 11, "Unified Web IDE hardware and settings interaction
// contract"), on a tank-level runtime of its own (serve-example.mjs, fixture web-ide) that serves the IDE
// itself. The inspector starts closed; a node's double-click opens it with that node's details, as a user
// does it. The tests change no file.
import { expect, test } from "@playwright/test";

const PORT = Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488);
const BASE = `http://127.0.0.1:${PORT}`;

/** Opens the Hardware tab and waits until its communication graph shows the runtime. */
async function openHardware(page) {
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
}

/** Where the first graph node whose details have the type `type` is drawn on the page. */
function nodePoint(page, type) {
  return page.evaluate((type) => {
    const [id] = [...hwState.fabricNodeMeta.entries()].find(([, meta]) => meta.type === type);
    const position = hwState.cy.getElementById(id).renderedPosition();
    const box = hwState.cy.container().getBoundingClientRect();
    return { x: box.left + position.x, y: box.top + position.y };
  }, type);
}

test("a runtime's double-click opens the inspector with the runtime's details", async ({ page }) => {
  await openHardware(page);
  const inspector = page.locator("#hwPropertyPanel");
  await expect(inspector).toBeHidden();

  const runtime = await nodePoint(page, "runtime");
  await page.mouse.dblclick(runtime.x, runtime.y);

  // Until 7 December 2026 (checklist G497) the double-click left the inspector closed: nothing on
  // the page opened it.
  await expect(inspector).toBeVisible();
  await expect(inspector.locator(".hw-prop-header")).toContainText("Runtime");
  await expect(inspector).toContainText("Cpu");
  await page.screenshot({ path: test.info().outputPath("inspector-runtime.png") });
});

test("an endpoint's double-click opens the inspector with the endpoint's details", async ({ page }) => {
  await openHardware(page);
  const endpoint = await nodePoint(page, "endpoint");
  await page.mouse.dblclick(endpoint.x, endpoint.y);

  const inspector = page.locator("#hwPropertyPanel");
  await expect(inspector).toBeVisible();
  await expect(inspector.locator(".hw-prop-header")).toContainText("Endpoint");
  await expect(inspector).toContainText(`127.0.0.1:${PORT}`);
});

test("with the inspector open, a module is chosen from its list and its editor shows", async ({ page }) => {
  await openHardware(page);
  const runtime = await nodePoint(page, "runtime");
  await page.mouse.dblclick(runtime.x, runtime.y);
  const inspector = page.locator("#hwPropertyPanel");
  await expect(inspector).toBeVisible();

  // A click on the graph's empty corner clears the selection, and the inspector lists the modules.
  const corner = await page.evaluate(() => {
    const box = hwState.cy.container().getBoundingClientRect();
    return { x: box.left + 24, y: box.top + 24 };
  });
  await page.mouse.click(corner.x, corner.y);
  // The graph shows the runtimes and their endpoints, not the modules, so the tip names any node.
  await expect(inspector.locator(".hw-inspector-note")).toHaveText("Tip: double-click a node in the graph to show its details here.");
  const module = inspector.locator("[data-hw-select]").first();
  await expect(module).toBeVisible();
  await module.click();

  await expect(inspector.locator('[data-hw-action="remove"]')).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("inspector-module.png") });
});
