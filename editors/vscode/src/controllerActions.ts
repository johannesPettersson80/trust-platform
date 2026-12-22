import * as vscode from "vscode";

import { getBinaryPath } from "./binary";
import {
  controllerModel,
  debugSessionAt,
  type ControllerBar,
  type ControllerControl,
  type ControllerView,
} from "./controllerBar";
import { startManagedRuntime, stopManagedRuntime } from "./localRuntime";
import { attachManagedRuntimeAfterStart, disconnectManagedRuntimeAfterStop } from "./managedRuntimeSession";
import { projectRequest } from "./projectRequest";
import { getControlAuthToken } from "./runtimeAuth";
import { resolveProjectConnection } from "./runtimeConnection";
import { runtimeLifecycleService, type RuntimeLifecycleResult } from "./runtimeLifecycle";
import { getSelectedRuntimeId } from "./selectedRuntime";
import { ensureToolchain } from "./toolchain";

// What a control of the controller bar does (specification 25 §6.1). The language server decides whether it is
// available, the question it asks and the request it sends; this module asks the question, forwards the request
// (`controllerConnect`, `controllerDisconnect`, `controllerAct`, `controllerDeploy`, `controllerSpeed`) and runs what
// the extension owns itself: the processes of the Simulator and of a managed runtime, and the debug sessions.

const CONTROLLER = "trust-lsp.runTargets";
const SET_AUTH_TOKEN = "Set auth token";
const OPEN_DEVICES = "Open Devices & Connections";

/** The outcome of a control: the words to show under the bar, and whether they report a failure. */
export interface ControlOutcome {
  readonly message: string;
  readonly failed: boolean;
  /** Devices & Connections shows why on the runtime's card. */
  readonly told?: boolean;
}

/** What the sidebar lends a control: the user's answers, and the Simulator's launch and update, which keep its
 * Compile state. */
export interface ControlHooks {
  /** Whether the user stays in the view that asked, so that Live Values does not open over it. */
  readonly stay?: boolean;
  /** Asks `question`; whether the user chose `action`. */
  confirm(question: string, action: string): Promise<boolean>;
  /** Lets the user choose one item of `control`'s menu. */
  pick(control: ControllerControl): Promise<ControllerControl | undefined>;
  /** Shows a failed Connect with the actions of its remedy; gives the action chosen. */
  offer(message: string, actions: readonly string[]): Promise<string | undefined>;
  startSimulator(): Promise<ControlOutcome | undefined>;
  updateSimulator(): Promise<ControlOutcome | undefined>;
}

/** Every control of `bar`, the items of the Restart menu included. */
function controls(bar: ControllerBar): ControllerControl[] {
  const shown = [bar.session, bar.start, bar.stop, bar.restart, bar.download, bar.onlineChange, bar.debug];
  return shown.flatMap((control) => (control ? [control, ...(control.items ?? [])] : []));
}

/** Performs the control `id` of the selected target's bar as the user chose it. */
export async function performControl(
  context: vscode.ExtensionContext,
  id: string,
  hooks: ControlHooks,
  shown = controllerModel.current()
): Promise<ControlOutcome | undefined> {
  // Keep the click bound to the target that drew the control (§6.1), even across a
  // confirmation. The Simulator's Stop is a local dispatch to the launch Rust named.
  const selection = shown?.selectionId ?? getSelectedRuntimeId();
  if (selection !== getSelectedRuntimeId()) return undefined;
  if (id === "stop" && shown?.target.owner === "simulator") {
    const stop = shown.bar?.stop;
    const sessionId = shown.targets.selected.controller?.simulatorSessionId;
    if (!stop?.enabled || !sessionId) {
      return { message: stop?.reason ?? shown.error ?? "The Simulator session has ended.", failed: true };
    }
    const result = await runtimeLifecycleService.stopSimulatorSession(sessionId);
    return result.ok ? undefined : { message: result.failure.message, failed: true };
  }
  await controllerModel.refresh();
  const view = controllerModel.current();
  if (selection !== getSelectedRuntimeId() || (shown && shown.targets.selected.id !== view?.targets.selected.id)) {
    return undefined;
  }
  if (view?.error || !view?.bar) {
    return view?.error ? { message: view.error, failed: true } : undefined;
  }
  let control = controls(view.bar).find((candidate) => candidate.id === id);
  if (!control) {
    return undefined;
  }
  if (control.enabled && control.items?.length) {
    const item = await hooks.pick(control);
    if (!item) {
      return undefined;
    }
    control = item;
  }
  if (!control.enabled) {
    return { message: control.reason ?? "", failed: true };
  }
  if (control.confirm && !(await hooks.confirm(control.confirm, control.label))) {
    return undefined;
  }
  if (selection !== getSelectedRuntimeId()) return undefined;
  // Refresh availability without replacing the identity the user clicked. Rust rechecks
  // that identity again before a program request and after a build.
  const clicked = shown ? { ...view, expected: shown.expected } : view;
  const outcome = await perform(context, clicked, control, control.confirm !== undefined, hooks);
  await controllerModel.refresh();
  return outcome;
}

function perform(
  context: vscode.ExtensionContext,
  view: ControllerView,
  control: ControllerControl,
  confirmed: boolean,
  hooks: ControlHooks
): Promise<ControlOutcome | undefined> {
  switch (control.id) {
    case "connect":
      return connect(view, hooks);
    case "disconnect":
      return disconnect(view);
    case "debug":
      return debug(view, hooks);
    case "endDebug":
      return endDebug(view);
    case "download":
    case "onlineChange":
      // The Simulator's Online Change is the update of the running simulation (§6.3).
      return control.request ? deploy(context, view, control, confirmed) : hooks.updateSimulator();
    default:
      return control.request ? act(view, control, confirmed) : own(context, view, control, hooks);
  }
}

/** The active inspector uses the bar's action and confirmation, with the view that drew its buttons.
 * Rust checks the originating node and selection against the selected controller and reads the
 * controller again before preparing, then rechecks the selection and connection after confirmation. */
export async function performInspectorControl(
  view: ControllerView,
  nodeEndpoint: unknown,
  id: unknown
): Promise<ControlOutcome | undefined> {
  const selection = () => ({
    ...view.target,
    nodeEndpoint,
    control: id,
    expected: view.expected,
    selectionId: view.selectionId,
    currentSelectionId: getSelectedRuntimeId(),
  });
  const prepared = await projectRequest<{ control: ControllerControl }>(CONTROLLER, {
    action: "controllerInspector",
    ...selection(),
  });
  if (!prepared.ok) return { message: prepared.error, failed: true };
  const { control } = prepared;
  if (control.confirm && await vscode.window.showWarningMessage(
    control.confirm, { modal: true }, control.label
  ) !== control.label) return undefined;
  const accepted = await projectRequest<object>(CONTROLLER, {
    action: "controllerInspectorAccept",
    ...selection(),
  });
  if (!accepted.ok) return { message: accepted.error, failed: true };
  switch (control.id) {
    case "liveValues":
      await vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
      return undefined;
    case "debug":
      return debug(view, {});
    case "endDebug":
      return endDebug(view);
    default:
      return act(view, control, control.confirm !== undefined);
  }
}

/** A control whose request the language server sends after it reads the target again. */
async function act(view: ControllerView, control: ControllerControl, confirmed: boolean): Promise<ControlOutcome | undefined> {
  const answer = await projectRequest<{ message: string; pending?: boolean }>(CONTROLLER, {
    action: "controllerAct",
    ...view.target,
    control: control.id,
    expected: view.expected,
    confirmed,
  });
  // The status line carries transient progress. A sticky message would outlive the transition.
  if (answer.ok && answer.pending) return undefined;
  return answer.ok ? { message: answer.message, failed: false } : { message: answer.error, failed: true };
}

/** The speed of a runtime that the window connects to: the language server reads the target again, sends the speed
 * when the bar's speed row still offers a change for the target it was drawn for, and saves it as the project's speed
 * (specification 25 §6.1, §6.7). */
export async function changeControllerSpeed(view: ControllerView, speed: number): Promise<ControlOutcome> {
  const answer = await projectRequest<{ message: string }>(CONTROLLER, {
    action: "controllerSpeed",
    ...view.target,
    expected: view.expected,
    speed,
  });
  await controllerModel.refresh();
  return answer.ok ? { message: answer.message, failed: false } : { message: answer.error, failed: true };
}

/** A Download or an Online Change: the language server builds the saved project with the extension's trust-runtime and
 * sends the build once. */
async function deploy(
  context: vscode.ExtensionContext,
  view: ControllerView,
  control: ControllerControl,
  confirmed: boolean
): Promise<ControlOutcome | undefined> {
  // The build needs the toolchain, as a Start does; its check says why when it is missing.
  if (!(await ensureToolchain(context))) {
    return undefined;
  }
  const answer = await vscode.window.withProgress(
    { location: vscode.ProgressLocation.Notification, title: `${control.label}…` },
    () =>
      projectRequest<{ message: string }>(CONTROLLER, {
        action: "controllerDeploy",
        ...view.target,
        control: control.id,
        expected: view.expected,
        confirmed,
        runtime: getBinaryPath(context, "trust-runtime", "runtime.cli.path"),
      })
  );
  return answer.ok ? { message: answer.message, failed: false } : { message: answer.error, failed: true };
}

async function connect(view: ControllerView, hooks: ControlHooks): Promise<ControlOutcome | undefined> {
  const { target } = view;
  let endpoint = target.endpoint;
  let authToken: string | undefined;
  let problem: string | undefined;
  const project = target.projectRuntime;
  if (project) {
    const folder = target.folder ? vscode.Uri.file(target.folder) : undefined;
    const connection = await resolveProjectConnection(folder);
    endpoint = connection.endpoint ?? endpoint;
    authToken = connection.authToken;
    problem = connection.problem?.message;
  } else if (endpoint) {
    authToken = await getControlAuthToken(endpoint);
  }
  const answer = await runtimeLifecycleService.connectController({
    origin: "sidebar",
    selectionId: view.selectionId ?? getSelectedRuntimeId(),
    projectEndpoint: project ? endpoint : undefined,
    projectAuthToken: project ? authToken : undefined,
    endpoint,
    authToken: project ? undefined : authToken,
    problem,
    targetLabel: target.name,
  });
  if (!answer.ok) {
    return { message: answer.error, failed: true };
  }
  if (answer.outcome === "connected") return undefined;
  const { message, remedy } = answer.failure;
  // The language server names the remedy (§5.1); the notice offers its action.
  const actions = remedy === "setAuthToken" ? [SET_AUTH_TOKEN] : remedy === "openDevices" ? [OPEN_DEVICES] : [];
  void hooks.offer(message, actions).then(async (chosen) => {
    if (chosen === SET_AUTH_TOKEN) {
      await vscode.commands.executeCommand("trust-lsp.runtime.setAuthToken", { endpoint });
    } else if (chosen === OPEN_DEVICES) {
      await vscode.commands.executeCommand("trust-lsp.networkCanvas.open");
    }
  });
  return { message, failed: true };
}

/** Ends the connection, and the debug session attached through it; nothing changes on the runtime. */
async function disconnect(view: ControllerView): Promise<ControlOutcome | undefined> {
  const session = debugSessionAt(view.target.endpoint);
  if (session) {
    await vscode.debug.stopDebugging(session);
  }
  const answer = await projectRequest<object>(CONTROLLER, { action: "controllerDisconnect", endpoint: view.target.endpoint, expected: view.expected });
  return answer.ok ? undefined : { message: answer.error, failed: true };
}

/** Debug: launches the Simulator under the debugger, or attaches a debug session to a runtime that runs. */
async function debug(view: ControllerView, hooks: Pick<ControlHooks, "stay">): Promise<ControlOutcome | undefined> {
  const { target } = view;
  if (target.owner === "simulator") {
    await vscode.commands.executeCommand("trust-lsp.debug.start");
    return undefined;
  }
  const result: RuntimeLifecycleResult = target.projectRuntime
    ? await runtimeLifecycleService.attachProjectRuntime(target.name, view.expected)
    : await runtimeLifecycleService.attachRemote(
        target.endpoint ?? "",
        target.name,
        target.folder ? vscode.Uri.file(target.folder) : undefined,
        view.expected
      );
  if (!result.ok) {
    return { message: result.failure.message, failed: true };
  }
  openLiveValues(hooks);
  return undefined;
}

/** Live Values beside a program that has just started or is debugged. */
function openLiveValues(hooks: Pick<ControlHooks, "stay">): void {
  if (hooks.stay !== true) {
    void vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
  }
}

/** End Debug: ends the debug session attached to the target; the connection and the program stay as they are. */
async function endDebug(view: ControllerView): Promise<ControlOutcome | undefined> {
  const session = debugSessionAt(view.target.endpoint);
  if (session) {
    await vscode.debug.stopDebugging(session);
  }
  return undefined;
}

/** Start and Stop of a process that the extension owns: the Simulator, or a managed runtime. */
async function own(
  context: vscode.ExtensionContext,
  view: ControllerView,
  control: ControllerControl,
  hooks: ControlHooks
): Promise<ControlOutcome | undefined> {
  const { target } = view;
  const id = view.targets.selected.id;
  if (target.owner === "simulator") {
    if (control.id === "start") {
      return hooks.startSimulator();
    }
    return undefined;
  }
  if (target.owner !== "managed") {
    return undefined;
  }
  if (control.id === "start") {
    const result = await startManagedRuntime(context, id);
    const attached = await attachManagedRuntimeAfterStart(id, result);
    if (!attached.ok) {
      return { message: attached.message ?? "", failed: true };
    }
    openLiveValues(hooks);
    return undefined;
  }
  if (control.id === "stop") {
    const result = await stopManagedRuntime(context, id);
    if (!result.ok) {
      return { message: result.message ?? "", failed: true };
    }
    await disconnectManagedRuntimeAfterStop(id, result);
  }
  return undefined;
}
