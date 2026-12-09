import * as assert from "assert";
import * as fs from "fs/promises";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { openRenderedExamplesGallery } from "./examples-rendered-harness";
import { pollValue, requiredEnvironment } from "./plant-rendered-harness";

if (process.env.TRUST_PLANT_RENDERED_TEST === "1") {
  suite("Rendered retained lesson projects", function () {
    this.timeout(90_000);

    test("CPEX-012 selected lesson detail offers Open existing project", async () => {
      const extension = vscode.extensions.getExtension("trust-platform.trust-lsp");
      assert.ok(extension);
      await extension.activate();
      const destination = await fs.mkdtemp(path.join(os.tmpdir(), "trust-cpex012-rendered-"));
      const previousDestination = process.env.TRUST_UX_EXAMPLE_DESTINATION;
      const previousName = process.env.TRUST_UX_EXAMPLE_NAME;
      const previousOpen = process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
      process.env.TRUST_UX_EXAMPLE_DESTINATION = destination;
      process.env.TRUST_UX_EXAMPLE_NAME = "rendered-lesson-copy";
      process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER = "0";
      const window = vscode.window as {
        showQuickPick: (items: readonly string[] | Thenable<readonly string[]>) => Thenable<string | undefined>;
        showWarningMessage: (message: string, ...items: string[]) => Thenable<string | undefined>;
      };
      const originalQuickPick = window.showQuickPick;
      const originalWarning = window.showWarningMessage;
      const originalExecute = vscode.commands.executeCommand;
      const gallery = await openRenderedExamplesGallery();
      try {
        const inner = gallery.inner;
        const click = async (action: string, id?: string) => pollValue(
          action,
          () => inner(`var b=[...d.querySelectorAll('button')].find(x=>x.dataset.actionType===${JSON.stringify(action)}${id ? `&&x.dataset.actionId===${JSON.stringify(id)}` : ""});if(!b)return 'WAIT';b.click();return 'CLICKED';`),
          (value) => value === "CLICKED",
          10_000
        );
        await click("openControlCurriculum");
        await click("openControlLesson", "control-lesson-01");
        await pollValue("lesson create action", () => inner("return String(Boolean([...d.querySelectorAll('button')].find(x=>x.dataset.actionType==='useExample')));"), (value) => value === "true", 10_000);
        await click("useExample", "control-lesson-01");
        await pollValue("created lesson state", () => inner("return String((d.querySelector('.lesson-detail')?.textContent||'').includes('Opened'));"), (value) => value === "true", 10_000);
        assert.strictEqual(await inner("return String([...d.querySelectorAll('button')].some(x=>x.textContent==='Open existing project'));"), "true");

        // Specification 25 §11.6: a deleted copy stays offered, with its recovery. Open existing project asks the
        // language server again, which finds the folder missing, so the copy is neither opened nor made again, and the
        // lesson no longer counts as opened.
        const copy = path.join(destination, "rendered-lesson-copy");
        const record = path.join(requiredEnvironment("TRUST_PLANT_RENDERED_USER_DATA_DIR"), "User", "globalStorage",
          "trust-platform.trust-lsp", "lesson-copies.json");
        assert.ok((await fs.readFile(record, "utf8")).includes("rendered-lesson-copy"), "the copy is recorded in global storage");
        await fs.rm(copy, { recursive: true, force: true });
        const picks: string[][] = [];
        const warnings: string[] = [];
        const opened: string[] = [];
        window.showQuickPick = async (items) => {
          const paths = [...await items];
          picks.push(paths);
          return paths[0];
        };
        window.showWarningMessage = async (message: string) => { warnings.push(message); return "Cancel"; };
        vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
          if (command === "vscode.openFolder") {
            opened.push((args[0] as vscode.Uri).fsPath);
            return undefined;
          }
          return originalExecute(command, ...args);
        }) as typeof vscode.commands.executeCommand;
        await click("openRetainedProject", "control-lesson-01");
        await pollValue("the missing copy's recovery", async () => String(warnings.length), (value) => value !== "0", 10_000);
        assert.deepStrictEqual(picks, [[copy]]);
        assert.ok(warnings[0].startsWith(`Saved project ${copy} is missing.`), warnings[0]);
        assert.deepStrictEqual(opened, []);
        await pollValue("the lesson without its copy", () => inner("return String(!(d.querySelector('.lesson-detail')?.textContent||'').includes('Opened'));"), (value) => value === "true", 10_000);
        assert.strictEqual(await inner("return String([...d.querySelectorAll('button')].some(x=>x.textContent==='Open existing project'));"), "true");

        // Specification 25 §3.1: a record of copies that cannot be read is named when the gallery opens, which still
        // shows.
        await fs.writeFile(record, "{");
        warnings.length = 0;
        await vscode.commands.executeCommand("trust.examples.start");
        await pollValue("the record's problem", async () => String(warnings.length), (value) => value !== "0", 10_000);
        assert.ok(warnings[0].includes("is not valid"), warnings[0]);
      } finally {
        window.showQuickPick = originalQuickPick;
        window.showWarningMessage = originalWarning;
        vscode.commands.executeCommand = originalExecute;
        gallery.close();
        if (previousDestination === undefined) delete process.env.TRUST_UX_EXAMPLE_DESTINATION; else process.env.TRUST_UX_EXAMPLE_DESTINATION = previousDestination;
        if (previousName === undefined) delete process.env.TRUST_UX_EXAMPLE_NAME; else process.env.TRUST_UX_EXAMPLE_NAME = previousName;
        if (previousOpen === undefined) delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER; else process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER = previousOpen;
        await fs.rm(destination, { recursive: true, force: true });
      }
    });

    test("CPEX-012 a lesson copy that the window could not open counts and reopening needs the language server answer", async () => {
      // Specification 25 §3.1: the language server records a lesson's copy before the window opens it, so a copy that the
      // window could not open counts as soon as the gallery shows again; Open existing project offers the copies that the
      // language server answers, and nothing without its answer. Catches: a gallery that asks again only after a copy that
      // opened, and a pick of copies from an earlier answer.
      const extension = vscode.extensions.getExtension("trust-platform.trust-lsp");
      assert.ok(extension);
      await extension.activate();
      const destination = await fs.mkdtemp(path.join(os.tmpdir(), "trust-cpex012-unopened-"));
      const copy = path.join(destination, "rendered-unopened-copy");
      const previousDestination = process.env.TRUST_UX_EXAMPLE_DESTINATION;
      const previousName = process.env.TRUST_UX_EXAMPLE_NAME;
      const previousOpen = process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
      process.env.TRUST_UX_EXAMPLE_DESTINATION = destination;
      process.env.TRUST_UX_EXAMPLE_NAME = "rendered-unopened-copy";
      delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
      const window = vscode.window as {
        showQuickPick: (items: readonly string[] | Thenable<readonly string[]>) => Thenable<string | undefined>;
        showErrorMessage: (message: string, ...items: string[]) => Thenable<string | undefined>;
      };
      const originalQuickPick = window.showQuickPick;
      const originalError = window.showErrorMessage;
      const originalExecute = vscode.commands.executeCommand;
      const errors: string[] = [];
      const picks: string[][] = [];
      const opened: string[] = [];
      let catalogAnswers = true;
      // The window cannot open the copy, and the learner dismisses Retry opening.
      window.showErrorMessage = async (message: string) => { errors.push(message); return undefined; };
      window.showQuickPick = async (items) => { picks.push([...await items]); return undefined; };
      vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
        if (command === "vscode.openFolder") {
          opened.push((args[0] as vscode.Uri).fsPath);
          throw new Error("The window could not open the folder.");
        }
        if (command === "trust-lsp.examplesCatalog" && !catalogAnswers) {
          return { ok: false, error: "The language server stopped." };
        }
        return originalExecute(command, ...args);
      }) as typeof vscode.commands.executeCommand;
      const gallery = await openRenderedExamplesGallery();
      try {
        const inner = gallery.inner;
        const click = async (action: string, id?: string) => pollValue(
          action,
          () => inner(`var b=[...d.querySelectorAll('button')].find(x=>x.dataset.actionType===${JSON.stringify(action)}${id ? `&&x.dataset.actionId===${JSON.stringify(id)}` : ""});if(!b)return 'WAIT';b.click();return 'CLICKED';`),
          (value) => value === "CLICKED",
          10_000
        );
        const lessonOpened = () => inner("return String((d.querySelector('.lesson-detail')?.textContent||'').includes('Opened'));");
        const errorStarting = (prefix: string) => errors.find((message) => message.startsWith(prefix)) ?? "";
        await click("openControlCurriculum");
        await click("openControlCourse");
        await click("openControlLesson", "control-lesson-02");
        await pollValue("lesson 2's Copy to folder", () => inner("return String(Boolean([...d.querySelectorAll('button')].find(x=>x.dataset.actionType==='useExample')));"), (value) => value === "true", 10_000);
        assert.strictEqual(await lessonOpened(), "false", "precondition: lesson 2 is not started");

        await click("useExample", "control-lesson-02");
        const failedOpen = await pollValue("the failed folder switch", async () => errorStarting(`Project created at ${copy}, but VS Code could not open it.`), Boolean, 20_000);
        assert.ok(failedOpen);
        assert.deepStrictEqual(opened, [copy]);
        await pollValue("lesson 2 counted as opened", lessonOpened, (value) => value === "true", 10_000);
        assert.strictEqual(await inner("return String([...d.querySelectorAll('button')].some(x=>x.textContent==='Open existing project'));"), "true");

        catalogAnswers = false;
        await click("openRetainedProject", "control-lesson-02");
        const unanswered = await pollValue("the unanswered request", async () => errorStarting("Could not load the examples list:"), Boolean, 10_000);
        assert.ok(unanswered.includes("The language server stopped."), unanswered);
        // An earlier answer offered the copy at once; the request is given time to do so.
        await new Promise((resolve) => setTimeout(resolve, 1_000));
        assert.deepStrictEqual(picks, []);
        assert.deepStrictEqual(opened, [copy]);
      } finally {
        window.showQuickPick = originalQuickPick;
        window.showErrorMessage = originalError;
        vscode.commands.executeCommand = originalExecute;
        gallery.close();
        if (previousDestination === undefined) delete process.env.TRUST_UX_EXAMPLE_DESTINATION; else process.env.TRUST_UX_EXAMPLE_DESTINATION = previousDestination;
        if (previousName === undefined) delete process.env.TRUST_UX_EXAMPLE_NAME; else process.env.TRUST_UX_EXAMPLE_NAME = previousName;
        if (previousOpen === undefined) delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER; else process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER = previousOpen;
        await fs.rm(destination, { recursive: true, force: true });
      }
    });
  });
}
