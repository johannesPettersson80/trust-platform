// The Web IDE's Settings tab saves a simulation setting to simulation.toml (specification 11,
// "Unified Web IDE hardware and settings interaction contract"), on a tank-level runtime of its own
// (serve-example.mjs, fixture web-ide) that serves the IDE itself. Each test changes the Simulation
// Seed, as a user does, and puts simulation.toml back as it found it. Until 8 December 2026
// (checklist G490) a save whose answer was lost made every later save of a simulation setting a
// conflict until Settings was loaded again, and where Settings could not read the file, it wrote the
// one setting over the whole file.
import { expect, test } from "@playwright/test";

const BASE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}`;
const SEED = "seed = 20261002";
const STEP = "plant_step_ms = 100";

/** `text` with its run of line ends at the end made one: Settings' TOML edit, still in JavaScript,
 * adds a blank line at the end with each save (checklist G495), which the comparisons leave out. */
function withOneFinalLineEnd(text) {
  return text.replace(/\n+$/, "\n");
}

/** Expects simulation.toml to hold `expected`, up to the blank lines at its end. */
async function expectSimulationToml(page, expected) {
  expect(withOneFinalLineEnd((await simulationToml(page)).content)).toBe(withOneFinalLineEnd(expected));
}

/** Opens the IDE on `tab` and waits until it has started. */
async function openIde(page, tab) {
  await page.goto(`${BASE}/ide/${tab}`, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Waits until Settings has loaded the project's configuration, then shows its Simulation category. */
async function showSimulationSettings(page) {
  await page.waitForFunction(() => typeof settingsState === "object" && settingsState.loaded === true, null, {
    timeout: 60_000,
  });
  await page.locator('.settings-category-btn[data-category="simulation"]').click();
  await expect(page.locator('[data-settings-key="simulation.seed"]')).toBeVisible();
}

/** Types `value` into the Simulation Seed field and leaves it, as a user does: Settings saves it. */
async function setSeed(page, value) {
  const field = page.locator('[data-settings-key="simulation.seed"]');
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

/** simulation.toml as the IDE server has it, `{ content, version }`. */
function simulationToml(page) {
  return api(page, "/api/ide/file?path=simulation.toml");
}

/** Puts `content` back into simulation.toml over the version that the server has now. */
async function restoreSimulationToml(page, content) {
  const current = await simulationToml(page);
  if (current.content !== content) {
    await api(page, "/api/ide/file", { path: "simulation.toml", expected_version: current.version, content });
  }
}

/** Writes `content` to simulation.toml as another writer does: with the page's session, past the
 * page's routes, over the version that the server has now. Gives the version written. */
async function anotherWriterWrites(page, content) {
  const current = await simulationToml(page);
  const headers = await page.evaluate(() => apiHeaders());
  const response = await page.request.post(`${BASE}/api/ide/file`, {
    headers,
    data: { path: "simulation.toml", expected_version: current.version, content },
  });
  expect(response.status()).toBe(200);
  return (await response.json()).result.version;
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

/** Loses the answer of Settings' first write of simulation.toml, as a slow link to a remote runtime
 * does: the server writes the file, and the answer comes after the browser's 6 s limit. `written`
 * gives the version that the server wrote; `requests` lists the body of each write. */
async function loseFirstSimulationWrite(page) {
  let letGo;
  const released = new Promise((resolve) => {
    letGo = resolve;
  });
  let lose;
  const written = new Promise((resolve) => {
    lose = resolve;
  });
  const requests = [];
  await page.route(
    (url) => url.pathname === "/api/ide/file",
    async (route) => {
      const request = route.request();
      if (request.method() !== "POST" || request.postDataJSON().path !== "simulation.toml") {
        await route.continue();
        return;
      }
      requests.push(request.postDataJSON());
      if (requests.length > 1) {
        await route.continue();
        return;
      }
      const response = await route.fetch();
      lose({ version: (await response.json()).result.version });
      await released;
      // The browser has given the request up: the answer reaches nobody.
      await route.fulfill({ response }).catch(() => {});
    },
  );
  return { written, requests, release: () => letGo() };
}

/** Answers every read of simulation.toml as a busy runtime does (specification 11, 6.9.7: 503
 * `server_busy`) until Settings first writes the file, however often Settings loads; later reads
 * pass. A create through `/api/ide/fs/create`, as Settings made before checklist G490, counts as a
 * write too. */
async function busyReadsUntilTheFirstWrite(page) {
  let written = false;
  await page.route(
    (url) => url.pathname === "/api/ide/file" || url.pathname === "/api/ide/fs/create",
    async (route) => {
      const request = route.request();
      if (request.method() === "POST") {
        if (request.postDataJSON()?.path === "simulation.toml") {
          written = true;
        }
        await route.continue();
        return;
      }
      if (written || new URL(request.url()).searchParams.get("path") !== "simulation.toml") {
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
}

test("after a simulation setting's save whose answer was lost, the next save reads the file again and is written", async ({ page }) => {
  await openIde(page, "settings");
  await showSimulationSettings(page);
  const original = await simulationToml(page);
  expect(original.content).toContain(SEED);
  expect(original.content).toContain(STEP);
  const lost = await loseFirstSimulationWrite(page);
  try {
    await recordToasts(page);
    await setSeed(page, "7");
    // The server writes the seed at once; the browser hears nothing of it within its 6 s.
    const written = await lost.written;
    await expectToast(page, /^Failed to save Simulation Seed: request timeout/);
    await expectSimulationToml(page, original.content.replace(SEED, "seed = 7"));

    // Another writer changes the plant step meanwhile; its write moves the version on by one.
    const changed = await anotherWriterWrites(
      page,
      (await simulationToml(page)).content.replace(STEP, "plant_step_ms = 50"),
    );
    expect(changed).toBe(written.version + 1);

    // The next save reads the file again: it carries the version that the file has now, keeps the
    // other writer's change and is no conflict. Before checklist G490 it sent the version that
    // Settings had loaded and was refused as a conflict, as every later save was; a save that
    // read only the version would have written the plant step back to 100.
    await setSeed(page, "8");
    const toasts = await expectToast(page, /^Saved Simulation Seed$/);
    await page.screenshot({ path: test.info().outputPath("saved-after-a-lost-answer.png") });
    expect(toasts.filter((message) => message.includes("conflict"))).toEqual([]);
    expect(lost.requests[1].expected_version).toBe(changed);
    await expectSimulationToml(
      page,
      original.content.replace(SEED, "seed = 8").replace(STEP, "plant_step_ms = 50"),
    );
  } finally {
    lost.release();
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreSimulationToml(page, original.content);
  }
});

test("Settings never writes over a simulation.toml that it could not read", async ({ page }) => {
  await openIde(page, "code");
  const original = await simulationToml(page);
  expect(original.content).toContain(SEED);
  try {
    // Settings' loads and its first save find the runtime busy, so Settings has no text of the file.
    await busyReadsUntilTheFirstWrite(page);
    await recordToasts(page);
    await page.locator("#ideTabBtn_settings").click();
    await showSimulationSettings(page);
    await setSeed(page, "7");

    // Settings asks the runtime to create the file, which is there: the runtime refuses, and the
    // file keeps its text. Before checklist G490 Settings then read the file's version and wrote
    // "[simulation] seed = 7" over the whole file, its plants and other settings lost, and said
    // "Saved Simulation Seed".
    const toasts = await expectToast(page, /^(Saved|Failed to save) Simulation Seed/);
    await page.screenshot({ path: test.info().outputPath("refused-over-an-unread-file.png") });
    expect((await simulationToml(page)).content).toBe(original.content);
    expect(toasts).toContainEqual(expect.stringMatching(/^Failed to save Simulation Seed: edit conflict/));
    expect(toasts.filter((message) => message.startsWith("Saved"))).toEqual([]);

    // The next save reads the file again and writes the seed into it.
    await setSeed(page, "8");
    await expectToast(page, /^Saved Simulation Seed$/);
    await expectSimulationToml(page, original.content.replace(SEED, "seed = 8"));
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreSimulationToml(page, original.content);
  }
});
