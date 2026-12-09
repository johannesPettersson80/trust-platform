// A lesson copied to a folder of the learner's choice (specification 25 §3.1 and §11.6; checklist G532), in two sessions.
// In a window without a project, the first module's lesson 2, not started, is copied with View lesson and Copy to folder…
// into the run's examples folder under a name that is not the lesson's own copy's, so that only the language server's
// record of copies counts it: the copy appears whole, nothing asks a question or reports a failure, and the lesson shows
// Opened and offers Open existing project. Opening the copy's folder reloads the window, which would end the test run, so
// this session answers "do not open" and ends right after the copy, as the reload ends the window. The second session opens
// the copy in a window with the first one's profile, as the reload does: it lands on the lesson's README, the gallery counts
// the lesson as opened, and Open existing project offers exactly the copy's folder. Until G532 a copy's progress was a
// globalState value written as the window reloaded, which the next window of the profile could lose (checklist W49).
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";

import * as cdp from "../cdp";
import { assertNoFailedStep, click, describe, expect, open, openScreen, pressHome, Session, step, waitText } from "../session";

const LESSON = "control-lesson-02";
/** The copy's folder in the run's examples folder, which the runner's second session opens. */
const COPY_NAME = "my-on-off-lesson";
const SESSION = process.env.E2E_SESSION || "copy-lesson-to-folder";
const project = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
const examplesHome = process.env.TRUST_UX_EXAMPLE_HOME ?? "";
const lessonCopy = path.join(examplesHome, COPY_NAME);

/** From the gallery's start page to the first module's lesson cards: Open learning path, then Open module. */
async function firstModule(s: Session, gallery: string): Promise<void> {
  await click(s, gallery, "^Open learning path$");
  await waitText(s, gallery, "Continue course");
  await click(s, gallery, "^Open module$");
  await waitText(s, gallery, "View lesson");
}

/** Clicks lesson 2's button of `action` in the gallery; gives `CLICKED:<label>` or `NO_BUTTON`. */
function clickLessonAction(s: Session, gallery: string, action: string): Promise<string> {
  return cdp.evalWebview(s.wb, gallery, [
    "var b = [...d.querySelectorAll('button')].find(function (x) {",
    `  return x.dataset.actionType === '${action}' && x.dataset.actionId === '${LESSON}'; });`,
    "if (!b) return 'NO_BUTTON';",
    "var label = b.innerText.trim();",
    "b.click();",
    "return 'CLICKED:' + label;",
  ].join("\n"));
}

/** The Progress of the lesson that the gallery's detail shows; its details are folded, so it is read as text. */
function detailProgress(s: Session, gallery: string): Promise<string> {
  return cdp.evalWebview(s.wb, gallery, [
    "var term = [...d.querySelectorAll('.lesson-detail dt')].find(function (t) { return t.textContent.trim() === 'Progress'; });",
    "return term && term.nextElementSibling ? term.nextElementSibling.textContent.trim() : 'NO_PROGRESS';",
  ].join("\n"));
}

/** Waits until the lesson's detail shows `progress` and, when it is Opened, Open existing project; gives the progress. */
async function detailShows(s: Session, gallery: string, progress: "Opened" | "Not started"): Promise<string> {
  const shown = await cdp.pollValue(`lesson 2's progress ${progress}`, () => detailProgress(s, gallery),
    (value) => value === progress, 30_000).catch(async () => detailProgress(s, gallery));
  expect(shown === progress, `lesson 2's progress is ${progress}: ${shown}`);
  if (progress === "Opened") await waitText(s, gallery, "Open existing project");
  return shown;
}

/** Waits until lesson 2's card in the gallery counts the lesson as opened; gives the card's text. */
async function cardCountedAsOpened(s: Session, gallery: string): Promise<string> {
  const card = await cdp.pollValue("lesson 2 counted as opened",
    () => cdp.evalWebview(s.wb, gallery, `return (d.querySelector('.lesson-card[data-example-id=${LESSON}]') || {}).innerText || '';`),
    (text) => /Opened/.test(text || ""), 30_000);
  return card.replace(/\s+/g, " ").slice(0, 300);
}

/** The labels of the window's tabs. */
function tabs(): string[] {
  return vscode.window.tabGroups.all.flatMap((group) => group.tabs.map((tab) => tab.label));
}

suite("Copy to folder…: a copied lesson keeps its progress", () => {
  if (!project) {
    let s: Session;
    suiteSetup(async () => { s = await open(SESSION, { welcome: true }); });

    test("Start from example, lesson 2's View lesson, Copy to folder…", async () => {
      let gallery = "";
      await step(s, "gallery", async () => {
        // The side panel's button reads "▦ Start from example".
        gallery = await openScreen(s, "Start from example", () => pressHome(s, "Start from example$"));
        await waitText(s, gallery, "Learning paths");
        return { body: (await describe(s, gallery)).body.slice(0, 600) };
      });
      await step(s, "lesson", async () => {
        await firstModule(s, gallery);
        const clicked = await clickLessonAction(s, gallery, "openControlLesson");
        expect(clicked === "CLICKED:View lesson", `lesson 2's View lesson: ${clicked}`);
        await waitText(s, gallery, "Copy to folder");
        // Not started: neither the lesson's own copy nor a copy of the learner's counts it yet.
        return { progress: await detailShows(s, gallery, "Not started") };
      });
      await step(s, "copy", async () => {
        // The learner chooses the run's examples folder and a name of their own, as the folder and name prompts ask.
        process.env.TRUST_UX_EXAMPLE_DESTINATION = examplesHome;
        process.env.TRUST_UX_EXAMPLE_NAME = COPY_NAME;
        const clicked = await clickLessonAction(s, gallery, "useExample");
        expect(clicked === "CLICKED:Copy to folder…", `lesson 2's Copy to folder…: ${clicked}`);
        await cdp.pollValue("the lesson's copy", async () =>
          String(fs.existsSync(path.join(lessonCopy, "README.md")) && fs.existsSync(path.join(lessonCopy, "src", "Main.st"))),
        (value) => value === "true", 30_000);
        const progress = await detailShows(s, gallery, "Opened");
        const question = await cdp.quickInput(s.wb).catch(() => null);
        expect(!question, `Copy to folder… asked: ${JSON.stringify(question)}`);
        const failure = (await cdp.notifications(s.wb).catch(() => [] as string[])).find((text) => /Could not|could not/.test(text));
        expect(!failure, `Copy to folder… failed: ${failure}`);
        return { clicked, copy: fs.readdirSync(lessonCopy).sort(), progress };
      });
      assertNoFailedStep(s);
    });
  } else {
    let s: Session;
    suiteSetup(async () => { s = await open(SESSION); });

    test("the copy lands on its README, and the gallery counts the lesson as opened and offers the copy", async () => {
      await step(s, "lesson-copy", async () => {
        expect(project === lessonCopy, `the window opened ${project}, not the lesson's copy ${lessonCopy}`);
        return { project };
      });
      await step(s, "readme", async () => {
        const readme = await cdp.pollValue("the lesson's README", async () => tabs().find((label) => /README\.md/.test(label)) ?? "",
          Boolean, 60_000).catch(() => "");
        expect(readme, `the window shows the lesson's README; its tabs: ${tabs().join(", ")}`);
        return { readme, tabs: tabs() };
      });
      let gallery = "";
      await step(s, "progress", async () => {
        gallery = await openScreen(s, "Start from example", async () => {
          await vscode.commands.executeCommand("trust.examples.start");
        });
        await waitText(s, gallery, "Learning paths");
        await firstModule(s, gallery);
        return { card: await cardCountedAsOpened(s, gallery) };
      });
      await step(s, "open-existing-project", async () => {
        const viewed = await clickLessonAction(s, gallery, "openControlLesson");
        expect(viewed === "CLICKED:View lesson", `lesson 2's View lesson: ${viewed}`);
        const progress = await detailShows(s, gallery, "Opened");
        const clicked = await clickLessonAction(s, gallery, "openRetainedProject");
        expect(clicked === "CLICKED:Open existing project", `lesson 2's Open existing project: ${clicked}`);
        const picker = await cdp.pollValue("the copies to reopen", () => cdp.quickInput(s.wb),
          (value) => Boolean(value?.items.length), 30_000).catch(() => null);
        expect(JSON.stringify(picker?.items) === JSON.stringify([lessonCopy]),
          `Open existing project offers exactly the copy ${lessonCopy}: ${JSON.stringify(picker)}`);
        // Picking the copy would open this window's own folder again; the pick is left unanswered.
        await cdp.pressKey(s.wb, "Escape");
        return { progress, clicked, picker };
      });
      assertNoFailedStep(s);
    });
  }
});
