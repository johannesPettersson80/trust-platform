// Transport only: Rust owns browser deadlines, diagnostics and subprocess cleanup.
const { execFileSync } = require("child_process");
const path = require("path");

const REPO = path.resolve(__dirname, "../../..");
let binary;

function runBrowser(stage, executable, args) {
  if (!binary) {
    const metadata = JSON.parse(execFileSync(
      "cargo", ["metadata", "--locked", "--no-deps", "--format-version", "1"],
      { cwd: REPO, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }
    ));
    binary = path.join(metadata.target_directory, "debug", process.platform === "win32" ? "xtask.exe" : "xtask");
  }
  return execFileSync(binary, ["browser-command", stage, executable, ...args], {
    cwd: REPO, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"],
    maxBuffer: 64 * 1024 * 1024,
  });
}

const fs = require("fs");
function findChrome() {
  const selected = process.env.CHROME || process.env.CHROMIUM;
  const cands = selected ? [selected] : [
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
  ];
  for (const c of cands) {
    try {
      const version = runBrowser("probe", c, ["--version"]).trim();
      console.error(`[canvas-geometry] browser=${c} version=${version}`);
      return c;
    } catch {
      /* try next */
    }
  }
  return null;
}
function resolveExecutable(selected) {
  if (path.basename(selected) !== selected) return path.resolve(selected);
  const suffixes = process.platform === "win32" ? ["", ".exe"] : [""];
  for (const dir of (process.env.PATH ?? "").split(path.delimiter)) {
    for (const suffix of suffixes) {
      const candidate = path.resolve(dir, selected + suffix);
      if (fs.existsSync(candidate)) return candidate;
    }
  }
  throw new Error("Cannot locate " + selected);
}
module.exports = {runBrowser, findChrome, resolveExecutable};
