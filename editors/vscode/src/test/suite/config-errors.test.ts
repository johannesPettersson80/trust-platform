import * as assert from "assert";
import * as vscode from "vscode";

// Specification 25 §12.3 and specification 14 §6.6.12: while runtime.toml, io.toml, ads.toml or opcua_client.toml is
// open, Problems shows what the runtime refuses in it, in the runtime's own words, as an error from truST with the code
// of Compile's issue for the file, on the place that the refusal names; it follows the text as it is typed, and closing
// the file takes it away. The runtime's check and the place of the error are proven by Rust tests (trust-runtime's
// config::refusal and trust-lsp's config_documents::refusal); this suite proves that VS Code's language client shows
// what the server publishes, from the text as it is open. Catches an error that only Compile shows, one read from the
// saved file instead of the typed text, and one that outlives the open file and keeps the gates of Start and Debug
// shut (specification 25 §6.6). Specification 25 §12.6: a variable's name that the program does not declare is
// underlined with the code config.variable, and the underline follows a source as it is typed; its messages and
// severities are proven by trust-lsp's server_config_name_underline_tests, and this suite proves that VS Code shows it
// and takes it away when a typed source declares the variable.

/** The minimal `runtime.toml` of its reference page, which the runtime takes; line 5 sets the scan interval. */
const MINIMAL_RUNTIME = [
  "[bundle]",
  "version = 1",
  "",
  "[resource]",
  'name = "main"',
  "cycle_interval_ms = 100",
  "",
  "[runtime.control]",
  'mode = "production"',
  "",
  "[runtime.log]",
  'level = "info"',
  "",
  "[runtime.retain]",
  'mode = "none"',
  "save_interval_ms = 1000",
  "",
  "[runtime.watchdog]",
  "enabled = false",
  "timeout_ms = 5000",
  'action = "halt"',
  "",
  "[runtime.fault]",
  'policy = "halt"',
  "",
].join("\n");

/** What Problems shows of one diagnostic: its code, message, severity, source and range. */
interface Shown {
  code: string;
  message: string;
  severity: vscode.DiagnosticSeverity;
  source: string | undefined;
  range: [number, number, number, number];
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function shown(uri: vscode.Uri): Shown[] {
  return vscode.languages.getDiagnostics(uri).map((diagnostic) => ({
    code: String(typeof diagnostic.code === "object" ? diagnostic.code.value : diagnostic.code),
    message: diagnostic.message,
    severity: diagnostic.severity,
    source: diagnostic.source,
    range: [
      diagnostic.range.start.line,
      diagnostic.range.start.character,
      diagnostic.range.end.line,
      diagnostic.range.end.character,
    ],
  }));
}

/** What Problems shows for `uri` once `done` holds for it, or after 20 s. */
async function shownWhen(uri: vscode.Uri, done: (items: Shown[]) => boolean): Promise<Shown[]> {
  const deadline = Date.now() + 20000;
  for (;;) {
    const items = shown(uri);
    if (done(items) || Date.now() > deadline) {
      return items;
    }
    await delay(250);
  }
}

/**
 * Writes `text` to `uri` and opens it as the user opens a file, so that closing its editor closes it at once: VS Code
 * keeps a document that `openTextDocument` opened for up to 3 minutes after its editor closes, and its errors in
 * Problems with it.
 */
async function openAsUser(uri: vscode.Uri, text: string): Promise<vscode.TextEditor> {
  await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
  await vscode.commands.executeCommand("vscode.open", uri, { preview: false });
  const editor = vscode.window.activeTextEditor;
  assert.ok(editor?.document.uri.toString() === uri.toString(), `Expected ${uri.fsPath} in the active editor`);
  return editor;
}

async function closeTabs(uri: vscode.Uri): Promise<void> {
  const tabs = vscode.window.tabGroups.all
    .flatMap((group) => group.tabs)
    .filter((tab) => tab.input instanceof vscode.TabInputText && tab.input.uri.toString() === uri.toString());
  await vscode.window.tabGroups.close(tabs);
}

/** Replaces line `line` of the editor's document with `text`, as typing does, without saving it. */
async function typeLine(editor: vscode.TextEditor, line: number, text: string): Promise<void> {
  const applied = await editor.edit((edit) => edit.replace(editor.document.lineAt(line).range, text));
  assert.ok(applied, `Expected the edit of line ${line} to apply`);
}

suite("Configuration file errors (VS Code)", function () {
  this.timeout(60000);
  let folder: vscode.Uri;

  suiteSetup(async () => {
    const workspaceFolder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(workspaceFolder, "Expected a workspace folder for tests.");
    folder = vscode.Uri.joinPath(workspaceFolder.uri, "tmp", "config-errors");
    await vscode.workspace.fs.createDirectory(folder);
    const serverPath = process.env.ST_LSP_TEST_SERVER ?? "";
    assert.ok(serverPath.length > 0, "ST_LSP_TEST_SERVER is not set.");
    await vscode.workspace
      .getConfiguration("trust")
      .update("languageServer.executablePath", serverPath, vscode.ConfigurationTarget.Workspace);
    await vscode.extensions.getExtension("trust-platform.trust-lsp")?.activate();
  });

  suiteTeardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    try {
      await vscode.workspace.fs.delete(folder, { recursive: true, useTrash: false });
    } catch {
      // Ignore cleanup failures in test teardown.
    }
  });

  test("a typed runtime.toml shows the runtime's refusal on the setting, and the fix takes it away", async () => {
    const uri = vscode.Uri.joinPath(folder, "runtime.toml");
    const editor = await openAsUser(uri, MINIMAL_RUNTIME);
    try {
      await typeLine(editor, 5, "cycle_interval_ms = 0");
      const refused = await shownWhen(uri, (items) => items.length > 0);
      assert.deepStrictEqual(
        refused,
        [
          {
            code: "config.runtime",
            message: "resource.cycle_interval_ms must be >= 1",
            severity: vscode.DiagnosticSeverity.Error,
            source: "truST",
            range: [5, 0, 5, 17],
          },
        ],
        "Expected the runtime's refusal of the typed value on cycle_interval_ms"
      );

      await typeLine(editor, 5, "cycle_intervall_ms = 100");
      const misspelt = await shownWhen(uri, (items) => items.some((item) => item.message.startsWith("unknown field")));
      assert.strictEqual(misspelt.length, 1, `Expected one error: ${JSON.stringify(misspelt)}`);
      assert.ok(
        misspelt[0].message.startsWith("unknown field `cycle_intervall_ms`, expected one of"),
        `Expected TOML's message for the misspelt key: ${misspelt[0].message}`
      );
      assert.deepStrictEqual(misspelt[0].range, [5, 0, 5, 18], "Expected the error on the misspelt key");

      await typeLine(editor, 5, "cycle_interval_ms = 100");
      const fixed = await shownWhen(uri, (items) => items.length === 0);
      assert.deepStrictEqual(fixed, [], "Expected no error once the typed text is one that the runtime takes");
    } finally {
      await vscode.window.showTextDocument(editor.document, { preview: false });
      await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    }
  });

  test("a name that the program does not declare is underlined until a typed source declares it", async function () {
    this.timeout(90000);
    const sources = vscode.Uri.joinPath(folder, "underline", "src");
    const probe = vscode.Uri.joinPath(sources, "UnderlineProbe.st");
    const probeText = "PROGRAM UnderlineProbe\nVAR\n    UnderlineSpeed : REAL;\nEND_VAR\nEND_PROGRAM\n";
    await vscode.workspace.fs.writeFile(probe, Buffer.from(probeText));
    await vscode.workspace.fs.writeFile(
      vscode.Uri.joinPath(sources, "UnderlinePlant.st"),
      Buffer.from(
        [
          "CONFIGURATION UnderlinePlant",
          "RESOURCE UnderlineCpu ON PLC",
          "    TASK UnderlineFast (INTERVAL := T#10ms, PRIORITY := 1);",
          "    PROGRAM UnderlineMain WITH UnderlineFast : UnderlineProbe;",
          "END_RESOURCE",
          "END_CONFIGURATION",
          "",
        ].join("\n")
      )
    );
    const io = vscode.Uri.joinPath(folder, "underline", "io.toml");
    const name = "UnderlineMain.UnderlineLevel";
    const ioEditor = await openAsUser(io, `[io]\ndriver = "mqtt"\n\n[[io.params.mappings]]\ntag = "${name}"\n`);
    const underlined = (items: Shown[]) => items.filter((item) => item.code === "config.variable");
    let source: vscode.TextEditor | undefined;
    try {
      const expected: Shown = {
        code: "config.variable",
        message: "Program instance `UnderlineMain` has no variable `UnderlineLevel`.",
        severity: vscode.DiagnosticSeverity.Error,
        source: "truST",
        range: [4, 7, 4, 7 + name.length],
      };
      const shownFirst = await shownWhen(io, (items) =>
        underlined(items).some((item) => item.message === expected.message)
      );
      assert.deepStrictEqual(underlined(shownFirst), [expected], "Expected the tag's name underlined as an error");

      source = await openAsUser(probe, probeText);
      await typeLine(source, 2, "    UnderlineSpeed : REAL;\n    UnderlineLevel : REAL;");
      const declared = await shownWhen(io, (items) => underlined(items).length === 0);
      assert.deepStrictEqual(underlined(declared), [], "Expected no underline once the typed source declares it");
    } finally {
      for (const editor of [source, ioEditor]) {
        if (editor) {
          await vscode.window.showTextDocument(editor.document, { preview: false });
          await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
        }
      }
      await vscode.workspace.fs.delete(vscode.Uri.joinPath(folder, "underline"), { recursive: true, useTrash: false });
    }
  });

  test("an io.toml that the runtime refuses shows the error when it opens, and closing it takes it away", async () => {
    const uri = vscode.Uri.joinPath(folder, "io.toml");
    await openAsUser(uri, '[[io.drivers]]\nname = ""\n');
    let open: Shown[] = [];
    try {
      open = await shownWhen(uri, (items) => items.length > 0);
    } finally {
      await closeTabs(uri);
    }
    assert.deepStrictEqual(
      open,
      [
        {
          code: "config.io",
          message: "io.drivers[0].name must not be empty",
          severity: vscode.DiagnosticSeverity.Error,
          source: "truST",
          range: [1, 0, 1, 4],
        },
      ],
      "Expected the runtime's refusal of the driver's empty name on its name"
    );
    const closed = await shownWhen(uri, (items) => items.length === 0);
    assert.deepStrictEqual(closed, [], "Closing io.toml takes its error out of Problems");
  });
});
