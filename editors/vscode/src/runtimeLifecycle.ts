import { randomUUID } from "crypto";
import * as vscode from "vscode";

import { affectsTrustConfiguration, getTrustConfiguration } from "./configuration";
import { debugChannel, DEBUG_TYPE } from "./debug/configuration";
import { runtimeSourceOptionsForTarget } from "./runtimeSourceOptions";
import { getControlAuthToken } from "./runtimeAuth";
import { getSelectedRuntimeId, setSelectedRuntimeId } from "./selectedRuntime";
import { resolveProjectConnection, resolveRuntimeConnection } from "./runtimeConnection";
import {
  classifyIoStateFailure,
  classifyRuntimeStartFailure,
  type RuntimeFailure as RuntimeStartFailure,
  type RuntimeFailureKind as RuntimeStartFailureKind,
} from "./runtimeFailures";
import { runtimeStatusPayload } from "./io-panel/status";
import type { IoState, RuntimeStatusPayload } from "./io-panel/types";
import { projectRequest } from "./projectRequest";
import { SimulatorLifecycle, type SimulatorDirective } from "./simulatorLifecycle";
import { runningToolchainCheck } from "./toolchain";
import { toModelSnapshot } from "./trustHomeModel";

const SESSION_WAIT_POLL_MS = 100;
const SIMULATOR_LAUNCH_TIMEOUT_MS = 15_000;
const IO_STATE_REQUEST_TIMEOUT_MS = 5_000;
const IO_NEXT_SCAN_TIMEOUT_MS = 1200;
const IO_NEXT_SCAN_POLL_MS = 60;
// While the runtime settings are online and no session is attached, the status is read again at this interval, so that
// a runtime started or stopped outside VS Code shows in the side panel and the status bar (specification 25, section
// 5.1). An attached session reports its own end.
const ONLINE_WATCH_INTERVAL_MS = 2000;

export type { RuntimeStartFailure, RuntimeStartFailureKind };

export type RuntimeLifecycleResult =
  | { readonly ok: true; readonly message: string }
  | { readonly ok: false; readonly failure: RuntimeStartFailure };

// The runtime a Connect attempt talks to: its endpoint and token, or why it has none, and whether it is the
// workspace project's own runtime, which trust-runtime finds at each attempt (spec 11 §6.8.0a).
type OnlineConnection = {
  readonly endpoint: string;
  readonly authToken?: string;
  readonly problem?: string;
  readonly followsProject: boolean;
  /**
   * The folder of the runtime's project, where its attach session starts (specification 25 §6.8): the folder whose
   * settings named the endpoint (runtimeConfigTarget), a managed runtime's project, or the folder Devices & Connections
   * reads. Every caller states it, so that none falls back to the first folder unnoticed.
   */
  readonly target: vscode.Uri | undefined;
};

// The language server's answer to a debug attach (`trust-lsp.runTargets`, action `connect`).
type AttachAnswer =
  | { readonly outcome: "attach"; readonly sessionName: string }
  | { readonly outcome: "debugDisabled"; readonly failure: RuntimeStartFailure }
  | { readonly outcome: "failed"; readonly failure: RuntimeStartFailure };

// A credential never comes back from the language server. Only a matching controllerAccept
// returns settings for the host to apply (specification 25 §5.1).
interface ConnectInput {
  readonly origin: "sidebar" | "inspector" | "online";
  readonly previousTarget?: { readonly owner: string; readonly endpoint?: string };
  readonly selectionId: string;
  readonly endpoint?: string;
  readonly projectEndpoint?: string;
  readonly authToken?: string;
  readonly projectAuthToken?: string;
  readonly problem?: string;
  readonly targetLabel?: string;
}

type Authentication =
  | { readonly outcome: "authenticated"; readonly attemptId: number }
  | { readonly outcome: "failed"; readonly failure: RuntimeStartFailure; readonly canvasFailure?: RuntimeStartFailure };

interface AcceptedConnection {
  readonly outcome: "connected";
  readonly settingsEndpoint?: string;
  readonly selectEndpoint?: string;
  readonly notice?: RuntimeStartFailure;
}

export type RuntimeLifecycleSnapshot = {
  readonly sessionId?: string;
  readonly simulatorSessionId?: string;
  readonly sessionEndpoint?: string;
  readonly status: RuntimeStatusPayload;
  readonly ioState: IoState;
  readonly starting: boolean;
  readonly failure?: RuntimeStartFailure;
};

export function runtimeSessionControlAuthToken(
  session: Pick<vscode.DebugSession, "configuration"> | undefined,
  endpoint: string
): string | undefined {
  const configuration = session?.configuration;
  const sessionEndpoint = configuration?.request === "attach"
    ? configuration.endpoint
    : configuration?.controlEndpoint;
  const token = configuration?.request === "attach"
    ? configuration.authToken
    : configuration?.controlAuthToken;
  return typeof sessionEndpoint === "string" && sessionEndpoint.trim() === endpoint.trim() &&
    typeof token === "string" && token.trim()
    ? token.trim()
    : undefined;
}

const EMPTY_IO_STATE: IoState = { inputs: [], outputs: [], memory: [], ads: [] };

/** What the online watch last told the surfaces of the runtime: its endpoint, whether it answers, and the project's
 * runtime and its name. The first status after the watch arms is news as well, because the surfaces may have read the
 * runtime before it: a project runtime that stopped in between stayed shown as answering (checklist W18, 1 November
 * 2026). */
export class OnlineStatusReport {
  private reported: string | undefined;

  /** Whether `status` differs from what the surfaces were last told; from now on it is what they were told. */
  changed(
    status: Pick<RuntimeStatusPayload, "endpoint" | "endpointReachable" | "projectEndpoint" | "projectReachable" | "projectLabel">
  ): boolean {
    const now = JSON.stringify([
      status.endpoint,
      status.endpointReachable,
      status.projectEndpoint,
      status.projectReachable,
      status.projectLabel,
    ]);
    const changed = now !== this.reported;
    this.reported = now;
    return changed;
  }

  /** The watch rests, offline or while a debug session reports the runtime, so its next status is news. */
  reset(): void {
    this.reported = undefined;
  }
}

function transportFailure(error: unknown): RuntimeLifecycleResult {
  return { ok: false, failure: { kind: "request_failed", message: String(error) } };
}

function outcome(reply: SimulatorDirective): RuntimeLifecycleResult {
  if (reply.operation !== "done") throw new Error("Missing lifecycle result.");
  return reply.result;
}

class RuntimeLifecycleService {
  private readonly sessions = new Map<string, vscode.DebugSession>();
  private readonly lifecycle = new SimulatorLifecycle(
    () => this.emitChanged(),
    (error) => debugChannel().appendLine(error)
  );
  private readonly changeEmitter = new vscode.EventEmitter<void>();
  private readonly ioStateChangeEmitter = new vscode.EventEmitter<IoState>();
  private registered = false;
  private readonly ioStates = new Map<string, { state: IoState; highWaterScan?: number }>();
  private get lastIoState(): IoState {
    const session = this.getStructuredTextSession();
    return session ? this.ioStates.get(structuredTextSessionKey(session))?.state ?? EMPTY_IO_STATE : EMPTY_IO_STATE;
  }

  readonly onDidChange = this.changeEmitter.event;
  readonly onDidIoStateChange = this.ioStateChangeEmitter.event;

  register(context: vscode.ExtensionContext): void {
    if (this.registered) {
      return;
    }
    this.registered = true;
    context.subscriptions.push(this.lifecycle);

    const activeSession = vscode.debug.activeDebugSession;
    if (activeSession && activeSession.type === DEBUG_TYPE) {
      this.trackStructuredTextSession(activeSession);
      this.started(activeSession, true);
    }

    context.subscriptions.push(
      vscode.debug.onDidReceiveDebugSessionCustomEvent((event) => {
        if (event.event !== "stIoState" || event.session.type !== DEBUG_TYPE) {
          return;
        }
        const key = structuredTextSessionKey(event.session);
        if (!this.sessions.has(key)) return;
        const state = normalizeIoState(event.body);
        const previous = this.ioStates.get(key);
        if (state.scan !== undefined && previous?.highWaterScan !== undefined && state.scan < previous.highWaterScan) return;
        this.ioStates.set(key, { state, highWaterScan: state.scan ?? previous?.highWaterScan });
        const active = this.getStructuredTextSession();
        if (active && structuredTextSessionKey(active) === key) this.emitIoStateChanged();
      })
    );

    context.subscriptions.push(
      vscode.debug.onDidStartDebugSession((session) => {
        if (session.type !== DEBUG_TYPE) {
          return;
        }
        this.trackStructuredTextSession(session);
        this.started(session);
        void this.requestIoState({ session });
        this.emitChanged();
      })
    );

    context.subscriptions.push(
      vscode.debug.onDidTerminateDebugSession((session) => {
        if (session.type !== DEBUG_TYPE) {
          return;
        }
        this.untrackStructuredTextSession(session);
        this.lifecycle.notify({ kind: "ended", sessionId: session.id });
        this.emitChanged();
      })
    );

    context.subscriptions.push(
      vscode.debug.onDidChangeActiveDebugSession((session) => {
        if (session && session.type === DEBUG_TYPE) {
          this.trackStructuredTextSession(session);
          void this.requestIoState();
        }
        this.emitChanged();
      })
    );

    this.watchOnline(context);

    context.subscriptions.push(
      vscode.workspace.onDidChangeConfiguration((event) => {
        if (
          affectsTrustConfiguration(event, "runtime.controlEndpoint") ||
          affectsTrustConfiguration(event, "runtime.controlEndpointEnabled") ||
          affectsTrustConfiguration(event, "runtime.inlineValuesEnabled") ||
          affectsTrustConfiguration(event, "runtime.mode")
        ) {
          this.emitChanged();
        }
      })
    );
  }

  // Reads the status again while online without a session and tells the surfaces when what the language server reported
  // of the runtime changed: its endpoint, whether it answers, and the project's runtime.
  private watchOnline(context: vscode.ExtensionContext): void {
    const report = new OnlineStatusReport();
    let reading = false;
    const timer = setInterval(() => {
      const online = getTrustConfiguration(this.runtimeConfigTarget()).get<string>("runtime.mode", "simulate") === "online";
      if (!online || this.getStructuredTextSession()) {
        report.reset();
        return;
      }
      if (reading) return;
      reading = true;
      void this.snapshot()
        .then(({ status }) => {
          if (report.changed(status)) this.emitChanged();
        })
        .catch(() => undefined)
        .finally(() => {
          reading = false;
        });
    }, ONLINE_WATCH_INTERVAL_MS);
    context.subscriptions.push({ dispose: () => clearInterval(timer) });
  }

  private started(session: vscode.DebugSession, existing = false): void {
    const { request, simulatorLaunchId, endpoint } = session.configuration;
    this.lifecycle.notify({
      kind: "started", sessionId: session.id, request, existing,
      endpoint: typeof endpoint === "string" ? endpoint : undefined,
      launchId: typeof simulatorLaunchId === "string" ? simulatorLaunchId : undefined,
    });
  }

  getSimulatorSession(): vscode.DebugSession | undefined {
    const id = this.lifecycle.current().simulatorSessionId;
    return id ? this.sessions.get(id) : undefined;
  }

  /** What the extension knows of the Simulator's launch, without asking anyone. A failure that names an endpoint is
   * a Connect's, not the Simulator's. */
  simulatorLaunch(): { readonly sessionId?: string; readonly starting: boolean; readonly failure?: RuntimeStartFailure } {
    const { simulatorSessionId, starting, failure } = this.lifecycle.current();
    return { sessionId: simulatorSessionId, starting: starting ?? false, failure: failure?.endpoint ? undefined : failure };
  }

  /** The Simulator's newest I/O values; none while it does not run. */
  simulatorValues(): IoState {
    const session = this.getSimulatorSession();
    return session ? this.ioStates.get(structuredTextSessionKey(session))?.state ?? EMPTY_IO_STATE : EMPTY_IO_STATE;
  }

  /** The control endpoints that a debug session of this window is attached to. */
  attachedEndpoints(): string[] {
    return Object.entries(this.lifecycle.current().attachments ?? {})
      .filter(([, id]) => this.sessions.has(id))
      .map(([endpoint]) => endpoint);
  }

  /** Resolve the handle Rust named for this endpoint, independently of VS Code's focus. */
  getAttachedSession(endpoint: string | undefined): vscode.DebugSession | undefined {
    const id = endpoint && this.lifecycle.current().attachments?.[endpoint.trim()];
    return id ? this.sessions.get(id) : undefined;
  }

  getStructuredTextSession(): vscode.DebugSession | undefined {
    const active = vscode.debug.activeDebugSession;
    if (active && active.type === DEBUG_TYPE) {
      return active;
    }
    for (const session of this.sessions.values()) {
      return session;
    }
    return undefined;
  }

  runtimeConfigTarget(): vscode.Uri | undefined {
    const activeSession = this.getStructuredTextSession();
    if (activeSession?.workspaceFolder) {
      return activeSession.workspaceFolder.uri;
    }
    const editor = vscode.window.activeTextEditor;
    if (editor) {
      const folder = vscode.workspace.getWorkspaceFolder(editor.document.uri);
      if (folder) {
        return folder.uri;
      }
    }
    return vscode.workspace.workspaceFolders?.[0]?.uri;
  }

  runtimeConfigScope(
    target: vscode.Uri | undefined
  ): vscode.ConfigurationTarget {
    return target
      ? vscode.ConfigurationTarget.WorkspaceFolder
      : vscode.ConfigurationTarget.Workspace;
  }

  async snapshot(): Promise<RuntimeLifecycleSnapshot> {
    await this.lifecycle.idle();
    const session = this.getStructuredTextSession();
    const state = this.lifecycle.current();
    return {
      sessionId: session?.id,
      simulatorSessionId: state.simulatorSessionId,
      sessionEndpoint: session?.configuration.endpoint,
      status: await runtimeStatusPayload({
        runtimeConfigTarget: () => this.runtimeConfigTarget(),
        getStructuredTextSession: () => session,
      }),
      ioState: this.lastIoState,
      starting: state.starting ?? false,
      failure: state.failure,
    };
  }

  async controlAuthToken(endpoint: string): Promise<string | undefined> {
    return runtimeSessionControlAuthToken(this.getStructuredTextSession(), endpoint) ??
      await getControlAuthToken(endpoint);
  }

  async requestIoState(options: { readonly session?: vscode.DebugSession; readonly afterScan?: number } = {}): Promise<RuntimeLifecycleResult> {
    const session = options.session ?? this.getStructuredTextSession();
    if (!session) {
      return { ok: false, failure: await classifyIoStateFailure() };
    }
    try {
      await withTimeout(
        session.customRequest(
          "stIoState",
          options.afterScan === undefined ? undefined : { afterScan: options.afterScan }
        ),
        IO_STATE_REQUEST_TIMEOUT_MS,
        "I/O state request timed out."
      );
      return { ok: true, message: "I/O state requested." };
    } catch (err) {
      const ioFailure = await classifyIoStateFailure(err);
      return { ok: false, failure: ioFailure };
    }
  }

  async requestIoStateAfterScan(
    previousScan: number | undefined,
    options: { readonly timeoutMs?: number } = {}
  ): Promise<RuntimeLifecycleResult> {
    const deadline = Date.now() + (options.timeoutMs ?? IO_NEXT_SCAN_TIMEOUT_MS);
    let lastResult: RuntimeLifecycleResult = {
      ok: true,
      message: "I/O state requested.",
    };
    do {
      lastResult = await this.requestIoState({ afterScan: previousScan });
      if (!lastResult.ok) {
        return lastResult;
      }
      const nextScan = this.lastIoState.scan;
      if (
        previousScan === undefined ||
        nextScan === undefined ||
        nextScan > previousScan
      ) {
        return lastResult;
      }
      await delay(IO_NEXT_SCAN_POLL_MS);
    } while (Date.now() < deadline);
    return lastResult;
  }

  async setRuntimeMode(mode: unknown): Promise<void> {
    const normalized = mode === "online" ? "online" : "simulate";
    const target = this.runtimeConfigTarget();
    const config = getTrustConfiguration(target);
    await config.update("runtime.mode", normalized, this.runtimeConfigScope(target));
    this.emitChanged();
  }

  async startRuntime(targetLabel?: string): Promise<RuntimeLifecycleResult> {
    const selectionId = getSelectedRuntimeId();
    const status = await this.snapshot();
    if (status.status.runtimeMode === "online") {
      // Spec 11 §6.8.0a — the endpoint and token are resolved again for this connection attempt, so a
      // workspace runtime that restarted on another port is found. An endpoint named in the settings is used as
      // it is, with the token stored for it (§0.6.8, legacy setting fallback, never plaintext-only).
      const target = this.runtimeConfigTarget();
      const named = getTrustConfiguration(target).get<string>("runtime.controlEndpoint", "").trim();
      const connection = await resolveRuntimeConnection(target);
      return this.connectOnlineRuntime(
        {
          endpoint:
            connection.endpoint ?? (status.status.endpointConfigured ? status.status.endpoint : ""),
          authToken: connection.authToken,
          problem: connection.problem?.message,
          followsProject: !named,
          target,
        },
        targetLabel, "online", selectionId
      );
    }
    return this.startLocalSimulator();
  }

  // Connect to a runtime by its control endpoint through the same engineering connection the sidebar uses. It never
  // attaches a debugger: the language server checks the runtime and its token, and a runtime that keeps debugging
  // disabled still becomes the connection with its Live Values notice. The runtime settings point at it only after a
  // successful Connect.
  async connectRemote(
    endpoint: string,
    targetLabel?: string,
    project?: vscode.Uri,
    previousTarget?: ConnectInput["previousTarget"]
  ): Promise<RuntimeLifecycleResult> {
    const selectionId = getSelectedRuntimeId();
    const trimmed = endpoint.trim();
    // §0.6.8 — the token stored for that endpoint (legacy setting fallback), never plaintext-only. A blank endpoint
    // is the language server's to refuse.
    return this.connectOnlineRuntime(
      {
        endpoint: trimmed,
        authToken: await getControlAuthToken(trimmed),
        followsProject: false,
        // The caller that knows the runtime's project names it (a managed runtime, the canvas); else the folder
        // whose settings Connect reads.
        target: project ?? this.runtimeConfigTarget(),
      },
      targetLabel, "inspector", selectionId, previousTarget
    );
  }

  // Explicit Debug, managed Start and Control Studio attach a debug session by the runtime's control endpoint. Connect
  // never attaches.
  async attachRemote(
    endpoint: string,
    targetLabel?: string,
    project?: vscode.Uri,
    expected?: unknown
  ): Promise<RuntimeLifecycleResult> {
    const trimmed = endpoint.trim();
    return this.attachOnlineRuntime(
      {
        endpoint: trimmed,
        authToken: await getControlAuthToken(trimmed),
        followsProject: false,
        target: project ?? this.runtimeConfigTarget(),
      },
      targetLabel,
      expected
    );
  }

  // Debug attach to the workspace project's own runtime (specification 25, section 5.1): its endpoint and token are
  // what trust-runtime reports for the project at this attempt, as Start in online mode asks them, so a runtime that
  // restarted on another port is found, and a successful connection leaves `runtime.controlEndpoint` empty.
  async attachProjectRuntime(targetLabel?: string, expected?: unknown): Promise<RuntimeLifecycleResult> {
    const target = this.runtimeConfigTarget();
    const connection = await resolveProjectConnection(target);
    return this.attachOnlineRuntime(
      {
        endpoint: connection.endpoint ?? "",
        authToken: connection.authToken,
        problem: connection.problem?.message,
        followsProject: true,
        target,
      },
      targetLabel,
      expected
    );
  }

  // The lifecycle's last failure, such as the one of a runtime that answered Connect but keeps debugging disabled. The
  // language server decides what it means for a target (`trust-lsp.runTargets`).
  lifecycleFailure(): RuntimeStartFailure | undefined {
    return this.lifecycle.current().failure;
  }

  /** Starts the Simulator with the program of the folder `project`, else with the window's. */
  async startLocalSimulator(project?: string): Promise<RuntimeLifecycleResult> {
    const launchId = randomUUID();
    try {
      let reply = await this.lifecycle.send({ kind: "begin", launchId });
      if (reply.operation === "none") {
        await this.setRuntimeMode("simulate");
        reply = await this.lifecycle.send({ kind: "ready", launchId });
      }
      if (reply.operation === "launch") {
        reply = await this.waitForStructuredTextSessionOrCommand(
          launchId, vscode.commands.executeCommand<boolean>("trust-lsp.debug.start", undefined, launchId, project)
        );
      }
      if (reply.operation === "readIo") {
        const session = this.sessions.get(reply.sessionId);
        const io = session ? await this.requestIoState({ session }) : undefined;
        reply = await this.lifecycle.send({ kind: "io", launchId, failure: io && !io.ok ? io.failure : undefined });
      }
      if (reply.operation === "done" && reply.watchMs !== undefined) {
        // The Simulator runs. Whether it goes on is watched beside the user's work (§5.10).
        setTimeout(() => this.lifecycle.notify({ kind: "stable", launchId }), reply.watchMs);
      }
      return outcome(reply);
    } catch (error) {
      const failure = await classifyRuntimeStartFailure(error);
      return this.lifecycle.send({ kind: "failed", launchId, failure }).then(outcome, transportFailure);
    }
  }

  stopSimulatorSession(sessionId: string): Promise<RuntimeLifecycleResult> {
    return this.stopSession(sessionId, true);
  }

  /** End the exact session named by the language server when the user changes targets. */
  stopSessionById(id: string): Promise<RuntimeLifecycleResult> {
    return this.stopSession(id, false);
  }

  async stopRuntime(): Promise<RuntimeLifecycleResult> {
    const activeSession = this.getStructuredTextSession();
    if (activeSession) {
      return this.stopSessionById(activeSession.id);
    }

    // What Stop does without a session is the language server's (`trust-lsp.runTargets`, action `stop`, specification
    // 25 §5.1): a runtime connected without a session is left by turning the control endpoint off; with none, Stop is
    // a success that changes nothing.
    const answer = await projectRequest<{ settings: "disableEndpoint" | "keep"; message: string }>(
      "trust-lsp.runTargets",
      { action: "stop", snapshot: toModelSnapshot(await this.snapshot()) }
    );
    if (!answer.ok) {
      return { ok: false, failure: { kind: "stale_runtime", message: answer.error } };
    }
    if (answer.settings === "disableEndpoint") {
      const target = this.runtimeConfigTarget();
      const config = getTrustConfiguration(target);
      await config.update(
        "runtime.controlEndpointEnabled",
        false,
        this.runtimeConfigScope(target)
      );
      this.emitChanged();
      return { ok: true, message: answer.message };
    }
    this.clearFailure();
    return { ok: true, message: answer.message };
  }

  /** Stop and its termination callback are separate events. Never queue a debug command
   * behind the event it must deliver, or substitute another session for the one Rust named. */
  private async stopSession(sessionId: string, simulator: boolean): Promise<RuntimeLifecycleResult> {
    try {
      const reply = await this.lifecycle.send({ kind: "stop", sessionId, simulator, present: this.sessions.has(sessionId) });
      if (reply.operation !== "stop") return outcome(reply);
      const id = reply.sessionId;
      let failure: RuntimeStartFailure | undefined;
      try {
        await vscode.commands.executeCommand("trust-lsp.debug.stop", id);
      } catch (err) {
        failure = await classifyRuntimeStartFailure(err);
      }
      return outcome(await this.lifecycle.send({ kind: "stopped", sessionId: id, present: this.sessions.has(id), failure }));
    } catch (error) {
      return transportFailure(error);
    }
  }

  // Connect changes nothing until it succeeds (specification 25, section 5.1): the language server authenticates the
  // runtime with the endpoint's credential and keeps the window's controller connection, without a debug session. Only
  // a successful Connect points the runtime settings at it; a failed one leaves the previous target, settings and
  // status bar as they were, and its failure names the endpoint so the runtime's node can show it.
  private async connectOnlineRuntime(
    connection: OnlineConnection,
    targetLabel: string | undefined,
    origin: "inspector" | "online",
    selectionId: string,
    previousTarget?: ConnectInput["previousTarget"]
  ): Promise<RuntimeLifecycleResult> {
    const project = await resolveProjectConnection(connection.target);
    const answer = await this.connectController({
      origin, selectionId,
      previousTarget: previousTarget && { owner: previousTarget.owner, endpoint: previousTarget.endpoint },
      projectEndpoint: project.endpoint,
      projectAuthToken: project.authToken,
      endpoint: connection.endpoint,
      authToken: connection.authToken,
      problem: connection.problem,
      targetLabel,
    });
    if (!answer.ok) {
      return { ok: false, failure: { kind: "stale_runtime", message: answer.error } };
    }
    if (answer.outcome === "failed") {
      return { ok: false, failure: answer.canvasFailure ?? answer.failure };
    }
    return { ok: true, message: answer.notice?.message ?? "Connected to runtime." };
  }

  /** Both Connect buttons forward the selection before and after authentication. The server
   * decides whether to accept the attempt and which VS Code settings to write. */
  async connectController(input: ConnectInput) {
    await this.lifecycle.idle();
    const checked = await projectRequest<Authentication>("trust-lsp.runTargets", {
      action: "controllerConnect", ...input, sessions: this.lifecycle.current(),
    });
    if (!checked.ok || checked.outcome === "failed") return checked;
    const accept = (ended?: boolean) => ({
      action: "controllerAccept", attemptId: checked.attemptId, selectionId: getSelectedRuntimeId(),
      sessions: this.lifecycle.current(), ended,
    });
    const first = await projectRequest<AcceptedConnection | { outcome: "endSession"; sessionId: string }>(
      "trust-lsp.runTargets", accept()
    );
    if (!first.ok) return first;
    let accepted;
    if (first.outcome === "endSession") {
      const ended = await this.stopSessionById(first.sessionId);
      await this.lifecycle.idle();
      accepted = await projectRequest<AcceptedConnection>("trust-lsp.runTargets", accept(ended.ok));
      if (!accepted.ok) return accepted;
    } else {
      accepted = first;
    }
    this.clearFailure();
    if (accepted.settingsEndpoint !== undefined) await this.useOnlineEndpoint(accepted.settingsEndpoint);
    if (accepted.selectEndpoint !== undefined) await setSelectedRuntimeId(accepted.selectEndpoint);
    return accepted;
  }

  // Explicit Debug, managed Start and Control Studio attach a debug session through the language server's `connect`
  // check. The session takes the name it answers and starts in the folder that names the runtime's project. Connect
  // never calls this.
  private async attachOnlineRuntime(
    connection: OnlineConnection,
    targetLabel?: string,
    expected?: unknown
  ): Promise<RuntimeLifecycleResult> {
    // The probe, the `status` request with the endpoint's token and the reading of its answer are the language
    // server's (`trust-lsp.runTargets`, action `connect`, specification 25 §5.1 and §6.4).
    const answer = await projectRequest<AttachAnswer>("trust-lsp.runTargets", {
      action: "connect",
      expected,
      endpoint: connection.endpoint,
      authToken: connection.authToken,
      problem: connection.problem,
      targetLabel,
    });
    if (!answer.ok) {
      return { ok: false, failure: { kind: "stale_runtime", message: answer.error } };
    }
    if (answer.outcome === "failed") {
      return { ok: false, failure: answer.failure };
    }
    const endpoint = connection.endpoint.trim();
    if (answer.outcome === "debugDisabled") {
      // The runtime answered, so it is the target; Live Values says why it has no session.
      this.lifecycle.notify({ kind: "setFailure", failure: answer.failure });
      await this.useConnectedRuntime(endpoint, connection.followsProject);
      return { ok: true, message: answer.failure.message };
    }
    const authToken = connection.authToken ?? "";
    // The session starts in the folder of the runtime's project, so that its runtime root and the language server's
    // attach record name that project: in a multi-root workspace (G347), and for a runtime of this computer, whose
    // project lies inside the open one (specification 25 §6.8).
    const runtimeOptions = runtimeSourceOptionsForTarget(connection.target);
    const folder =
      (connection.target ? vscode.workspace.getWorkspaceFolder(connection.target) : undefined) ??
      vscode.workspace.workspaceFolders?.[0];
    const debugConfig: vscode.DebugConfiguration = {
      type: DEBUG_TYPE,
      request: "attach",
      name: answer.sessionName,
      endpoint,
      authToken: authToken || undefined,
      targetLabel,
      internalConsoleOptions: "neverOpen",
      ...runtimeOptions,
    };
    const project = connection.target?.fsPath ?? folder?.uri.fsPath;
    if (project) {
      debugConfig.runtimeRoot = project;
      debugConfig.cwd = project;
    }
    try {
      const started = await vscode.debug.startDebugging(folder, debugConfig);
      if (!started) {
        throw new Error("Attach failed to start.");
      }
    } catch (err) {
      return {
        ok: false,
        failure: { ...(await classifyRuntimeStartFailure(err)), endpoint },
      };
    }
    await this.useConnectedRuntime(endpoint, connection.followsProject);
    return { ok: true, message: "Attached to runtime." };
  }

  // The workspace project's runtime is asked of trust-runtime at each connection attempt (spec 11 §6.8.0a), so a
  // successful Connect to it leaves `runtime.controlEndpoint` empty and the next attempt follows a restart on
  // another port. Any other runtime is named there (specification 25, section 5.1).
  private async useConnectedRuntime(endpoint: string, followsProject: boolean): Promise<void> {
    await this.useOnlineEndpoint(followsProject ? "" : endpoint);
  }

  // A successful Connect, or selecting a runtime as the run target, points the runtime settings at it: its
  // endpoint, in use, in online mode. An empty endpoint follows the workspace project's own runtime, whose endpoint each
  // connection asks of trust-runtime (spec 11 §6.8.0a). Only values that differ are written.
  async useOnlineEndpoint(endpoint: string): Promise<void> {
    const target = this.runtimeConfigTarget();
    const config = getTrustConfiguration(target);
    const scope = this.runtimeConfigScope(target);
    if (config.get<string>("runtime.controlEndpoint", "").trim() !== endpoint) {
      await config.update("runtime.controlEndpoint", endpoint, scope);
    }
    if (!config.get<boolean>("runtime.controlEndpointEnabled", true)) {
      await config.update("runtime.controlEndpointEnabled", true, scope);
    }
    if (config.get<string>("runtime.mode", "simulate") !== "online") {
      await config.update("runtime.mode", "online", scope);
    }
    this.emitChanged();
  }

  /** Observe the VS Code command without waiting on it. The launch event can arrive before
   * startDebugging settles, and a first toolchain installation has its own clock (§5.10). */
  private async waitForStructuredTextSessionOrCommand(
    launchId: string,
    command: Thenable<boolean>
  ): Promise<SimulatorDirective> {
    let status = "pending";
    let failure: RuntimeStartFailure | undefined;
    void Promise.resolve(command).then(
      (started) => { status = started ? "started" : "failed"; },
      async (error: unknown) => { failure = await classifyRuntimeStartFailure(error); }
    );
    let startedAt = Date.now();
    for (;;) {
      const install = runningToolchainCheck();
      const reply = await this.lifecycle.send({
        kind: "observe", launchId, command: status, failure, installing: !!install,
        timedOut: Date.now() - startedAt >= SIMULATOR_LAUNCH_TIMEOUT_MS,
      });
      if (reply.operation !== "wait") return reply;
      if (install) {
        await install.catch(() => false);
        startedAt = Date.now();
      } else {
        await delay(SESSION_WAIT_POLL_MS);
      }
    }
  }

  private trackStructuredTextSession(session: vscode.DebugSession): void {
    this.sessions.set(structuredTextSessionKey(session), session);
  }

  private untrackStructuredTextSession(session: vscode.DebugSession): void {
    this.sessions.delete(structuredTextSessionKey(session));
    this.ioStates.delete(structuredTextSessionKey(session));
  }

  // A failure belongs to the target it was reported for; selecting another target forgets it.
  clearFailure(): void {
    this.lifecycle.notify({ kind: "clearFailure" });
  }

  private emitChanged(): void {
    this.changeEmitter.fire();
  }

  private emitIoStateChanged(): void {
    this.ioStateChangeEmitter.fire(this.lastIoState);
  }
}

export const runtimeLifecycleService = new RuntimeLifecycleService();

export function registerRuntimeLifecycle(context: vscode.ExtensionContext): void {
  runtimeLifecycleService.register(context);
}

async function withTimeout<T>(
  promise: Thenable<T>,
  timeoutMs: number,
  timeoutMessage: string
): Promise<T> {
  let timer: NodeJS.Timeout | undefined;
  try {
    return await Promise.race([
      promise,
      new Promise<T>((_, reject) => {
        timer = setTimeout(() => reject(new Error(timeoutMessage)), timeoutMs);
      }),
    ]);
  } finally {
    if (timer) {
      clearTimeout(timer);
    }
  }
}

function structuredTextSessionKey(session: vscode.DebugSession): string {
  return session.id ?? session.name;
}

/** The I/O state that the debug adapter's `stIoState` event carries. The adapter writes it as Live Values shows it: values in
 * IEC text, types in capitals, the ADS tags apart (trust-runtime `io/live_rows.rs`, specification 25 §4.3); this keeps
 * only the entries of the event's shape. */
export function normalizeIoState(value: unknown): IoState {
  if (!isRecord(value)) {
    return EMPTY_IO_STATE;
  }
  const entries = (list: unknown): IoState["inputs"] =>
    Array.isArray(list) ? list.filter(isIoEntry) : [];
  return {
    scan: typeof value.scan === "number" && Number.isFinite(value.scan) ? value.scan : undefined,
    inputs: entries(value.inputs),
    outputs: entries(value.outputs),
    memory: entries(value.memory),
    ads: entries(value.ads),
  };
}

function isIoEntry(entry: unknown): entry is IoState["inputs"][number] {
  return isRecord(entry) && typeof entry.address === "string" && typeof entry.value === "string";
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}
