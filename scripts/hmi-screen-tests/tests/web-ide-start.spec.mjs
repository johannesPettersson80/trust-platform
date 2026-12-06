// The Web IDE's editor start and status bar (specification 11, "Unified Web IDE editor start and
// status bar contract"), on a tank-level runtime of their own (serve-example.mjs, fixture web-ide):
// its project was built, so it holds build/build.json, the first of its files in alphabetical
// order, and it lies in a path long enough that the status bar must cut it.
import { expect, test } from "@playwright/test";

const IDE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}/ide`;

/** Opens the IDE and waits until it has started: its session, its project's files and the editors
 * or the welcome panel it shows first. */
async function start(page) {
  await page.goto(IDE, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Opens a file from the project tree, one row after another: its folders, then the file. */
async function openFromTree(page, rows) {
  for (const row of rows) {
    await page.locator("#fileTree").getByText(row, { exact: true }).click();
  }
  await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${rows.join("/")}`);
}

/** Creates a file in the project's folder with the New File action; the IDE opens it. */
async function createFile(page, name) {
  await page.locator("#newFileBtn").click();
  await page.locator("#inputModalField").fill(name);
  await page.locator("#inputModalOk").click();
  await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${name}`);
}

/** Deletes the selected file with the Delete action, confirmed. */
async function deleteSelected(page, name) {
  await page.locator("#deletePathBtn").click();
  await expect(page.locator("#confirmModalMessage")).toHaveText(`Delete ${name}?`);
  await page.locator("#confirmModalOk").click();
  await expect(page.locator("#fileTree").getByText(name, { exact: true })).toHaveCount(0);
}

const tabs = (page) => page.locator("#tabBar .ide-tab");

/** Every file whose text the IDE asks the runtime for, in order: a file opened late, after a check
 * of the editor area has passed, still shows here. */
function requestedFiles(page) {
  const paths = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.pathname === "/api/ide/file") paths.push(url.searchParams.get("path"));
  });
  return paths;
}

test("the IDE opens no file by itself and shows the editors that were open again", async ({ page }) => {
  const requested = requestedFiles(page);
  await start(page);
  // Until 6 December 2026 (checklist G444) the IDE opened the project's first file, the build's
  // report of a project that had been built.
  expect(await page.evaluate(() => state.files[0])).toMatch(/^build\//);
  await expect(page.locator("#editorWelcome")).toBeVisible();
  await expect(page.locator("#editorGrid")).toBeHidden();
  await expect(tabs(page)).toHaveCount(0);

  await openFromTree(page, ["runtime.toml"]);
  await openFromTree(page, ["src", "Main.st"]);
  await expect(tabs(page)).toHaveText(["runtime.toml", "src/Main.st"]);

  // The next start in this browser shows them again, the active one in front.
  await start(page);
  await expect(tabs(page)).toHaveText(["runtime.toml", "src/Main.st"]);
  await expect(page.locator("#editorTitle")).toHaveText("Editor - src/Main.st");
  await expect(page.locator("#editorWelcome")).toBeHidden();
  await page.screenshot({ path: test.info().outputPath("editors-again.png") });
  expect(requested.filter((path) => path.startsWith("build/"))).toEqual([]);
});

test("deleting the active file shows the last other editor, or the welcome panel", async ({ page }) => {
  const requested = requestedFiles(page);
  await start(page);
  // The only open file: nothing is left to show, and no other file opens.
  await createFile(page, "notes-a.md");
  await deleteSelected(page, "notes-a.md");
  await expect(page.locator("#editorWelcome")).toBeVisible();
  await expect(page.locator("#editorGrid")).toBeHidden();
  await expect(tabs(page)).toHaveCount(0);

  // Beside another open file: that file's editor.
  await openFromTree(page, ["runtime.toml"]);
  await createFile(page, "notes-b.md");
  await deleteSelected(page, "notes-b.md");
  await expect(page.locator("#editorTitle")).toHaveText("Editor - runtime.toml");
  await expect(tabs(page)).toHaveText(["runtime.toml"]);

  // What the next start shows follows the delete.
  await start(page);
  await expect(tabs(page)).toHaveText(["runtime.toml"]);
  await expect(page.locator("#editorTitle")).toHaveText("Editor - runtime.toml");
  // Until 6 December 2026 a delete that left no file active opened the project's first file.
  expect(requested.filter((path) => path.startsWith("build/"))).toEqual([]);
});

/** The status bar's layout: its height, the number of lines each item's text takes, and how much of
 * the project's path shows. */
function statusBarLayout() {
  const lines = (element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const tops = [...range.getClientRects()].filter((rect) => rect.width > 0).map((rect) => Math.round(rect.top));
    return new Set(tops).size;
  };
  const items = ["connectionPillText", "statusMode", "runtimeState", "statusText", "syncBadge", "statusLatency", "draftInfo"];
  const [head, tail] = document.getElementById("statusProject").children;
  return {
    height: Math.round(document.querySelector(".ide-unified-statusbar").getBoundingClientRect().height),
    lines: Object.fromEntries(
      items
        .map((id) => document.getElementById(id))
        .filter((element) => element.getClientRects().length > 0 && element.textContent.trim() !== "")
        .map((element) => [element.id, lines(element)]),
    ),
    head: { text: head.textContent, shown: head.clientWidth, whole: head.scrollWidth },
    tail: { text: tail.textContent, shown: tail.clientWidth, whole: tail.scrollWidth },
  };
}

test("the status bar keeps one row and cuts the project's path in its middle", async ({ page }) => {
  await page.setViewportSize({ width: 2560, height: 900 });
  await start(page);
  await expect(page.locator("#connectionPill")).toHaveAttribute("data-state", "online", { timeout: 30_000 });
  await expect(page.locator("#runtimeState")).toHaveText("RUNNING");
  const project = await page.evaluate(() => state.activeProject);
  expect(project).toMatch(/\/commissioning\/line-2-filling-and-capping\/tank-level-station$/);
  await expect(page.locator("#statusProject")).toHaveAttribute("title", project);
  await expect(page.locator("#statusProject")).toHaveText(project);

  // Wide enough for the whole path, wherever the system keeps its temporary folders.
  let layout = await page.evaluate(statusBarLayout);
  expect(layout.head.whole).toBeLessThanOrEqual(layout.head.shown);
  expect(layout.tail.text).toBe("/tank-level-station");

  // At 1280 px the bar is too short for it: the path's start gives way, its folder stays whole.
  await page.setViewportSize({ width: 1280, height: 760 });
  layout = await page.evaluate(statusBarLayout);
  expect(layout.head.whole).toBeGreaterThan(layout.head.shown);
  expect(layout.head.shown).toBeGreaterThan(0);
  expect(layout.tail.whole).toBeLessThanOrEqual(layout.tail.shown);
  // Until 6 December 2026 (checklist G445) the pill took two lines and the runtime's state three.
  for (const [id, count] of Object.entries(layout.lines)) expect(count, id).toBe(1);
  expect(layout.height).toBeLessThan(40);
  await page.screenshot({ path: test.info().outputPath("status-bar-1280.png") });

  // At 800 px, in the stacked page whose status bar still holds one row.
  await page.setViewportSize({ width: 800, height: 760 });
  layout = await page.evaluate(statusBarLayout);
  for (const [id, count] of Object.entries(layout.lines)) expect(count, id).toBe(1);
  expect(layout.height).toBeLessThan(40);
  await page.locator(".ide-unified-statusbar").screenshot({ path: test.info().outputPath("status-bar-800.png") });
});
