// A new user's first lesson (specification 25 §3.1; owner, 8 December 2026: "we shall open a tutorial not create any
// project"), in two sessions. In a window without a project, the truST side panel's Start from example opens the gallery;
// Open learning path, the first module's Open module and lesson 1's Open lesson open the lesson in one click, with no
// folder or name asked: its own copy appears whole in the run's examples folder (TRUST_UX_EXAMPLE_HOME) and the gallery
// counts the lesson as opened. Opening the copy's folder reloads the window, which would end the test run, so this session
// answers "do not open" (TRUST_UX_EXAMPLE_OPEN_FOLDER=0). The second session opens the copy in a window with the first
// one's profile, as the reload does: it lands on the lesson's README, counts the lesson as opened, and an Open lesson
// there keeps the window, whose folder the copy is, and lands on the README again. Until 8 December 2026 every card's only
// action was Create project, which asked for a folder and a name first, and no journey walked this path (checklist G531).
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";

import * as cdp from "../cdp";
import { assertNoFailedStep, click, describe, expect, open, openScreen, pressHome, Session, step, waitText } from "../session";

const LESSON = "control-lesson-01";
const SESSION = process.env.E2E_SESSION || "start-from-example";
const project = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
const lessonCopy = path.join(process.env.TRUST_UX_EXAMPLE_HOME ?? "", LESSON);

/** From the gallery's start page to the first module's lesson cards: Open learning path, then Open module. */
async function firstModule(s: Session, gallery: string): Promise<void> {
  await click(s, gallery, "^Open learning path$");
  await waitText(s, gallery, "Continue course");
  await click(s, gallery, "^Open module$");
  await waitText(s, gallery, "Open lesson");
}

/** Clicks lesson 1's Open lesson in the gallery; gives `CLICKED:<label>` or `NO_BUTTON`. */
function openLesson(s: Session, gallery: string): Promise<string> {
  return cdp.evalWebview(s.wb, gallery, [
    "var b = [...d.querySelectorAll('button')].find(function (x) {",
    `  return x.dataset.actionType === 'openExample' && x.dataset.actionId === '${LESSON}'; });`,
    "if (!b) return 'NO_BUTTON';",
    "var label = b.innerText.trim();",
    "b.click();",
    "return 'CLICKED:' + label;",
  ].join("\n"));
}

/** Waits until lesson 1's card in the gallery counts the lesson as opened; gives the card's text. */
async function countedAsOpened(s: Session, gallery: string): Promise<string> {
  const card = await cdp.pollValue("lesson 1 counted as opened",
    () => cdp.evalWebview(s.wb, gallery, `return (d.querySelector('.lesson-card[data-example-id=${LESSON}]') || {}).innerText || '';`),
    (text) => /Opened/.test(text || ""), 30_000);
  return card.replace(/\s+/g, " ").slice(0, 300);
}

/** The labels of the window's tabs. */
function tabs(): string[] {
  return vscode.window.tabGroups.all.flatMap((group) => group.tabs.map((tab) => tab.label));
}

/** Waits until a tab shows the lesson's README; gives its label. */
async function readmeShown(timeoutMs: number): Promise<string> {
  const readme = await cdp.pollValue("the lesson's README", async () => tabs().find((label) => /README\.md/.test(label)) ?? "",
    Boolean, timeoutMs).catch(() => "");
  expect(readme, `the window shows the lesson's README; its tabs: ${tabs().join(", ")}`);
  return readme;
}

suite("Start from example: one click opens a lesson", () => {
  if (!project) {
    let s: Session;
    suiteSetup(async () => { s = await open(SESSION, { welcome: true }); });

    test("Start from example, Open learning path, Open module, Open lesson", async () => {
      let gallery = "";
      await step(s, "gallery", async () => {
        // The side panel's button reads "▦ Start from example".
        gallery = await openScreen(s, "Start from example", () => pressHome(s, "Start from example$"));
        await waitText(s, gallery, "Learning paths");
        return { body: (await describe(s, gallery)).body.slice(0, 600) };
      });
      await step(s, "module", async () => {
        await firstModule(s, gallery);
        const asks = await cdp.evalWebview(s.wb, gallery,
          "return String([...d.querySelectorAll('button')].some(function (b) { return b.innerText.trim() === 'Create project'; }));");
        expect(asks === "false", "no lesson card asks to create a project");
        return { body: (await describe(s, gallery)).body.slice(0, 600) };
      });
      await step(s, "open-lesson", async () => {
        const clicked = await openLesson(s, gallery);
        expect(clicked === "CLICKED:Open lesson", `lesson 1's Open lesson: ${clicked}`);
        await cdp.pollValue("the lesson's copy", async () =>
          String(fs.existsSync(path.join(lessonCopy, "README.md")) && fs.existsSync(path.join(lessonCopy, "src", "Main.st"))),
        (value) => value === "true", 30_000);
        const card = await countedAsOpened(s, gallery);
        const question = await cdp.quickInput(s.wb).catch(() => null);
        expect(!question, `Open lesson asked: ${JSON.stringify(question)}`);
        const failure = (await cdp.notifications(s.wb).catch(() => [] as string[])).find((text) => /Could not/i.test(text));
        expect(!failure, `Open lesson failed: ${failure}`);
        return { clicked, copy: fs.readdirSync(lessonCopy).sort(), card };
      });
      assertNoFailedStep(s);
    });
  } else {
    let s: Session;
    suiteSetup(async () => { s = await open(SESSION); });

    test("the lesson's copy lands on its README, counts as opened and opens again in the same window", async () => {
      await step(s, "lesson-copy", async () => {
        expect(project === lessonCopy, `the window opened ${project}, not the lesson's copy ${lessonCopy}`);
        return { project };
      });
      await step(s, "readme", async () => ({ readme: await readmeShown(60_000), tabs: tabs() }));
      let gallery = "";
      await step(s, "progress", async () => {
        gallery = await openScreen(s, "Start from example", async () => {
          await vscode.commands.executeCommand("trust.examples.start");
        });
        await waitText(s, gallery, "Learning paths");
        await firstModule(s, gallery);
        return { card: await countedAsOpened(s, gallery) };
      });
      await step(s, "open-again", async () => {
        // The copy is this window's folder: Open lesson keeps the window and lands on the README at once.
        for (const tab of vscode.window.tabGroups.all.flatMap((group) => group.tabs)) {
          if (/README\.md/.test(tab.label)) await vscode.window.tabGroups.close(tab);
        }
        expect(!tabs().some((label) => /README\.md/.test(label)), `the README stays open: ${tabs().join(", ")}`);
        const clicked = await openLesson(s, gallery);
        expect(clicked === "CLICKED:Open lesson", `lesson 1's Open lesson: ${clicked}`);
        return { clicked, readme: await readmeShown(30_000), project: vscode.workspace.workspaceFolders?.[0]?.uri.fsPath };
      });
      assertNoFailedStep(s);
    });
  }
});
