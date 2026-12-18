// The Web IDE's Settings tab saves the I/O configuration to io.toml with the revision that it read
// (specification 11, I/O configuration routes), on a tank-level runtime of its own (serve-example.mjs,
// fixture web-ide) that serves the IDE itself. Each test gives io.toml two drivers and a safe state,
// changes the MQTT broker in Settings as a user does, and puts io.toml back as it found it. Until
// 8 December 2026 (checklist G519) Settings, where it could not read the configuration, saved a
// default with the one value over io.toml, and wrote over a configuration changed since it read it.
import { expect, test } from "@playwright/test";

const BASE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}`;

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

/** The same configuration with the drive out of service: Devices & Connections' Disable left its
 * driver with `enabled = false`, so the runtime does not start it. */
const DRIVE_OUT_OF_SERVICE = STORED.replace('name = "modbus-tcp"\n', 'name = "modbus-tcp"\nenabled = false\n');

/** Opens the IDE on `tab` and waits until it has started. */
async function openIde(page, tab) {
  await page.goto(`${BASE}/ide/${tab}`, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Waits until Settings has loaded the project's configuration, then shows its Communication
 * category, which holds the MQTT fields. */
async function showMqttSettings(page) {
  await page.waitForFunction(() => typeof settingsState === "object" && settingsState.loaded === true, null, {
    timeout: 60_000,
  });
  await page.locator('.settings-category-btn[data-category="communication"]').click({ timeout: 10_000 });
  await expect(page.locator('[data-settings-key="io.mqtt.broker"]')).toBeVisible();
}

/** Shows Settings' MQTT fields once the IDE is connected to its runtime. The IDE connects as it
 * starts, and Settings loads again on that connection while it is shown: opening Settings after it
 * makes Settings read io.toml once, so that only a save reads it again. */
async function openSettingsOnceConnected(page) {
  await page.waitForFunction(() => typeof onlineState === "object" && onlineState.connected === true, null, {
    timeout: 60_000,
  });
  await page.locator("#ideTabBtn_settings").click();
  await showMqttSettings(page);
}

/** Types `value` into the MQTT Broker field and leaves it, as a user does: Settings saves it. */
async function setBroker(page, value) {
  const field = page.locator('[data-settings-key="io.mqtt.broker"]');
  await field.fill(value);
  await field.blur();
}

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** io.toml as the IDE server has it, `{ content, version }`. */
function ioToml(page) {
  return api(page, "/api/ide/file?path=io.toml");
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

/** Puts `content` back into io.toml over the version that the server has now. */
async function restoreIoToml(page, content) {
  const current = await ioToml(page);
  if (current.content !== content) {
    await api(page, "/api/ide/file", { path: "io.toml", expected_version: current.version, content });
  }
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

test("Settings saves nothing over an io.toml that it could not read", async ({ page }) => {
  await openIde(page, "code");
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  let busy = true;
  try {
    // Every read of the I/O configuration finds the runtime busy (specification 11, 6.9.7: 503
    // `server_busy`) until the test lets them through, however often Settings loads.
    await page.route(
      (url) => url.pathname === "/api/ide/io/config",
      async (route) => {
        if (!busy || route.request().method() !== "GET") {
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
    await recordToasts(page);
    await page.locator("#ideTabBtn_settings").click();
    await showMqttSettings(page);
    await setBroker(page, "127.0.0.1:1889");

    // Settings sends nothing and says so; io.toml keeps its text. Before checklist G519 Settings
    // saved {simulated driver + this broker} over the whole file, the drive and the safe state lost,
    // and said "Saved MQTT Broker".
    const toasts = await expectToast(page, /^(Saved|Failed to save) MQTT Broker/);
    await page.screenshot({ path: test.info().outputPath("refused-over-an-unread-io-toml.png") });
    expect((await ioToml(page)).content).toBe(STORED);
    expect(toasts).toContainEqual(
      expect.stringMatching(/^Failed to save MQTT Broker: the I\/O configuration could not be read/),
    );
    expect(toasts.filter((message) => message.startsWith("Saved"))).toEqual([]);

    // Once the runtime answers, the next save reads the configuration and keeps the rest of it.
    busy = false;
    await setBroker(page, "127.0.0.1:1890");
    await expectToast(page, /^Saved MQTT Broker$/);
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1890", "line2/in");
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

test("a save over an io.toml changed since Settings read it is refused, and the next keeps the change", async ({ page }) => {
  await openIde(page, "code");
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  try {
    await recordToasts(page);
    await openSettingsOnceConnected(page);

    // Another writer changes the MQTT topic after Settings read the configuration.
    const changed = STORED.replace('topic_in = "line2/in"', 'topic_in = "line2/in-b"');
    await anotherWriterWrites(page, changed);
    await setBroker(page, "127.0.0.1:1889");

    // The runtime refuses the save as a conflict, and the other writer's change stays. Before
    // checklist G519 the save was written and the topic went back to line2/in.
    await expectToast(page, /^Failed to save MQTT Broker: stale write conflict/);
    await page.screenshot({ path: test.info().outputPath("refused-over-a-changed-io-toml.png") });
    expect((await ioToml(page)).content).toBe(changed);

    // The next save reads the configuration again: it keeps the other writer's topic.
    await setBroker(page, "127.0.0.1:1890");
    await expectToast(page, /^Saved MQTT Broker$/);
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1890", "line2/in-b");

    // A save after a save names the revision that the first one wrote: it is no conflict.
    await page.evaluate(() => {
      window.toasts = [];
    });
    await setBroker(page, "127.0.0.1:1891");
    const toasts = await expectToast(page, /^(Saved|Failed to save) MQTT Broker/);
    expect(toasts.filter((message) => message.startsWith("Failed"))).toEqual([]);
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1891", "line2/in-b");
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

test("after a save whose answer was lost, the next save reads io.toml again and is written", async ({ page }) => {
  await openIde(page, "code");
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  let letGo;
  const released = new Promise((resolve) => {
    letGo = resolve;
  });
  try {
    await recordToasts(page);
    await openSettingsOnceConnected(page);

    // The server writes the first save at once, and its answer comes after the browser's 5 s
    // limit, as on a slow link to a remote runtime. `requests` lists the body of each save.
    const requests = [];
    let lost;
    const written = new Promise((resolve) => {
      lost = resolve;
    });
    await page.route(
      (url) => url.pathname === "/api/ide/io/config",
      async (route) => {
        const request = route.request();
        if (request.method() !== "POST") {
          await route.continue();
          return;
        }
        requests.push(request.postDataJSON());
        if (requests.length > 1) {
          await route.continue();
          return;
        }
        const response = await route.fetch();
        lost((await response.json()).result.revision);
        await released;
        // The browser has given the request up: the answer reaches nobody.
        await route.fulfill({ response }).catch(() => {});
      },
    );
    await setBroker(page, "127.0.0.1:1889");
    const revision = await written;
    expect(revision).toMatch(/^[0-9a-f]{64}$/);
    await expectToast(page, /^Failed to save MQTT Broker: request timeout/);
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1889", "line2/in");

    // The next save reads the configuration again, so it names the revision that the lost save
    // wrote and is no conflict with it. A save that named the revision read before would be
    // refused, as every later one would.
    await setBroker(page, "127.0.0.1:1890");
    const toasts = await expectToast(page, /^Saved MQTT Broker$/);
    await page.screenshot({ path: test.info().outputPath("saved-after-a-lost-answer.png") });
    expect(toasts.filter((message) => message.includes("conflict"))).toEqual([]);
    expect(requests[1].expected_revision).toBe(revision);
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1890", "line2/in");
  } finally {
    letGo();
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

test("a Settings save keeps the drive that Devices & Connections disabled out of service", async ({ page }) => {
  await openIde(page, "code");
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, DRIVE_OUT_OF_SERVICE);
  try {
    await recordToasts(page);
    await openSettingsOnceConnected(page);
    await setBroker(page, "127.0.0.1:1889");
    await expectToast(page, /^Saved MQTT Broker$/);
    await page.screenshot({ path: test.info().outputPath("saved-with-the-drive-out-of-service.png") });
    await expectBothDriversAndTheSafeState(page, "127.0.0.1:1889", "line2/in");
    await expectTheDriveOutOfService(page);
  } finally {
    await restoreIoToml(page, original);
  }
});

/** Saves a remote MQTT broker without TLS, `10.24.10.<host>`, which the runtime refuses with the
 * driver's reason. Step the paused clock 10 ms at a time to let page timers run during the save.
 * Check for this broker's reason after each step, so at most 10 ms of its 15 s have elapsed
 * when the test starts measuring, however long the runtime took to answer. */
async function saveRefusedBroker(page, host) {
  const reason = new RegExp(`^Failed to save MQTT Broker: .*allow_insecure_remote.*remote broker "10\\.24\\.10\\.${host}"`);
  await saveBrokerWithClock(page, `10.24.10.${host}:1883`, reason);
  await expect(page.locator("#ideToast")).toHaveClass(/visible/);
}

// Wrong behaviour caught: an error toast that goes after 3.5 s, as a confirmation does, so that a
// refusal's reason of about 150 characters cannot be read (checklist G546); one that goes while the
// pointer rests on it, while it holds the keyboard or while the window is in the background; and one
// that cannot be closed.
// The edit no longer races a Settings reload when the clock outruns a runtime status request.
test("a refused save's reason stays 15 s on its toast, longer while the user is on it, and closes at once", async ({ page }) => {
  // Once each toast shows its message, at most 10 ms of its time pass before the steps below measure it.
  await page.clock.install();
  await openIde(page, "code");
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, STORED);
  const toast = page.locator("#ideToast");
  const stopClock = async () => page.clock.pauseAt(await page.evaluate(() => Date.now() + 1_000));
  try {
    await openSettingsOnceConnected(page);

    // The reason is there 5 s after the refusal, and until 15 s have passed.
    await stopClock();
    await saveRefusedBroker(page, 50);
    await page.clock.runFor(5_000);
    await expect(toast).toHaveClass(/visible/);
    await page.screenshot({ path: test.info().outputPath("refusal-after-5-s.png"), animations: "disabled" });
    await page.clock.runFor(9_900);
    await expect(toast).toHaveClass(/visible/);
    await page.clock.runFor(200);
    await expect(toast).not.toHaveClass(/visible/);

    // While the pointer rests on it, it stays; once the pointer has left, it goes when its time
    // comes again.
    await saveRefusedBroker(page, 51);
    await toast.hover();
    await page.clock.runFor(16_000);
    await expect(toast).toHaveClass(/visible/);
    await page.mouse.move(5, 5);
    await page.clock.runFor(15_000);
    await expect(toast).not.toHaveClass(/visible/);

    // While it holds the keyboard, it stays.
    await saveRefusedBroker(page, 52);
    await toast.getByRole("button", { name: "Close" }).focus();
    await page.clock.runFor(16_000);
    await expect(toast).toHaveClass(/visible/);
    await page.locator('[data-settings-key="io.mqtt.broker"]').focus();
    await page.clock.runFor(15_000);
    await expect(toast).not.toHaveClass(/visible/);

    // While the window is in the background, it stays (the page's own answer stands in for a window
    // that the user has left).
    await saveRefusedBroker(page, 53);
    await page.evaluate(() => {
      document.hasFocus = () => false;
    });
    await page.clock.runFor(16_000);
    await expect(toast).toHaveClass(/visible/);
    await page.evaluate(() => {
      delete document.hasFocus;
    });
    await page.clock.runFor(15_000);
    await expect(toast).not.toHaveClass(/visible/);

    // Its close button closes it at once, in either theme.
    await page.locator("#themeToggle").click();
    await expect(page.locator("body")).toHaveAttribute("data-theme", "dark");
    await saveRefusedBroker(page, 54);
    await page.screenshot({ path: test.info().outputPath("refusal-dark.png"), animations: "disabled" });
    await toast.getByRole("button", { name: "Close" }).click();
    await expect(toast).not.toHaveClass(/visible/);
    await page.locator("#themeToggle").click();

    // A confirmation still goes after 3.5 s.
    await saveBrokerWithClock(page, "127.0.0.1:1889", "Saved MQTT Broker");
    await page.clock.runFor(3_400);
    await expect(toast).toHaveClass(/visible/);
    await page.clock.runFor(200);
    await expect(toast).not.toHaveClass(/visible/);
  } finally {
    await page.clock.resume();
    await restoreIoToml(page, original);
  }
});

/** A long clock step can time out a status poll. Wait for any reconnect and Settings reload
 * to finish before filling the field, or the new form can replace it before blur. No toast is
 * measured while it waits, so that wait steps the clock 100 ms at a time, with time for a
 * reconnect: the page polls every 4 s, each poll with a 2.5 s timeout. */
async function saveBrokerWithClock(page, value, message) {
  const poll = (step, read, options = {}) => expect.poll(async () => {
    await page.clock.runFor(step);
    return read();
  }, { intervals: [10], ...options });

  await poll(100, () =>
    page.evaluate(() => settingsState.loaded && onlineState.connectionState !== "reconnecting"),
    { timeout: 20_000 },
  ).toBe(true);
  await setBroker(page, value);
  const toast = page.locator("#ideToast");
  await poll(10, () => toast.textContent()).toMatch(message);
  await expect(toast).toHaveText(message);
}
