// What the Web IDE's Hardware journeys that save io.toml share (specification 11, I/O configuration
// routes). They run on a tank-level runtime of its own (serve-example.mjs, fixture web-ide) that serves
// the IDE itself, read and write its project's io.toml, and drive the canvas as a user does.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { settledCornerPoint, settledNodePoint } from "./hardware-graph.mjs";

const PORT = Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488);
export const BASE = `http://127.0.0.1:${PORT}`;

/** Line A's I/O configuration as Devices & Connections writes it: two Modbus/TCP couplers of one name,
 * with comments, and a safe state. */
export const TWO_COUPLERS = `# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:1502" # filling
unit_id = 1
timeout_ms = 500

# The capping station's coupler
[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:1503" # capping
unit_id = 2
timeout_ms = 500

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
`;

/** Calls the IDE server's `path` with the page's own session. */
export function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** io.toml as the IDE server has it, `{ content, version }`, with a marker in place of each secret. */
export function ioToml(page) {
  return api(page, "/api/ide/file?path=io.toml");
}

/** io.toml as it is stored, its secrets too, which the IDE's file route gives as markers: read from
 * the active project's folder, on the host that serves the IDE. */
export async function storedIoToml(page) {
  const project = await api(page, "/api/ide/project");
  return readFileSync(join(project.active_project, "io.toml"), "utf8");
}

/** Writes `content` to io.toml as another writer does: with the page's session, past the page's
 * routes, over the version that the server has now. */
export async function anotherWriterWrites(page, content) {
  const current = await ioToml(page);
  const headers = await page.evaluate(() => apiHeaders());
  const response = await page.request.post(`${BASE}/api/ide/file`, {
    headers,
    data: { path: "io.toml", expected_version: current.version, content },
  });
  expect(response.status()).toBe(200);
}

/** Puts `content` back into io.toml over the version that the server has then. After a journey that
 * failed, a save that it left under way can write between the read of the version and the write, so
 * that a conflict is tried again rather than reported in place of the journey's own failure. */
export async function restoreIoToml(page, content) {
  for (let attempt = 1; ; attempt += 1) {
    const current = await ioToml(page);
    if (current.content === content) return;
    try {
      await api(page, "/api/ide/file", { path: "io.toml", expected_version: current.version, content });
      return;
    } catch (error) {
      if (attempt === 5 || !String(error).includes("conflict")) throw error;
      await page.waitForTimeout(200);
    }
  }
}

/** Opens the IDE on its Code tab and waits until it has started. */
export async function openIde(page) {
  await page.goto(`${BASE}/ide/code`, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Shows the Hardware tab and waits until its graph shows the runtime and Hardware has read the
 * configuration. */
export async function showHardware(page) {
  await page.locator("#ideTabBtn_hardware").click();
  await page.waitForFunction(
    () =>
      typeof hwState === "object" &&
      hwState.cy &&
      !hwState.hydrating &&
      hwState.workspaceRuntimes.length > 0 &&
      [...hwState.fabricNodeMeta.values()].some((meta) => meta.type === "runtime"),
    null,
    { timeout: 60_000 },
  );
}

/** Opens the inspector with the editor of the module whose driver is `driver`, or whose label is
 * `label`, the `nth` of several from 0, as a user does: a double-click on the runtime opens the
 * inspector, a click on the graph's empty corner lists the modules, and a click chooses one. */
export async function openModuleEditor(page, driver, label, nth) {
  const inspector = page.locator("#hwPropertyPanel");
  if (!(await inspector.isVisible())) {
    const runtime = await settledNodePoint(page, "runtime");
    await page.mouse.dblclick(runtime.x, runtime.y);
    await expect(inspector).toBeVisible();
  }
  const corner = await settledCornerPoint(page);
  await page.mouse.click(corner.x, corner.y);
  const modules = inspector.locator("[data-hw-select]", { hasText: label ?? `${driver} •` });
  await (nth === undefined ? modules : modules.nth(nth)).click();
  return inspector;
}

/** Gives the answer to Hardware's next save of io.toml: an edit through /api/ide/io/edit, or a save of
 * the whole configuration, as the canvas made every save until checklist G524 and the link editor
 * makes. */
export function nextIoSave(page) {
  return page.waitForResponse(
    (response) =>
      ["/api/ide/io/edit", "/api/ide/io/config"].includes(new URL(response.url()).pathname) &&
      response.request().method() === "POST",
  );
}

/** Records each message that the IDE's toast shows from now on, in `window.toasts`. */
export async function recordToasts(page) {
  await page.evaluate(() => {
    window.toasts = [];
    const toast = document.querySelector("#ideToast");
    new MutationObserver(() => window.toasts.push(toast.textContent)).observe(toast, {
      childList: true,
      characterData: true,
      subtree: true,
    });
  });
}

/** Waits until the toast has shown a message that matches `expected`. */
export async function expectToast(page, expected) {
  await expect
    .poll(() => page.evaluate(() => window.toasts), { timeout: 20_000 })
    .toContainEqual(expect.stringMatching(expected));
}

/** Makes Hardware read the configuration again, as a save in Settings does; gives whether the read
 * began. */
export function settingsSaved(page) {
  return page.evaluate(() => {
    document.dispatchEvent(new CustomEvent("ide-io-config-updated", { detail: { source: "settings" } }));
    return hwState.hydrating;
  });
}

/** Holds each request to `pathname` until the returned function is called, as a slow runtime would. */
export async function holdRequests(page, pathname) {
  let release;
  const held = new Promise((resolve) => {
    release = resolve;
  });
  await page.route(
    (url) => url.pathname === pathname,
    async (route) => {
      await held;
      await route.continue();
    },
  );
  return release;
}
