// The Web IDE's Hardware tab saves its modules to io.toml with the revision that it read
// (specification 11, I/O configuration routes), on a tank-level runtime of its own (serve-example.mjs,
// fixture web-ide) that serves the IDE itself. Each test gives io.toml two drivers and a safe state,
// changes the canvas or a link as a user does, and puts io.toml back as it found it. Until 8 December 2026
// (checklist G519) a Hardware save that the IDE's route refused went to the runtime's other I/O route,
// which wrote it whatever io.toml held: where Hardware could not read the configuration, its canvas
// replaced the drivers and the safe state. Until 9 December 2026 (checklist G524) a change of a
// module's field saved the whole configuration rebuilt from the canvas's modules; it is now an edit of
// that value of the module's driver, through /api/ide/io/edit.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { settledCornerPoint, settledLinkPoint, settledNodePoint } from "./hardware-graph.mjs";

const PORT = Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488);
const BASE = `http://127.0.0.1:${PORT}`;

/** Line 2's I/O configuration: an MQTT broker, a Modbus/TCP drive and the drive's safe state. */
const STORED = `# Line 2's supervisory broker and drive.
[[io.drivers]]
name = "mqtt"

[io.drivers.params]
broker = "127.0.0.1:1883"
topic_in = "line2/in"
topic_out = "line2/out"

[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:1502"
unit_id = 1
timeout_ms = 500
on_error = "fault"

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
`;

/** Line A's I/O configuration as Devices & Connections writes it: two Modbus/TCP couplers of one name,
 * with comments, and a safe state. */
const TWO_COUPLERS = `# Line A field devices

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

/** The same configuration with the drive out of service: Devices & Connections' Disable left its
 * driver with `enabled = false`, so the runtime does not start it. */
const DRIVE_OUT_OF_SERVICE = STORED.replace('name = "modbus-tcp"\n', 'name = "modbus-tcp"\nenabled = false\n');

/** The same configuration as another tool may write it: a TLS broker that its mqtts:// scheme alone
 * names as one, and the drive at Modbus/TCP unit 0, which the runtime takes. */
const SCHEME_TLS_AND_UNIT_0 = STORED.replace(
  'broker = "127.0.0.1:1883"\n',
  'broker = "mqtts://127.0.0.1:8883"\ntls_ca_path = "certs/broker-ca.pem"\n',
).replace("unit_id = 1\n", "unit_id = 0\n");

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** io.toml as the IDE server has it, `{ content, version }`, with a marker in place of each secret. */
function ioToml(page) {
  return api(page, "/api/ide/file?path=io.toml");
}

/** io.toml as it is stored, its secrets too, which the IDE's file route gives as markers: read from
 * the active project's folder, on the host that serves the IDE. */
async function storedIoToml(page) {
  const project = await api(page, "/api/ide/project");
  return readFileSync(join(project.active_project, "io.toml"), "utf8");
}

/** Writes `content` to io.toml as another writer does: with the page's session, past the page's
 * routes, over the version that the server has now. */
async function anotherWriterWrites(page, content) {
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
async function restoreIoToml(page, content) {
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
async function openIde(page) {
  await page.goto(`${BASE}/ide/code`, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Shows the Hardware tab and waits until its graph shows the runtime and Hardware has read the
 * configuration. */
async function showHardware(page) {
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
 * `label`, as a user does: a double-click on the runtime opens the inspector, a click on the graph's
 * empty corner lists the modules, and a click chooses one. */
async function openModuleEditor(page, driver, label) {
  const inspector = page.locator("#hwPropertyPanel");
  if (!(await inspector.isVisible())) {
    const runtime = await settledNodePoint(page, "runtime");
    await page.mouse.dblclick(runtime.x, runtime.y);
    await expect(inspector).toBeVisible();
  }
  const corner = await settledCornerPoint(page);
  await page.mouse.click(corner.x, corner.y);
  await inspector.locator("[data-hw-select]", { hasText: label ?? `${driver} •` }).click();
  return inspector;
}

/** Gives the answer to Hardware's next save of io.toml: an edit of a module's field, or a save of the
 * whole configuration, as the canvas made every save until checklist G524. */
function nextIoSave(page) {
  return page.waitForResponse(
    (response) =>
      ["/api/ide/io/edit", "/api/ide/io/config"].includes(new URL(response.url()).pathname) &&
      response.request().method() === "POST",
  );
}

/** Types `value` into the open module editor's Broker field and leaves it, as a user does, and gives
 * the answer to Hardware's save of io.toml. */
async function setBroker(page, inspector, value) {
  const answer = nextIoSave(page);
  const field = inspector.locator('[data-hw-param="broker"]');
  await field.fill(value);
  await field.press("Tab");
  return answer;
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

/** Presses the link editor's Save and gives the answer to its write, through the I/O configuration
 * route or, as the editor wrote until checklist G491b, through the IDE's file route. */
async function saveLink(page) {
  const answer = page.waitForResponse(
    (response) =>
      ["/api/ide/io/config", "/api/ide/file"].includes(new URL(response.url()).pathname) &&
      response.request().method() === "POST",
  );
  await page.locator("#hwLinkSaveBtn").click();
  return answer;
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

/** Waits until the toast has shown a message that matches `expected`. */
async function expectToast(page, expected) {
  await expect
    .poll(() => page.evaluate(() => window.toasts), { timeout: 20_000 })
    .toContainEqual(expect.stringMatching(expected));
}

/** Expects io.toml to keep both drivers and the safe state, with the broker `broker` and the MQTT
 * topic in `topicIn`. */
async function expectBothDriversAndTheSafeState(page, broker, topicIn) {
  const { content } = await ioToml(page);
  expect(content).toContain(`broker = "${broker}"`);
  expect(content).toContain(`topic_in = "${topicIn}"`);
  expect(content).toContain('name = "modbus-tcp"');
  expect(content).toContain('address = "127.0.0.1:1502"');
  expect(content).toMatch(/\[\[io\.safe_state\]\]\s*address = "%QX0\.0"/);
}

/** Expects io.toml to keep the Modbus/TCP drive out of service, in its text and as the runtime
 * reads it. Before checklist G529 every save wrote each driver enabled. */
async function expectTheDriveOutOfService(page) {
  expect((await ioToml(page)).content).toContain("enabled = false");
  const config = await api(page, "/api/ide/io/config");
  expect(config.drivers.map((driver) => [driver.name, driver.enabled])).toEqual([
    ["mqtt", true],
    ["modbus-tcp", false],
  ]);
}

test("a module's change saves io.toml at the revision Hardware read and keeps the rest", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    await showHardware(page);
    const inspector = await openModuleEditor(page, "mqtt");
    const answer = await setBroker(page, inspector, "127.0.0.1:1889");
    expect(answer.status()).toBe(200);
    expect(answer.request().postDataJSON().expected_revision).toMatch(/^[0-9a-f]{64}$/);
    expect((await ioToml(page)).content).toBe(STORED.replace('broker = "127.0.0.1:1883"', 'broker = "127.0.0.1:1889"'));
    expect(new URL(answer.url()).pathname, "the change is an edit of its driver").toBe("/api/ide/io/edit");
    expect(answer.request().postDataJSON().edit).toEqual({
      set: { driver: 0, name: "mqtt", params: { broker: "127.0.0.1:1889" } },
    });

    // The next change names the revision that the first save gave: it is no conflict.
    const next = await setBroker(page, inspector, "127.0.0.1:1890");
    expect(next.status()).toBe(200);
    expect(next.request().postDataJSON().expected_revision).toBe((await answer.json()).result.revision);
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1890", "line2/in");
  } finally {
    await restoreIoToml(page, original);
  }
});

test("a module's change over an io.toml changed since Hardware read it is refused, and Hardware shows what is stored", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    await showHardware(page);
    await recordToasts(page);
    // Another writer changes the broker and the MQTT topic after Hardware read the configuration.
    const changed = STORED.replace('broker = "127.0.0.1:1883"', 'broker = "127.0.0.1:1887"').replace(
      'topic_in = "line2/in"',
      'topic_in = "line2/in-b"',
    );
    await anotherWriterWrites(page, changed);
    let inspector = await openModuleEditor(page, "mqtt");
    const refused = await setBroker(page, inspector, "127.0.0.1:1889");

    // The runtime refuses the save as a conflict, and the other writer's change stays. Before
    // checklist G519 Hardware sent the save again to the runtime's other I/O route, which wrote it.
    expect(refused.status()).toBe(409);
    await expectToast(page, /^Failed to save io\.toml: stale write conflict/);
    expect((await ioToml(page)).content).toBe(changed);

    // Hardware reads the configuration again: its MQTT module shows the other writer's broker.
    await page.waitForFunction(
      () => !hwState.hydrating && hwState.modules.some((module) => module.params?.broker === "127.0.0.1:1887"),
      null,
      { timeout: 20_000 },
    );
    inspector = await openModuleEditor(page, "mqtt");
    await expect(inspector.locator('[data-hw-param="broker"]')).toHaveValue("127.0.0.1:1887");
    await page.screenshot({ path: test.info().outputPath("hardware-after-a-conflict.png") });

    // The next change is saved at the revision read again, with the other writer's topic.
    const saved = await setBroker(page, inspector, "127.0.0.1:1889");
    expect(saved.status()).toBe(200);
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1889", "line2/in-b");
  } finally {
    await restoreIoToml(page, original);
  }
});

/** Shows Settings' Communication category, which holds the drivers' fields, once Settings has loaded
 * the project's configuration. */
async function showCommunicationSettings(page) {
  await page.locator("#ideTabBtn_settings").click();
  await page.waitForFunction(() => typeof settingsState === "object" && settingsState.loaded === true, null, {
    timeout: 60_000,
  });
  await page.locator('.settings-category-btn[data-category="communication"]').click({ timeout: 10_000 });
  await expect(page.locator('[data-settings-key="io.modbus.address"]')).toBeVisible();
}

test("after Hardware saves io.toml, Settings shows what is stored and its next save keeps it", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    // Settings reads the configuration first. The IDE connects to its runtime as it starts, and
    // Settings loads again on that connection while it is shown, so it is opened after it.
    await page.waitForFunction(() => typeof onlineState === "object" && onlineState.connected === true, null, {
      timeout: 60_000,
    });
    await showCommunicationSettings(page);
    await expect(page.locator('[data-settings-key="io.modbus.address"]')).toHaveValue("127.0.0.1:1502");

    // Hardware changes the drive's address, an edit of that one value (checklist G524). Until G527 the
    // canvas's whole save wrote its MQTT module's empty user name, which the runtime refuses, so
    // Settings' next save was refused.
    await showHardware(page);
    const inspector = await openModuleEditor(page, "modbus-tcp");
    const answer = nextIoSave(page);
    const address = inspector.locator('[data-hw-param="address"]');
    await address.fill("127.0.0.1:1503");
    await address.press("Tab");
    expect((await answer).status()).toBe(200);
    const afterHardware = (await ioToml(page)).content;
    expect(afterHardware).toBe(STORED.replace('address = "127.0.0.1:1502"', 'address = "127.0.0.1:1503"'));
    expect(afterHardware).not.toMatch(/^(client_id|username|password) = /m);

    // Settings shows Hardware's address, and its change of the MQTT topic keeps it: Settings read the
    // configuration again, so its save names the stored revision and is no conflict. A Settings that
    // kept its first copy showed the address that it had read first, and its save was refused.
    await recordToasts(page);
    await showCommunicationSettings(page);
    await expect(page.locator('[data-settings-key="io.modbus.address"]')).toHaveValue("127.0.0.1:1503");
    const topic = page.locator('[data-settings-key="io.mqtt.topic_in"]');
    await topic.fill("line2/in-c");
    await topic.blur();
    await expectToast(page, /^(Saved|Failed to save) MQTT Topic In/);
    await page.screenshot({ path: test.info().outputPath("settings-after-a-hardware-save.png") });
    expect(await page.evaluate(() => window.toasts)).toContainEqual("Saved MQTT Topic In");
    const { content } = await ioToml(page);
    expect(content).toContain('address = "127.0.0.1:1503"');
    expect(content).toContain('topic_in = "line2/in-c"');
    expect(content).not.toMatch(/^(client_id|username|password) = /m);
    expect(content).toMatch(/\[\[io\.safe_state\]\]\s*address = "%QX0\.0"/);
  } finally {
    await restoreIoToml(page, original);
  }
});

test("Hardware saves nothing over an io.toml that it could not read", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    // Every read of the I/O configuration finds the runtime busy (specification 11, 6.9.7: 503
    // `server_busy`), so Hardware has no configuration and no revision.
    await page.route(
      (url) => url.pathname === "/api/ide/io/config",
      async (route) => {
        if (route.request().method() !== "GET") {
          await route.continue();
          return;
        }
        await route.fulfill({
          status: 503,
          headers: { "Content-Type": "application/json", "Retry-After": "1" },
          body: JSON.stringify({ ok: false, error: "server_busy" }),
        });
      },
    );
    await showHardware(page);
    await recordToasts(page);
    const answer = page.waitForResponse(
      (response) => new URL(response.url()).pathname === "/api/ide/io/config" && response.request().method() === "POST",
    );
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();

    // The runtime refuses a save that names no revision, and io.toml keeps its text. Before
    // checklist G519 the canvas's modules were written over the drivers and the safe state.
    expect((await answer).status()).toBe(400);
    await expectToast(page, /^Failed to save io\.toml: expected_revision is required/);
    await page.screenshot({ path: test.info().outputPath("hardware-refused-over-an-unread-io-toml.png") });
    expect((await ioToml(page)).content).toBe(STORED);
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

test("a module's change keeps the drive that Devices & Connections disabled out of service", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, DRIVE_OUT_OF_SERVICE);
  try {
    await showHardware(page);
    const inspector = await openModuleEditor(page, "mqtt");
    const answer = await setBroker(page, inspector, "127.0.0.1:1889");
    expect(answer.status()).toBe(200);
    await page.screenshot({ path: test.info().outputPath("module-saved-with-the-drive-out-of-service.png") });
    expect((await ioToml(page)).content).toBe(
      DRIVE_OUT_OF_SERVICE.replace('broker = "127.0.0.1:1883"', 'broker = "127.0.0.1:1889"'),
    );
    await expectTheDriveOutOfService(page);
  } finally {
    await restoreIoToml(page, original);
  }
});

// A module's field is saved as an edit of that value of the module's driver, in place
// (specification 11, I/O configuration routes). Wrong behaviour caught: until 9 December 2026
// (checklist G524) the canvas saved the whole configuration rebuilt from its modules, one driver of
// each name, so a change of the first coupler's unit removed the second coupler and the comments.
test("a module's field change edits that value of its driver, and every other line of io.toml stays", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    const inspector = await openModuleEditor(page, "modbus-tcp");
    const unit = inspector.locator('[data-hw-param="unit_id"]');
    await expect(unit).toHaveValue("1");
    const answer = nextIoSave(page);
    await unit.fill("4");
    await unit.press("Tab");
    const saved = await answer;
    expect(saved.status()).toBe(200);
    await page.screenshot({ path: test.info().outputPath("module-field-edited-in-place.png") });
    expect((await ioToml(page)).content).toBe(TWO_COUPLERS.replace("unit_id = 1\n", "unit_id = 4\n"));
    expect(new URL(saved.url()).pathname, "the change is an edit of its driver").toBe("/api/ide/io/edit");
    expect(saved.request().postDataJSON().edit).toEqual({
      set: { driver: 0, name: "modbus-tcp", params: { unit_id: 4 } },
    });
    // The canvas holds the configuration that the runtime's answer gives, which a read now gives too.
    const { revision, ...read } = await api(page, "/api/ide/io/config");
    expect(revision).toBe((await saved.json()).result.revision);
    expect(await page.evaluate(() => hwState.lastIoConfig)).toEqual(read);
  } finally {
    await restoreIoToml(page, original);
  }
});

/** An EtherCAT bus as examples/communication/ethercat stores it, with comments. */
const ETHERCAT_BUS = `# The packaging line's EtherCAT bus
[io]
driver = "ethercat"

[io.params]
adapter = "mock"
timeout_ms = 250

# The coupler
[[io.params.modules]]
model = "EK1100"
slot = 0

# Digital inputs, wired to the filling station
[[io.params.modules]]
model = "EL1008"
slot = 1
channels = 8 # one per sensor
`;

// A module's JSON field sets that parameter of its driver part by part (specification 11, I/O
// configuration routes). Wrong behaviour caught: an edit refused for a parameter stored as an array of
// tables, as the examples store an EtherCAT bus's modules (from G524's review), and one that writes the
// bus again as one inline array without its tables and comments.
test("a module's JSON field edits the bus's [[io.params.modules]] tables in place", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, ETHERCAT_BUS);
  try {
    await showHardware(page);
    const inspector = await openModuleEditor(page, "ethercat", "EtherCAT Coupler");
    const field = inspector.locator('[data-hw-param="modules_json"]');
    const modules = JSON.parse(await field.inputValue());
    expect(modules).toEqual([{ model: "EK1100", slot: 0 }, { model: "EL1008", slot: 1, channels: 8 }]);
    modules[1].channels = 16;
    modules.push({ model: "EL2008", slot: 2, channels: 8 });
    const answer = nextIoSave(page);
    await field.fill(JSON.stringify(modules, null, 2));
    await field.press("Tab");
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect((await ioToml(page)).content).toBe(
      ETHERCAT_BUS.replace(
        "channels = 8 # one per sensor\n",
        'channels = 16 # one per sensor\n\n[[io.params.modules]]\nchannels = 8\nmodel = "EL2008"\nslot = 2\n',
      ),
    );
  } finally {
    await restoreIoToml(page, original);
  }
});

/** Line 2's broker with its credentials. */
const BROKER_WITH_CREDENTIALS = `# Line 2's supervisory broker
[io]
driver = "mqtt"

[io.params]
broker = "127.0.0.1:1883"
topic_in = "line2/in"
topic_out = "line2/out"
username = "line2"
password = "s3cret" # rotated monthly
`;

// A field's edit carries every field of its driver that the user changed since Hardware read the
// configuration (specification 11, Unified Web IDE hardware and settings interaction contract). Wrong
// behaviour caught: an edit of one field at a time, which the runtime refuses for a user name changed
// without its password, and again after the password is saved, so that no user name could change
// (from G524's review); and a user name saved without its password.
test("a user name changed after its new password is typed is saved with it", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, BROKER_WITH_CREDENTIALS);
  try {
    await showHardware(page);
    await recordToasts(page);
    let inspector = await openModuleEditor(page, "mqtt");
    // The stored password goes with no other user name, and Hardware then shows what is stored.
    let answer = nextIoSave(page);
    let field = inspector.locator('[data-hw-param="username"]');
    await field.fill("line2-ops");
    await field.press("Tab");
    expect((await answer).status()).toBe(400);
    await expectToast(page, /enter replacement credentials/);
    await page.waitForFunction(() => !hwState.hydrating);
    expect(await storedIoToml(page)).toBe(BROKER_WITH_CREDENTIALS);

    inspector = await openModuleEditor(page, "mqtt");
    answer = nextIoSave(page);
    field = inspector.locator('[data-hw-param="password"]');
    await field.fill("n3w-secret");
    await field.press("Tab");
    expect((await answer).status()).toBe(200);
    answer = nextIoSave(page);
    field = inspector.locator('[data-hw-param="username"]');
    await field.fill("line2-ops");
    await field.press("Tab");
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(saved.request().postDataJSON().edit.set.params).toEqual({ password: "n3w-secret", username: "line2-ops" });
    expect(await storedIoToml(page)).toBe(
      BROKER_WITH_CREDENTIALS.replace('username = "line2"', 'username = "line2-ops"').replace(
        'password = "s3cret"',
        'password = "n3w-secret"',
      ),
    );
  } finally {
    await restoreIoToml(page, original);
  }
});

/** Makes Hardware read the configuration again, as a save in Settings does; gives whether the read
 * began. */
function settingsSaved(page) {
  return page.evaluate(() => {
    document.dispatchEvent(new CustomEvent("ide-io-config-updated", { detail: { source: "settings" } }));
    return hwState.hydrating;
  });
}

/** Records the path of each save of io.toml that the page sends from now on. */
function recordIoSaves(page) {
  const saves = [];
  page.on("request", (request) => {
    const path = new URL(request.url()).pathname;
    if (["/api/ide/io/edit", "/api/ide/io/config"].includes(path) && request.method() === "POST") saves.push(path);
  });
  return saves;
}

// A field changed while Hardware reads the configuration again belongs to a canvas that the read
// replaces (specification 11, Unified Web IDE hardware and settings interaction contract). Wrong
// behaviour caught (from G524's review): such a change saved while the read is under way, after which
// the canvas shows what the read gave, from before the change, at a revision that the change made
// stale; in the standalone IDE the change went to the runtime being chosen.
test("a field changed while Hardware reads the configuration again is not saved, and Hardware says so", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    await recordToasts(page);
    const inspector = await openModuleEditor(page, "modbus-tcp");
    const release = await holdRequests(page, "/api/ide/io/config");
    const saves = recordIoSaves(page);
    await settingsSaved(page);
    await page.waitForFunction(() => hwState.hydrating);
    const unit = inspector.locator('[data-hw-param="unit_id"]');
    await unit.fill("4");
    await unit.press("Tab");
    await expectToast(page, /^Hardware is reading the I\/O configuration again/);
    await expect(page.locator("#ideToast")).toHaveCSS("opacity", "1");
    await page.screenshot({ path: test.info().outputPath("field-changed-while-reading.png") });
    release();
    await page.waitForFunction(() => !hwState.hydrating);
    expect(saves).toEqual([]);
    expect((await ioToml(page)).content).toBe(TWO_COUPLERS);
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

// The answer to an edit sent before Hardware drew the canvas again does not change what the canvas
// holds (specification 11, Unified Web IDE hardware and settings interaction contract). Wrong behaviour
// caught (from G524's review): the canvas taking that answer's revision while it shows what it read
// before the edit was written, so that its next save writes the field's old value back over the edit
// at a revision that the runtime takes.
test("after an edit answered once Hardware has read the configuration again, the canvas's next save is refused and the edit stays", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    await recordToasts(page);
    const inspector = await openModuleEditor(page, "modbus-tcp");
    const release = await holdRequests(page, "/api/ide/io/edit");
    const editAnswer = page.waitForResponse(
      (response) => new URL(response.url()).pathname === "/api/ide/io/edit" && response.request().method() === "POST",
      { timeout: 30_000 },
    );
    const wholeAnswer = page.waitForResponse(
      (response) => new URL(response.url()).pathname === "/api/ide/io/config" && response.request().method() === "POST",
      { timeout: 30_000 },
    );
    const unit = inspector.locator('[data-hw-param="unit_id"]');
    await unit.fill("4");
    await unit.press("Tab");
    // Hardware reads the configuration again while the edit waits, and draws what the read gave.
    expect(await settingsSaved(page), "Hardware reads the configuration again").toBe(true);
    await page.waitForFunction(() => !hwState.hydrating);
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();
    release();
    expect((await editAnswer).status()).toBe(200);
    expect((await wholeAnswer).status(), "the save names the revision that the canvas read").toBe(409);
    expect((await ioToml(page)).content).toBe(TWO_COUPLERS.replace("unit_id = 1\n", "unit_id = 4\n"));
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

/** Holds each request to `pathname` until the returned function is called, as a slow runtime would. */
async function holdRequests(page, pathname) {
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

// The canvas saves one change at a time, in the order of the user's changes, each at the revision
// that the save before it gave (specification 11, I/O configuration routes). Wrong behaviour caught:
// a save of the whole configuration, as an added module makes, sent while a field's edit is still
// being saved, at the revision that the edit replaces, so that one of the two is refused as a
// conflict.
test("a module added while a field's edit is being saved is saved after it, at the revision that the edit gave", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    await showHardware(page);
    await recordToasts(page);
    const inspector = await openModuleEditor(page, "mqtt");
    const release = await holdRequests(page, "/api/ide/io/edit");
    const wholeSaves = [];
    page.on("request", (request) => {
      if (new URL(request.url()).pathname === "/api/ide/io/config" && request.method() === "POST") {
        wholeSaves.push(request.postDataJSON().expected_revision);
      }
    });
    const editAnswer = page.waitForResponse(
      (response) => new URL(response.url()).pathname === "/api/ide/io/edit" && response.request().method() === "POST",
    );
    const wholeAnswer = page.waitForResponse(
      (response) => new URL(response.url()).pathname === "/api/ide/io/config" && response.request().method() === "POST",
    );
    const field = inspector.locator('[data-hw-param="broker"]');
    await field.fill("127.0.0.1:1889");
    await field.press("Tab");
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();

    // Past the canvas's save delay, the added module waits for the edit.
    await page.waitForTimeout(1_000);
    expect(wholeSaves, "a save of the whole configuration sent while the edit was being saved").toEqual([]);
    release();
    const edited = await editAnswer;
    expect(edited.status()).toBe(200);
    const saved = await wholeAnswer;
    expect(saved.status()).toBe(200);
    expect(wholeSaves).toEqual([(await edited.json()).result.revision]);
    expect((await ioToml(page)).content).toContain('broker = "127.0.0.1:1889"');
    expect(await page.evaluate(() => window.toasts)).not.toContainEqual(expect.stringMatching(/^Failed to save/));
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

// The link editor saves an MQTT, Modbus/TCP or EtherCAT link, a driver of io.toml, through the I/O
// configuration route at the revision that it read (specification 11, Unified Web IDE hardware and
// settings interaction contract). Wrong behaviour caught: until 9 December 2026 (checklist G491b)
// the editor wrote io.toml's text, rendered in JavaScript with every driver enabled, through
// /api/ide/file without a version, which refused every such save.
test("an MQTT link's save writes io.toml through the I/O configuration route and keeps the drive out of service", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, DRIVE_OUT_OF_SERVICE);
  try {
    const read = await api(page, "/api/ide/io/config");
    await showHardware(page);
    await recordToasts(page);
    const inspector = await editLink(page, "mqtt");
    await inspector.locator('[data-hw-link-field="broker"]').fill("127.0.0.1:1891");
    const answer = await saveLink(page);
    expect(new URL(answer.url()).pathname, "the link's save goes to the I/O configuration route").toBe("/api/ide/io/config");
    expect(answer.status()).toBe(200);
    const sent = answer.request().postDataJSON();
    expect(sent.expected_revision, "the save names the revision that Hardware read").toBe(read.revision);
    expect(sent.drivers.map((driver) => [driver.name, driver.enabled])).toEqual([
      ["mqtt", true],
      ["modbus-tcp", false],
    ]);
    await expectToast(page, /^Communication link updated\./);
    await page.screenshot({ path: test.info().outputPath("link-saved-with-the-drive-out-of-service.png") });
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1891", "line2/in");
    expect((await ioToml(page)).content).toContain('topic_out = "line2/out"');
    await expectTheDriveOutOfService(page);
  } finally {
    await restoreIoToml(page, original);
  }
});

// Rust checks the link's driver before anything is written. Wrong behaviour caught: a link that the
// runtime refuses at its start is saved, or the refusal shows no reason.
test("an MQTT link that the runtime would refuse is not saved, and the toast gives the driver's reason", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, DRIVE_OUT_OF_SERVICE);
  try {
    await showHardware(page);
    await recordToasts(page);
    const inspector = await editLink(page, "mqtt");
    // A remote broker without TLS needs `allow_insecure_remote` (specification 32 §2).
    await inspector.locator('[data-hw-link-field="broker"]').fill("10.24.10.50:1883");
    const answer = await saveLink(page);
    expect(new URL(answer.url()).pathname, "the link's save goes to the I/O configuration route").toBe("/api/ide/io/config");
    expect(answer.status()).toBe(400);
    await expectToast(
      page,
      /^Save failed: .*mqtt: allow_insecure_remote: must be true for the remote broker "10\.24\.10\.50" without TLS/,
    );
    await page.screenshot({ path: test.info().outputPath("link-refused.png") });
    expect((await ioToml(page)).content).toBe(DRIVE_OUT_OF_SERVICE);
  } finally {
    await restoreIoToml(page, original);
  }
});

// The editor saves only the fields that the user changed. Wrong behaviour caught: until 9 December
// 2026 (checklist G491b) each field was written as the editor showed it, so a stored unit 0 became 1,
// and the TLS box, unchecked where the broker's mqtts:// scheme alone gives TLS, wrote `tls = false`,
// which the runtime refuses; and an emptied text field that keeps the stored text.
test("a link's save leaves out an emptied field and keeps each field that the user did not change", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, SCHEME_TLS_AND_UNIT_0);
  try {
    await showHardware(page);
    // The MQTT link's Topic Out emptied: the driver's default topic applies.
    let inspector = await editLink(page, "mqtt");
    await inspector.locator('[data-hw-link-field="topicOut"]').fill("");
    let answer = await saveLink(page);
    expect(answer.status()).toBe(200);
    let { content } = await ioToml(page);
    expect(content).not.toContain("topic_out");
    expect(content).not.toMatch(/^tls\s*=/m);
    expect(content).toContain('broker = "mqtts://127.0.0.1:8883"');
    expect(content).toContain('topic_in = "line2/in"');
    // The Modbus/TCP link shows its unit 0, and a change of its timeout keeps it.
    inspector = await editLink(page, "modbus");
    await expect(inspector.locator('[data-hw-link-field="unitId"]')).toHaveValue("0");
    await inspector.locator('[data-hw-link-field="timeoutMs"]').fill("750");
    answer = await saveLink(page);
    expect(answer.status()).toBe(200);
    ({ content } = await ioToml(page));
    expect(content).toContain("unit_id = 0");
    expect(content).toContain("timeout_ms = 750");
  } finally {
    await restoreIoToml(page, original);
  }
});

// After a link's save, Settings reads the configuration again before it next shows it, as after a
// save of the canvas (specification 11, I/O configuration routes). Wrong behaviour caught: until 9
// December 2026 (checklist G491b) Settings kept the copy that it had read first, so it showed the old
// broker and its next save was refused as a conflict.
test("after a link's save, Settings shows the saved link and its next save keeps it", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    // Settings reads the configuration first, once the IDE has connected to its runtime (see the
    // canvas's journey above).
    await page.waitForFunction(() => typeof onlineState === "object" && onlineState.connected === true, null, {
      timeout: 60_000,
    });
    await showCommunicationSettings(page);
    await expect(page.locator('[data-settings-key="io.mqtt.broker"]')).toHaveValue("127.0.0.1:1883");

    await showHardware(page);
    const inspector = await editLink(page, "mqtt");
    await inspector.locator('[data-hw-link-field="broker"]').fill("127.0.0.1:1893");
    expect((await saveLink(page)).status()).toBe(200);

    await recordToasts(page);
    await showCommunicationSettings(page);
    await expect(page.locator('[data-settings-key="io.mqtt.broker"]')).toHaveValue("127.0.0.1:1893");
    const topic = page.locator('[data-settings-key="io.mqtt.topic_in"]');
    await topic.fill("line2/in-d");
    await topic.blur();
    await expectToast(page, /^(Saved|Failed to save) MQTT Topic In/);
    expect(await page.evaluate(() => window.toasts)).toContainEqual("Saved MQTT Topic In");
    const { content } = await ioToml(page);
    expect(content).toContain('broker = "127.0.0.1:1893"');
    expect(content).toContain('topic_in = "line2/in-d"');
  } finally {
    await restoreIoToml(page, original);
  }
});

// The editor saves once at a time. Wrong behaviour caught: a second press of Save while the first
// save runs sent a second save at the same revision, whose refusal as a conflict followed the first
// one's success.
test("a second press of a link's Save while it saves sends one save", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    await showHardware(page);
    await recordToasts(page);
    const saves = [];
    page.on("request", (request) => {
      if (new URL(request.url()).pathname === "/api/ide/io/config" && request.method() === "POST") {
        saves.push(request.postDataJSON().expected_revision);
      }
    });
    const inspector = await editLink(page, "mqtt");
    await inspector.locator('[data-hw-link-field="broker"]').fill("127.0.0.1:1894");
    await page.locator("#hwLinkSaveBtn").dblclick();
    await expectToast(page, /^Communication link updated\./);
    await page.waitForTimeout(1_000);
    expect(saves, "one save").toHaveLength(1);
    expect(await page.evaluate(() => window.toasts)).not.toContainEqual(expect.stringMatching(/^Save failed/));
    expect((await ioToml(page)).content).toContain('broker = "127.0.0.1:1894"');
  } finally {
    await restoreIoToml(page, original);
  }
});

// A field that the user leaves empty gives no value, so that the driver's default applies: the
// Modbus/TCP timeout's is 500 ms (crates/trust-runtime-services io_drivers/modbus/params.rs). Wrong
// behaviour caught: an empty field that keeps the stored value, or that is written as an empty text
// that the driver refuses.
test("a link's field left empty takes the driver's default", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    await showHardware(page);
    const inspector = await editLink(page, "modbus");
    await inspector.locator('[data-hw-link-field="timeoutMs"]').fill("");
    const answer = await saveLink(page);
    expect(new URL(answer.url()).pathname, "the link's save goes to the I/O configuration route").toBe("/api/ide/io/config");
    expect(answer.status()).toBe(200);
    const { content } = await ioToml(page);
    expect(content).not.toContain("timeout_ms");
    expect(content).toContain("unit_id = 1");
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1883", "line2/in");
  } finally {
    await restoreIoToml(page, original);
  }
});
