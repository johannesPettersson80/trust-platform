// A new user's first lesson (specification 25 §3.1; owner, 8 December 2026: "we shall open a tutorial not create any
// project"). In a window without a project, the truST side panel's Start from example opens the gallery; Open learning
// path, the first module's Open module and lesson 1's Open lesson open the lesson in one click, with no folder or name
// asked. The window then turns to the lesson's own copy in the run's examples folder (TRUST_UX_EXAMPLE_HOME) and shows its
// README. Opening the folder reloads the window, and VS Code runs this journey again in it: the first run walks the
// gallery, the second checks what the reloaded window shows. Until 8 December 2026 every card's only action was Create
// project, which asked for a folder and a name first, and no journey walked this path (checklist G531).
import * as path from "path";
import * as vscode from "vscode";

import * as cdp from "../cdp";
import { assertNoFailedStep, click, describe, expect, open, openScreen, pressHome, Session, step, waitText } from "../session";

const LESSON = "control-lesson-01";
const SESSION = process.env.E2E_SESSION || "start-from-example";
const project = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
const lessonCopy = path.join(process.env.TRUST_UX_EXAMPLE_HOME ?? "", LESSON);

suite("Start from example: one click opens a lesson", () => {
  if (!project) {
    let s: Session;
    suiteSetup(async () => { s = await open(SESSION, { welcome: true }); });

    test("Start from example, Open learning path, Open module, Open lesson", async () => {
      let gallery = "";
      await step(s, "gallery", async () => {
        gallery = await openScreen(s, "Start from example", () => pressHome(s, "^Start from example$"));
        await waitText(s, gallery, "Learning paths");
        return { body: (await describe(s, gallery)).body.slice(0, 600) };
      });
      await step(s, "learning-path", async () => {
        await click(s, gallery, "^Open learning path$");
        await waitText(s, gallery, "Continue course");
        return { body: (await describe(s, gallery)).body.slice(0, 600) };
      });
      await step(s, "module", async () => {
        await click(s, gallery, "^Open module$");
        await waitText(s, gallery, "Open lesson");
        const asks = await cdp.evalWebview(s.wb, gallery,
          "return String([...d.querySelectorAll('button')].some(function (b) { return b.innerText.trim() === 'Create project'; }));");
        expect(asks === "false", "no lesson card asks to create a project");
        return { body: (await describe(s, gallery)).body.slice(0, 600) };
      });
      await step(s, "open-lesson", async () => {
        const clicked = await cdp.evalWebview(s.wb, gallery, [
          "var b = [...d.querySelectorAll('button')].find(function (x) {",
          `  return x.dataset.actionType === 'openExample' && x.dataset.actionId === '${LESSON}'; });`,
          "if (!b) return 'NO_BUTTON';",
          "var label = b.innerText.trim();",
          "b.click();",
          "return 'CLICKED:' + label;",
        ].join("\n"));
        expect(clicked === "CLICKED:Open lesson", `lesson 1's Open lesson: ${clicked}`);
        // No folder picker or name box comes up: the window turns to the lesson's copy.
        await cdp.sleep(1_500);
        const question = await cdp.quickInput(s.wb).catch(() => null);
        expect(!question, `Open lesson asks nothing: ${JSON.stringify(question)}`);
        return { clicked };
      });
      assertNoFailedStep(s);
      // Opening the lesson's folder reloads the window, which ends this run; VS Code runs the journey again in the
      // reloaded window. A window that is still here has not opened the lesson.
      await cdp.sleep(120_000);
      throw new Error(`the window did not turn to ${lessonCopy} within 2 minutes of Open lesson`);
    });
  } else {
    let s: Session;
    suiteSetup(async () => { s = await open(`${SESSION}-opened`); });

    test("the reloaded window holds the lesson's own copy and shows its README", async () => {
      await step(s, "lesson-copy", async () => {
        expect(project === lessonCopy, `the window opened ${project}, not the lesson's copy ${lessonCopy}`);
        return { project };
      });
      await step(s, "readme", async () => {
        const tabs = () => vscode.window.tabGroups.all.flatMap((group) => group.tabs.map((tab) => tab.label));
        const readme = await cdp.pollValue("the lesson's README", async () => tabs().find((label) => /README\.md/.test(label)) ?? "",
          Boolean, 60_000).catch(() => "");
        expect(readme, `the window shows the lesson's README; its tabs: ${tabs().join(", ")}`);
        return { readme, tabs: tabs() };
      });
      assertNoFailedStep(s);
    });
  }
});
