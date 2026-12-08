import * as assert from "assert";
import * as fs from "fs/promises";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { openRenderedExamplesGallery } from "./examples-rendered-harness";
import { pollValue, requiredEnvironment } from "./plant-rendered-harness";

// One click opens a lesson or an example (specification 25 §3.1): no folder or name prompt. The first Open copies the
// entry into the examples folder and the window opens that copy, landing on the lesson's README or the example's
// program (§3.2); a later Open reopens the same copy with the learner's work, and lands at once when the copy is the
// window's folder already. A refused Open shows its reason and offers Copy to folder…. Until 8 December 2026 every
// card's only action was Create project, which asked for a folder and a name before showing anything (checklist G531).
if (process.env.TRUST_PLANT_RENDERED_TEST === "1") {
  suite("Rendered one-click example open", function () {
    this.timeout(90_000);

    test("CPEX-014 Open lesson and Open example open their own copy in one click", async () => {
      const extension = vscode.extensions.getExtension("trust-platform.trust-lsp");
      assert.ok(extension);
      await extension.activate();
      const examples = await fs.mkdtemp(path.join(os.tmpdir(), "trust-cpex014-examples-"));
      const previousHome = process.env.TRUST_UX_EXAMPLE_HOME;
      const previousOpen = process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
      const previousDestination = process.env.TRUST_UX_EXAMPLE_DESTINATION;
      process.env.TRUST_UX_EXAMPLE_HOME = examples;
      delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
      delete process.env.TRUST_UX_EXAMPLE_DESTINATION;
      const window = vscode.window as {
        showOpenDialog: typeof vscode.window.showOpenDialog;
        showInputBox: typeof vscode.window.showInputBox;
        showErrorMessage: (message: string, ...items: string[]) => Thenable<string | undefined>;
      };
      const workspace = vscode.workspace as { getWorkspaceFolder: typeof vscode.workspace.getWorkspaceFolder };
      const originalOpenDialog = window.showOpenDialog;
      const originalInputBox = window.showInputBox;
      const originalErrorMessage = window.showErrorMessage;
      const originalWorkspaceFolder = workspace.getWorkspaceFolder;
      const originalExecute = vscode.commands.executeCommand;
      const prompts: string[] = [];
      const opened: string[] = [];
      const errors: string[] = [];
      window.showOpenDialog = async () => { prompts.push("folder"); return undefined; };
      window.showInputBox = async () => { prompts.push("name"); return undefined; };
      // A refused Open: the learner takes the offered Copy to folder…, whose folder prompt then comes up.
      window.showErrorMessage = async (message: string) => {
        errors.push(message);
        return message.startsWith("Could not open ") ? "Copy to folder…" : undefined;
      };
      vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
        if (command === "vscode.openFolder") {
          opened.push((args[0] as vscode.Uri).fsPath);
          return undefined;
        }
        return originalExecute(command, ...args);
      }) as typeof vscode.commands.executeCommand;
      const landingFile = path.join(requiredEnvironment("TRUST_PLANT_RENDERED_USER_DATA_DIR"), "User", "globalStorage",
        "trust-platform.trust-lsp", "project-landing.json");
      const landing = async () => JSON.parse(await fs.readFile(landingFile, "utf8")) as
        { projectPath: string; kind: string; filePath: string; exampleId?: string };
      const screenshot = process.env.TRUST_CONTROL_STUDIO_RENDERED_SCREENSHOT;
      const gallery = await openRenderedExamplesGallery();
      try {
        const inner = gallery.inner;
        const click = async (action: string, id?: string) => pollValue(
          action,
          () => inner(`var b=[...d.querySelectorAll('button')].find(x=>x.dataset.actionType===${JSON.stringify(action)}${id ? `&&x.dataset.actionId===${JSON.stringify(id)}` : ""});if(!b)return 'WAIT';b.click();return 'CLICKED';`),
          (value) => value === "CLICKED",
          10_000
        );
        const lessonCard = (id: string) => inner(`return d.querySelector('.lesson-card[data-example-id=${id}]')?.textContent||'';`);

        // The course's first module lists its lessons, each with Open lesson as its primary action.
        await click("openControlCurriculum");
        await click("openControlCourse");
        await pollValue("lesson 1's card", () => lessonCard("control-lesson-01"), (text) => text.includes("Open lesson"), 10_000);
        assert.strictEqual(await inner("return [...d.querySelectorAll('.lesson-card button')].some(x=>x.textContent==='Create project')?'yes':'no';"), "no",
          "no lesson card asks to create a project");
        if (screenshot) await gallery.capture(screenshot.replace(/\.png$/, "-course.png"));

        await click("openExample", "control-lesson-01");
        const lesson = path.join(examples, "control-lesson-01");
        await pollValue("lesson 1 opened", async () => String(opened.length), (value) => value === "1", 20_000);
        assert.deepStrictEqual(opened, [lesson], "Open lesson opens the lesson's own copy in the examples folder");
        assert.deepStrictEqual(prompts, [], "Open lesson asks for no folder and no name");
        const lessonLanding = await landing();
        assert.deepStrictEqual(
          [lessonLanding.projectPath, lessonLanding.kind, lessonLanding.filePath, lessonLanding.exampleId],
          [lesson, "lesson", path.join(lesson, "README.md"), "control-lesson-01"],
          "the window lands on the lesson's README");
        await fs.access(path.join(lesson, "src", "Main.st"));
        await pollValue("lesson 1 counted as opened", () => lessonCard("control-lesson-01"), (text) => text.includes("Opened"), 10_000);
        if (screenshot) await gallery.capture(screenshot.replace(/\.png$/, "-opened.png"));

        // A later Open reopens the same copy as the learner left it.
        const readme = path.join(lesson, "README.md");
        await fs.appendFile(readme, "\nThe learner's note.\n");
        const learners = await fs.readFile(readme, "utf8");
        await click("openExample", "control-lesson-01");
        await pollValue("lesson 1 reopened", async () => String(opened.length), (value) => value === "2", 20_000);
        assert.strictEqual(opened[1], lesson);
        assert.strictEqual(await fs.readFile(readme, "utf8"), learners, "a later Open keeps the learner's work");

        // A copy that is the window's folder already: the window stays and lands on the README at once.
        const lessonFolder: vscode.WorkspaceFolder = { uri: vscode.Uri.file(lesson), name: "control-lesson-01", index: 0 };
        workspace.getWorkspaceFolder = (uri: vscode.Uri) =>
          uri.fsPath === lesson || uri.fsPath.startsWith(lesson + path.sep) ? lessonFolder : originalWorkspaceFolder(uri);
        await click("openExample", "control-lesson-01");
        const tabs = () => vscode.window.tabGroups.all.flatMap((group) => group.tabs.map((tab) => tab.label));
        await pollValue("the README landed", async () => tabs().join(" | "), (labels) => /README\.md/.test(labels), 20_000);
        assert.strictEqual(opened.length, 2, "a copy that is the window's folder does not open it again");
        await assert.rejects(fs.access(landingFile), "the landing was taken at once");
        workspace.getWorkspaceFolder = originalWorkspaceFolder;

        // A refused Open shows its reason and offers Copy to folder…: here a file stands in lesson 2's copy's place.
        await fs.writeFile(path.join(examples, "control-lesson-02"), "a note\n");
        await click("openExample", "control-lesson-02");
        await pollValue("the refusal", async () => String(errors.length), (value) => value === "1", 20_000);
        assert.match(errors[0], /^Could not open .+: .*control-lesson-02 is a file, so the example cannot be opened there; move the file to open it\.$/);
        await pollValue("Copy to folder… asks for a folder", async () => prompts.join(","), (value) => value === "folder", 20_000);
        assert.strictEqual(opened.length, 2, "a refused Open opens nothing");
        prompts.length = 0;

        // An example opens the same way, on its program: Back to the course, Back to the start page, Browse examples.
        const back = () => pollValue("Back", () => inner("var b=d.getElementById('back');if(!b||b.hidden)return 'WAIT';b.click();return 'CLICKED';"),
          (value) => value === "CLICKED", 10_000);
        await back();
        await pollValue("the course", () => inner("return String(Boolean(d.querySelector('.course-card')));"), (value) => value === "true", 10_000);
        await back();
        await click("browseExamples");
        await click("openExample", "empty-simulator");
        const starter = path.join(examples, "empty-simulator");
        await pollValue("the example opened", async () => String(opened.length), (value) => value === "3", 20_000);
        assert.strictEqual(opened[2], starter);
        const starterLanding = await landing();
        assert.deepStrictEqual([starterLanding.projectPath, starterLanding.kind, starterLanding.filePath],
          [starter, "starter", path.join(starter, "src", "Main.st")], "the window lands on the example's program");
        await fs.access(path.join(starter, "src", "Main.st"));
        assert.deepStrictEqual(prompts, [], "Open example asks for no folder and no name");
      } finally {
        gallery.close();
        vscode.commands.executeCommand = originalExecute;
        window.showOpenDialog = originalOpenDialog;
        window.showInputBox = originalInputBox;
        window.showErrorMessage = originalErrorMessage;
        workspace.getWorkspaceFolder = originalWorkspaceFolder;
        if (previousHome === undefined) delete process.env.TRUST_UX_EXAMPLE_HOME; else process.env.TRUST_UX_EXAMPLE_HOME = previousHome;
        if (previousOpen === undefined) delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER; else process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER = previousOpen;
        if (previousDestination !== undefined) process.env.TRUST_UX_EXAMPLE_DESTINATION = previousDestination;
        await fs.rm(examples, { recursive: true, force: true });
      }
    });
  });
}
