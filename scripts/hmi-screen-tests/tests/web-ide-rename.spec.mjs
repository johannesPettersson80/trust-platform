// Rename symbol runs through the runtime, on the saved files (specification 11, 6.8.1e; checklist
// G505b), on a tank-level runtime of its own (serve-example.mjs, fixture web-ide). That runtime
// carries no browser analysis, as no released runtime does. Each test makes two files of its own at
// the project's top and deletes them.
import { expect, test } from "@playwright/test";

const IDE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}/ide`;
const PROBE = "rename-probe.st";
const LIBRARY = "rename-pump.st";
const DRAFT_PREFIX = "trust.ide.draft.";
// Lines and columns counted from 1: line 4 names the function block `RenamePump` from column 10
// (`  pump : ` holds 9 characters); line 8 is empty.
const PROGRAM = [
  "PROGRAM RenameProbe",
  "VAR",
  "  counter : INT;",
  "  pump : RenamePump;",
  "END_VAR",
  "counter := counter + 1;",
  "END_PROGRAM",
  "",
].join("\n");
const PUMP = ["FUNCTION_BLOCK RenamePump", "VAR_INPUT", "  run : BOOL;", "END_VAR", "END_FUNCTION_BLOCK", ""].join("\n");

/** Opens the IDE and waits until it has started. */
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

/** Calls the IDE server's `path` with the page's own session: a POST of `body`, or a GET without one. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      body === undefined
        ? apiJson(path, { method: "GET", headers: apiHeaders() })
        : apiJson(path, { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** The text of the project's file `path` as the IDE server reads it. */
async function fileText(page, path) {
  return (await api(page, `/api/ide/file?path=${encodeURIComponent(path)}`)).content;
}

/** The editor's text. */
function editorText(page) {
  return page.evaluate(() => state.editorView.getValue());
}

/** Whether the tab `path` shows unsaved changes, and the file's draft. */
function unsavedState(page, path) {
  return page.evaluate(
    ([path, prefix]) => ({
      dot: document.querySelector(`.ide-tab[aria-label="Open tab ${path}"] .dirty-dot`) !== null,
      draft: localStorage.getItem(`${prefix}${path}`),
    }),
    [path, DRAFT_PREFIX],
  );
}

/**
 * Records each text that the status line shows from now on, in `window.statusLines`: the runtime's
 * state, which the IDE shows there too, may replace a message soon after it shows.
 */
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

/**
 * Writes the library file, which no tab opens, then opens the probe file in the editor with the
 * program. The program stays unsaved: the save that the IDE would start 800 ms after the change is
 * called off, so that Rename symbol finds a tab with unsaved changes.
 */
async function openProbe(page) {
  await start(page);
  await api(page, "/api/ide/fs/create", { path: LIBRARY, kind: "file", content: PUMP });
  await createFile(page, PROBE);
  await page.evaluate((text) => {
    state.editorView.setValue(text);
    clearTimeout(state.autosaveTimer);
  }, PROGRAM);
  expect((await unsavedState(page, PROBE)).dot).toBe(true);
  await recordStatusLines(page);
}

/** Deletes the test's two files. */
async function deleteFiles(page) {
  await api(page, "/api/ide/fs/delete", { path: PROBE });
  await api(page, "/api/ide/fs/delete", { path: LIBRARY });
}

/** Puts the text cursor at `line` and `column`, both counted from 1, and gives the editor the keyboard. */
async function placeCursor(page, line, column) {
  await page.evaluate(([lineNumber, column]) => {
    state.editorView.setPosition({ lineNumber, column });
    state.editorView.focus();
  }, [line, column]);
}

/** Renames the symbol at the cursor to `name` with F2, as in VS Code. */
async function renameWithF2(page, name) {
  await page.keyboard.press("F2");
  await expect(page.locator("#inputModalField")).toBeFocused();
  await page.locator("#inputModalField").fill(name);
  await page.locator("#inputModalOk").click();
}

test("Rename symbol saves the open tab, renames the function block in every file, and the tab saves after it", async ({ page }) => {
  await openProbe(page);
  try {
    await placeCursor(page, 4, 12);
    await renameWithF2(page, "RenameMixer");
    // The declaration in the library file, which no tab holds, and the use in the open tab: two
    // places in two files. Until 7 December 2026 (checklist G505b) the browser renamed with an
    // engine of its own, which no released runtime carries, so that the command said "Rename symbol
    // is not available"; where the engine was present, it changed the open tabs alone.
    await expectStatusShown(page, "Renamed 2 places in 2 files.");
    const renamed = PROGRAM.replace("RenamePump", "RenameMixer");
    expect(await fileText(page, LIBRARY)).toBe(PUMP.replace("RenamePump", "RenameMixer"));
    expect(await fileText(page, PROBE)).toBe(renamed);
    // The tab shows the file as the runtime wrote it, with no unsaved changes.
    expect(await editorText(page)).toBe(renamed);
    expect(await unsavedState(page, PROBE)).toEqual({ dot: false, draft: null });
    await page.screenshot({ path: test.info().outputPath("renamed.png") });

    // The tab's next save carries the version that the rename wrote, so the runtime takes it; a
    // tab that kept the version it had before would be refused as a conflict.
    await placeCursor(page, 8, 1);
    await page.keyboard.type("(* after the rename *)");
    await expect.poll(() => fileText(page, PROBE), { timeout: 15_000 }).toBe(`${renamed}(* after the rename *)`);
    expect(await page.evaluate(() => window.statusLines.filter((line) => line.startsWith("Save conflict")))).toEqual([]);
  } finally {
    await deleteFiles(page);
  }
});

test("a rename that the runtime refuses names the reason, changes no file and gives the editor back", async ({ page }) => {
  await openProbe(page);
  try {
    await placeCursor(page, 4, 12);
    await page.keyboard.press("Control+Shift+P");
    await expect(page.locator("#commandInput")).toBeFocused();
    await page.keyboard.type("Rename symbol");
    await page.keyboard.press("Enter");
    await expect(page.locator("#inputModalField")).toBeFocused();
    await page.locator("#inputModalField").fill("END_IF");
    await page.locator("#inputModalOk").click();
    // Specification 14, 6.4.1: a refusal returns a named reason and no partial edit. The command
    // palette's command shows it as F2 does.
    await expectStatusShown(page, "Rename failed: `END_IF` is a reserved IEC keyword");
    await page.screenshot({ path: test.info().outputPath("refused.png") });
    expect(await fileText(page, LIBRARY)).toBe(PUMP);
    // The probe's unsaved text was saved before the rename, and nothing else changed it.
    expect(await fileText(page, PROBE)).toBe(PROGRAM);
    expect(await editorText(page)).toBe(PROGRAM);
    // The editor takes keys again.
    await placeCursor(page, 8, 1);
    await page.keyboard.type("(* still editable *)");
    expect(await editorText(page)).toBe(`${PROGRAM}(* still editable *)`);
  } finally {
    await deleteFiles(page);
  }
});

test("a tab that cannot be saved stops the rename, which says why and changes no file", async ({ page }) => {
  // Every save fails, as when the runtime cannot write the file.
  await page.route(
    (url) => url.pathname === "/api/ide/file",
    (route) =>
      route.request().method() === "POST"
        ? route.fulfill({ status: 500, contentType: "application/json", body: '{"ok":false,"error":"disk full"}' })
        : route.continue(),
  );
  await openProbe(page);
  try {
    await placeCursor(page, 4, 12);
    await renameWithF2(page, "RenameMixer");
    // Specification 11, 6.8.1e: Rename symbol runs on the saved files, so the runtime renames
    // nothing while an open tab holds other text than its file.
    await expectStatusShown(
      page,
      `Rename failed: 1 open tab holds changes that are not saved: ${PROBE}; Rename symbol runs on the saved files, so save or undo them first`,
    );
    expect(await fileText(page, LIBRARY)).toBe(PUMP);
    expect(await fileText(page, PROBE)).toBe("");
    expect(await editorText(page)).toBe(PROGRAM);
    expect((await unsavedState(page, PROBE)).dot).toBe(true);
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await deleteFiles(page);
  }
});

test("the editor takes no keys while the rename is under way", async ({ page }) => {
  await openProbe(page);
  // The rename's answer is held until the keys have been typed.
  let release;
  const held = new Promise((resolve) => {
    release = resolve;
  });
  let sent;
  const renameSent = new Promise((resolve) => {
    sent = resolve;
  });
  await page.route(
    (url) => url.pathname === "/api/ide/rename",
    async (route) => {
      sent();
      await held;
      await route.continue();
    },
  );
  try {
    await placeCursor(page, 4, 12);
    await renameWithF2(page, "RenameMixer");
    await renameSent;
    await placeCursor(page, 8, 1);
    await page.keyboard.type("(* typed meanwhile *)");
    // Specification 11, 6.8.1e: the editor takes no keys while the rename is under way, so no key
    // is lost when the tab then shows the file as the runtime wrote it.
    expect(await editorText(page)).toBe(PROGRAM);
    release();
    await expectStatusShown(page, "Renamed 2 places in 2 files.");
    expect(await editorText(page)).toBe(PROGRAM.replace("RenamePump", "RenameMixer"));
    expect(await fileText(page, PROBE)).toBe(PROGRAM.replace("RenamePump", "RenameMixer"));
  } finally {
    release();
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await deleteFiles(page);
  }
});

test("a rename whose answer is lost shows the files as the runtime wrote them", async ({ page }) => {
  await openProbe(page);
  // The runtime renames, and its answer is lost on the way back, as when the link drops.
  await page.route(
    (url) => url.pathname === "/api/ide/rename",
    async (route) => {
      await route.fetch();
      await route.abort("connectionreset");
    },
  );
  try {
    await placeCursor(page, 4, 12);
    await renameWithF2(page, "RenameMixer");
    // Specification 11, 6.8.1e: a rename without an answer may have been carried out, so each
    // open tab shows its file as the runtime holds it now. Before the review of 7 December 2026
    // (checklist G505b) the tab kept the old text and the version before the rename, so that its
    // next save was refused as a conflict.
    await expect
      .poll(() => page.evaluate(() => window.statusLines.some((line) => line.startsWith("Rename got no answer"))), {
        timeout: 15_000,
      })
      .toBe(true);
    const renamed = PROGRAM.replace("RenamePump", "RenameMixer");
    expect(await fileText(page, PROBE)).toBe(renamed);
    await expect.poll(() => editorText(page), { timeout: 15_000 }).toBe(renamed);
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await placeCursor(page, 8, 1);
    await page.keyboard.type("(* after the lost answer *)");
    await expect.poll(() => fileText(page, PROBE), { timeout: 15_000 }).toBe(`${renamed}(* after the lost answer *)`);
    expect(await page.evaluate(() => window.statusLines.filter((line) => line.startsWith("Save conflict")))).toEqual([]);
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await deleteFiles(page);
  }
});

test("a rename whose answer takes longer than other requests' is waited for", async ({ page }) => {
  await openProbe(page);
  // The answer comes 7 seconds late: other requests of the IDE give up after 6 (checklist G505b).
  await page.route(
    (url) => url.pathname === "/api/ide/rename",
    async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 7_000));
      await route.continue().catch(() => {});
    },
  );
  try {
    await placeCursor(page, 4, 12);
    await renameWithF2(page, "RenameMixer");
    await expectStatusShown(page, "Renamed 2 places in 2 files.");
    expect(await editorText(page)).toBe(PROGRAM.replace("RenamePump", "RenameMixer"));
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await deleteFiles(page);
  }
});
