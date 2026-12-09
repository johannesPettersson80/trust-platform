import * as assert from "assert";
import * as fs from "fs/promises";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { copyExample } from "../../examples/copy";
import { loadExampleCatalog, type LessonCopy } from "../../examples/load";
import { openRetainedControlLessonProject } from "../../examples/projectReopening";
import { readProjectLanding } from "../../projectLanding";

/** An extension context with the packaged gallery of `extensionRoot`, the global storage `storage` and `state` as
 * its globalState. */
function lessonContext(extensionRoot: string, storage: string, state: Map<string, unknown>): vscode.ExtensionContext {
  return {
    extensionUri: vscode.Uri.file(extensionRoot),
    globalStorageUri: vscode.Uri.file(storage),
    globalState: {
      get: <T>(key: string, fallback?: T) => (state.has(key) ? state.get(key) : fallback) as T,
      update: async (key: string, value: unknown) => { state.set(key, value); },
    },
  } as unknown as vscode.ExtensionContext;
}

suite("Created project folder recovery", () => {
  test("retained lesson picker opens the explicitly selected copy", async () => {
    const selected = "/projects/lesson-copy-two";
    const opened: string[] = [];
    const result = await openRetainedControlLessonProject(
      [{ folder: "/projects/lesson-copy-one", present: true }, { folder: selected, present: true }],
      async (paths) => {
        assert.deepStrictEqual(paths, ["/projects/lesson-copy-one", selected]);
        return selected;
      },
      async (projectPath) => { opened.push(projectPath); return true; }
    );
    assert.deepStrictEqual(result, { kind: "opened", projectPath: selected });
    assert.deepStrictEqual(opened, [selected]);
  });

  test("retained lesson picker offers recovery for a missing copy without recreating it", async () => {
    const result = await openRetainedControlLessonProject(
      [{ folder: "/projects/moved-copy", present: false }],
      async () => "/projects/moved-copy",
      async () => {
        throw new Error("missing projects must not be recreated");
      }
    );
    assert.deepStrictEqual(result, { kind: "missing", projectPath: "/projects/moved-copy" });
  });

  test("retained lesson picker rejects a path that was not persisted for the lesson, and a dismissed pick", async () => {
    const opened: string[] = [];
    const open = async (projectPath: string) => { opened.push(projectPath); return true; };
    const copies = [{ folder: "/projects/known", present: true }];
    assert.deepStrictEqual(
      await openRetainedControlLessonProject(copies, async () => "/projects/not-persisted", open),
      { kind: "cancelled" }
    );
    assert.deepStrictEqual(await openRetainedControlLessonProject(copies, async () => undefined, open), { kind: "cancelled" });
    assert.deepStrictEqual(opened, []);
  });

  test("retained project open failure uses existing-project recovery wording", async () => {
    const originalExecute = vscode.commands.executeCommand;
    const originalError = vscode.window.showErrorMessage;
    const messages: string[] = [];
    vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
      if (command === "vscode.openFolder") throw new Error("reopen rejected");
      return originalExecute(command, ...args);
    }) as typeof vscode.commands.executeCommand;
    vscode.window.showErrorMessage = (async (message: string) => { messages.push(message); return undefined; }) as typeof vscode.window.showErrorMessage;
    try {
      const result = await openRetainedControlLessonProject(
        [{ folder: "/projects/existing-copy", present: true }],
        async () => "/projects/existing-copy"
      );
      assert.deepStrictEqual(result, { kind: "cancelled" });
      assert.ok(messages.some((message) => message.includes("Could not open existing project at /projects/existing-copy")));
      assert.ok(messages.every((message) => !message.includes("Project created at")));
    } finally {
      vscode.commands.executeCommand = originalExecute;
      vscode.window.showErrorMessage = originalError;
    }
  });

  test("Copy to folder… has the language server record each copy of a lesson before the window opens it", async () => {
    // Specification 25 §3.1 and §11.6: once a lesson's copy is complete, the language server records it in the
    // extension's global storage, before the window opens the copy; a value written to globalState just before the
    // reload can be lost. Two copies of one lesson stay two records, and a copy whose folder switch fails is recorded
    // already. VS Code creates no global storage folder, so the first record makes it. Catches: a copy recorded after
    // the folder switch, or in globalState, and a record that keeps one copy of a lesson.
    const extensionRoot = path.resolve(__dirname, "..", "..", "..");
    const destination = vscode.Uri.file(await fs.mkdtemp(path.join(os.tmpdir(), "trust-cpex012-")));
    const storageRoot = await fs.mkdtemp(path.join(os.tmpdir(), "trust-cpex012-storage-"));
    const state = new Map<string, unknown>();
    const context = lessonContext(extensionRoot, path.join(storageRoot, "trust-platform.trust-lsp"), state);
    const previousDestination = process.env.TRUST_UX_EXAMPLE_DESTINATION;
    const previousName = process.env.TRUST_UX_EXAMPLE_NAME;
    const previousOpen = process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
    const previousExecute = vscode.commands.executeCommand;
    const previousError = vscode.window.showErrorMessage;
    let opens = 0;
    process.env.TRUST_UX_EXAMPLE_DESTINATION = destination.fsPath;
    process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER = "0";
    const lesson = {
      id: "control-lesson-01", title: "Control · Cold storage loop anatomy", description: "",
      path: "control/01-feedback-foundations-and-temperature-control/01-cold-storage-loop-anatomy", hardware: "none",
      tags: ["control"], lesson: { sequence: 1, level: "Foundation", equipment: "Simulator", principalTechnique: "Feedback", prerequisites: [] },
    };
    const copy = (name: string) => ({ folder: path.join(destination.fsPath, name), present: true });
    try {
      process.env.TRUST_UX_EXAMPLE_NAME = "lesson-copy-one";
      assert.strictEqual(await copyExample(context, lesson), true);
      process.env.TRUST_UX_EXAMPLE_NAME = "lesson-copy-two";
      assert.strictEqual(await copyExample(context, lesson), true);
      const catalog = await loadExampleCatalog(context);
      assert.deepStrictEqual(catalog.lessonCopies[lesson.id], [copy("lesson-copy-one"), copy("lesson-copy-two")]);
      assert.ok(catalog.createdLessonIds.includes(lesson.id), "a lesson with a copy counts as opened");
      assert.deepStrictEqual([...state.keys()], [], "nothing of a copy is kept in globalState");

      process.env.TRUST_UX_EXAMPLE_NAME = "lesson-copy-failed-open";
      delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
      let recordedAtTheSwitch: ReadonlyArray<LessonCopy> | undefined;
      vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
        if (command !== "vscode.openFolder") return previousExecute(command, ...args);
        opens++;
        recordedAtTheSwitch = (await loadExampleCatalog(context)).lessonCopies[lesson.id];
        throw new Error("folder switch rejected");
      }) as typeof vscode.commands.executeCommand;
      vscode.window.showErrorMessage = (async () => undefined) as typeof vscode.window.showErrorMessage;
      assert.strictEqual(await copyExample(context, lesson), false);
      assert.strictEqual(opens, 1);
      assert.deepStrictEqual(
        recordedAtTheSwitch,
        [copy("lesson-copy-one"), copy("lesson-copy-two"), copy("lesson-copy-failed-open")],
        "the copy is recorded before the window opens it"
      );
    } finally {
      vscode.commands.executeCommand = previousExecute;
      vscode.window.showErrorMessage = previousError;
      if (previousDestination === undefined) delete process.env.TRUST_UX_EXAMPLE_DESTINATION; else process.env.TRUST_UX_EXAMPLE_DESTINATION = previousDestination;
      if (previousName === undefined) delete process.env.TRUST_UX_EXAMPLE_NAME; else process.env.TRUST_UX_EXAMPLE_NAME = previousName;
      if (previousOpen === undefined) delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER; else process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER = previousOpen;
      await fs.rm(storageRoot, { recursive: true, force: true });
      await fs.rm(destination.fsPath, { recursive: true, force: true });
    }
  });

  test("a copy whose record cannot be written is reported, and the window still opens it", async () => {
    // Specification 25 §3.1: when the record cannot be written, the window says why in a dialog, which the learner closes
    // before the window opens the copy, and then opens it. The record in the global storage cannot be read, and the
    // language server never writes over it. Catches: a failed record that goes unreported, a notification that the
    // window's reload closes unread, and a copy that a failed record keeps from opening.
    const extensionRoot = path.resolve(__dirname, "..", "..", "..");
    const destination = await fs.mkdtemp(path.join(os.tmpdir(), "trust-g532-unwritten-"));
    const storage = path.join(destination, "globalStorage");
    await fs.mkdir(storage);
    await fs.writeFile(path.join(storage, "lesson-copies.json"), "{");
    const context = lessonContext(extensionRoot, storage, new Map());
    const previousDestination = process.env.TRUST_UX_EXAMPLE_DESTINATION;
    const previousName = process.env.TRUST_UX_EXAMPLE_NAME;
    const previousOpen = process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
    const previousExecute = vscode.commands.executeCommand;
    const window = vscode.window as { showWarningMessage: (message: string, ...rest: unknown[]) => Thenable<string | undefined> };
    const previousWarning = window.showWarningMessage;
    const warnings: { message: string; options: unknown }[] = [];
    const opened: string[] = [];
    let closeWarning = () => {};
    const warningClosed = new Promise<void>((resolve) => { closeWarning = resolve; });
    process.env.TRUST_UX_EXAMPLE_DESTINATION = destination;
    process.env.TRUST_UX_EXAMPLE_NAME = "lesson-copy";
    delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER;
    window.showWarningMessage = async (message: string, options?: unknown) => {
      warnings.push({ message, options });
      await warningClosed;
      return undefined;
    };
    vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
      if (command !== "vscode.openFolder") return previousExecute(command, ...args);
      opened.push((args[0] as vscode.Uri).fsPath);
      return undefined;
    }) as typeof vscode.commands.executeCommand;
    const copy = path.join(destination, "lesson-copy");
    try {
      let settled = false;
      const copying = copyExample(context, {
        id: "control-lesson-01", title: "Control · Cold storage loop anatomy", description: "",
        path: "control/01-feedback-foundations-and-temperature-control/01-cold-storage-loop-anatomy", hardware: "none",
        tags: ["control"], lesson: { sequence: 1, level: "Foundation", equipment: "Simulator", principalTechnique: "Feedback", prerequisites: [] },
      }).finally(() => { settled = true; });
      for (const start = Date.now(); warnings.length === 0 && !settled && Date.now() - start < 8_000;) {
        await new Promise((resolve) => setTimeout(resolve, 20));
      }
      assert.strictEqual(warnings.length, 1, JSON.stringify(warnings));
      assert.ok(
        warnings[0].message.startsWith(`The lesson is copied to ${copy}, but the gallery could not record the copy for your progress: `),
        warnings[0].message
      );
      assert.deepStrictEqual(warnings[0].options, { modal: true }, "a dialog, which the window's reload cannot close unread");
      // Without the dialog's answer, the window would open the copy at once; it is given time to.
      await new Promise((resolve) => setTimeout(resolve, 1_000));
      assert.strictEqual(settled, false, "the copy waits until the learner closes the dialog");
      assert.deepStrictEqual(opened, [], "nothing opens while the dialog is open");
      closeWarning();
      assert.strictEqual(await copying, true);
      assert.deepStrictEqual(opened, [copy]);
      assert.strictEqual(await fs.readFile(path.join(storage, "lesson-copies.json"), "utf8"), "{", "the record is not written over");
    } finally {
      vscode.commands.executeCommand = previousExecute;
      window.showWarningMessage = previousWarning;
      if (previousDestination === undefined) delete process.env.TRUST_UX_EXAMPLE_DESTINATION; else process.env.TRUST_UX_EXAMPLE_DESTINATION = previousDestination;
      if (previousName === undefined) delete process.env.TRUST_UX_EXAMPLE_NAME; else process.env.TRUST_UX_EXAMPLE_NAME = previousName;
      if (previousOpen === undefined) delete process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER; else process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER = previousOpen;
      await fs.rm(destination, { recursive: true, force: true });
    }
  });

  test("the gallery's progress still counts the lessons and copies that an earlier version kept in globalState", async () => {
    // Specification 25 §11.6: records and lesson ids that an earlier version kept in globalState are still read and
    // count as before. The extension passes both, as they are stored, with its global storage; the language server
    // reads them. Catches: progress of earlier versions lost with the move to the record.
    const extensionRoot = path.resolve(__dirname, "..", "..", "..");
    const kept = await fs.mkdtemp(path.join(os.tmpdir(), "trust-g532-kept-"));
    const storage = path.join(kept, "no-storage-yet");
    try {
      const before = await loadExampleCatalog(lessonContext(extensionRoot, storage, new Map()));
      for (const id of ["control-lesson-02", "control-lesson-03"]) {
        assert.ok(!before.createdLessonIds.includes(id), `precondition: the examples folder holds no copy of ${id}`);
      }
      const catalog = await loadExampleCatalog(lessonContext(extensionRoot, storage, new Map<string, unknown>([
        ["trust.examples.completedControlLessons", ["control-lesson-03"]],
        ["trust.examples.controlLessonProjects", [{ lessonId: "control-lesson-02", projectPath: kept }]],
      ])));
      assert.ok(catalog.createdLessonIds.includes("control-lesson-03"), "a lesson id kept in globalState counts");
      assert.ok(catalog.createdLessonIds.includes("control-lesson-02"), "a copy kept in globalState counts while it exists");
      assert.deepStrictEqual(catalog.lessonCopies, { "control-lesson-02": [{ folder: kept, present: true }] });
      assert.strictEqual(catalog.copiesProblem, undefined);
    } finally {
      await fs.rm(kept, { recursive: true, force: true });
    }
  });

  test("starter creation preserves its scaffold and does not report success when opening recovery is dismissed", async () => {
    const root = vscode.workspace.workspaceFolders?.[0]?.uri;
    assert.ok(root);
    const project = vscode.Uri.joinPath(root, "starter-opening-failure");
    const originalExecute = vscode.commands.executeCommand;
    const originalError = vscode.window.showErrorMessage;
    const originalInfo = vscode.window.showInformationMessage;
    let attempts = 0;
    const notices: string[] = [];
    const successes: string[] = [];
    try {
      vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
        if (command !== "vscode.openFolder") return originalExecute(command, ...args);
        attempts++;
        throw new Error("folder switch rejected");
      }) as typeof vscode.commands.executeCommand;
      vscode.window.showErrorMessage = (async (message: string) => { notices.push(message); return undefined; }) as typeof vscode.window.showErrorMessage;
      vscode.window.showInformationMessage = (async (message: string) => { successes.push(message); return undefined; }) as typeof vscode.window.showInformationMessage;
      assert.strictEqual(await vscode.commands.executeCommand("trust-lsp.newProject", { targetUri: project, openWorkspace: true }), false);
      assert.strictEqual(attempts, 1);
      assert.strictEqual(notices.length, 1);
      assert.ok(notices[0].includes(project.fsPath));
      assert.deepStrictEqual(successes, []);
      assert.match(Buffer.from(await vscode.workspace.fs.readFile(vscode.Uri.joinPath(project, "src", "Main.st"))).toString(), /PROGRAM Main/);
    } finally {
      vscode.commands.executeCommand = originalExecute;
      vscode.window.showErrorMessage = originalError;
      vscode.window.showInformationMessage = originalInfo;
      await vscode.workspace.fs.delete(project, { recursive: true, useTrash: false });
    }
  });
  test("a copied project survives failed folder opening and retries without copying again", async () => {
    const root = vscode.workspace.workspaceFolders?.[0]?.uri;
    assert.ok(root);
    const fixture = vscode.Uri.joinPath(root, "project-opening-fixture");
    const source = vscode.Uri.joinPath(fixture, "extension", "media", "examples", "starter");
    const destination = vscode.Uri.joinPath(fixture, "projects");
    await vscode.workspace.fs.createDirectory(source);
    await vscode.workspace.fs.createDirectory(destination);
    await vscode.workspace.fs.writeFile(vscode.Uri.joinPath(source, "marker.txt"), Buffer.from("original"));
    const originalDialog = vscode.window.showOpenDialog;
    const originalInput = vscode.window.showInputBox;
    const originalError = vscode.window.showErrorMessage;
    const originalExecute = vscode.commands.executeCommand;
    const state = new Map<string, unknown>();
    let opens = 0;
    const notices: string[] = [];
    const context = {
      extensionUri: vscode.Uri.joinPath(fixture, "extension"),
      globalStorageUri: vscode.Uri.joinPath(fixture, "global-storage"),
      globalState: {
        get: (key: string) => state.get(key),
        update: async (key: string, value: unknown) => { state.set(key, value); },
      },
    } as unknown as vscode.ExtensionContext;
    try {
      vscode.window.showOpenDialog = async () => [destination];
      vscode.window.showInputBox = async () => "chosen-project";
      vscode.commands.executeCommand = (async (command: string, ...args: unknown[]) => {
        // The copy asks the language server (`trust-lsp.copyExample`); only the folder switch is stubbed.
        if (command !== "vscode.openFolder") return originalExecute(command, ...args);
        assert.strictEqual((args[0] as vscode.Uri).fsPath, vscode.Uri.joinPath(destination, "chosen-project").fsPath);
        assert.strictEqual(args[1], false);
        if (++opens === 1) {
          await vscode.workspace.fs.writeFile(vscode.Uri.joinPath(destination, "chosen-project", "marker.txt"), Buffer.from("edited after copy"));
          throw new Error("folder switch rejected");
        }
      }) as typeof vscode.commands.executeCommand;
      vscode.window.showErrorMessage = (async (message: string, ...actions: unknown[]) => {
        notices.push(message);
        assert.ok(message.includes(vscode.Uri.joinPath(destination, "chosen-project").fsPath));
        assert.match(message, /created/i);
        assert.ok(actions.includes("Retry opening"));
        return "Retry opening";
      }) as typeof vscode.window.showErrorMessage;
      // The entry as the language server answers it: a starter names its program (specification 25 §3.2).
      assert.strictEqual(await copyExample(context, { id: "starter", title: "Starter", path: "starter", program: "src/Main.st", description: "Starter", tags: [], hardware: "none" }), true);
      assert.strictEqual(opens, 2);
      assert.strictEqual(notices.length, 1);
      assert.ok(readProjectLanding(context));
      assert.strictEqual(Buffer.from(await vscode.workspace.fs.readFile(vscode.Uri.joinPath(destination, "chosen-project", "marker.txt"))).toString(), "edited after copy");
    } finally {
      vscode.window.showOpenDialog = originalDialog;
      vscode.window.showInputBox = originalInput;
      vscode.window.showErrorMessage = originalError;
      vscode.commands.executeCommand = originalExecute;
      await vscode.workspace.fs.delete(fixture, { recursive: true, useTrash: false });
    }
  });
});
