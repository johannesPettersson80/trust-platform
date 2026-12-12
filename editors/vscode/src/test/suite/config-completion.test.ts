import * as assert from "assert";
import * as vscode from "vscode";

// Specification 25 §12.4 and specification 14 §6.6.12: in runtime.toml and the other configuration files, VS Code's
// suggestions offer the sections, keys and values that the place takes, from the descriptions that the hover shows.
// Which items, in which order and with which text, is proven by trust-lsp's Rust tests (config_documents::completion);
// this suite proves that VS Code's language client asks the server for them in these files, also on the characters
// that ask for them, shows what it answers, and that a key's item, applied as accepting it applies it, leads to the
// setting's values. Catches suggestions that VS Code never asks for in a TOML file, a key's item that writes no `=`, and
// values that do not follow it.

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function label(item: vscode.CompletionItem): string {
  return typeof item.label === "string" ? item.label : item.label.label;
}

function rangeOf(item: vscode.CompletionItem): [number, number, number, number] {
  const range = item.range instanceof vscode.Range ? item.range : item.range?.replacing;
  assert.ok(range, `Expected a range on ${label(item)}`);
  return [range.start.line, range.start.character, range.end.line, range.end.character];
}

function documentation(item: vscode.CompletionItem): string {
  const shown = item.documentation;
  return shown instanceof vscode.MarkdownString ? shown.value : String(shown ?? "");
}

/**
 * The suggestions at `position` of `uri`, in the order of their sort texts, once `done` holds for them, or after 20 s:
 * the language server registers its completion for the configuration files when the session starts.
 */
async function suggestionsWhen(
  uri: vscode.Uri,
  position: vscode.Position,
  trigger: string | undefined,
  done: (items: vscode.CompletionItem[]) => boolean
): Promise<vscode.CompletionItem[]> {
  const deadline = Date.now() + 20000;
  for (;;) {
    const list = await vscode.commands.executeCommand<vscode.CompletionList>(
      "vscode.executeCompletionItemProvider",
      uri,
      position,
      trigger
    );
    const items = [...(list?.items ?? [])].sort((a, b) =>
      (a.sortText ?? label(a)).localeCompare(b.sortText ?? label(b))
    );
    if (done(items) || Date.now() > deadline) {
      return items;
    }
    await delay(250);
  }
}

/**
 * Writes `text` to `uri` and opens it as the user opens a file, so that closing its editor closes it at once, and the
 * runtime's error for the file with it (§12.3): VS Code keeps a document that `openTextDocument` opened for up to 3
 * minutes after its editor closes.
 */
async function openAsUser(uri: vscode.Uri, text: string): Promise<vscode.TextEditor> {
  await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
  await vscode.commands.executeCommand("vscode.open", uri, { preview: false });
  const deadline = Date.now() + 10000;
  let editor = vscode.window.activeTextEditor;
  while (editor?.document.getText() !== text && Date.now() < deadline) {
    await delay(100);
    editor = vscode.window.activeTextEditor;
  }
  assert.ok(editor?.document.uri.toString() === uri.toString(), `Expected ${uri.fsPath} in the active editor`);
  assert.strictEqual(editor.document.getText(), text, `Expected ${uri.fsPath} as the case wrote it`);
  return editor;
}

async function revertAndClose(editor: vscode.TextEditor): Promise<void> {
  await vscode.window.showTextDocument(editor.document, { preview: false });
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
}

suite("Configuration file completion (VS Code)", function () {
  this.timeout(60000);
  let folder: vscode.Uri;

  suiteSetup(async () => {
    const workspaceFolder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(workspaceFolder, "Expected a workspace folder for tests.");
    folder = vscode.Uri.joinPath(workspaceFolder.uri, "tmp", "config-completion");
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

  test("a key in [runtime.mesh] offers the mesh's settings, and a chosen setting offers its values", async () => {
    const keysFolder = vscode.Uri.joinPath(folder, "keys");
    await vscode.workspace.fs.createDirectory(keysFolder);
    const uri = vscode.Uri.joinPath(keysFolder, "runtime.toml");
    const editor = await openAsUser(uri, "[runtime.mesh]\nenabled = true\n\n");
    try {
      const keys = await suggestionsWhen(uri, new vscode.Position(2, 0), undefined, (items) =>
        items.some((item) => label(item) === "role")
      );
      assert.deepStrictEqual(keys.map(label), [
        "auth_token",
        "connect",
        "listen",
        "plugin_versions",
        "publish",
        "role",
        "subscribe",
        "tls",
        "zenohd_version",
      ]);
      const role = keys.find((item) => label(item) === "role");
      assert.ok(role, "Expected role among the mesh's settings");
      assert.strictEqual(role.detail, "text · optional");
      assert.strictEqual(role.kind, vscode.CompletionItemKind.Property);
      assert.strictEqual(role.command?.command, "editor.action.triggerSuggest");
      assert.ok(
        documentation(role).startsWith("**`runtime.mesh.role`** · text · optional"),
        `Expected role's hover beside it: ${documentation(role)}`
      );
      const subscribe = keys.find((item) => label(item) === "subscribe");
      assert.ok(
        subscribe?.insertText instanceof vscode.SnippetString && subscribe.insertText.value === "subscribe = { $0 }",
        "Expected the mesh's subscribe written as an inline table"
      );
      assert.deepStrictEqual(rangeOf(role), [2, 0, 2, 0]);

      // Accepting `role` applies its text at its range.
      const applied = await editor.edit((edit) => edit.replace(role.range as vscode.Range, role.insertText as string));
      assert.ok(applied, "Expected role's edit to apply");
      assert.strictEqual(editor.document.lineAt(2).text, "role = ");
      const values = await suggestionsWhen(uri, new vscode.Position(2, 7), undefined, (items) =>
        items.some((item) => label(item) === '"peer"')
      );
      assert.deepStrictEqual(values.map(label), ['"peer"', '"client"', '"router"']);
      assert.strictEqual(values[0].detail, "default");
      assert.strictEqual(values[0].preselect, true);
      assert.strictEqual(values[0].kind, vscode.CompletionItemKind.EnumMember);
      assert.strictEqual(documentation(values[1]), "Only connects to `connect`.");
    } finally {
      await revertAndClose(editor);
    }
  });

  test("a `[` typed at the start of a line offers the file's sections, besides the one that it has", async () => {
    const headingsFolder = vscode.Uri.joinPath(folder, "headings");
    await vscode.workspace.fs.createDirectory(headingsFolder);
    const uri = vscode.Uri.joinPath(headingsFolder, "runtime.toml");
    const editor = await openAsUser(uri, "[runtime.mesh]\nenabled = true\n\n[]");
    try {
      const sections = await suggestionsWhen(uri, new vscode.Position(3, 1), "[", (items) =>
        items.some((item) => label(item) === "[runtime.web]")
      );
      const labels = sections.map(label);
      assert.ok(labels.includes("[[resource.tasks]]"), `Expected the tasks' list among ${labels.join(", ")}`);
      assert.ok(!labels.includes("[runtime.mesh]"), `Expected no second [runtime.mesh] among ${labels.join(", ")}`);
      const web = sections.find((item) => label(item) === "[runtime.web]");
      assert.ok(web, "Expected [runtime.web] among the sections");
      assert.strictEqual(web.kind, vscode.CompletionItemKind.Module);
      assert.strictEqual(web.detail, "section · optional");
      assert.deepStrictEqual(rangeOf(web), [3, 0, 3, 2], "Expected the item to replace the typed brackets");
    } finally {
      await revertAndClose(editor);
    }
  });
});
