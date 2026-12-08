import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import { compileGate } from "../../compileGate";
import { runtimeLifecycleService } from "../../runtimeLifecycle";

// Specification 25 §5.10 and specification 44 §4.6: the first Start on a computer without the toolchain installs it in the
// launch, before the Simulator's debug session exists, and the Start's 15 s wait for that session counts from the install's
// end. The runner gives this journey its own window on examples/empty-simulator and sets its switch (runTest.ts). The
// runtime is a stand-in for the toolchain's status and install only: it answers "not installed" until its install, which
// takes 18 s, has run; the launch's build takes the toolchain at TRUST_TOOLCHAIN, as in the other launches of these tests.
// Catches a wait that counts the install (G515: the first acceptance session's Start said "A stale runtime or debug session
// blocked startup." while the Simulator came up, and Live Values did not open).

const INSTALL_SECONDS = 18;

/** A stand-in trust-runtime that installs a toolchain in `INSTALL_SECONDS`, refuses every other command and logs how it was
 * called. */
function slowInstaller(folder: string): string {
  const script = path.join(folder, "trust-runtime");
  const log = path.join(folder, "calls.log");
  const marker = path.join(folder, "installed");
  const installed = '{"installed": true, "folder": "/toolchains/stand-in", "source": "installed", "trust": "stand-in"}';
  const missing = '{"installed": false, "folder": null, "source": null, "trust": null}';
  fs.writeFileSync(
    script,
    [
      "#!/bin/sh",
      `echo "$*" >> '${log}'`,
      'case "$1 $2" in',
      '  "toolchain status")',
      `    if [ -f '${marker}' ]; then echo '${installed}'; else echo '${missing}'; fi ;;`,
      '  "toolchain install")',
      `    echo '{"event": "download", "bytes": 0, "total": null}'`,
      `    sleep ${INSTALL_SECONDS}`,
      `    touch '${marker}'`,
      `    echo '{"event": "installed", "folder": "/toolchains/stand-in"}' ;;`,
      "  *)",
      '    echo "the stand-in answers only the toolchain status and install: $*" >&2',
      "    exit 2 ;;",
      "esac",
      "",
    ].join("\n"),
    { mode: 0o755 }
  );
  return script;
}

suite("Simulator first Start", () => {
  test("waits for the toolchain install that its launch runs before the session", async function () {
    if (process.env.TRUST_FIRST_START_SLOW_INSTALL !== "1" || process.platform === "win32") this.skip();
    this.timeout(180000);
    await vscode.extensions.getExtension("trust-platform.trust-lsp")?.activate();
    const configuration = vscode.workspace.getConfiguration("trust");
    const workspaceRuntime = configuration.inspect<string>("runtime.executablePath")?.workspaceValue;
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), "trust-first-start-"));
    try {
      await configuration.update("runtime.executablePath", slowInstaller(folder), vscode.ConfigurationTarget.Workspace);
      // Debug starts once the language server finds no project error (specification 25 §6.6).
      const deadline = Date.now() + 60000;
      while ((await compileGate()).reasons.debug && Date.now() < deadline) {
        await new Promise((resolve) => setTimeout(resolve, 250));
      }
      assert.strictEqual((await compileGate()).reasons.debug ?? null, null, "Debug must be allowed before Start");

      const pressed = Date.now();
      const started = await runtimeLifecycleService.startLocalSimulator();
      const seconds = (Date.now() - pressed) / 1000;
      assert.deepStrictEqual(
        { ok: started.ok, message: started.ok ? started.message : started.failure.message },
        { ok: true, message: "Simulator running." },
        `the first Start after ${seconds} s`
      );
      // The install ran once, in the launch, and the Start waited past the 15 s limit for it.
      const calls = fs.readFileSync(path.join(folder, "calls.log"), "utf8").trim().split("\n");
      assert.strictEqual(calls.filter((call) => call === "toolchain install --json").length, 1, calls.join(", "));
      assert.ok(seconds >= INSTALL_SECONDS, `the Start took ${seconds} s, less than the install's ${INSTALL_SECONDS} s`);
    } finally {
      await runtimeLifecycleService.stopRuntime();
      await configuration.update("runtime.executablePath", workspaceRuntime, vscode.ConfigurationTarget.Workspace);
      fs.rmSync(folder, { recursive: true, force: true });
    }
  });
});
