// The standalone IDE (`trust-runtime ide serve`) saves a runtime's I/O configuration in that
// runtime's own io.toml, as structured drivers through the configuration route, and keeps each
// driver's `enabled` (specification 11, I/O configuration routes). It serves a workspace of two
// runtimes of its own, Filling and Capping, whose folder holds no runtime (serve-standalone-ide.mjs).
// Each test gives Filling's io.toml an MQTT broker beside a Modbus/TCP drive out of service, changes
// it as a user does, and puts the files back as it found them. Until 8 December 2026 (checklists
// G529b and G525) both tabs wrote io.toml in JavaScript, which turned the drive back on, Hardware's
// canvas saved through the IDE's own route, which holds no runtime's configuration, and a refusal of
// the configuration route showed as "request failed". Until 9 December 2026 (G529b's review) a
// choice of the canvas's runtime drew its modules as if each were added, so the canvas saved them
// 220 ms later with each module's default values, and lost a change that it still held. Until 9
// December 2026 (checklist G524) a change of a module's field saved the whole configuration rebuilt
// from the canvas's modules; it is now an edit of that value through /api/config-ui/io/edit.
import { expect, test } from "@playwright/test";
import { settledCornerPoint, settledLinkPoint, settledRuntimePoint } from "./hardware-graph.mjs";

const BASE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_STANDALONE_IDE_PORT || 18489)}`;

/** Filling's I/O configuration: its MQTT broker, and its capper's drive out of service, as Devices &
 * Connections' Disable leaves it; the runtime does not start the drive. */
const DRIVE_OUT_OF_SERVICE = `# Filling: the supervisory broker, and the capper's drive out of service.
[[io.drivers]]
name = "mqtt"

[io.drivers.params]
broker = "127.0.0.1:1883"
topic_in = "line2/in"
topic_out = "line2/out"

[[io.drivers]]
name = "modbus-tcp"
enabled = false

[io.drivers.params]
address = "192.168.10.5:502"
unit_id = 3
timeout_ms = 500

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
`;

/** Opens the standalone IDE on its Code tab and waits until it has started. */
async function openIde(page) {
  await page.goto(`${BASE}/ide/code`, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
  expect(await page.evaluate(() => !!state.standaloneMode), "the standalone IDE serves this page").toBe(true);
}

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** The file at `path` in the workspace, `{ content, version }`. */
function workspaceFile(page, path) {
  return api(page, `/api/ide/file?path=${encodeURIComponent(path)}`);
}

/** Writes `content` to the workspace's file at `path` as another writer does, over the version that
 * the server has now. */
async function anotherWriterWrites(page, path, content) {
  const current = await workspaceFile(page, path);
  if (current.content !== content) {
    await api(page, "/api/ide/file", { path, expected_version: current.version, content });
  }
}

/** Whether the workspace's own folder holds an io.toml, which no runtime of the workspace reads. */
async function workspaceHasIoToml(page) {
  const headers = await page.evaluate(() => apiHeaders());
  const response = await page.request.get(`${BASE}/api/ide/file?path=io.toml`, { headers });
  return response.ok();
}

/** Records each save and each edit of the I/O configuration that the page sends from now on, as
 * `[route, runtime ID]`. */
function recordIoSaves(page) {
  const saves = [];
  page.on("request", (request) => {
    const route = new URL(request.url()).pathname;
    if (request.method() === "POST" && (route.endsWith("/io/config") || route.endsWith("/io/edit"))) {
      saves.push([route, request.postDataJSON()?.runtime_id ?? null]);
    }
  });
  return saves;
}

/** Shows Hardware with the runtime `runtimeId` on its canvas, chosen as a user chooses it: a
 * double-click on the runtime's node opens its inspector, and Set Active Runtime chooses it. */
async function showRuntimeOnCanvas(page, runtimeId) {
  await page.locator("#ideTabBtn_hardware").click();
  await page.waitForFunction(
    () => typeof hwState === "object" && hwState.cy && !hwState.hydrating && hwState.workspaceRuntimes.length === 2,
    null,
    { timeout: 60_000 },
  );
  const inspector = page.locator("#hwPropertyPanel");
  const node = await settledRuntimePoint(page, runtimeId);
  await page.mouse.dblclick(node.x, node.y);
  await expect(inspector).toBeVisible();
  await inspector.locator("#hwSetActiveRuntimeBtn").click();
  await page.waitForFunction((runtimeId) => hwState.activeRuntimeId === runtimeId && !hwState.hydrating, runtimeId, {
    timeout: 60_000,
  });
}

/** Opens the inspector's editor of the canvas's module whose driver is `driver`: a click on the
 * graph's empty corner lists the modules, and a click chooses one. */
async function openModuleEditor(page, driver) {
  const inspector = page.locator("#hwPropertyPanel");
  const corner = await settledCornerPoint(page);
  await page.mouse.click(corner.x, corner.y);
  await inspector.locator("[data-hw-select]", { hasText: `${driver} •` }).click();
  return inspector;
}

/** Right-clicks the first link of the type `type` once the graph has settled and chooses Edit Link,
 * as a user does, and gives the inspector with the link's editor. */
async function editLink(page, type) {
  const point = await settledLinkPoint(page, type);
  await page.mouse.click(point.x, point.y, { button: "right" });
  await page.locator("#hwCtxEditLinkBtn").click({ timeout: 10_000 });
  const inspector = page.locator("#hwPropertyPanel");
  await expect(inspector).toContainText("Communication Link");
  await expect(page.locator("#hwLinkSaveBtn")).toBeVisible();
  return inspector;
}

/** Records each message that the IDE's toast shows from now on, in `window.toasts`. */
async function recordToasts(page) {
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

/** Waits until the toast has shown a message that matches `expected`, and gives the messages shown. */
async function expectToast(page, expected) {
  await expect
    .poll(() => page.evaluate(() => window.toasts), { timeout: 20_000 })
    .toContainEqual(expect.stringMatching(expected));
  return page.evaluate(() => window.toasts);
}

/** Shows Settings for the runtime `runtimeId`, chosen in its runtime scope as a user chooses it, and
 * its Communication category, which holds the MQTT fields. */
async function showMqttSettingsOf(page, runtimeId) {
  await page.locator("#ideTabBtn_settings").click();
  const loaded = () => typeof settingsState === "object" && settingsState.loaded === true;
  await page.waitForFunction(loaded, null, { timeout: 60_000 });
  await page.locator("#settingsRuntimeSelect").selectOption(runtimeId);
  await page.waitForFunction(
    (runtimeId) => settingsState.loaded === true && settingsState.selectedRuntimeId === runtimeId,
    runtimeId,
    { timeout: 60_000 },
  );
  await page.locator('.settings-category-btn[data-category="communication"]').click({ timeout: 10_000 });
  await expect(page.locator('[data-settings-key="io.mqtt.broker"]')).toHaveValue("127.0.0.1:1883");
}

/** Types `value` into Settings' MQTT Broker field and leaves it, as a user does: Settings saves it. */
async function setSettingsBroker(page, value) {
  const field = page.locator('[data-settings-key="io.mqtt.broker"]');
  await field.fill(value);
  await field.blur();
}

/** Expects Filling's io.toml to hold the broker `broker` with the MQTT driver's other settings, beside
 * the drive, still out of service in its text and as the runtime reads it, and Capping's io.toml and
 * the workspace's folder untouched. Before G529b a standalone Settings save wrote a `simulated` driver
 * and the broker alone in place of the file's `[[io.drivers]]` tables. */
async function expectOnlyFillingSavedWithTheDriveOutOfService(page, broker, capping) {
  const { content } = await workspaceFile(page, "filling/io.toml");
  expect(content).toContain(`broker = "${broker}"`);
  expect(content).toContain('topic_in = "line2/in"');
  expect(content).toContain('topic_out = "line2/out"');
  expect(content).toContain('address = "192.168.10.5:502"');
  expect(content).toContain("enabled = false");
  expect(content).toMatch(/\[\[io\.safe_state\]\]\s*address = "%QX0\.0"/);
  const read = await api(page, "/api/config-ui/io/config?runtime_id=Filling");
  expect(read.config.drivers.map((driver) => [driver.name, driver.enabled])).toEqual([
    ["mqtt", true],
    ["modbus-tcp", false],
  ]);
  expect((await workspaceFile(page, "capping/io.toml")).content).toBe(capping);
  expect(await workspaceHasIoToml(page), "the workspace's folder got an io.toml").toBe(false);
}

/** Runs `journey` with Filling's io.toml set to the drive out of service, and puts Filling's and
 * Capping's io.toml back as they were. */
async function withTheDriveOutOfService(page, journey) {
  const filling = (await workspaceFile(page, "filling/io.toml")).content;
  const capping = (await workspaceFile(page, "capping/io.toml")).content;
  await anotherWriterWrites(page, "filling/io.toml", DRIVE_OUT_OF_SERVICE);
  try {
    await journey(capping);
  } finally {
    await putBack(page, "filling/io.toml", filling);
    await putBack(page, "capping/io.toml", capping);
  }
}

/** Puts `content` back into the workspace's file at `path` over the version that the server has
 * then. After a journey that failed, a save that it left under way can write between the read of the
 * version and the write, so that a conflict is tried again rather than reported in place of the
 * journey's own failure. */
async function putBack(page, path, content) {
  for (let attempt = 1; ; attempt += 1) {
    try {
      await anotherWriterWrites(page, path, content);
      return;
    } catch (error) {
      if (attempt === 5 || !String(error).includes("conflict")) throw error;
      await page.waitForTimeout(200);
    }
  }
}

test("a standalone Settings save writes the chosen runtime's io.toml and keeps its drive out of service", async ({ page }) => {
  await openIde(page);
  await withTheDriveOutOfService(page, async (capping) => {
    await recordToasts(page);
    await showMqttSettingsOf(page, "Filling");
    await setSettingsBroker(page, "127.0.0.1:1889");
    await expectToast(page, /^Saved MQTT Broker$/);
    await page.screenshot({ path: test.info().outputPath("standalone-settings-saved.png") });
    await expectOnlyFillingSavedWithTheDriveOutOfService(page, "127.0.0.1:1889", capping);
  });
});

test("a standalone Settings save that the runtime refuses shows the refusal's message", async ({ page }) => {
  await openIde(page);
  await withTheDriveOutOfService(page, async () => {
    await recordToasts(page);
    await showMqttSettingsOf(page, "Filling");
    // A remote broker without TLS needs `allow_insecure_remote` (specification 32 §2): the save is
    // refused with the driver's reason, which the toast shows rather than "request failed (400)".
    await setSettingsBroker(page, "10.24.10.50:1883");
    await expectToast(
      page,
      /^Failed to save MQTT Broker: .*mqtt: allow_insecure_remote: must be true for the remote broker "10\.24\.10\.50" without TLS/,
    );
    await page.screenshot({ path: test.info().outputPath("standalone-settings-refused.png") });
    expect((await workspaceFile(page, "filling/io.toml")).content).toBe(DRIVE_OUT_OF_SERVICE);
  });
});

test("a standalone Hardware module's change saves the shown runtime's io.toml and keeps its drive out of service", async ({ page }) => {
  await openIde(page);
  await withTheDriveOutOfService(page, async (capping) => {
    const saves = recordIoSaves(page);
    // The canvas draws each runtime of the workspace; Filling is made the runtime whose modules it
    // shows, the broker and the drive. Choosing a runtime saves nothing: no save is sent, also after
    // the canvas's save delay, and Filling's io.toml stays as it was (until G529b's review, drawing the
    // chosen runtime's modules saved them, with each module's default values, 220 ms later).
    await showRuntimeOnCanvas(page, "Filling");
    await page.waitForTimeout(1_000);
    expect(saves, "choosing Filling sent a save").toEqual([]);
    expect((await workspaceFile(page, "filling/io.toml")).content).toBe(DRIVE_OUT_OF_SERVICE);
    const inspector = await openModuleEditor(page, "mqtt");

    const answer = page.waitForResponse(
      (response) => /\/io\/(config|edit)$/.test(new URL(response.url()).pathname) && response.request().method() === "POST",
    );
    const field = inspector.locator('[data-hw-param="broker"]');
    await field.fill("127.0.0.1:1889");
    await field.press("Tab");
    const saved = await answer;
    expect(new URL(saved.url()).pathname, "the change is an edit through the runtime's configuration route").toBe(
      "/api/config-ui/io/edit",
    );
    expect(saved.status()).toBe(200);
    expect(saved.request().postDataJSON().runtime_id).toBe("Filling");
    expect(saved.request().postDataJSON().edit).toEqual({
      set: { driver: 0, name: "mqtt", params: { broker: "127.0.0.1:1889" } },
    });
    await page.screenshot({ path: test.info().outputPath("standalone-hardware-saved.png") });
    await expectOnlyFillingSavedWithTheDriveOutOfService(page, "127.0.0.1:1889", capping);
    // Every other line stays as it was written, the comment among them.
    expect((await workspaceFile(page, "filling/io.toml")).content).toBe(
      DRIVE_OUT_OF_SERVICE.replace('broker = "127.0.0.1:1883"', 'broker = "127.0.0.1:1889"'),
    );
    expect(saves, "one edit, of the change").toEqual([["/api/config-ui/io/edit", "Filling"]]);
  });
});

// Settings' runtime scope, which Hardware follows, chooses Capping while the canvas still holds a
// change of Filling, inside its save delay. Wrong behaviour caught: Capping's modules replace the
// change before its save, so that it is lost, or a save after the choice goes to Capping.
test("a standalone Hardware change made as another runtime is chosen is saved to the runtime that it was made on", async ({ page }) => {
  await openIde(page);
  await withTheDriveOutOfService(page, async (capping) => {
    await showRuntimeOnCanvas(page, "Filling");
    const saves = recordIoSaves(page);
    // Filling's edit is held, as a slow runtime would answer it, so that a canvas that showed Capping
    // before the change was saved would be seen. Wrong behaviour caught (checklist G524): Capping drawn
    // while Filling's edit is under way, whose answer then gives the canvas Filling's revision.
    let release;
    const held = new Promise((resolve) => {
      release = resolve;
    });
    await page.route(
      (url) => url.pathname === "/api/config-ui/io/edit",
      async (route) => {
        await held;
        await route.continue();
      },
    );
    try {
      const inspector = await openModuleEditor(page, "mqtt");
      await inspector.locator('[data-hw-param="broker"]').fill("127.0.0.1:1890");
      // The user leaves the field, which saves the change, and at once Capping is chosen in Settings'
      // runtime scope, which Hardware follows. The change is saved to Filling before the canvas shows
      // Capping, and Capping, drawn as it is stored, is not saved.
      await page.evaluate(() => {
        document.activeElement.blur();
        document.dispatchEvent(
          new CustomEvent("ide-runtime-selection-changed", { detail: { runtimeId: "Capping", source: "settings" } }),
        );
      });
      await page.waitForTimeout(1_000);
      expect(
        await page.evaluate(() => hwState.activeRuntimeId),
        "the canvas showed Capping before Filling's change was saved",
      ).toBe("Filling");
      release();
      await page.waitForFunction(() => hwState.activeRuntimeId === "Capping" && !hwState.hydrating, null, {
        timeout: 60_000,
      });
      await page.waitForTimeout(1_000);
      expect(saves, "one edit, of the change, to Filling").toEqual([["/api/config-ui/io/edit", "Filling"]]);
      await expectOnlyFillingSavedWithTheDriveOutOfService(page, "127.0.0.1:1890", capping);
      // The canvas holds Capping's revision, which its next save names.
      const cappingRead = await api(page, "/api/config-ui/io/config?runtime_id=Capping");
      expect(await page.evaluate(() => hwState.ioRevision)).toBe(cappingRead.revision);
    } finally {
      await page.unrouteAll({ behavior: "ignoreErrors" });
    }
  });
});

// The link editor saves a link to the io.toml of the runtime that the link belongs to, whichever
// runtime the canvas shows, through the configuration route (specification 11, Unified Web IDE
// hardware and settings interaction contract). Wrong behaviour caught: until 9 December 2026
// (checklist G491b) the editor wrote io.toml's text, rendered in JavaScript with every driver
// enabled, so the save turned Filling's drive back on; a save named for the runtime that the canvas
// shows goes to Capping.
test("a standalone link save writes the io.toml of the link's runtime and keeps its drive out of service", async ({ page }) => {
  await openIde(page);
  await withTheDriveOutOfService(page, async (capping) => {
    await showRuntimeOnCanvas(page, "Capping");
    const saves = recordIoSaves(page);
    await recordToasts(page);
    // Capping's io.toml has the simulated driver alone, so the graph's MQTT link is Filling's.
    const inspector = await editLink(page, "mqtt");
    await inspector.locator('[data-hw-link-field="broker"]').fill("127.0.0.1:1892");
    await page.locator("#hwLinkSaveBtn").click();
    await expectToast(page, /^Communication link updated\./);
    await page.screenshot({ path: test.info().outputPath("standalone-link-saved.png") });
    // Past the canvas's save delay, so that a save that the link's save queued would be seen.
    await page.waitForTimeout(1_000);
    expect(saves, "one save, of Filling's link, to Filling").toEqual([["/api/config-ui/io/config", "Filling"]]);
    await expectOnlyFillingSavedWithTheDriveOutOfService(page, "127.0.0.1:1892", capping);
    const { content } = await workspaceFile(page, "filling/io.toml");
    expect(content).toContain("unit_id = 3");
    expect(content).toContain("timeout_ms = 500");
  });
});

// The standalone IDE's canvas adds a module to the io.toml of the runtime that it shows, as an `add`
// through the configuration route: the runtime writes the driver after the last one, and every other
// line stays (specification 11, I/O configuration routes). Wrong behaviour caught: until checklist
// G524b the add saved the whole configuration rebuilt from the canvas's modules, which dropped the
// comment; an add sent to another runtime.
test("a standalone Hardware module added from the palette writes its driver into the shown runtime's io.toml", async ({ page }) => {
  await openIde(page);
  await withTheDriveOutOfService(page, async (capping) => {
    await showRuntimeOnCanvas(page, "Filling");
    const saves = recordIoSaves(page);
    const answer = page.waitForResponse(
      (response) => /\/io\/(config|edit)$/.test(new URL(response.url()).pathname) && response.request().method() === "POST",
    );
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(new URL(saved.url()).pathname, "the add is an edit through the runtime's configuration route").toBe(
      "/api/config-ui/io/edit",
    );
    expect(saved.request().postDataJSON().runtime_id).toBe("Filling");
    expect(saved.request().postDataJSON().edit).toEqual({ add: { name: "modbus-tcp" } });
    expect((await saved.json()).driver).toBe(2);
    const safeState = DRIVE_OUT_OF_SERVICE.indexOf("\n[[io.safe_state]]");
    expect((await workspaceFile(page, "filling/io.toml")).content).toBe(
      `${DRIVE_OUT_OF_SERVICE.slice(0, safeState)}
[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:502"
unit_id = 1
input_start = 0
output_start = 0
timeout_ms = 500
on_error = "fault"
${DRIVE_OUT_OF_SERVICE.slice(safeState)}`,
    );
    await page.screenshot({ path: test.info().outputPath("standalone-module-added.png") });
    expect((await workspaceFile(page, "capping/io.toml")).content).toBe(capping);
    expect(await workspaceHasIoToml(page), "the workspace's folder got an io.toml").toBe(false);
    expect(saves, "one edit, the add, to Filling").toEqual([["/api/config-ui/io/edit", "Filling"]]);
  });
});
