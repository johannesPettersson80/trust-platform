// The Web IDE's Hardware tab saves a communication link (specification 11, "Unified Web IDE hardware
// and settings interaction contract"), on a tank-level runtime of its own (serve-example.mjs, fixture
// web-ide) that serves the IDE itself. Each test edits the runtime's web link, as a user does, and
// puts runtime.toml back as it found it.
import { expect, test } from "@playwright/test";

const PORT = Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488);
const BASE = `http://127.0.0.1:${PORT}`;
const WEB_LISTEN = `listen = "127.0.0.1:${PORT}"`;
const OTHER_LISTEN = "127.0.0.1:18499";

/** Opens the Hardware tab and waits until its communication graph shows the runtime's web link. */
async function openHardware(page) {
  await page.goto(`${BASE}/ide/hardware`, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
  await page.waitForFunction(
    () =>
      typeof hwState === "object" &&
      hwState.cy &&
      [...hwState.fabricEdgeMeta.values()].some((meta) => meta.type === "web"),
    null,
    { timeout: 60_000 },
  );
  expect(await page.evaluate(() => !!state.standaloneMode), "the runtime serves this IDE").toBe(false);
}

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** runtime.toml as the IDE server has it, `{ content, version }`. */
function runtimeToml(page) {
  return api(page, "/api/ide/file?path=runtime.toml");
}

/** Writes `content` to runtime.toml over the version that the server has now. */
async function writeRuntimeToml(page, content) {
  const current = await runtimeToml(page);
  await api(page, "/api/ide/file", { path: "runtime.toml", expected_version: current.version, content });
}

/** Right-clicks the runtime's web link in the graph and chooses Edit Link, as a user does. */
async function editWebLink(page) {
  const point = await page.evaluate(() => {
    const [id] = [...hwState.fabricEdgeMeta.entries()].find(([, meta]) => meta.type === "web");
    const middle = hwState.cy.getElementById(id).renderedMidpoint();
    const box = hwState.cy.container().getBoundingClientRect();
    return { x: box.left + middle.x, y: box.top + middle.y };
  });
  await page.mouse.click(point.x, point.y, { button: "right" });
  await page.locator("#hwCtxEditLinkBtn").click();
  // Until 7 December 2026 (checklist G491) opening the inspector put the empty module panel over
  // the link's editor, so Edit Link showed no editor.
  await expect(page.locator("#hwPropertyPanel")).toContainText("Communication Link");
  await expect(page.locator("#hwLinkSaveBtn")).toBeVisible();
}

/** Records each text that the toast shows from now on, in `window.toasts`. */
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

/** The texts that the toast has shown, once it has shown one that starts with `start`. */
async function toastsOnceShown(page, start) {
  await expect
    .poll(() => page.evaluate((start) => window.toasts.some((text) => text.startsWith(start)), start), { timeout: 15_000 })
    .toBe(true);
  return page.evaluate(() => window.toasts);
}

test("Edit Link opens the link's editor, and Save changes only that key of runtime.toml", async ({ page }) => {
  await openHardware(page);
  const before = await runtimeToml(page);
  expect(before.content.split(WEB_LISTEN).length, "runtime.toml names the web link's address once").toBe(2);
  try {
    await editWebLink(page);
    await page.locator('[data-hw-link-field="listen"]').fill(OTHER_LISTEN);
    await recordToasts(page);
    await page.locator("#hwLinkSaveBtn").click();

    // Until 7 December 2026 (checklist G491) the save sent no version, and the server refused it:
    // "Save failed: invalid json".
    const toasts = await toastsOnceShown(page, "Communication link updated.");
    expect(toasts.filter((text) => text.startsWith("Save failed"))).toEqual([]);
    // The save writes the link's address, authentication and TLS; only the address differs from the
    // file, so only its line changes, and every other line and comment stays.
    expect((await runtimeToml(page)).content).toBe(before.content.replace(WEB_LISTEN, `listen = "${OTHER_LISTEN}"`));
    await page.screenshot({ path: test.info().outputPath("hardware-link-saved.png") });
  } finally {
    await writeRuntimeToml(page, before.content);
  }
});

test("a link Save whose runtime.toml would not be valid is refused, and runtime.toml stays", async ({ page }) => {
  await openHardware(page);
  const before = await runtimeToml(page);
  // The runtime refuses web TLS while runtime.tls is disabled, as the example's runtime.toml has it.
  expect(before.content).toContain('[runtime.tls]\nmode = "disabled"');
  await editWebLink(page);
  await page.locator('[data-hw-link-field="tls"]').check();
  await recordToasts(page);
  await page.locator("#hwLinkSaveBtn").click();

  const toasts = await toastsOnceShown(page, "Save failed");
  expect(toasts.find((text) => text.startsWith("Save failed"))).toContain("the edited runtime.toml is not valid");
  expect(toasts.find((text) => text.startsWith("Save failed"))).toContain(
    "runtime.web.tls=true requires runtime.tls.mode != 'disabled'",
  );
  expect(toasts).not.toContain("Communication link updated.");
  const after = await runtimeToml(page);
  expect(after.content).toBe(before.content);
  expect(after.version).toBe(before.version);
  await page.screenshot({ path: test.info().outputPath("hardware-link-refused.png") });
});

test("a link Save after runtime.toml changed since Hardware read it is refused as a conflict, and the next one is written", async ({ page }) => {
  await openHardware(page);
  const before = await runtimeToml(page);
  const changed = `${before.content}\n# Changed in another tab while the link was saved.\n`;
  try {
    await editWebLink(page);
    await page.locator('[data-hw-link-field="listen"]').fill(OTHER_LISTEN);
    // Another tab writes runtime.toml while the save is under way, after Hardware read the file.
    await page.route(
      (url) => url.pathname === "/api/ide/runtime-toml/edit",
      async (route) => {
        await writeRuntimeToml(page, changed);
        await route.continue();
      },
      { times: 1 },
    );
    await recordToasts(page);
    await page.locator("#hwLinkSaveBtn").click();

    const toasts = await toastsOnceShown(page, "Save failed");
    expect(toasts.find((text) => text.startsWith("Save failed"))).toContain("edit conflict");
    expect(toasts).not.toContain("Communication link updated.");
    // The other tab's change stays: the save wrote nothing over it.
    expect((await runtimeToml(page)).content).toBe(changed);

    // Hardware reads runtime.toml again after the refused Save, so the next Save names the version
    // that the other tab wrote: it is written and keeps the other tab's change. Until checklist
    // G519's review Hardware kept the version that it had read, and refused every later Save of a
    // link until the page was loaded again.
    await expect
      .poll(
        () =>
          page.evaluate(
            () =>
              !hwState.hydrating &&
              hwState.workspaceRuntimes.some((model) => model.runtimeTomlText.includes("# Changed in another tab")),
          ),
        { timeout: 20_000, message: "Hardware reads runtime.toml again after the refused Save" },
      )
      .toBe(true);
    await page.evaluate(() => {
      window.toasts = [];
    });
    await editWebLink(page);
    await page.locator('[data-hw-link-field="listen"]').fill(OTHER_LISTEN);
    await page.locator("#hwLinkSaveBtn").click();
    const next = await toastsOnceShown(page, "Communication link updated.");
    expect(next.filter((text) => text.startsWith("Save failed"))).toEqual([]);
    expect((await runtimeToml(page)).content).toBe(changed.replace(WEB_LISTEN, `listen = "${OTHER_LISTEN}"`));
  } finally {
    await writeRuntimeToml(page, before.content);
  }
});
