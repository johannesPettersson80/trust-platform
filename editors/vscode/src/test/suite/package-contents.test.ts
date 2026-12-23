import * as assert from "assert";
import * as fs from "fs";
import { builtinModules } from "module";
import * as path from "path";

const ROOT = path.resolve(__dirname, "..", "..", "..");

/** The modules that `source` asks for, as it names them. */
function modulesOf(source: string): string[] {
  return [...source.matchAll(/\b(?:require|import)\("([^"]+)"\)/g)].map((match) => match[1]);
}

/** What the pages of `source` take from node_modules, as a module would name it. */
function pageFilesOf(source: string): string[] {
  return [...source.matchAll(/"node_modules",\s*"([^"]+)"(?:,\s*"([^"]+)")?/g)].map(
    (match) => `${match[1]}/${match[2] ?? ""}`,
  );
}

/** The sources of the extension: its compiled main file and every file that one of them asks for. */
function extensionSources(main: string): string[] {
  const sources = new Map<string, string>();
  const waiting = [main];
  for (let file = waiting.pop(); file !== undefined; file = waiting.pop()) {
    if (sources.has(file)) continue;
    const source = fs.readFileSync(file, "utf8");
    sources.set(file, source);
    const folder = path.dirname(file);
    for (const name of modulesOf(source)) {
      const resolved = name.startsWith(".") ? require.resolve(path.join(folder, name)) : "";
      if (resolved.endsWith(".js")) waiting.push(resolved);
    }
  }
  return [...sources.values()];
}

suite("The extension's package", () => {
  // Specification 25 §3.4. vsce packages the `dependencies` alone, so one that is missing here breaks the
  // installed extension, although every test in the repository passes; and one that only a page's bundle holds
  // makes the package larger, as React, ECharts and Blockly did by 140 MB (checklist G933).
  test("depends on the node packages that the extension loads, and on no others", () => {
    const manifest = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
    const own = new Set(["vscode", ...builtinModules]);
    const packages = extensionSources(path.join(ROOT, manifest.main))
      .flatMap((source) => [...modulesOf(source), ...pageFilesOf(source)])
      .filter((name) => !name.startsWith(".") && !name.startsWith("node:") && !own.has(name))
      .map((name) => name.split("/", name.startsWith("@") ? 2 : 1).join("/"));
    assert.deepStrictEqual([...new Set(packages)].sort(), Object.keys(manifest.dependencies).sort());
  });
});
