// The Web IDE's tasks run on the saved files (specification 11, "Unified Web IDE task contract"),
// on a tank-level runtime of their own (serve-example.mjs, fixture web-ide). Each test makes a file
// of its own and deletes it: the first at the project's top, which the build does not compile, the
// second in the project's sources, which it does.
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

/** Types `text` into the active editor, as a user does. */
async function type(page, text) {
  await page.locator("#editorGrid .monaco-editor .view-lines").first().click();
  await page.keyboard.type(text);
}

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** Deletes the project's file `path` through the IDE server. */
async function remove(page, path) {
  await api(page, "/api/ide/fs/delete", { path });
}

test("a task does not start while a tab holds changes that its save did not keep", async ({ page }) => {
  await start(page);
  await createFile(page, "task-probe.st");
  try {
    // Another session saves the file after this tab read it, so this tab's save is a conflict.
    const version = await page.evaluate(() => state.openTabs.get("task-probe.st").version);
    const other = "(* Saved by another session. *)\n";
    await api(page, "/api/ide/file", { path: "task-probe.st", expected_version: version, content: other });
    await type(page, "PROGRAM Probe\nEND_PROGRAM\n");
    // Each text that the status line shows from here on, in order: the runtime's status writes
    // there too, every few seconds, so the line's text at one moment proves nothing.
    await page.evaluate(() => {
      window.statusTexts = [];
      const show = setStatus;
      setStatus = (text) => {
        window.statusTexts.push(text);
        show(text);
      };
    });

    const answer = page.waitForResponse((response) => new URL(response.url()).pathname === "/api/ide/build", {
      timeout: 30_000,
    });
    await page.locator("#buildBtn").click();
    // Until 7 December 2026 (checklist G420b) the build started on the file the other session saved.
    expect((await answer).status()).toBe(409);
    const notice =
      "Build did not start: 1 open tab holds changes that are not saved: task-probe.st; the task runs on the saved files, so save or undo them first";
    const toast = page.locator("#ideToast");
    await expect(toast).toHaveText(notice);
    await expect(toast).toHaveClass(/visible/);
    // The status line said the same and never "Build failed" (the review of 7 December 2026), and
    // Retry offers the build again.
    const statusTexts = await page.evaluate(() => window.statusTexts);
    expect(statusTexts).toContain(notice);
    expect(statusTexts.filter((text) => /failed/i.test(text))).toEqual([]);
    await expect(page.locator("#retryActionBtn")).toBeEnabled();
    expect(await page.evaluate(() => state.lastFailedAction?.kind)).toBe("build");
    await page.screenshot({ path: test.info().outputPath("build-refused.png") });
    expect(await page.evaluate(() => state.activeTaskId ?? null)).toBeNull();
    // The tab keeps its edit, and the file the other session's text.
    expect(await page.evaluate(() => state.openTabs.get("task-probe.st").dirty)).toBe(true);
    expect((await api(page, "/api/ide/file?path=task-probe.st")).content).toBe(other);
  } finally {
    await remove(page, "task-probe.st");
  }
});

test("Build starts while the active tab shows an error: the build reports the error itself", async ({ page }) => {
  await start(page);
  // The runtime that the screen tests serve has no analysis package to give the browser (checklist
  // G480), so the test stands in for the analysis, which reports the undeclared name as an error.
  await page.evaluate(() => {
    fetchDiagnostics = async () => [
      {
        code: "E101",
        severity: "error",
        message: "undefined identifier 'Undeclared'",
        range: { start: { line: 1, character: 0 }, end: { line: 1, character: 10 } },
        span: { start: 15, end: 25 },
        related: [],
      },
    ];
  });
  // In the project's sources, so that the build compiles it.
  await createFile(page, "src/task-error.st");
  try {
    await type(page, "PROGRAM Broken\nUndeclared := 1;\nEND_PROGRAM\n");
    // The tab's own diagnostics hold an error, which until 7 December 2026 (checklist G420b) kept
    // the browser from sending the build at all ("Fix 1 error first").
    await page.waitForFunction(
      () => (state.diagnostics || []).some((diagnostic) => String(diagnostic.severity || "").toLowerCase().includes("error")),
      null,
      { timeout: 30_000 },
    );

    const answer = page.waitForResponse((response) => new URL(response.url()).pathname === "/api/ide/build", {
      timeout: 30_000,
    });
    await page.locator("#buildBtn").click();
    const response = await answer;
    expect(response.status()).toBe(200);
    const task = (await response.json()).result;
    expect(task.kind).toBe("build");
    await expect(page.locator("#ideToast")).not.toHaveText(/Fix \d+ errors? first/);
    // The build compiles the file and fails, naming the file, the error's line and column, its code and
    // its message (`trust-runtime build`, run in the project's folder; specification 11, the build's
    // error text): `Undeclared` starts line 2 of the typed text, at its first column.
    await expect
      .poll(async () => (await api(page, `/api/ide/task?id=${task.job_id}`)).status, { timeout: 150_000 })
      .toBe("completed");
    const ended = await api(page, `/api/ide/task?id=${task.job_id}`);
    expect(ended.success).toBe(false);
    expect(ended.output).toContain("src/task-error.st:2:1: error[E101]: undefined identifier 'Undeclared'");
    // The Tasks panel shows the end and the error, as the user reads them.
    await expect(page.locator("#taskStatus")).toContainText(`build #${task.job_id}: completed (failed)`);
    await expect(page.locator("#taskOutput")).toContainText(
      "src/task-error.st:2:1: error[E101]: undefined identifier 'Undeclared'",
    );
    // The Problems view names the same place, counted from 1 (the analysis's range starts at line 1,
    // character 0, counted from 0).
    await expect(page.locator("#problemsPanel")).toContainText("E101 at 2:1");
    // The task's one link names the place, and opens the file there: the cursor moves from the end of
    // the typed text to line 2, column 1.
    const link = page.locator("#taskLinksPanel button", { hasText: "src/task-error.st:2:1" });
    await expect(link).toHaveCount(1);
    await expect(page.locator("#cursorLabel")).not.toHaveText("Ln 2, Col 1");
    await link.click();
    await expect(page.locator("#cursorLabel")).toHaveText("Ln 2, Col 1");
    await page.screenshot({ path: test.info().outputPath("build-with-error.png") });
  } finally {
    await remove(page, "src/task-error.st");
  }
});
