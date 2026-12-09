// Serves the standalone IDE for the screen tests, as one of Playwright's web servers: `trust-runtime
// ide serve` over a workspace of two runtimes, copies of the tank-level example (examples/
// hmi_tank_level) named Filling and Capping, each in a folder of its own. The workspace's own folder
// holds no runtime, so the IDE's project is not a runtime's (specification 11, I/O configuration
// routes). TRUST_RUNTIME names the binary; by default the debug build of this checkout.
//   node serve-standalone-ide.mjs [web port]
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const runtime = process.env.TRUST_RUNTIME || path.join(repo, "target/debug/trust-runtime");
const [webPort] = process.argv.slice(2);
const WEB_PORT = Number(webPort || process.env.HMI_SCREEN_STANDALONE_IDE_PORT || 18489);

const workspace = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "trust-standalone-ide-")), "line-2");
for (const [folder, name] of [
  ["filling", "Filling"],
  ["capping", "Capping"],
]) {
  const project = path.join(workspace, folder);
  fs.cpSync(path.join(repo, "examples", "hmi_tank_level"), project, { recursive: true });
  const config = path.join(project, "runtime.toml");
  const text = fs.readFileSync(config, "utf8");
  // A copy whose name stays the example's would be refused: a workspace's runtimes have names of
  // their own.
  if (!text.includes('name = "Cpu"')) {
    console.error(`${config} has no name = "Cpu" to rename`);
    process.exit(1);
  }
  fs.writeFileSync(config, text.replace('name = "Cpu"', `name = "${name}"`));
}

const serving = spawn(runtime, ["ide", "serve", "--project", workspace, "--listen", `127.0.0.1:${WEB_PORT}`], {
  stdio: "inherit",
});
const stop = () => serving.kill();
process.on("SIGINT", stop);
process.on("SIGTERM", stop);
serving.on("exit", (code) => process.exit(code ?? 0));
