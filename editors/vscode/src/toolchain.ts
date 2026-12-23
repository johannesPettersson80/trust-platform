import { execFile, spawn } from "child_process";
import * as vscode from "vscode";

import { getBinaryPath } from "./binary";

// Specification 44 §4.6: the toolchain bundle that compiles programs. Rust owns where it lies,
// its download and its check (`trust-runtime toolchain status|install`); this module asks for the
// status before a debug launch, starts the install when none is installed, and shows its progress.
// The bundle that the package carries is installed as soon as a truST project is open.

export const INSTALL_TOOLCHAIN_COMMAND = "trust-lsp.toolchain.install";
export const INSTALL_TOOLCHAIN_FROM_FILE_COMMAND =
  "trust-lsp.toolchain.installFromFile";

/** `trust-runtime toolchain status --json`. */
export interface ToolchainStatus {
  readonly installed: boolean;
  readonly folder: string | null;
  readonly source: string | null;
  readonly trust: string | null;
}

/** One line of `trust-runtime toolchain install --json`. */
type InstallEvent =
  | { readonly event: "download"; readonly bytes: number; readonly total: number | null }
  | { readonly event: "unpack"; readonly bytes: number; readonly total: number }
  | { readonly event: "verify" }
  | { readonly event: "installed"; readonly folder: string }
  | { readonly event: "failed"; readonly error: string };

function runtimeBinary(context: vscode.ExtensionContext): string {
  return getBinaryPath(context, "trust-runtime", "runtime.cli.path");
}

export function registerToolchainCommands(context: vscode.ExtensionContext): void {
  context.subscriptions.push(
    vscode.commands.registerCommand(INSTALL_TOOLCHAIN_COMMAND, () =>
      installToolchain(context)
    ),
    vscode.commands.registerCommand(INSTALL_TOOLCHAIN_FROM_FILE_COMMAND, async () => {
      const picked = await vscode.window.showOpenDialog({
        canSelectMany: false,
        openLabel: "Install",
        filters: { "truST toolchain": ["gz"] },
      });
      return picked?.[0] ? installToolchain(context, picked[0].fsPath) : false;
    })
  );
}

/** The toolchain's status, or `undefined` when trust-runtime cannot answer. */
export function toolchainStatus(
  context: vscode.ExtensionContext
): Promise<ToolchainStatus | undefined> {
  return new Promise((resolve) => {
    execFile(
      runtimeBinary(context),
      ["toolchain", "status", "--json"],
      { timeout: 30000 },
      (error, stdout) => {
        if (error) {
          resolve(undefined);
          return;
        }
        try {
          resolve(JSON.parse(stdout) as ToolchainStatus);
        } catch {
          resolve(undefined);
        }
      }
    );
  });
}

/** The installations that are at work. */
let working = 0;
const workingEmitter = new vscode.EventEmitter<void>();
/** Fires when an installation of the toolchain begins or ends its work. */
export const onDidChangeToolchainInstall = workingEmitter.event;

/** Whether the toolchain is being installed now, which every Start waits for. */
export function installingToolchain(): boolean {
  return working > 0;
}

/** The installation of what the package carries, which began when the project opened. */
let preparing: Promise<void> = Promise.resolve();

/**
 * Installs the bundle that the package carries, so that the first Start finds the compiler there (specification 44
 * §4.6). Rust decides whether there is anything to do. Its progress stands in the status bar; a failure is left to the
 * next build, which tries again and says why.
 */
export function prepareToolchain(context: vscode.ExtensionContext): Promise<void> {
  let shown = false;
  let report: ((event: InstallEvent) => void) | undefined;
  const finished: Promise<string | undefined> = runInstall(context, ["--carried"], (event) => {
    if (event.event === "unpack" && !shown) {
      shown = true;
      void vscode.window.withProgress(
        { location: vscode.ProgressLocation.Window, title: "truST: preparing the compiler" },
        (progress) => {
          report = reporter(progress);
          return finished;
        }
      );
    }
    report?.(event);
  });
  preparing = finished.then(() => undefined);
  return preparing;
}

/** The `ensureToolchain` that runs now, if any. */
let ensuring: Promise<boolean> | undefined;

/**
 * The toolchain check, and its install, that runs now, if any: a Start's wait for the Simulator's
 * debug session does not count its time (specification 25 §5.10).
 */
export function runningToolchainCheck(): Promise<boolean> | undefined {
  return ensuring;
}

/**
 * Before a build that needs the toolchain: installs it when none is installed, as specification 44
 * §4.6 has the extension do on the first build. Resolves whether a toolchain is there; a launch
 * goes on either way, and without one its build fails with the reason (NX-16).
 */
export async function ensureToolchain(
  context: vscode.ExtensionContext
): Promise<boolean> {
  const run = checkAndInstall(context);
  ensuring = run;
  try {
    return await run;
  } finally {
    if (ensuring === run) {
      ensuring = undefined;
    }
  }
}

async function checkAndInstall(context: vscode.ExtensionContext): Promise<boolean> {
  // What the opened project has begun is not begun a second time.
  await preparing;
  const status = await toolchainStatus(context);
  if (!status) {
    return false;
  }
  if (status.installed) {
    return true;
  }
  return installToolchain(context);
}

/**
 * Installs the toolchain with `trust-runtime toolchain install --json`, downloaded or from the
 * bundle file `from`, its progress in a notification. A failure offers the install from a file.
 */
export function installToolchain(
  context: vscode.ExtensionContext,
  from?: string
): Thenable<boolean> {
  return vscode.window
    .withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: "Installing the truST toolchain",
        cancellable: true,
      },
      (progress, token) => runInstall(context, from ? ["--from", from] : [], reporter(progress), token)
    )
    .then((failure) => {
      if (failure === undefined) {
        vscode.window.showInformationMessage("The truST toolchain is installed.");
        return true;
      }
      // Nobody has to answer: VS Code hides an unanswered message after a few seconds, and the
      // Start that waits for this install must end with its reason instead of waiting for ever.
      void offerInstallFromFile(failure);
      return false;
    });
}

/** Runs `trust-runtime toolchain install --json` with `options` and passes its events on. Resolves with why it failed,
 * or with nothing. */
function runInstall(
  context: vscode.ExtensionContext,
  options: string[],
  told: (event: InstallEvent) => void,
  token?: vscode.CancellationToken
): Promise<string | undefined> {
  return new Promise((resolve) => {
    const child = spawn(runtimeBinary(context), ["toolchain", "install", "--json", ...options]);
    token?.onCancellationRequested(() => child.kill());
    let failure: string | undefined = "the install stopped";
    let atWork = false;
    let pending = "";
    child.stdout.on("data", (chunk: Buffer) => {
      pending += chunk.toString();
      const lines = pending.split("\n");
      pending = lines.pop() ?? "";
      for (const line of lines) {
        let event: InstallEvent;
        try {
          event = JSON.parse(line) as InstallEvent;
        } catch {
          continue;
        }
        if (event.event === "installed") {
          failure = undefined;
        } else if (event.event === "failed") {
          failure = event.error;
        } else if (!atWork) {
          atWork = true;
          working += 1;
          workingEmitter.fire();
        }
        told(event);
      }
    });
    const end = (why: string | undefined): void => {
      if (atWork) {
        atWork = false;
        working -= 1;
        workingEmitter.fire();
      }
      resolve(why);
    };
    child.on("error", (error) => end(error.message));
    child.on("close", (code) => end(code === 0 ? failure : (failure ?? `exit ${code}`)));
  });
}

/** Shows how far an installation is in `progress`. */
function reporter(
  progress: vscode.Progress<{ message?: string; increment?: number }>
): (event: InstallEvent) => void {
  let shown = 0;
  return (event) => {
    if (event.event === "verify") {
      progress.report({ message: "checking the files" });
    } else if (event.event === "unpack") {
      const percent = Math.floor((event.bytes * 100) / event.total);
      progress.report({ message: `${percent}%`, increment: Math.max(0, percent - shown) });
      shown = percent;
    } else if (event.event === "download") {
      const mb = Math.floor(event.bytes / 1048576);
      if (event.total) {
        const percent = Math.floor((event.bytes * 100) / event.total);
        progress.report({
          message: `${mb} of ${Math.floor(event.total / 1048576)} MB`,
          increment: percent - shown,
        });
        shown = percent;
      } else {
        progress.report({ message: `${mb} MB` });
      }
    }
  };
}

async function offerInstallFromFile(failure: string): Promise<void> {
  const choice = await vscode.window.showWarningMessage(
    `The truST toolchain was not installed: ${failure}`,
    "Install Toolchain from File"
  );
  if (choice) {
    await vscode.commands.executeCommand(INSTALL_TOOLCHAIN_FROM_FILE_COMMAND);
  }
}
