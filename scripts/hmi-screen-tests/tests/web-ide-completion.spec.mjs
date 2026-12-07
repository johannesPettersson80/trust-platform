// The Web IDE's completion list (specification 11, "Unified Web IDE editor save contract"), on a
// tank-level runtime of its own (serve-example.mjs, fixture web-ide). The test makes a file of its own
// at the project's top and deletes it.
import { expect, test } from "@playwright/test";

const IDE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}/ide`;
// The IDE opens the completion list 120 ms after a typed letter. The test waits well past that before
// it types in the command palette, so that a completion that took the keyboard would take those keys.
const PAST_THE_COMPLETION_DELAY_MS = 600;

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

/** The text that the editor shows. */
function editorText(page) {
  return page.evaluate(() => state.editorView.getValue());
}

test("the command palette opened just after a key in the editor keeps the keyboard, and its command runs", async ({ page }) => {
  const path = "completion-probe.st";
  await start(page);
  await createFile(page, path);
  try {
    await page.locator("#editorGrid .monaco-editor .view-lines").first().click();
    await page.keyboard.press("Control+A");
    await page.keyboard.type("PROGRAM CompletionProbe\nx := 1;\nEND_PROGRAM");
    // The user opens the palette at once after the editor's last key, as a fast typist does.
    await page.keyboard.press("Control+Shift+P");
    const input = page.locator("#commandInput");
    await expect(input).toBeFocused();
    await page.waitForTimeout(PAST_THE_COMPLETION_DELAY_MS);

    // Until 7 December 2026 (checklist G498) the completion that the editor's last key started took
    // the keyboard back into the editor here, and the keys below went into the editor.
    await expect(input).toBeFocused();
    await page.keyboard.type("Format document");
    await page.keyboard.press("Enter");

    // The command ran on the text typed in the editor, and none of the palette's keys reached it. The
    // formatter indents a POU's body by two spaces and ends the text with one newline (specification
    // 11, 6.8.1e).
    await expect(page.locator("#commandPalette")).toBeHidden();
    await expect.poll(() => editorText(page)).toBe("PROGRAM CompletionProbe\n  x := 1;\nEND_PROGRAM\n");
  } finally {
    await api(page, "/api/ide/fs/delete", { path });
  }
});
