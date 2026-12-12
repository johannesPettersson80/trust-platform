import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

// Specification 25 §12.1: the extension contributes the TOML language, and its grammar colours each part of a project
// file by the colour that the active theme gives the part's scope (checklist G587: VS Code has no TOML support of its
// own, so an example's runtime.toml was plain grey text).

/** A token as VS Code's `_workbench.captureSyntaxTokens` gives it: its text `c`, its scopes `t` from the outermost,
 * and for each of VS Code's built-in themes the rule and colour that the theme gives it, as `"<rule>: #RRGGBB"`. */
interface CapturedToken {
  c: string;
  t: string;
  r: Record<string, string | undefined>;
}

/** A text and the innermost scopes that its token has, the last one innermost. */
type Expected = [text: string, ...scopes: string[]];

// One of each part of TOML 1.1, the version that the runtime reads. Plain text separates the escapes, because VS Code
// gives adjacent text with the same scopes as one token.
const SAMPLE = [
  "# The PLC resource",
  "[resource]",
  'name = "Conveyor"',
  "cycle_interval_ms = 10",
  "",
  "[runtime.mesh] # the mesh",
  "enabled = false",
  "\"quoted key\" = 'literal'",
  'site.hall = "Hall 1"',
  'publish = ["Status.Running", "Status.Speed"]',
  "limits = { max = 1_000, ratio = 2.5e-3, mask = 0xFF, mode = 0o17, bits = 0b1010, low = -inf }",
  "started = 1979-05-27T07:32:00Z",
  "day = 2026-12-10",
  "at = 07:32",
  'escapes = "tab\\t, esc\\e, x\\x41, u\\u00E9, bad\\q"',
  'text = """',
  "two \\",
  "lines",
  '"""',
  "raw = '''C:\\no\\escape'''",
  "",
  "[[runtime.opcua_client.connections]]",
  'name = "plant-a"',
  "",
].join("\n");

// The scopes of specification 25 §12.1, in the order of the sample.
const EXPECTED: Expected[] = [
  ["#", "comment.line.number-sign.toml", "punctuation.definition.comment.toml"],
  [" The PLC resource", "comment.line.number-sign.toml"],
  ["[", "markup.heading.table.toml", "punctuation.definition.table.begin.toml"],
  ["resource", "markup.heading.table.toml", "entity.name.type.table.toml"],
  ["]", "markup.heading.table.toml", "punctuation.definition.table.end.toml"],
  ["name", "support.type.property-name.toml"],
  ["=", "keyword.operator.assignment.toml"],
  ['"', "string.quoted.double.basic.toml", "punctuation.definition.string.begin.toml"],
  ["Conveyor", "string.quoted.double.basic.toml"],
  ['"', "string.quoted.double.basic.toml", "punctuation.definition.string.end.toml"],
  ["cycle_interval_ms", "support.type.property-name.toml"],
  ["10", "constant.numeric.integer.decimal.toml"],
  ["runtime", "markup.heading.table.toml", "entity.name.type.table.toml"],
  [".", "markup.heading.table.toml", "punctuation.separator.dot.toml"],
  ["mesh", "markup.heading.table.toml", "entity.name.type.table.toml"],
  [" the mesh", "comment.line.number-sign.toml"],
  ["enabled", "support.type.property-name.toml"],
  ["false", "constant.language.boolean.toml"],
  ['"quoted key"', "support.type.property-name.toml"],
  ["literal", "string.quoted.single.literal.toml"],
  ["site", "support.type.property-name.toml"],
  [".", "punctuation.separator.dot.toml"],
  ["hall", "support.type.property-name.toml"],
  ["[", "meta.array.toml", "punctuation.definition.array.begin.toml"],
  ["Status.Running", "meta.array.toml", "string.quoted.double.basic.toml"],
  [",", "meta.array.toml", "punctuation.separator.array.toml"],
  ["]", "meta.array.toml", "punctuation.definition.array.end.toml"],
  ["{", "meta.inline-table.toml", "punctuation.definition.inline-table.begin.toml"],
  ["max", "meta.inline-table.toml", "support.type.property-name.toml"],
  ["1_000", "meta.inline-table.toml", "constant.numeric.integer.decimal.toml"],
  [",", "meta.inline-table.toml", "punctuation.separator.inline-table.toml"],
  ["2.5e-3", "constant.numeric.float.toml"],
  ["0xFF", "constant.numeric.integer.hex.toml"],
  ["0o17", "constant.numeric.integer.octal.toml"],
  ["0b1010", "constant.numeric.integer.binary.toml"],
  ["-inf", "constant.numeric.float.toml"],
  ["}", "meta.inline-table.toml", "punctuation.definition.inline-table.end.toml"],
  ["1979-05-27T07:32:00Z", "constant.numeric.datetime.toml"],
  ["2026-12-10", "constant.numeric.datetime.toml"],
  ["07:32", "constant.numeric.datetime.toml"],
  ["\\t", "string.quoted.double.basic.toml", "constant.character.escape.toml"],
  ["\\e", "string.quoted.double.basic.toml", "constant.character.escape.toml"],
  ["\\x41", "string.quoted.double.basic.toml", "constant.character.escape.toml"],
  ["\\u00E9", "string.quoted.double.basic.toml", "constant.character.escape.toml"],
  ["\\q", "string.quoted.double.basic.toml", "invalid.illegal.escape.toml"],
  ['"""', "string.quoted.triple.basic.block.toml", "punctuation.definition.string.begin.toml"],
  ["two ", "string.quoted.triple.basic.block.toml"],
  ["\\", "string.quoted.triple.basic.block.toml", "constant.character.escape.line-ending.toml"],
  ["lines", "string.quoted.triple.basic.block.toml"],
  ['"""', "string.quoted.triple.basic.block.toml", "punctuation.definition.string.end.toml"],
  ["'''", "string.quoted.triple.literal.block.toml", "punctuation.definition.string.begin.toml"],
  ["C:\\no\\escape", "string.quoted.triple.literal.block.toml"],
  ["[[", "markup.heading.array-table.toml", "punctuation.definition.array-table.begin.toml"],
  ["runtime", "markup.heading.array-table.toml", "entity.name.type.array-table.toml"],
  ["opcua_client", "markup.heading.array-table.toml", "entity.name.type.array-table.toml"],
  ["connections", "markup.heading.array-table.toml", "entity.name.type.array-table.toml"],
  ["]]", "markup.heading.array-table.toml", "punctuation.definition.array-table.end.toml"],
];

// The themes in which §12.1 gives the six parts six colours: VS Code's default dark, light and high-contrast themes,
// and Dark Modern, Light Modern, Dark+ and Light+.
const SIX_COLOUR_THEMES = ["2026-dark", "2026-light", "hc_black", "dark_modern", "light_modern", "dark_plus", "light_plus"];

async function withTomlFile<T>(text: string, use: (file: vscode.Uri) => Thenable<T>): Promise<T> {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "trust-toml-colours-"));
  const file = path.join(folder, "runtime.toml");
  fs.writeFileSync(file, text);
  try {
    return await use(vscode.Uri.file(file));
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
}

async function capture(text: string): Promise<CapturedToken[]> {
  return withTomlFile(text, (file) =>
    vscode.commands.executeCommand<CapturedToken[]>("_workbench.captureSyntaxTokens", file),
  );
}

/** The tokens of `expected`, each the next token after the previous one with the expected text. */
function find(tokens: CapturedToken[], expected: Expected[]): CapturedToken[] {
  const found: CapturedToken[] = [];
  let next = 0;
  for (const [text] of expected) {
    const at = tokens.findIndex((token, index) => index >= next && token.c === text);
    assert.notStrictEqual(
      at,
      -1,
      `no token ${JSON.stringify(text)} after token ${next}; the tokens: ${JSON.stringify(tokens.map((token) => token.c))}`,
    );
    found.push(tokens[at]);
    next = at + 1;
  }
  return found;
}

/** Types `text` into a new TOML editor holding `content`, its cursor at the end, and gives the editor's text. */
async function typed(content: string, text: string): Promise<string> {
  const document = await vscode.workspace.openTextDocument({ language: "toml", content });
  const editor = await vscode.window.showTextDocument(document);
  const end = document.lineAt(document.lineCount - 1).range.end;
  editor.selection = new vscode.Selection(end, end);
  await vscode.commands.executeCommand("type", { text });
  const result = document.getText();
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  return result;
}

suite("TOML colours (specification 25 §12.1)", function () {
  // The capture colours the sample once in each of VS Code's built-in themes.
  this.timeout(60000);

  test("a file whose name ends in .toml is in the TOML language", async () => {
    // Wrong behaviour caught: a project file opened as plain text, the grey file the owner saw. The file is opened as
    // the user opens it and closed at once, so that the error that the runtime finds in the sample (specification 25
    // §12.3) leaves Problems with it instead of shutting the gates of Start and Debug in later suites.
    const language = await withTomlFile(SAMPLE, async (file) => {
      await vscode.commands.executeCommand("vscode.open", file, { preview: false });
      const opened = vscode.window.activeTextEditor?.document;
      const tabs = vscode.window.tabGroups.all
        .flatMap((group) => group.tabs)
        .filter((tab) => tab.input instanceof vscode.TabInputText && tab.input.uri.toString() === file.toString());
      await vscode.window.tabGroups.close(tabs);
      const deadline = Date.now() + 20000;
      while (vscode.languages.getDiagnostics(file).length > 0 && Date.now() < deadline) {
        await new Promise((resolve) => setTimeout(resolve, 250));
      }
      assert.deepStrictEqual(vscode.languages.getDiagnostics(file), [], "Expected no diagnostics once the file closes");
      return opened?.uri.toString() === file.toString() ? opened.languageId : `not opened: ${opened?.uri.toString()}`;
    });
    assert.strictEqual(language, "toml");
  });

  test("each part of a project file has the scope that specification 25 §12.1 names", async () => {
    // Wrong behaviour caught: a part left uncoloured or coloured as another part, such as a heading's name as a key,
    // an integer split at its `_`, a date read as a subtraction, or an unknown escape shown as a valid one.
    const tokens = await capture(SAMPLE);
    const found = find(tokens, EXPECTED);
    EXPECTED.forEach(([text, ...scopes], index) => {
      const actual = found[index].t.split(" ");
      assert.deepStrictEqual(
        actual.slice(-scopes.length),
        scopes,
        `${JSON.stringify(text)} has the scopes ${found[index].t}`,
      );
      assert.strictEqual(actual[0], "source.toml", `${JSON.stringify(text)} is in ${actual[0]}`);
    });
  });

  test("a [ typed at the start of a line leaves the lines below it as they were", async () => {
    // Wrong behaviour caught: the `[` taken as an array's start, so that each line below it is coloured as the array's
    // values until a `]`, as soon as a user begins to type a heading.
    const [name, resource] = find(await capture(["[", 'name = "Conveyor"', "[resource]", ""].join("\n")), [
      ["name"],
      ["resource"],
    ]);
    assert.strictEqual(name.t, "source.toml meta.entry.toml support.type.property-name.toml");
    assert.strictEqual(resource.t, "source.toml markup.heading.table.toml entity.name.type.table.toml");
  });

  test("a heading's name, a key, a string, a number, a Boolean and a comment have six colours in the default themes", async () => {
    // Wrong behaviour caught: scopes that the themes colour alike, which would leave a file as hard to read as before.
    const parts: Expected[] = [
      [" The PLC resource"],
      ["resource"],
      ["name"],
      ["Conveyor"],
      ["10"],
      ["false"],
    ];
    const found = find(await capture(SAMPLE), parts);
    for (const theme of SIX_COLOUR_THEMES) {
      const colours = found.map((token, index) => {
        const explained = token.r[theme];
        assert.ok(explained, `VS Code gave ${JSON.stringify(parts[index][0])} no colour in the theme ${theme}`);
        const colour = /#[0-9A-F]{6}/i.exec(explained);
        assert.ok(colour, `the theme ${theme} gave ${JSON.stringify(parts[index][0])} ${explained}`);
        return colour[0].toUpperCase();
      });
      assert.strictEqual(
        new Set(colours).size,
        6,
        `the theme ${theme} gives the comment, heading, key, string, number and Boolean ${colours.join(", ")}`,
      );
    }
  });

  test("Toggle Line Comment comments a line out with #", async () => {
    // Wrong behaviour caught: the language configuration's comment missing, so Ctrl+/ does nothing or writes `//`.
    const document = await vscode.workspace.openTextDocument({ language: "toml", content: "enabled = true" });
    await vscode.window.showTextDocument(document);
    await vscode.commands.executeCommand("editor.action.commentLine");
    const text = document.getText();
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    assert.strictEqual(text, "# enabled = true");
  });

  test("a bracket and a quote close as they are typed, a quote in a comment does not", async () => {
    // Wrong behaviour caught: no auto-closing pairs, or a quote closed inside a comment, where it is only an apostrophe.
    // The comment's quote follows a space: VS Code never closes a quote typed right after a word's letter.
    assert.strictEqual(await typed("", "["), "[]");
    assert.strictEqual(await typed("name = ", '"'), 'name = ""');
    assert.strictEqual(await typed("# ", "'"), "# '");
  });
});
