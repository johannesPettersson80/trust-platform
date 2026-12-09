// The Web IDE's language features come from the runtime's analysis of the project (specification 11,
// 6.8.1e "Standalone Web IDE contract", checklist G505), on a tank-level runtime of its own
// (serve-example.mjs, fixture web-ide). That runtime carries no browser analysis, as no released
// runtime does. Each test makes two files of its own at the project's top and deletes them.
import { expect, test } from "@playwright/test";

const IDE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}/ide`;
const PROBE = "analysis-probe.st";
const LIBRARY = "analysis-pump.st";
// Lines counted from 1: `counter` is declared in line 3 and written, then read, in line 6; line 7 is
// empty.
const PROGRAM = [
  "PROGRAM AnalysisProbe",
  "VAR",
  "  counter : INT;",
  "  pump : AnalysisPump;",
  "END_VAR",
  "counter := counter + 1;",
  "",
  "END_PROGRAM",
].join("\n");
const PUMP = ["FUNCTION_BLOCK AnalysisPump", "VAR_INPUT", "  run : BOOL;", "END_VAR", "END_FUNCTION_BLOCK", ""].join("\n");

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

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) => apiJson(path, { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/**
 * Writes the library file, which no tab opens, then opens the probe file in the editor with the
 * program, which stays unsaved: the runtime's analysis reads the one from the project and the other
 * from the request.
 */
async function openProbe(page) {
  await start(page);
  await api(page, "/api/ide/fs/create", { path: LIBRARY, kind: "file", content: PUMP });
  await createFile(page, PROBE);
  await page.evaluate((text) => state.editorView.setValue(text), PROGRAM);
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

/** Runs the command palette's command `label`. */
async function runCommand(page, label) {
  await page.keyboard.press("Control+Shift+P");
  await expect(page.locator("#commandInput")).toBeFocused();
  await page.keyboard.type(label);
  await page.keyboard.press("Enter");
}

test("completion lists the program's variable with the type that the runtime's analysis gives it", async ({ page }) => {
  await openProbe(page);
  try {
    await placeCursor(page, 7, 1);
    await page.keyboard.type("counte");
    // The selected entry shows its detail: here the variable's type. Until 7 December 2026 (checklist
    // G505) a released runtime's IDE had no analysis and showed a list of its own words instead, the
    // typed `counte` first, each labelled `local symbol`.
    const selected = page.locator(".suggest-widget.visible .monaco-list-row.focused");
    await expect(selected).toContainText("counter", { timeout: 15_000 });
    await expect(selected).toContainText("INT");
    await page.screenshot({ path: test.info().outputPath("completion.png") });
  } finally {
    await deleteFiles(page);
  }
});

test("the hover of a variable shows its declared type from the runtime's analysis", async ({ page }) => {
  await openProbe(page);
  try {
    // The cursor on `counter` in line 6, then Monaco's Show Hover keys.
    await placeCursor(page, 6, 3);
    await page.keyboard.press("Control+K");
    await page.keyboard.press("Control+I");
    // Until 7 December 2026 (checklist G505) the hover of a released runtime's IDE repeated the word.
    await expect(page.locator(".monaco-editor .monaco-hover:visible")).toContainText("INT", { timeout: 15_000 });
    await page.screenshot({ path: test.info().outputPath("hover.png") });
  } finally {
    await deleteFiles(page);
  }
});

test("a name that nothing declares shows in Problems as the runtime's analysis reports it", async ({ page }) => {
  await openProbe(page);
  try {
    await page.evaluate((text) => state.editorView.setValue(text), PROGRAM.replace("counter + 1", "missing_value + 1"));
    // Until 7 December 2026 (checklist G505) a released runtime's IDE showed `No diagnostics.` here.
    await expect(page.locator("#problemsPanel")).toContainText("missing_value", { timeout: 15_000 });
    await page.screenshot({ path: test.info().outputPath("problems.png") });
  } finally {
    await deleteFiles(page);
  }
});

test("go to definition opens the file that declares the function block, though no tab holds it", async ({ page }) => {
  await openProbe(page);
  try {
    // The cursor on `AnalysisPump` in line 4.
    await placeCursor(page, 4, 12);
    await runCommand(page, "Go to definition");
    await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${LIBRARY}`, { timeout: 15_000 });
    await expect.poll(() => page.evaluate(() => state.editorView.getPosition().lineNumber)).toBe(1);
  } finally {
    await deleteFiles(page);
  }
});

test("the cursor on a variable highlights its uses, the write apart, and lists its references", async ({ page }) => {
  await openProbe(page);
  try {
    // The cursor on `counter` in line 6, which writes it at its start and reads it at column 12;
    // line 3 declares it. Specification 14, 6.3.2: highlights mark the writes as writes and the rest
    // as reads.
    await placeCursor(page, 6, 3);
    await expect(page.locator(".monaco-editor .ide-document-highlight-write")).toHaveCount(1, { timeout: 15_000 });
    await expect(page.locator(".monaco-editor .ide-document-highlight-read")).toHaveCount(2);
    const references = page.locator("#referencesPanel button");
    await expect(references).toHaveText([
      `${PROBE}:3:3`,
      `${PROBE}:6:1 [write]`,
      `${PROBE}:6:12`,
    ]);
    // The Output panel's References section opens to show them.
    await page.locator(".ide-section-header", { hasText: "References" }).click();
    await expect(references.first()).toBeVisible();
    await page.screenshot({ path: test.info().outputPath("highlights-and-references.png") });
  } finally {
    await deleteFiles(page);
  }
});

test("typing sends the runtime one analysis request at a time", async ({ page }) => {
  await openProbe(page);
  // Each analysis answer comes 500 ms late, so that requests sent as the keys come would overlap.
  // References, which the cursor's rest asks for, and definitions take the same queue.
  const analysis = /^\/api\/ide\/(diagnostics|hover|completion|document-highlight|definition|references)$/;
  let underWay = 0;
  let most = 0;
  let sent = 0;
  await page.route(
    (url) => analysis.test(url.pathname),
    async (route) => {
      underWay += 1;
      sent += 1;
      most = Math.max(most, underWay);
      const response = await route.fetch();
      await new Promise((resolve) => setTimeout(resolve, 500));
      underWay -= 1;
      await route.fulfill({ response });
    },
  );
  try {
    await placeCursor(page, 7, 1);
    await page.keyboard.type("missing_value := counter;", { delay: 30 });
    // The last text's diagnostics show.
    await expect(page.locator("#problemsPanel")).toContainText("missing_value", { timeout: 15_000 });
    console.log(`analysis requests: ${sent}, at most ${most} at once`);
    // Specification 11, 6.8.1e: one analysis request under way at a time, because the runtime admits
    // only four requests with a body at once, saves among them (6.9.7). Until 7 December 2026
    // (checklist G505) each letter sent a completion request at once, so that a format sent while
    // the user typed was refused as busy.
    expect(sent).toBeGreaterThan(1);
    expect(most).toBe(1);
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await deleteFiles(page);
  }
});

test("an analysis request that waits gives way to a newer one for the same file, whose answer serves both", async ({ page }) => {
  await openProbe(page);
  await expect(page.locator("#problemsPanel")).toContainText("AnalysisProbe", { timeout: 15_000 });
  // The first diagnostics request from now on is held until the text has changed twice more.
  let release;
  const held = new Promise((resolve) => {
    release = resolve;
  });
  const names = ["first_missing", "second_missing", "third_missing"];
  const sent = [];
  await page.route(
    (url) => url.pathname === "/api/ide/diagnostics",
    async (route) => {
      const content = route.request().postDataJSON().content;
      sent.push(names.find((name) => content.includes(name)));
      if (sent.length === 1) {
        await held;
      }
      await route.continue();
    },
  );
  try {
    for (const name of names) {
      await page.evaluate((text) => state.editorView.setValue(text), PROGRAM.replace("counter + 1", `${name} + 1`));
      // Longer than the 220 ms that the IDE waits after a change before it asks for diagnostics.
      await page.waitForTimeout(600);
    }
    release();
    await expect(page.locator("#problemsPanel")).toContainText("third_missing", { timeout: 15_000 });
    // Specification 11, 6.8.1e: the first request was under way; the second waited when the third
    // came, so it was not sent, and the third's answer served both.
    expect(sent).toEqual(["first_missing", "third_missing"]);
    await expect(page.locator("#problemsPanel")).not.toContainText("second_missing");
  } finally {
    release();
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await deleteFiles(page);
  }
});
