import { basename, isAbsolute, relative } from "path";
import * as vscode from "vscode";

import type { CompileGate } from "./compileGate";
import { listManagedRuntimes, onDidChangeManagedRuntimes } from "./localRuntime";
import { LatestRefreshCoordinator } from "./refreshCoordinator";
import { projectRequest } from "./projectRequest";
import { getControlAuthToken } from "./runtimeAuth";
import { runtimeLifecycleService, runtimeSessionControlAuthToken, type RuntimeStartFailure } from "./runtimeLifecycle";
import { onDidChangeRuntimeLabels } from "./runtimeLabels";
import { getSelectedRuntimeId, onDidChangeSelectedRuntime } from "./selectedRuntime";
import { resolveRunTargets, toModelSnapshot, type RunTargets, type SelectedController } from "./trustHomeModel";

// The controller bar of the selected target (specification 25 §6.1). The language server decides the bar: every
// control's label, whether it is available and why not, the question it asks and the request it sends, the status
// words, the location and the next step (`trust-lsp.runTargets`, `controller`). This module gathers what the extension
// knows of the target, asks for the bar, and keeps the newest answer for the sidebar and the status bar, which draw it.

const CONTROLLER = "trust-lsp.runTargets";
/** How often the bar of a target that runs or is connected is read again, as an online view of a PLC follows it. */
const FOLLOW_MS = 2000;

/** One control of the bar, as the language server answers it. */
export interface ControllerControl {
  readonly id: string;
  readonly label: string;
  readonly enabled: boolean;
  readonly reason?: string;
  readonly primary: boolean;
  readonly confirm?: string;
  readonly request?: { readonly kind: string; readonly params?: unknown };
  readonly items?: readonly ControllerControl[];
}

/** The bar's simulation speed row, as the language server answers it: the speed in words, the speed the chooser marks,
 * and why the speed cannot change now. */
export interface ControllerSpeed {
  readonly text?: string;
  readonly scale?: number;
  readonly reason?: string;
}

/** The bar, as the language server answers it. */
export interface ControllerBar {
  readonly location?: string;
  readonly state: string;
  readonly tone: "running" | "paused" | "faulted" | "neutral";
  /** The status line's dot: green while the window is connected to the runtime, else the state's colour (§6.1). */
  readonly dot: "running" | "paused" | "faulted" | "neutral";
  readonly session?: ControllerControl;
  readonly start: ControllerControl;
  readonly stop: ControllerControl;
  readonly restart: ControllerControl;
  readonly download: ControllerControl;
  readonly onlineChange: ControllerControl;
  readonly debug: ControllerControl;
  /** The simulation speed row; none hides it. */
  readonly speed?: ControllerSpeed;
  readonly next?: string;
  /** The control that the toolbar's run place shows: `start` (Start or Resume) or `stop`. */
  readonly run: "start" | "stop";
  /** The control that the toolbar's transfer place shows: `download` or `onlineChange`. */
  readonly transfer: "download" | "onlineChange";
  /** The status line's words, such as `Connected · Running`. */
  readonly line: string;
  /** The debugger's mark at the end of the status line. */
  readonly debugger?: { readonly kind: "attached" | "breakpoint"; readonly label: string };
}

/** What the language server reads the target from: what the extension knows of it. */
export interface ControllerTarget {
  readonly owner: "simulator" | "managed" | "session";
  readonly name: string;
  readonly endpoint?: string;
  readonly authToken?: string;
  readonly process?: string;
  readonly debugging: boolean;
  readonly savedChange: boolean;
  readonly project: string;
  readonly unsaved: number;
  readonly folder?: string;
  readonly gate: CompileGate["reasons"];
  readonly absent?: SelectedController["absent"];
  readonly failure?: string;
  readonly projectRuntime?: boolean;
  readonly pointedAt?: string;
}

/** Where a control was chosen when that was not the side panel: the project that Devices & Connections shows, and the
 * control endpoint of the runtime that the user pointed at there. */
export interface ControlOrigin {
  readonly project?: string;
  readonly endpoint?: string;
}

/** The selected target, the facts the bar was read from, and the bar or why there is none. */
export interface ControllerView {
  readonly targets: RunTargets;
  /** Selection at the time of this read, including a stored id that fell back to the Simulator. */
  readonly selectionId?: string;
  readonly target: ControllerTarget;
  readonly bar?: ControllerBar;
  /** What the bar was drawn from: a control acts only on the target it was drawn for. */
  readonly expected?: unknown;
  /** A capability notice belongs to the current connection and ends with it. */
  readonly notice?: RuntimeStartFailure;
  readonly error?: string;
}

const NO_GATE: CompileGate["reasons"] = { start: null, update: null, debug: null };

/** The project's name, as the sidebar's header and the transfer confirmations give it. */
export function displayProjectName(name: string): string {
  const trimmed = name.trim();
  if (!trimmed) {
    return "";
  }
  if (/^network[_-]+canvas[_-]+demo$/i.test(trimmed)) {
    return "Conveyor Demo";
  }
  if (!/[_-]/.test(trimmed)) {
    return trimmed;
  }
  return trimmed
    .split(/[_-]+/)
    .filter((part) => part.length > 0)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}

/** The debug session of the extension that is attached to the runtime at `endpoint`, if any. */
export function debugSessionAt(endpoint: string | undefined): vscode.DebugSession | undefined {
  return runtimeLifecycleService.getAttachedSession(endpoint);
}

/** What the bar takes from the project in `folder`: its name, how many of its files editors hold unsaved, and where a
 * control builds it. */
function projectFacts(folder: string | undefined): Pick<ControllerTarget, "project" | "unsaved" | "folder"> {
  if (!folder) {
    return { project: "", unsaved: 0 };
  }
  const workspace = vscode.workspace.getWorkspaceFolder(vscode.Uri.file(folder));
  const unsaved = vscode.workspace.textDocuments.filter(({ isDirty, uri }) => {
    const inside = relative(folder, uri.fsPath);
    return isDirty && !inside.startsWith("..") && !isAbsolute(inside);
  });
  return {
    project: displayProjectName(workspace?.uri.fsPath === folder ? workspace.name : basename(folder)),
    unsaved: unsaved.length,
    folder,
  };
}

/** The newest bar of the selected target, read on every change the extension sees and, while the target runs or is
 * connected, every two seconds. */
class ControllerModel {
  private context?: vscode.ExtensionContext;
  private latest?: ControllerView;
  private gate: CompileGate["reasons"] = NO_GATE;
  private savedChange = false;
  private follow?: NodeJS.Timeout;
  private readonly refreshes = new LatestRefreshCoordinator();
  private readonly changed = new vscode.EventEmitter<ControllerView>();
  readonly onDidChange = this.changed.event;

  register(context: vscode.ExtensionContext): void {
    this.context = context;
    const refresh = () => void this.refresh();
    context.subscriptions.push(
      this.changed,
      runtimeLifecycleService.onDidChange(refresh),
      onDidChangeSelectedRuntime(refresh),
      onDidChangeRuntimeLabels(refresh),
      onDidChangeManagedRuntimes(refresh),
      vscode.debug.onDidStartDebugSession(refresh),
      vscode.debug.onDidTerminateDebugSession(refresh),
      { dispose: () => this.stopFollowing() }
    );
    refresh();
  }

  /** The newest view, if one was read. */
  current(): ControllerView | undefined {
    return this.latest;
  }

  /** The newest view as a control needs it that was chosen at `origin`: what it builds and sends is the project shown
   * there, whichever editor is active. The Simulator runs the project that it was started with, and a managed runtime
   * the one of its own folder. */
  async viewAt({ project, endpoint }: ControlOrigin): Promise<ControllerView | undefined> {
    const view = this.latest;
    if (!view || view.error || view.target.owner === "simulator") return view;
    const target = {
      ...view.target,
      ...(project && !view.targets.selected.controller?.folder ? projectFacts(project) : {}),
      ...(endpoint ? { pointedAt: endpoint } : {}),
    };
    return this.read(view.targets, target, view.selectionId);
  }

  /** The compile gate's reasons, which the bar's rules take in (§6.6). */
  setGate(gate: CompileGate["reasons"]): void {
    if (JSON.stringify(gate) !== JSON.stringify(this.gate)) {
      this.gate = gate;
      void this.refresh();
    }
  }

  /** Whether a saved change waits for the Simulator's Online Change (§6.3). */
  setSavedChange(savedChange: boolean): void {
    if (savedChange !== this.savedChange) {
      this.savedChange = savedChange;
      void this.refresh();
    }
  }

  /** Reads the selection, the target's facts and its bar again; reads asked for while one runs come to one more. */
  refresh(): Promise<void> {
    this.refreshes.invalidate();
    return this.refreshes.request(async ({ isCurrent }) => {
      const context = this.context;
      if (!context) {
        return;
      }
      const selectionId = getSelectedRuntimeId();
      const snapshot = await runtimeLifecycleService.snapshot();
      const targets = await resolveRunTargets({
        snapshot: toModelSnapshot(snapshot),
        managed: await listManagedRuntimes(context),
        selectedId: selectionId,
      });
      if (!isCurrent()) return;
      const target = await this.target(targets);
      if (!isCurrent()) return;
      const view = targets.error
        ? this.failed({ targets, target, selectionId }, snapshot.simulatorSessionId, targets.error)
        : await this.read(targets, target, selectionId);
      if (isCurrent()) this.show(view);
    });
  }

  /** Reads the bar of the target that the newest view shows again: what the extension knows of it changes only by the
   * events that `refresh` follows, the target's state by itself. */
  private followUp(): Promise<void> {
    // A tick never queues behind a read. Otherwise consecutive slow reads can keep the
    // coordinator draining forever, or overwrite the session-ended update.
    const latest = this.latest;
    if (this.refreshes.busy || !latest) return Promise.resolve();
    if (latest.error) return this.refresh();
    return this.refreshes.request(async ({ isCurrent }) => {
      const view = await this.read(latest.targets, latest.target, latest.selectionId);
      if (isCurrent()) this.show(view);
    });
  }

  private show(view: ControllerView): void {
    // A follow-up read that finds the same target in the same state redraws nothing.
    const changed = JSON.stringify(view) !== JSON.stringify(this.latest);
    this.latest = view;
    this.followWhileLive(view);
    if (changed) {
      this.changed.fire(view);
    }
  }

  private async read(targets: RunTargets, target: ControllerTarget, selectionId?: string): Promise<ControllerView> {
    const answer = await projectRequest<{ bar: ControllerBar; expected: unknown; notice?: RuntimeStartFailure }>(
      CONTROLLER,
      { action: "controller", ...target },
      { wait: false }
    );
    if (answer.ok) return { targets, target, selectionId, bar: answer.bar, expected: answer.expected, notice: answer.notice };
    return this.failed({ targets, target, selectionId }, targets.selected.controller?.simulatorSessionId, answer.error);
  }

  /** Keep the last Rust controls only for the same live launch. Its Stop ends that session
   * locally. Every controller request still goes through a fresh read and the server's checks. */
  private failed(view: ControllerView, sessionId: string | undefined, error: string): ControllerView {
    const previous = this.latest;
    if (sessionId && previous?.selectionId === view.selectionId &&
      previous?.targets.selected.controller?.simulatorSessionId === sessionId) {
      return { ...previous, error };
    }
    return { ...view, error };
  }

  /** What the extension knows of the selected target. */
  private async target(targets: RunTargets): Promise<ControllerTarget> {
    const selected = targets.selected;
    const owner = selected.controller?.owner ?? "simulator";
    const endpoint = selected.controller?.endpoint ?? undefined;
    const process = selected.controller?.process ?? undefined;
    const launch = owner === "simulator" ? runtimeLifecycleService.getSimulatorSession() : undefined;
    const folder = selected.controller?.folder ??
      (launch?.workspaceFolder?.uri ?? runtimeLifecycleService.runtimeConfigTarget())?.fsPath;
    const session = owner === "simulator" ? undefined : debugSessionAt(endpoint);
    // A managed runtime's token was stored when it started, and a debug session's is the one it attached with; a
    // connection keeps its own, and the language server names the Simulator's by its folder.
    const authToken = owner === "managed" && endpoint
      ? await getControlAuthToken(endpoint)
      : session && endpoint
        ? runtimeSessionControlAuthToken(session, endpoint)
        : undefined;
    return {
      owner,
      name: selected.label,
      ...(endpoint ? { endpoint } : {}),
      ...(authToken ? { authToken } : {}),
      ...(process ? { process } : {}),
      debugging: session !== undefined,
      savedChange: this.savedChange,
      ...projectFacts(folder),
      gate: this.gate,
      ...(selected.controller?.absent ? { absent: selected.controller.absent } : {}),
      ...(selected.controller?.failure ? { failure: selected.controller.failure } : {}),
      ...(selected.controller?.projectRuntime ? { projectRuntime: true } : {}),
    };
  }

  /** Follows a target that runs or is connected, as an online view follows a controller; stops for any other. */
  private followWhileLive(view: ControllerView): void {
    const live = view.error !== undefined ||
      (view.bar !== undefined && (view.bar.stop.enabled || view.bar.tone !== "neutral" || view.bar.session?.id === "disconnect"));
    if (live && this.follow === undefined) {
      this.follow = setInterval(() => void this.followUp(), FOLLOW_MS);
    } else if (!live) {
      this.stopFollowing();
    }
  }

  private stopFollowing(): void {
    if (this.follow !== undefined) {
      clearInterval(this.follow);
      this.follow = undefined;
    }
  }
}

export const controllerModel = new ControllerModel();

/** Starts the model; the sidebar and the status bar subscribe to it. */
export function registerControllerBar(context: vscode.ExtensionContext): void {
  controllerModel.register(context);
}
