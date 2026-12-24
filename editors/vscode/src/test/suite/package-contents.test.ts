import * as assert from "assert";
import * as fs from "fs";
import { builtinModules, createRequire } from "module";
import * as path from "path";
import * as ts from "typescript";

const ROOT = path.resolve(__dirname, "..", "..", "..");

/** Module references and the files passed to a page as webview URIs. */
function referencesOf(source: string): { modules: string[]; pages: string[] } {
  const modules: string[] = [];
  const pages: string[] = [];
  const file = ts.createSourceFile("extension.js", source, ts.ScriptTarget.Latest, false, ts.ScriptKind.JS);

  function visit(node: ts.Node, page = false): void {
    if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
      if (node.moduleSpecifier && ts.isStringLiteralLike(node.moduleSpecifier)) {
        modules.push(node.moduleSpecifier.text);
      }
    } else if (ts.isCallExpression(node)) {
      const call = node.expression;
      const [first, ...parts] = node.arguments;
      if (call.kind === ts.SyntaxKind.ImportKeyword || (ts.isIdentifier(call) && call.text === "require")) {
        if (first && ts.isStringLiteralLike(first)) modules.push(first.text);
      } else if (ts.isPropertyAccessExpression(call)) {
        const name = call.name.text;
        if (name === "asWebviewUri") page = true;
        if ((name === "joinPath" || name === "join") && first && parts.length && parts.every(ts.isStringLiteralLike)) {
          const names = parts.map((part) => part.text);
          if (ts.isIdentifier(first) && first.text === "media") names.unshift("media");
          if (page || (names[0] === "node_modules" && names.length > 1)) {
            pages.push(path.posix.join(...names));
          }
        }
      }
    }
    ts.forEachChild(node, (child) => visit(child, page));
  }
  visit(file);
  return { modules, pages };
}

/** Follow the compiled extension's local imports once, including lazy imports. */
function extensionReferences(main: string) {
  const sources = new Map<string, ReturnType<typeof referencesOf>>();
  const waiting = [main];
  for (let file = waiting.pop(); file !== undefined; file = waiting.pop()) {
    if (sources.has(file)) continue;
    const references = referencesOf(fs.readFileSync(file, "utf8"));
    sources.set(file, references);
    const folder = path.dirname(file);
    for (const name of references.modules) {
      const resolved = name.startsWith(".") ? require.resolve(path.join(folder, name)) : "";
      if (resolved.endsWith(".js")) waiting.push(resolved);
    }
  }
  return [...sources.values()];
}

suite("The extension's package", () => {
  // Specification 25 §3.4 counts the modules the extension loads. Catches single-quoted imports
  // missed by a text search, and comments or strings mistaken for imports.
  test("finds module references regardless of quotes", () => {
    const references = referencesOf(`
      require('react'); import('echarts'); import 'ws'; export * from "katex";
      // require("unused")
      const text = "require('also-unused')";
      webview.asWebviewUri(Uri.joinPath(root, 'node_modules', '@vscode', 'codicons', 'dist', 'codicon.css'));
    `);
    assert.deepStrictEqual(references.modules, ["react", "echarts", "ws", "katex"]);
    assert.deepStrictEqual(references.pages, ["node_modules/@vscode/codicons/dist/codicon.css"]);
  });

  // Specification 25 §3.4 requires the installed extension to carry exactly its runtime packages.
  // Catches an excluded runtime entry point even when package.json still names its package.
  test("depends on the node packages that the extension loads, and on no others", async function () {
    this.timeout(30_000);
    const rootManifest = path.join(ROOT, "package.json");
    const manifest = JSON.parse(fs.readFileSync(rootManifest, "utf8"));
    const own = new Set(["vscode", ...builtinModules]);
    const references = extensionReferences(path.join(ROOT, manifest.main));
    const pages = new Set(references.flatMap((source) => source.pages));
    const modules = references.flatMap((source) => source.modules)
      .filter((name) => !name.startsWith(".") && !name.startsWith("node:") && !own.has(name));
    const packageName = (name: string) => name.split("/", name.startsWith("@") ? 2 : 1).join("/");
    const imported = new Set(modules.map(packageName));
    const packages = new Set(imported);
    for (const file of pages) {
      if (file.startsWith("node_modules/")) packages.add(packageName(file.slice("node_modules/".length)));
    }
    assert.deepStrictEqual([...packages].sort(), Object.keys(manifest.dependencies).sort());

    const { listFiles } = await import("@vscode/vsce");
    const files = await listFiles({ cwd: ROOT });
    const packaged = new Set(files.map((file) => file.split(path.sep).join("/")));
    for (const file of pages) {
      assert.ok(packaged.has(file), `The VSIX omits ${file}, which a page reads`);
    }
    function included(file: string): void {
      const relative = path.relative(ROOT, file).split(path.sep).join("/");
      assert.ok(packaged.has(relative), `The VSIX omits the runtime file ${relative}`);
    }

    // A package can export a different file for a subpath such as vscode-languageclient/node.
    const extension = createRequire(rootManifest);
    for (const name of new Set(modules)) included(extension.resolve(name));

    const checked = new Set<string>();
    function checkDependencies(owner: string, dependencies: Record<string, string>): void {
      const local = createRequire(owner);
      for (const name of Object.keys(dependencies)) {
        // A page may use only assets, as with the codicon font, which has no JavaScript entry.
        if (owner !== rootManifest || imported.has(name)) included(local.resolve(name));
        // Packages with an exports map need not export their package.json.
        const file = local.resolve.paths(name)?.map((dir) => path.join(dir, name, "package.json")).find(fs.existsSync);
        assert.ok(file, `Cannot find ${name} from ${owner}`);
        if (checked.has(file)) continue;
        checked.add(file);
        included(file);
        const dependency = JSON.parse(fs.readFileSync(file, "utf8"));
        checkDependencies(file, dependency.dependencies ?? {});
      }
    }
    checkDependencies(rootManifest, manifest.dependencies);
  });
});
