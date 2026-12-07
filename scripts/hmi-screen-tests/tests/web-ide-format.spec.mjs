// The Web IDE's Format document (specification 11, "Unified Web IDE editor save contract"), on a
// tank-level runtime of its own (serve-example.mjs, fixture web-ide). Each test makes files of its own
// at the project's top and deletes them. The test holds the answer of the format request, as a slow
// link to a remote runtime does, and the user goes on working meanwhile. The IDE gives a format 2.5 s,
// so each test lets the answer through well before.
import { expect, test } from "@playwright/test";

const IDE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}/ide`;

/** Opens the IDE and waits until it has started: its session, its project's files and the editors
 * or the welcome panel it shows first. */
async function start(page) {
  await page.goto(IDE, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Creates a file in the project's folder with the New File action; the IDE opens it. */
async function createFile(page, name) {
  await page.locator("#newFileBtn").click();
  await page.locator("#inputModalField").fill(name);
  await page.locator("#inputModalOk").click();
  await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${name}`);
}

/** Replaces the active editor's text with `text`, typed as a user does. */
async function typeText(page, text) {
  await page.locator("#editorGrid .monaco-editor .view-lines").first().click();
  await page.keyboard.press("Control+A");
  await page.keyboard.type(text);
}

/** Runs Format document from the command palette, as a user does. */
async function formatDocument(page) {
  await page.locator("#editorGrid .monaco-editor .view-lines").first().click();
  await page.keyboard.press("Control+Shift+P");
  await page.locator("#commandInput").fill("Format document");
  await page.keyboard.press("Enter");
}

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** The text that the editor shows. */
function editorText(page) {
  return page.evaluate(() => state.editorView.getValue());
}

/** The text of the open tab `path`. */
function tabText(page, path) {
  return page.evaluate((path) => state.openTabs.get(path).content, path);
}

/** Records each text that the status line shows from now on, in `window.statusLines`: a save that
 * ends soon after may replace a message before an assertion reads the line. */
async function recordStatusLines(page) {
  await page.evaluate(() => {
    window.statusLines = [];
    const status = document.querySelector("#statusText");
    new MutationObserver(() => window.statusLines.push(status.textContent)).observe(status, {
      childList: true,
      characterData: true,
      subtree: true,
    });
  });
}

/** Waits until the status line has shown `text`. */
async function expectStatusShown(page, text) {
  await expect.poll(() => page.evaluate(() => window.statusLines), { timeout: 15_000 }).toContain(text);
}

/** Holds the answer of the browser's format request until `release()`. `held` gives the request's
 * body once the server has answered it. */
async function holdFormat(page) {
  let letThrough;
  const released = new Promise((resolve) => {
    letThrough = resolve;
  });
  let hold;
  const held = new Promise((resolve) => {
    hold = resolve;
  });
  await page.route(
    (url) => url.pathname === "/api/ide/format",
    async (route) => {
      const response = await route.fetch();
      hold(route.request().postDataJSON());
      await released;
      await route.fulfill({ response });
    },
  );
  return { held, release: () => letThrough() };
}

test("keys typed while a format is under way stay in the tab, and the format changes nothing", async ({ page }) => {
  const path = "format-probe.st";
  await start(page);
  await createFile(page, path);
  let format;
  try {
    await typeText(page, "PROGRAM FormatProbe\nx := 1;\nEND_PROGRAM");
    format = await holdFormat(page);
    await recordStatusLines(page);
    await formatDocument(page);
    const sent = await format.held;
    // The user types on while the format is under way.
    await page.locator("#editorGrid .monaco-editor .view-lines").first().click();
    await page.keyboard.press("Control+End");
    await page.keyboard.type("\n(* typed during the format *)");
    const typed = await editorText(page);
    expect(typed).not.toBe(sent.content);
    format.release();

    // The answer formats the text sent, without the keys typed meanwhile: the IDE keeps the tab's
    // text and says why. Until 7 December 2026 (checklist G487) the formatted text replaced the
    // editor's text, and the keys typed meanwhile were gone.
    await expectStatusShown(page, `Format skipped: ${path} changed while it was formatted`);
    expect(await editorText(page)).toBe(typed);
    expect(await tabText(page, path)).toBe(typed);
    await page.screenshot({ path: test.info().outputPath("format-skipped-after-typing.png") });
  } finally {
    format?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("a format whose tab is left while it is under way changes neither tab", async ({ page }) => {
  const first = "format-first.st";
  const second = "format-second.st";
  await start(page);
  let format;
  try {
    await createFile(page, second);
    await typeText(page, "PROGRAM FormatSecond\nEND_PROGRAM");
    await createFile(page, first);
    await typeText(page, "PROGRAM FormatFirst\nx := 1;\nEND_PROGRAM");
    const firstText = await tabText(page, first);
    const secondText = await tabText(page, second);
    format = await holdFormat(page);
    await recordStatusLines(page);
    await formatDocument(page);
    await format.held;
    // The user opens the other tab while the format is under way.
    await page.locator(`.ide-tab[aria-label="Open tab ${second}"]`).click();
    await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${second}`);
    format.release();

    // Until 7 December 2026 (checklist G487) the formatted text of the first file went into the
    // editor, which now showed the second file, and into the second file's tab, whose next save
    // wrote it to the second file.
    await expectStatusShown(page, `Format skipped: ${first} is no longer the active tab`);
    expect(await editorText(page)).toBe(secondText);
    expect(await tabText(page, second)).toBe(secondText);
    expect(await tabText(page, first)).toBe(firstText);
    await page.screenshot({ path: test.info().outputPath("format-skipped-after-tab-switch.png") });
  } finally {
    format?.release();
    await api(page, "/api/ide/fs/delete", { path: first });
    await api(page, "/api/ide/fs/delete", { path: second });
  }
});

test("a format with no keys typed meanwhile puts the formatted text in the tab", async ({ page }) => {
  // The control of the two tests above: holding the answer alone does not skip the format. The
  // formatter indents a POU's body by two spaces, puts END_PROGRAM back at the POU's level and ends
  // the text with one newline (specification 11, 6.8.1e).
  const path = "format-control.st";
  await start(page);
  await createFile(page, path);
  let format;
  try {
    await typeText(page, "PROGRAM FormatControl\nx := 1;\nEND_PROGRAM");
    format = await holdFormat(page);
    await recordStatusLines(page);
    await formatDocument(page);
    await format.held;
    format.release();

    await expectStatusShown(page, `Formatted ${path}`);
    const formatted = "PROGRAM FormatControl\n  x := 1;\nEND_PROGRAM\n";
    expect(await editorText(page)).toBe(formatted);
    expect(await tabText(page, path)).toBe(formatted);
  } finally {
    format?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});
