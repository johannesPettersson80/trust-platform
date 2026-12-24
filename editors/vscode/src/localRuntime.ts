import * as vscode from "vscode";

import { getBinaryPath } from "./binary";
import type { ManagedLifecycleResult, ManagedRuntime } from "./localRuntimeModel";
import { projectRequest } from "./projectRequest";
import { during } from "./runtimeTransitions";
import { resolveProjectControlEndpoint } from "./projectControlEndpoint";
import { ensureToolchain } from "./toolchain";
import { setControlAuthToken } from "./runtimeAuth";

// Managed local runtimes: the runtime projects of fleet.toml on this computer, whose processes truST
// owns. The language server lists them with their states, starts, stops and restarts them, and reads
// their logs (`trust-lsp.runTargets`, actions `managed`, `managedLifecycle` and `managedLogs`,
// specification 25 §5.1 and §6.5). The extension passes the request on and shows the answer.

const RUN_TARGETS_COMMAND = "trust-lsp.runTargets";

const changeEmitter = new vscode.EventEmitter<void>();
export const onDidChangeManagedRuntimes = changeEmitter.event;

let logChannel: vscode.OutputChannel | undefined;
const importedRuntimeAuthTokens = new Map<string, string>();

export function registerLocalRuntime(context: vscode.ExtensionContext): void {
  context.subscriptions.push(changeEmitter);
  // Watch fleet.toml so a managed runtime added/removed OUTSIDE the extension — CLI
  // `fleet runtime add`, a hand-edit, or another tool — refreshes the Run-target dropdown and
  // the canvas's owned-runtime nodes, not only programmatic start/stop. Both surfaces already
  // listen on onDidChangeManagedRuntimes, so re-firing it is all that's needed.
  const fleetWatcher = vscode.workspace.createFileSystemWatcher("**/fleet.toml");
  fleetWatcher.onDidCreate(() => changeEmitter.fire());
  fleetWatcher.onDidChange(() => changeEmitter.fire());
  fleetWatcher.onDidDelete(() => changeEmitter.fire());
  context.subscriptions.push(fleetWatcher);
}

function binary(context: vscode.ExtensionContext): string {
  return getBinaryPath(context, "trust-runtime", "runtime.cli.path");
}

// The fleet root is the workspace folder that holds fleet.toml (where `fleet runtime add` registers).
async function fleetRoot(): Promise<string | undefined> {
  const found = await vscode.workspace.findFiles(
    "**/fleet.toml",
    "**/node_modules/**",
    1
  );
  return found.length > 0
    ? vscode.Uri.joinPath(found[0], "..").fsPath
    : undefined;
}

export async function listManagedRuntimes(
  context: vscode.ExtensionContext,
  project?: string
): Promise<ManagedRuntime[]> {
  const root = project ?? await fleetRoot();
  if (!root) {
    return [];
  }
  const answer = await projectRequest<{ runtimes: ManagedRuntime[] }>(RUN_TARGETS_COMMAND, {
    action: "managed",
    fleetRoot: root,
  });
  if (!answer.ok) {
    return [];
  }
  const managed = answer.runtimes.map(withoutNulls);
  await syncManagedRuntimeAuthTokens(binary(context), managed);
  return managed;
}

const STEPS = { start: "starting", stop: "stopping", restart: "restarting" } as const;

function lifecycle(
  context: vscode.ExtensionContext,
  action: "start" | "stop" | "restart",
  name: string,
  project?: string
): Promise<ManagedLifecycleResult> {
  return during(name, STEPS[action], () => runLifecycle(context, action, name, project));
}

async function runLifecycle(
  context: vscode.ExtensionContext,
  action: "start" | "stop" | "restart",
  name: string,
  project?: string
): Promise<ManagedLifecycleResult> {
  const root = project ?? await fleetRoot();
  if (!root) {
    return { ok: false, message: "No fleet runtime project found." };
  }
  const answer = await projectRequest<{ success: boolean } & Omit<ManagedLifecycleResult, "ok">>(RUN_TARGETS_COMMAND, {
    action: "managedLifecycle",
    lifecycle: action,
    name,
    fleetRoot: root,
    runtime: binary(context),
  });
  changeEmitter.fire();
  if (!answer.ok) {
    return { ok: false, message: answer.error };
  }
  const { success, ...outcome } = withoutNulls(answer);
  if (outcome.controlEndpoint && outcome.projectPath) {
    await importManagedRuntimeAuthToken(binary(context), outcome.projectPath);
  }
  return { ...outcome, ok: success };
}

export function startManagedRuntime(
  context: vscode.ExtensionContext,
  name: string,
  project?: string
): Promise<ManagedLifecycleResult> {
  return startWithToolchain(context, "start", name, project);
}

/** Stops the runtime and starts it again with its saved configuration. */
export function restartManagedRuntime(
  context: vscode.ExtensionContext,
  name: string,
  project?: string
): Promise<ManagedLifecycleResult> {
  return startWithToolchain(context, "restart", name, project);
}

// A fleet start builds a native program. A fresh profile has no toolchain until the first launch,
// whichever Start the user chooses.
async function startWithToolchain(
  context: vscode.ExtensionContext,
  action: "start" | "restart",
  name: string,
  project?: string
): Promise<ManagedLifecycleResult> {
  if (!(await ensureToolchain(context))) {
    return { ok: false, message: "Install the truST toolchain before starting this runtime." };
  }
  return lifecycle(context, action, name, project);
}

export function stopManagedRuntime(
  context: vscode.ExtensionContext,
  name: string,
  project?: string
): Promise<ManagedLifecycleResult> {
  return lifecycle(context, "stop", name, project);
}

export async function showManagedRuntimeLogs(
  context: vscode.ExtensionContext,
  name: string,
  project?: string
): Promise<void> {
  const root = project ?? await fleetRoot();
  if (!root) {
    void vscode.window.showWarningMessage("No managed runtime to show logs for.");
    return;
  }
  if (!logChannel) {
    logChannel = vscode.window.createOutputChannel("truST Runtime");
    // Best-effort: tracked via the channel's own lifetime; VS Code disposes output channels on exit.
  }
  logChannel.clear();
  logChannel.show(true);
  const answer = await projectRequest<{ text: string }>(RUN_TARGETS_COMMAND, {
    action: "managedLogs",
    name,
    fleetRoot: root,
    runtime: binary(context),
  });
  logChannel.append(answer.ok ? answer.text : `${answer.error}\n`);
}

// The token comes from `trust-runtime ctl --project <dir> endpoint --json` (spec 11 §6.8.0a), which
// reads the project's endpoint file and runtime.toml; the extension never parses them. The token is
// stored for the endpoint that the runtime reports, and imported again only when it changes.
async function importManagedRuntimeAuthToken(
  bin: string,
  projectPath: string
): Promise<void> {
  const resolved = await resolveProjectControlEndpoint(bin, projectPath);
  if (!resolved.ok) {
    return;
  }
  const endpoint = resolved.value.endpoint;
  const token = resolved.value.authToken;
  if (!token || importedRuntimeAuthTokens.get(endpoint) === token) {
    return;
  }
  await setControlAuthToken(endpoint, token);
  importedRuntimeAuthTokens.set(endpoint, token);
}

async function syncManagedRuntimeAuthTokens(
  bin: string,
  runtimes: ReadonlyArray<ManagedRuntime>
): Promise<void> {
  await Promise.all(
    runtimes.map(async (runtime) => {
      if (!runtime.controlEndpoint || !runtime.projectPath) {
        return;
      }
      await importManagedRuntimeAuthToken(bin, runtime.projectPath);
    })
  );
}

/** `value` without the members the language server sent as `null`, which the extension's types leave out. */
function withoutNulls<T extends object>(value: T): T {
  return Object.fromEntries(Object.entries(value).filter(([, member]) => member !== null)) as T;
}
