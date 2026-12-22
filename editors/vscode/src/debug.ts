import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";

import { ensureToolchain } from "./toolchain";
import { getBinaryPath } from "./binary";
import { getTrustConfiguration } from "./configuration";
import { launchEndpointProblem, localSimControl } from "./simControl";
import { credentialRefusal, traceLogsParameters } from "./lspCredentials";
import {
  __testCreateDefaultConfigurationAuto,
  __testEnsureConfigurationEntryAuto,
  captureStructuredTextEditor,
  clearSessionProgram,
  DEBUG_TYPE,
  debugChannel,
  ensureConfigurationEntry,
  ensureConfigurationEntryAuto,
  initializeDebugConfigurationState,
  isConfigurationFile,
  markSessionProgram,
  maybeReloadForEditor,
  preferredStructuredTextUri,
  resolveRuntimeControlForFolder,
  runtimeSourceOptions,
  validateConfiguration,
} from "./debug/configuration";
import { compileGate } from "./compileGate";

const LAUNCH_WARN_DELAY_MS = 1500;
const HOT_RELOAD_REQUEST_TIMEOUT_MS = 30000;
const DEBUG_STOP_WAIT_TIMEOUT_MS = 8000;
const DEBUG_STOP_UI_SETTLE_MS = 100;
const TEST_CONTROL_ENDPOINT_OVERRIDE_ENV = "TRUST_UX_DEBUG_CONTROL_ENDPOINT";
const TEST_CONTROL_AUTH_TOKEN_ENV = "TRUST_UX_DEBUG_CONTROL_AUTH_TOKEN";

export type DebugReloadEvent = {
  readonly ok: boolean;
  readonly message?: string;
  readonly gated?: boolean;
};

const debugReloadEmitter = new vscode.EventEmitter<DebugReloadEvent>();
export const onDidDebugReload = debugReloadEmitter.event;

// The debug output channel is user-visible and pasted into issues: its lines name a session or a message, never a
// configuration or a message's arguments or body, which hold control tokens (a launch's `controlAuthToken`, an
// attach's `authToken`; checklist G346).

/** The channel's line for `session` at `event`: its name, type and request. */
export function debugSessionLine(
  event: string,
  session: Pick<vscode.DebugSession, "name" | "type" | "configuration">
): string {
  return `Debug session ${event}: ${session.name} type=${session.type} request=${session.configuration?.request ?? "<none>"}`;
}

/** The channel's text for the Debug Adapter Protocol message `value`: its kind, command or event and sequence number,
 * and a response's success and error text; never its arguments or body. */
export function dapMessageLine(value: unknown): string {
  const message = (value ?? {}) as Record<string, unknown>;
  const parts = [typeof message.type === "string" ? message.type : "message"];
  for (const name of ["command", "event"]) {
    if (typeof message[name] === "string") parts.push(message[name] as string);
  }
  if (typeof message.seq === "number") parts.push(`seq=${message.seq}`);
  if (typeof message.success === "boolean") parts.push(`success=${message.success}`);
  if (typeof message.message === "string" && message.message) parts.push(`message=${JSON.stringify(message.message)}`);
  return parts.join(" ");
}

async function applyLaunchControlEndpoint(
  config: vscode.DebugConfiguration,
  folder: vscode.WorkspaceFolder | undefined,
  allowTestControlEndpointOverride: boolean
): Promise<void> {
  if (config.request !== "launch" || config.controlEndpoint) {
    return;
  }
  const testEndpoint = allowTestControlEndpointOverride
    ? (process.env[TEST_CONTROL_ENDPOINT_OVERRIDE_ENV] ?? "").trim()
    : "";
  if (testEndpoint) {
    config.controlEndpoint = testEndpoint;
    const testToken = (process.env[TEST_CONTROL_AUTH_TOKEN_ENV] ?? "").trim();
    if (testToken) {
      config.controlAuthToken = testToken;
    }
    return;
  }
  const sim = await localSimControl(folder?.uri.fsPath);
  if (sim) {
    config.controlEndpoint = sim.endpoint;
    config.controlAuthToken = sim.authToken;
  } else if (traceLogsParameters()) {
    // The simulator's control token was refused, since the trace would log it: the launch stops here instead of
    // starting the simulator on the adapter's default endpoint without a token (specification 25 §6.4).
    throw credentialRefusal();
  }
}

function remoteAttachDebugSessionName(endpoint: string | undefined): string {
  const label = shortDebugEndpointLabel(endpoint);
  return label ? `truST Remote (${label})` : "truST Remote";
}

function shortDebugEndpointLabel(endpoint: string | undefined): string {
  const text = endpoint?.trim();
  if (!text) {
    return "";
  }
  if (text.startsWith("tcp://")) {
    try {
      return new URL(text).host || text;
    } catch {
      return text;
    }
  }
  if (text.startsWith("unix://")) {
    return "local control socket";
  }
  return text;
}

function withTimeout<T>(
  operation: () => Thenable<T>,
  timeoutMs: number,
  message: string
): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return new Promise<T>((resolve, reject) => {
    timer = setTimeout(() => reject(new Error(message)), timeoutMs);
    void Promise.resolve().then(operation).then(
      (value) => {
        if (timer) {
          clearTimeout(timer);
        }
        resolve(value);
      },
      (error) => {
        if (timer) {
          clearTimeout(timer);
        }
        reject(error);
      }
    );
  });
}

// Same, for a DAP message (the launch request carries the config under `arguments`).
type LaunchFallbackState = {
  seenLaunch: boolean;
  fallbackTimer?: NodeJS.Timeout;
};

const launchFallbackState = new Map<string, LaunchFallbackState>();
const structuredTextSessions = new Map<string, vscode.DebugSession>();

type IoCommandArgs = {
  address?: string;
  value?: string;
};

export type IoDebugAction = "write" | "force" | "release";

export interface IoDebugRequestSession {
  customRequest(command: string, args?: unknown): Thenable<unknown>;
}

type ExpressionCommandArgs = {
  expression?: string;
  value?: string;
};

function structuredTextSessionKey(session: vscode.DebugSession): string {
  return session.id ?? session.name;
}

function structuredTextSession(): vscode.DebugSession | undefined {
  const active = vscode.debug.activeDebugSession;
  if (active && active.type === DEBUG_TYPE) {
    return active;
  }
  for (const session of structuredTextSessions.values()) {
    return session;
  }
  return undefined;
}

function sameDebugSession(
  left: vscode.DebugSession | undefined,
  right: vscode.DebugSession
): boolean {
  if (!left) {
    return false;
  }
  if (left.id && right.id) {
    return left.id === right.id;
  }
  return left.name === right.name && left.type === right.type;
}

async function waitForStructuredTextSessionTerminated(
  session: vscode.DebugSession,
  timeoutMs = DEBUG_STOP_WAIT_TIMEOUT_MS
): Promise<boolean> {
  return new Promise((resolve) => {
    const finish = (ok: boolean) => {
      clearTimeout(timer);
      disposable.dispose();
      resolve(ok);
    };
    const timer = setTimeout(() => finish(false), timeoutMs);
    const disposable = vscode.debug.onDidTerminateDebugSession((terminated) => {
      if (sameDebugSession(terminated, session)) {
        finish(true);
      }
    });
  });
}

function normalizeIoCommandArgs(args: unknown[]): IoCommandArgs {
  const first = args[0];
  if (first && typeof first === "object") {
    const typed = first as { address?: unknown; value?: unknown };
    return {
      address:
        typeof typed.address === "string" ? typed.address.trim() : undefined,
      value: typeof typed.value === "string" ? typed.value : undefined,
    };
  }
  return {
    address: typeof first === "string" ? first.trim() : undefined,
    value: typeof args[1] === "string" ? args[1] : undefined,
  };
}

function normalizeExpressionCommandArgs(args: unknown[]): ExpressionCommandArgs {
  const first = args[0];
  if (first && typeof first === "object") {
    const typed = first as {
      expression?: unknown;
      address?: unknown;
      value?: unknown;
    };
    const expression =
      typeof typed.expression === "string"
        ? typed.expression.trim()
        : typeof typed.address === "string"
          ? typed.address.trim()
          : undefined;
    return {
      expression,
      value: typeof typed.value === "string" ? typed.value : undefined,
    };
  }
  return {
    expression: typeof first === "string" ? first.trim() : undefined,
    value: typeof args[1] === "string" ? args[1] : undefined,
  };
}

export async function __testSendIoDebugRequest(
  session: IoDebugRequestSession,
  action: IoDebugAction,
  address: string,
  value?: string
): Promise<void> {
  await sendIoDebugRequest(session, action, address, value);
}

// Each request goes to the adapter once: the adapter sends a write again while the runtime is
// busy (specification 13, "setVariable and setExpression"), and its answer is the one shown.
async function sendIoDebugRequest(
  session: IoDebugRequestSession,
  action: IoDebugAction,
  address: string,
  value?: string
): Promise<void> {
  switch (action) {
    case "write":
      await session.customRequest("stIoWrite", {
        address,
        value: value ?? "FALSE",
      });
      return;
    case "force":
      await session.customRequest("stIoForce", {
        address,
        value: value ?? "FALSE",
      });
      return;
    case "release":
      await session.customRequest("stIoRelease", { address });
      return;
  }
}

async function sleep(ms: number): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, ms));
}

function resolveAdapterCommand(
  config: vscode.WorkspaceConfiguration,
  context: vscode.ExtensionContext
): string {
  return getBinaryPath(context, "trust-debug", "debug.adapter.path");
}

async function ensureAdapterCommand(
  config: vscode.WorkspaceConfiguration,
  context: vscode.ExtensionContext
): Promise<string | undefined> {
  const command = resolveAdapterCommand(config, context);

  if (path.isAbsolute(command) && !fs.existsSync(command)) {
    void vscode.window
      .showErrorMessage(
        `Structured Text debug adapter not found at '${command}'. ` +
          `Install the extension from the Marketplace or set trust.debugAdapter.executablePath.`,
        "Open Settings"
      )
      .then((choice) => {
        if (choice === "Open Settings") {
          void vscode.commands.executeCommand(
            "workbench.action.openSettings",
            "trust.debugAdapter.executablePath"
          );
        }
      });
    return undefined;
  }

  return command;
}

function adapterEnv(
  config: vscode.WorkspaceConfiguration
): Record<string, string> {
  const overrides =
    config.get<Record<string, string>>("debug.adapter.env") ?? {};
  return {
    ...(process.env as Record<string, string>),
    ...overrides,
  };
}

class StructuredTextDebugAdapterFactory
  implements vscode.DebugAdapterDescriptorFactory, vscode.Disposable
{
  constructor(private readonly context: vscode.ExtensionContext) {}

  dispose(): void {
    // No resources to dispose yet.
  }

  createDebugAdapterDescriptor(
    _session: vscode.DebugSession
  ): vscode.ProviderResult<vscode.DebugAdapterDescriptor> {
    const config = getTrustConfiguration();
    debugChannel().appendLine("createDebugAdapterDescriptor called");
    return ensureAdapterCommand(config, this.context).then((command) => {
      if (!command) {
        debugChannel().appendLine(
          "No debug adapter command resolved; aborting session."
        );
        return undefined;
      }
      debugChannel().appendLine(`Launching adapter: ${command}`);
      const args = config.get<string[]>("debug.adapter.args") ?? [];
      const options: vscode.DebugAdapterExecutableOptions = {
        env: adapterEnv(config),
      };
      return new vscode.DebugAdapterExecutable(command, args, options);
    });
  }
}

class StructuredTextDebugConfigurationProvider
  implements vscode.DebugConfigurationProvider
{
  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly allowTestControlEndpointOverride: boolean,
    private readonly ensureToolchain: () => Promise<boolean>
  ) {}

  provideDebugConfigurations(
    _folder: vscode.WorkspaceFolder | undefined,
    _token?: vscode.CancellationToken
  ): vscode.ProviderResult<vscode.DebugConfiguration[]> {
    return [
      {
        type: DEBUG_TYPE,
        request: "launch",
        name: "truST Simulator",
        program: "${file}",
        internalConsoleOptions: "neverOpen",
      },
    ];
  }

  async resolveDebugConfiguration(
    folder: vscode.WorkspaceFolder | undefined,
    config: vscode.DebugConfiguration
  ): Promise<vscode.DebugConfiguration | null | undefined> {
    if (!config.type && !config.request && !config.name) {
      config.type = DEBUG_TYPE;
      config.request = "launch";
      config.name = "truST Simulator";
    }

    if (!config.type) {
      config.type = DEBUG_TYPE;
    }
    if (!config.request) {
      config.request = "launch";
    }
    if (!config.name) {
      config.name = "truST Simulator";
    }

    if (config.request === "attach") {
      if (!config.endpoint) {
        const control = await resolveRuntimeControlForFolder(
          getBinaryPath(this.context, "trust-runtime", "runtime.cli.path"),
          folder
        );
        if (!control.ok) {
          vscode.window.showErrorMessage(control.message);
          return null;
        }
        config.endpoint = control.value.endpoint;
        if (control.value.authToken && !config.authToken) {
          config.authToken = control.value.authToken;
        }
      }
      // The options the configuration does not carry come from the settings of the session's folder: an attach that
      // Connect starts already names its runtime's folder (G347), and an explicit launch configuration wins.
      for (const [key, value] of Object.entries(runtimeSourceOptions(folder?.uri))) {
        if (config[key] === undefined) {
          config[key] = value;
        }
      }
    } else {
      if (!config.program) {
        const configUri = await ensureConfigurationEntryAuto();
        if (!configUri) {
          return null;
        }
        config.program = configUri.fsPath;
      } else {
        const programUri = vscode.Uri.file(config.program);
        if (!(await isConfigurationFile(programUri))) {
          const configUri = await ensureConfigurationEntryAuto();
          if (!configUri) {
            return null;
          }
          config.program = configUri.fsPath;
        }
      }
      // The launch builds the program compiled (specification 44 NX-16): the toolchain is
      // installed first when none is (§4.6).
      await this.ensureToolchain();
    }

    if (!config.cwd && folder) {
      config.cwd = folder.uri.fsPath;
    }

    // Pin the launch session's control server to a known per-workspace endpoint + a random
    // per-session token (the adapter already starts a control server on launch). This lets the
    // Network Canvas reach the live simulator for comm.schema/apply + fleet.topology with write
    // access, and avoids two workspaces colliding on one default socket. Explicit user configs win.
    //
    // Test-mode evidence runners can override the endpoint to force a real TCP bind conflict for
    // ERR-04. This is intentionally not a user setting: production/dev users keep the normal
    // per-workspace Unix socket.
    await applyLaunchControlEndpoint(
      config,
      folder,
      this.allowTestControlEndpointOverride
    );

    debugChannel().appendLine(
      `Resolved debug config: type=${config.type} request=${config.request} program=${config.program ?? "<none>"} cwd=${config.cwd ?? "<none>"}`
    );

    return config;
  }

  resolveDebugConfigurationWithSubstitutedVariables(
    _folder: vscode.WorkspaceFolder | undefined,
    config: vscode.DebugConfiguration
  ): vscode.DebugConfiguration | null | undefined {
    debugChannel().appendLine(
      `Resolved debug config (substituted): type=${config.type} request=${config.request} program=${config.program ?? "<none>"} cwd=${config.cwd ?? "<none>"}`
    );
    return config;
  }
}

/** Why the adapter refused a launch, by the start of the Simulator that made it (`simulatorLaunchId`). */
const refusedLaunches = new Map<string, string>();

class StructuredTextDebugAdapterTrackerFactory
  implements vscode.DebugAdapterTrackerFactory
{
  createDebugAdapterTracker(
    session: vscode.DebugSession
  ): vscode.ProviderResult<vscode.DebugAdapterTracker> {
    if (session.type !== DEBUG_TYPE) {
      return undefined;
    }
    const interestingCommands = new Set([
      "initialize",
      "launch",
      "configurationDone",
      "setBreakpoints",
      "threads",
      "stackTrace",
      "scopes",
      "variables",
      "continue",
      "pause",
      "disconnect",
    ]);
    const interestingEvents = new Set([
      "initialized",
      "stopped",
      "continued",
      "terminated",
      "exited",
      "output",
    ]);
    const sessionId = session.id ?? session.name;
    const state: LaunchFallbackState = {
      seenLaunch: false,
    };
    launchFallbackState.set(sessionId, state);
    const channel = debugChannel();
    channel.appendLine(`Debug adapter tracker attached: ${session.name}`);
    return {
      onWillReceiveMessage: (message) => {
        channel.appendLine(`[DAP <-] ${dapMessageLine(message)}`);
        const command = (message as { command?: string }).command;
        if (command && interestingCommands.has(command)) {
          channel.appendLine(`[DAP <-] ${command}`);
        }
        if (command === "launch") {
          state.seenLaunch = true;
        }
      },
      onDidSendMessage: (message) => {
        channel.appendLine(`[DAP ->] ${dapMessageLine(message)}`);
        const answer = message as { type?: string; command?: string; success?: boolean; message?: string };
        const launch: unknown = session.configuration.simulatorLaunchId;
        if (answer.command === "launch" && answer.success === false && typeof launch === "string") {
          refusedLaunches.set(launch, answer.message ?? "");
        }
        const event = (message as { event?: string }).event;
        if (event && interestingEvents.has(event)) {
          channel.appendLine(`[DAP ->] event ${event}`);
        }
        if (event === "initialized" && !state.fallbackTimer) {
          state.fallbackTimer = setTimeout(() => {
            const current = launchFallbackState.get(sessionId);
            if (!current || current.seenLaunch) {
              return;
            }
            channel.appendLine(
              "[DAP] launch not seen after initialized; waiting for VS Code"
            );
          }, LAUNCH_WARN_DELAY_MS);
        }
      },
      onError: (error) => {
        channel.appendLine(`[DAP] error: ${error}`);
      },
      onExit: (code, signal) => {
        channel.appendLine(
          `[DAP] exit: code=${code ?? "<none>"} signal=${signal ?? "<none>"}`
        );
        const current = launchFallbackState.get(sessionId);
        if (current?.fallbackTimer) {
          clearTimeout(current.fallbackTimer);
        }
        launchFallbackState.delete(sessionId);
      },
    };
  }
}

export function registerDebugAdapter(
  context: vscode.ExtensionContext
): void {
  initializeDebugConfigurationState(context.workspaceState);
  captureStructuredTextEditor(vscode.window.activeTextEditor);

  const factory = new StructuredTextDebugAdapterFactory(context);
  context.subscriptions.push(
    vscode.debug.registerDebugAdapterDescriptorFactory(DEBUG_TYPE, factory)
  );
  context.subscriptions.push(factory);
  debugChannel().appendLine("Structured Text debug adapter factory registered.");

  const provider = new StructuredTextDebugConfigurationProvider(
    context,
    context.extensionMode === vscode.ExtensionMode.Test,
    () => ensureToolchain(context)
  );
  context.subscriptions.push(
    vscode.debug.registerDebugConfigurationProvider(DEBUG_TYPE, provider)
  );
  context.subscriptions.push(
    vscode.debug.registerDebugConfigurationProvider(
      DEBUG_TYPE,
      provider,
      vscode.DebugConfigurationProviderTriggerKind.Dynamic
    )
  );

  const trackerFactory = new StructuredTextDebugAdapterTrackerFactory();
  const active = vscode.debug.activeDebugSession;
  if (active?.type === DEBUG_TYPE) {
    structuredTextSessions.set(structuredTextSessionKey(active), active);
  }
  context.subscriptions.push(
    vscode.debug.registerDebugAdapterTrackerFactory(DEBUG_TYPE, trackerFactory)
  );

  context.subscriptions.push(
    vscode.debug.onDidStartDebugSession((session) => {
      debugChannel().appendLine(debugSessionLine("started", session));
      if (session.type === DEBUG_TYPE) {
        structuredTextSessions.set(structuredTextSessionKey(session), session);
        markSessionProgram(session);
      }
    })
  );

  context.subscriptions.push(
    vscode.debug.onDidTerminateDebugSession((session) => {
      debugChannel().appendLine(debugSessionLine("terminated", session));
      if (session.type === DEBUG_TYPE) {
        const sessionId = session.id ?? session.name;
        const current = launchFallbackState.get(sessionId);
        if (current?.fallbackTimer) {
          clearTimeout(current.fallbackTimer);
        }
        structuredTextSessions.delete(structuredTextSessionKey(session));
        launchFallbackState.delete(sessionId);
        clearSessionProgram(session);
      }
    })
  );

  context.subscriptions.push(
    vscode.debug.onDidChangeActiveDebugSession((session) => {
      if (session) {
        debugChannel().appendLine(
          `Debug session active: ${session.name} type=${session.type}`
        );
      } else {
        debugChannel().appendLine("Debug session active: <none>");
      }
    })
  );

  context.subscriptions.push(
    vscode.window.onDidChangeActiveTextEditor((editor) => {
      captureStructuredTextEditor(editor);
      void maybeReloadForEditor(editor);
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.start",
      async (programOverride?: string | vscode.Uri, simulatorLaunchId?: string, project?: string) => {
        // The Simulator's lifecycle shows, with the Simulator, why a start that it made did not happen; a start by
        // this command alone says it here.
        const refuse = (reason: string): false => {
          if (simulatorLaunchId) {
            throw new Error(reason);
          }
          void vscode.window.showErrorMessage(reason);
          return false;
        };
        let programUri: vscode.Uri | undefined;
        let folder: vscode.WorkspaceFolder | undefined;

        if (typeof programOverride === "string" && programOverride.trim()) {
          programUri = vscode.Uri.file(programOverride);
        } else if (programOverride instanceof vscode.Uri) {
          programUri = programOverride;
        }

        if (programUri) {
          if (!(await isConfigurationFile(programUri))) {
            return refuse("Debugging requires a CONFIGURATION entry file.");
          }
        } else {
          programUri = await ensureConfigurationEntryAuto(project, refuse);
          if (!programUri) {
            return false;
          }
        }

        folder = vscode.workspace.getWorkspaceFolder(programUri);
        if (!folder) {
          folder = vscode.workspace.workspaceFolders?.[0];
        }

        // The language server decides whether the project's problems let a debug session start
        // (`trust-lsp.compileGate`, the sidebar's rule). A start that names its project has just compiled it from its
        // files, which Problems can lag behind (specification 25 §6.6).
        const debugRefusal = project ? undefined : (await compileGate()).reasons.debug;
        if (debugRefusal) {
          return refuse(debugRefusal);
        }
        if (!(await validateConfiguration(programUri, refuse))) {
          return false;
        }

        const program = programUri.fsPath;
        debugChannel().appendLine(`Start debugging command: program=${program}`);

        const runtimeOptions = runtimeSourceOptions(programUri);
        const config: vscode.DebugConfiguration = {
          type: DEBUG_TYPE,
          request: "launch",
          name: "truST Simulator",
          ...(simulatorLaunchId ? { simulatorLaunchId } : {}),
          program,
          internalConsoleOptions: "neverOpen",
          ...runtimeOptions,
        };

        if (folder) {
          config.cwd = folder.uri.fsPath;
        }
        await applyLaunchControlEndpoint(
          config,
          folder,
          context.extensionMode === vscode.ExtensionMode.Test
        );
        const launchEndpointError = await launchEndpointProblem(
          config.controlEndpoint
        );
        if (launchEndpointError) {
          throw new Error(launchEndpointError);
        }

        const pendingTimer = setTimeout(() => {
          const active = vscode.debug.activeDebugSession;
          debugChannel().appendLine(
            `startDebugging still pending after 5s: active=${active?.name ?? "<none>"} type=${active?.type ?? "<none>"} request=${config.request ?? "<none>"}`
          );
        }, 5000);
        try {
          const started = await vscode.debug.startDebugging(folder, config);
          clearTimeout(pendingTimer);
          debugChannel().appendLine(
            `startDebugging result: ${started} folder=${folder?.name ?? "<none>"} request=${config.request ?? "<none>"}`
          );
          const refused = simulatorLaunchId ? refusedLaunches.get(simulatorLaunchId) : undefined;
          return !started && refused ? refuse(refused) : started;
        } catch (err: unknown) {
          clearTimeout(pendingTimer);
          debugChannel().appendLine(
            `startDebugging error: ${err instanceof Error ? err.message : String(err)} folder=${folder?.name ?? "<none>"} request=${config.request ?? "<none>"}`
          );
          throw err;
        } finally {
          refusedLaunches.delete(simulatorLaunchId ?? "");
        }
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("trust-lsp.debug.attach", async () => {
      const folder = vscode.workspace.workspaceFolders?.[0];
      const control = await resolveRuntimeControlForFolder(
        getBinaryPath(context, "trust-runtime", "runtime.cli.path"),
        folder
      );
      if (!control.ok) {
        vscode.window.showErrorMessage(control.message);
        return false;
      }
      const runtimeOptions = runtimeSourceOptions();
      const config: vscode.DebugConfiguration = {
        type: DEBUG_TYPE,
        request: "attach",
        name: remoteAttachDebugSessionName(control.value.endpoint),
        endpoint: control.value.endpoint,
        authToken: control.value.authToken,
        internalConsoleOptions: "neverOpen",
        ...runtimeOptions,
      };
      if (folder) {
        config.cwd = folder.uri.fsPath;
      }
      return vscode.debug.startDebugging(folder, config);
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("trust-lsp.debug.stop", async (sessionId?: string) => {
      // An explicit session can end between the click and this command. Never substitute the active session.
      const session = sessionId === undefined ? structuredTextSession() : structuredTextSessions.get(sessionId);
      if (!session) {
        return false;
      }
      const terminated = waitForStructuredTextSessionTerminated(session);
      // VS Code can reject Stop with Canceled even while it ends that session. Its termination event is authoritative,
      // including when the stop promise is still settling.
      let failure: unknown;
      void Promise.resolve(vscode.debug.stopDebugging(session)).catch((error: unknown) => { failure = error; });
      const stopped = await terminated;
      if (stopped) {
        await sleep(DEBUG_STOP_UI_SETTLE_MS);
      } else if (failure) {
        throw failure;
      }
      return stopped;
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.io.write",
      async (...args: unknown[]) => {
        const { address, value } = normalizeIoCommandArgs(args);
        if (!address) {
          throw new Error("Missing I/O address.");
        }
        const session = structuredTextSession();
        if (!session) {
          throw new Error("No active Structured Text debug session.");
        }
        await sendIoDebugRequest(session, "write", address, value);
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.io.force",
      async (...args: unknown[]) => {
        const { address, value } = normalizeIoCommandArgs(args);
        if (!address) {
          throw new Error("Missing I/O address.");
        }
        const session = structuredTextSession();
        if (!session) {
          throw new Error("No active Structured Text debug session.");
        }
        await sendIoDebugRequest(session, "force", address, value);
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.io.release",
      async (...args: unknown[]) => {
        const { address } = normalizeIoCommandArgs(args);
        if (!address) {
          throw new Error("Missing I/O address.");
        }
        const session = structuredTextSession();
        if (!session) {
          throw new Error("No active Structured Text debug session.");
        }
        await sendIoDebugRequest(session, "release", address);
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.expr.write",
      async (...args: unknown[]) => {
        const { expression, value } = normalizeExpressionCommandArgs(args);
        if (!expression) {
          throw new Error("Missing expression.");
        }
        const session = structuredTextSession();
        if (!session) {
          throw new Error("No active Structured Text debug session.");
        }
        await session.customRequest("setExpression", {
          expression,
          value: value ?? "FALSE",
        });
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.expr.force",
      async (...args: unknown[]) => {
        const { expression, value } = normalizeExpressionCommandArgs(args);
        if (!expression) {
          throw new Error("Missing expression.");
        }
        const session = structuredTextSession();
        if (!session) {
          throw new Error("No active Structured Text debug session.");
        }
        await session.customRequest("setExpression", {
          expression,
          value: `force: ${value ?? "FALSE"}`,
        });
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.expr.release",
      async (...args: unknown[]) => {
        const { expression } = normalizeExpressionCommandArgs(args);
        if (!expression) {
          throw new Error("Missing expression.");
        }
        const session = structuredTextSession();
        if (!session) {
          throw new Error("No active Structured Text debug session.");
        }
        await session.customRequest("setExpression", {
          expression,
          value: "release",
        });
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand(
      "trust-lsp.debug.ensureConfiguration",
      async () => {
        await ensureConfigurationEntry();
      }
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("trust-lsp.debug.reload", async () => {
      const session = vscode.debug.activeDebugSession;
      if (!session || session.type !== DEBUG_TYPE) {
        const message = "No active Structured Text debug session to update.";
        vscode.window.showErrorMessage(
          message
        );
        return { ok: false, message };
      }
      // Problems decides alone here: the sidebar's Update adds the last Compile (specification 25 §6.6).
      const gateReason = (await compileGate()).reasons.update ?? undefined;
      if (gateReason) {
        vscode.window.showWarningMessage(gateReason);
        debugReloadEmitter.fire({ ok: false, message: gateReason, gated: true });
        return { ok: false, message: gateReason, gated: true };
      }

      const config = session.configuration ?? {};
      const program =
        typeof config.program === "string" ? config.program : undefined;
      const preferred = preferredStructuredTextUri();
      const activeFile = preferred?.fsPath;

      try {
        const target =
          program && program.trim().length > 0
            ? vscode.Uri.file(program)
            : preferred;
        const runtimeOptions = runtimeSourceOptions(target);
        await withTimeout(
          () => session.customRequest("stReload", {
            program: program ?? activeFile,
            ...runtimeOptions,
          }),
          HOT_RELOAD_REQUEST_TIMEOUT_MS,
          "Update running simulation timed out. The simulator may still be busy; try again or restart it."
        );
        debugReloadEmitter.fire({ ok: true });
        return { ok: true };
      } catch (err) {
        // The debug adapter answers a failed reload with its summary (specification 25 §6.3).
        const message = (err instanceof Error ? err.message : String(err)).trim();
        vscode.window.showErrorMessage(`Update failed: ${message}`);
        debugReloadEmitter.fire({ ok: false, message });
        return { ok: false, message };
      }
    })
  );
}

export {
  __testCreateDefaultConfigurationAuto,
  __testEnsureConfigurationEntryAuto,
};
