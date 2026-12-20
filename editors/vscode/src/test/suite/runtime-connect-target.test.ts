// Specification 25, section 5.1: Connect changes the run target only when it succeeds, a failed Connect stays on the
// runtime's node with its recovery, a runtime that answers but keeps debugging disabled is the selected target that
// Live Values explains, and the Target picker offers the workspace project's own runtime while it answers. The runtime
// is a fake control endpoint that answers as trust-runtime does, at the endpoint the workspace project's runtime.toml
// names, so it is the project's own runtime started outside VS Code; the lifecycle, Devices & Connections, the side
// panel, the status bar and Live Values are the extension's own.
import * as assert from "assert";
import * as fs from "fs";
import * as net from "net";
import * as os from "os";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import * as vscode from "vscode";

import { getTrustConfiguration } from "../../configuration";
import { controllerModel } from "../../controllerBar";
import { harness as lifecycleHarness } from "./runtime-lifecycle-observation.test";
import { projectRequest } from "../../projectRequest";
import { resolveHmiRunTarget } from "../../hmiBuilder/editor/runTarget";
import { buildGraph } from "../../networkCanvas/webview/layout";
import type { NCGraph, NCRuntime } from "../../networkCanvas/webview/types";
import { getControlAuthToken, setControlAuthToken } from "../../runtimeAuth";
import { statusText } from "../../runtimeControls";
import { OnlineStatusReport, runtimeLifecycleService } from "../../runtimeLifecycle";
import { getSelectedRuntimeId, setSelectedRuntimeId } from "../../selectedRuntime";
import { selectRunTarget } from "../../runTargetSelection";
import { SIMULATOR_RUNTIME_ID } from "../../trustHomeModel";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: Record<string, unknown>) => any;
};
const { buildSync } = require("esbuild") as {
  buildSync(options: Record<string, unknown>): void;
};

const EXTENSION_ROOT = path.resolve(__dirname, "..", "..", "..");
// Made up for this test; the project's runtime.toml names the same token.
const TOKEN = "connect-target-test-token";
// Connect's text for a runtime that needs a token none was stored for (spec 25 section 5.6: distinct missing-token text).
const MISSING_TOKEN = "No auth token provided — this runtime requires one.";
const RUNTIME_SETTINGS = ["runtime.controlEndpoint", "runtime.controlEndpointEnabled", "runtime.mode"] as const;
// The Target picker's entry for the workspace project's own runtime (specification 25, section 5.1), named by the resource
// name of the project's runtime.toml, as every runtime has its own name.
const PROJECT_ID = "project";
const PROJECT_LABEL = "Cpu";

interface FakeRuntime {
  readonly endpoint: string;
  /** How the extension names the runtime: its host and port. */
  readonly hostPort: string;
  /** The kinds of the requests it was sent with the right token, in order. */
  readonly requests: string[];
  /** The modes of the `restart` requests it was sent, in order. */
  readonly restarts: string[];
  close(): Promise<void>;
}

/**
 * The tank example's runtime as a control endpoint that answers as trust-runtime does: one JSON request per line, one
 * reply per request (control.rs). It requires TOKEN: a request without it gets `missing_auth_token`, a wrong one
 * `invalid_auth_token` (spec 11, section 6.9.6). `status` returns the runtime's state, the fields of the status annex
 * (control-studio-runtime-protocol.md E1.3), `debug_enabled = false` as the example configures it unless `debugEnabled`
 * is set, and the `access` of the primary token (Admin, control.rs); `io.read` answers one published scan, as the shared
 * request pipeline does (`trust_runtime_services::live_values::io_requests`); `shutdown` is accepted and changes
 * nothing, and so is `restart`, whose mode it records and which it answers `restart queued` as trust-runtime does; any
 * other request is unsupported.
 */
async function startFakeRuntime(options: { debugEnabled?: boolean } = {}): Promise<FakeRuntime> {
  const sockets = new Set<net.Socket>();
  const requests: string[] = [];
  const restarts: string[] = [];
  const answer = (request: {
    id?: number;
    type?: string;
    auth?: string;
    params?: { mode?: string };
  }): Record<string, unknown> => {
    const id = request.id ?? 0;
    if (request.auth !== TOKEN) {
      return request.auth === undefined
        ? { id, ok: false, error: "missing auth token", error_code: "missing_auth_token" }
        : { id, ok: false, error: "invalid auth token", error_code: "invalid_auth_token" };
    }
    requests.push(request.type ?? "");
    if (request.type === "shutdown") {
      return { id, ok: true, result: {} };
    }
    if (request.type === "restart") {
      restarts.push(request.params?.mode ?? "");
      return { id, ok: true, result: { status: "restart queued" } };
    }
    if (request.type === "io.read") {
      // Each value in the runtime's own text, which the language server shows as IEC text (specification 25 §4.3).
      return {
        id,
        ok: true,
        result: {
          snapshot: {
            inputs: [{ address: "%IX0.0", forced: false, name: "StartButton", value: "Bool(true)", valueType: "BOOL" }],
            memory: [],
            outputs: [{ address: "%QX0.0", forced: false, name: "Pump", value: "Bool(false)", valueType: "BOOL" }],
            scan: 7,
          },
        },
      };
    }
    if (request.type !== "status") {
      return { id, ok: false, error: "unsupported request" };
    }
    return {
      id,
      ok: true,
      result: {
        state: "running",
        resource: "Cpu",
        // Every truST runtime stays reachable when its program stops (specification 34 STATE-08).
        program_control: "keeps_control",
        runtime_id: "connect-target-test-runtime",
        debug_enabled: options.debugEnabled ?? false,
        session_epoch: 1,
        simulation_enabled: true,
        simulation_only_io: true,
        simulated: true,
        simulation_time_scale: 1,
        simulation_achieved_time_scale: null,
        simulation_speed_text: "",
        simulation_speed_behind: false,
        program_revision: `sha256:${"0".repeat(64)}`,
        tasks: [{ name: "MainTask", interval_ms: 100 }],
        cycle_interval_ms: 100,
        access: { role: "admin", io: { write: true, force: true, release: true }, reason: null },
      },
    };
  };
  const server = net.createServer((socket) => {
    sockets.add(socket);
    socket.on("close", () => sockets.delete(socket));
    socket.on("error", () => undefined);
    let buffer = "";
    socket.on("data", (chunk) => {
      buffer += chunk.toString("utf8");
      for (let newline = buffer.indexOf("\n"); newline >= 0; newline = buffer.indexOf("\n")) {
        const line = buffer.slice(0, newline).trim();
        buffer = buffer.slice(newline + 1);
        if (line) {
          socket.write(`${JSON.stringify(answer(JSON.parse(line)))}\n`);
        }
      }
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const port = (server.address() as net.AddressInfo).port;
  return {
    endpoint: `tcp://127.0.0.1:${port}`,
    hostPort: `127.0.0.1:${port}`,
    requests,
    restarts,
    close: async () => {
      sockets.forEach((socket) => socket.destroy());
      await new Promise<void>((resolve) => server.close(() => resolve()));
    },
  };
}

/** The tank example's project at the workspace root, whose runtime is the fake: Devices & Connections reads it there. */
function writeRootProject(root: string, endpoint: string): () => void {
  const files: Record<string, string> = {
    "runtime.toml": [
      "[bundle]", "version = 1", "",
      "[resource]", 'name = "Cpu"', "cycle_interval_ms = 100", "",
      "[runtime.control]", `endpoint = "${endpoint}"`, `auth_token = "${TOKEN}"`, 'mode = "production"', "debug_enabled = false", "",
      "[runtime.log]", 'level = "info"', "",
      "[runtime.retain]", 'mode = "none"', "save_interval_ms = 1000", "",
      "[runtime.watchdog]", "enabled = false", "timeout_ms = 5000", 'action = "halt"', "",
      "[runtime.fault]", 'policy = "halt"', "",
      "[runtime.web]", "enabled = false", 'listen = "127.0.0.1:8080"', 'auth = "local"', "tls = false", "",
      "[runtime.tls]", 'mode = "disabled"', "",
    ].join("\n"),
    "io.toml": '[io]\ndriver = "simulated"\nparams = {}\n',
    "trust-lsp.toml": '[project]\ninclude_paths = ["src"]\n',
  };
  const previous = new Map<string, string | undefined>();
  for (const [name, text] of Object.entries(files)) {
    const file = path.join(root, name);
    previous.set(file, fs.existsSync(file) ? fs.readFileSync(file, "utf8") : undefined);
    fs.writeFileSync(file, text);
  }
  return () => {
    for (const [file, text] of previous) {
      if (text === undefined) {
        fs.rmSync(file, { force: true });
      } else {
        fs.writeFileSync(file, text);
      }
    }
  };
}

interface TargetState {
  readonly settings: Record<string, unknown>;
  readonly selected: string;
  readonly statusBar: string;
}

/** The run target as the user sees it: the runtime settings, the selected target and the status bar. */
async function targetState(folder: vscode.WorkspaceFolder): Promise<TargetState> {
  const config = getTrustConfiguration(folder.uri);
  return {
    settings: Object.fromEntries(RUNTIME_SETTINGS.map((key) => [key, config.get<unknown>(key)])),
    selected: getSelectedRuntimeId(),
    statusBar: await statusBarText(),
  };
}

/** The status bar's text, after the controller bar of the selected target was read again (specification 25 §6.9). */
async function statusBarText(): Promise<string> {
  await controllerModel.refresh();
  return (await statusText(await runtimeLifecycleService.snapshot(), controllerModel.current())).text;
}

async function waitFor<T>(what: string, read: () => T | undefined | false | Promise<T | undefined | false>): Promise<T> {
  const deadline = Date.now() + 30_000;
  for (;;) {
    const value = await read();
    if (value) {
      return value;
    }
    if (Date.now() > deadline) {
      throw new Error(`Timed out waiting for ${what}.`);
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

interface CapturedPanel {
  readonly viewType: string;
  readonly posted: unknown[];
  /** A message from the webview to the extension, as the real webview sends it. */
  receive(message: unknown): void;
  /** Hides or shows the panel, as another editor tab in front of it, or a click on its own tab, does. */
  setVisible(visible: boolean): void;
  dispose(): void;
}

/** Lets the extension's real panels post into memory instead of a webview. */
function captureWebviewPanels(): { readonly panels: CapturedPanel[]; restore(): void } {
  const create = vscode.window.createWebviewPanel;
  const panels: CapturedPanel[] = [];
  (vscode.window as any).createWebviewPanel = (viewType: string) => {
    const posted: unknown[] = [];
    const receivers: Array<(message: unknown) => void> = [];
    const viewStates: Array<(event: { webviewPanel: unknown }) => void> = [];
    const disposers: Array<() => void> = [];
    const none = new vscode.Disposable(() => undefined);
    const dispose = () => disposers.splice(0).forEach((listener) => listener());
    const panel = {
      viewType,
      visible: true,
      active: true,
      webview: {
        html: "",
        options: {},
        cspSource: "vscode-webview://connect-target-test",
        asWebviewUri: (uri: vscode.Uri) => uri,
        postMessage: async (message: unknown) => {
          posted.push(message);
          return true;
        },
        onDidReceiveMessage: (listener: (message: unknown) => void) => {
          receivers.push(listener);
          return none;
        },
      },
      reveal: () => undefined,
      onDidDispose: (listener: () => void) => {
        disposers.push(listener);
        return none;
      },
      onDidChangeViewState: (listener: (event: { webviewPanel: unknown }) => void) => {
        viewStates.push(listener);
        return none;
      },
      dispose,
    };
    panels.push({
      viewType,
      posted,
      receive: (message) => receivers.forEach((listener) => listener(message)),
      setVisible: (visible) => {
        panel.visible = visible;
        panel.active = visible;
        viewStates.forEach((listener) => listener({ webviewPanel: panel }));
      },
      dispose,
    });
    return panel;
  };
  return {
    panels,
    restore: () => {
      panels.forEach((panel) => panel.dispose());
      (vscode.window as any).createWebviewPanel = create;
    },
  };
}

function postedGraphs(panel: CapturedPanel): NCGraph[] {
  return panel.posted.flatMap((message) => {
    const posted = message as { type?: string; graph?: NCGraph };
    return posted.type === "graph" && posted.graph ? [posted.graph] : [];
  });
}

function runtimeAt(graph: NCGraph, endpoint: string): NCRuntime | undefined {
  return graph.hosts
    .flatMap((host) => [...host.runtimes, ...host.containers.flatMap((container) => container.runtimes)])
    .find((runtime) => runtime.controlEndpoint === endpoint);
}

/** Opens Devices & Connections and waits until it shows the project's runtime. */
async function openCanvas(capture: { readonly panels: CapturedPanel[] }, endpoint: string): Promise<CapturedPanel> {
  await vscode.commands.executeCommand("trust-lsp.networkCanvas.open");
  const canvas = await waitFor("Devices & Connections", () =>
    capture.panels.find((panel) => panel.viewType === "trust-network-canvas"));
  await waitFor("the project's runtime in Devices & Connections", () =>
    postedGraphs(canvas).some((graph) => runtimeAt(graph, endpoint) !== undefined));
  return canvas;
}

interface RenderedInspector {
  readonly posted: unknown[];
  primary(): string;
  click(label: string): Promise<void>;
  close(): Promise<void>;
}

/** The canvas's node inspector, bundled from its source as the canvas bundle builds it. */
function loadNodeInspector(): React.ComponentType<Record<string, unknown>> {
  const temp = fs.mkdtempSync(path.join(EXTENSION_ROOT, "node_modules", ".trust-node-inspector-test-"));
  const outfile = path.join(temp, "node-inspector.cjs");
  try {
    buildSync({
      entryPoints: [path.join(EXTENSION_ROOT, "src", "networkCanvas", "webview", "NodeInspector.tsx")],
      outfile,
      bundle: true,
      platform: "node",
      format: "cjs",
      jsx: "automatic",
      external: ["react", "react-dom", "vscode"],
      logLevel: "silent",
    });
    return require(outfile).NodeInspector as React.ComponentType<Record<string, unknown>>;
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

/** Renders the canvas's real node inspector for one rendered graph node. */
async function renderNodeInspector(node: { id: string; type?: string; data: Record<string, unknown> }): Promise<RenderedInspector> {
  const dom = new JSDOM('<!doctype html><body><div id="root"></div></body>', { url: "https://devices.test/" });
  const globals = globalThis as any;
  const previous = { window: globals.window, document: globals.document, act: globals.IS_REACT_ACT_ENVIRONMENT };
  const restoreGlobals = () => {
    globals.window = previous.window;
    globals.document = previous.document;
    globals.IS_REACT_ACT_ENVIRONMENT = previous.act;
    dom.window.close();
  };
  globals.window = dom.window;
  globals.document = dom.window.document;
  globals.IS_REACT_ACT_ENVIRONMENT = true;
  let root: Root | undefined;
  try {
    const NodeInspector = loadNodeInspector();
    const posted: unknown[] = [];
    const container = dom.window.document.getElementById("root");
    const mounted: Root = createRoot(container);
    root = mounted;
    await act(async () => {
      mounted.render(
        React.createElement(NodeInspector, {
          node,
          reachable: false,
          onClose: () => undefined,
          onFocus: () => undefined,
          post: (message: unknown) => posted.push(message),
        }),
      );
    });
    const button = (label: string): any =>
      [...container.querySelectorAll("button")].find((candidate: any) => candidate.textContent === label);
    return {
      posted,
      primary: () => container.querySelector("button.trust-button--primary")?.textContent ?? "",
      click: async (label: string) => {
        const target = button(label);
        assert.ok(target, `the inspector shows ${label}`);
        assert.strictEqual(target.disabled, false, `${label} is enabled`);
        await act(async () => {
          target.dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true }));
        });
      },
      close: async () => {
        await act(async () => mounted.unmount());
        restoreGlobals();
      },
    };
  } catch (error) {
    const mounted = root;
    if (mounted) {
      await act(async () => mounted.unmount());
    }
    restoreGlobals();
    throw error;
  }
}

interface BarControl {
  readonly id: string;
  readonly enabled: boolean;
  readonly reason?: string;
}

interface SidebarState {
  readonly controlRevision: number;
  readonly selectedId: string;
  readonly selected: {
    readonly id: string;
    readonly label: string;
    readonly status: string;
    readonly statusLabel: string;
  };
  readonly options: ReadonlyArray<{ readonly id: string; readonly label: string; readonly kind: string }>;
  /** The controller bar of the selected target (specification 25 §6.1). */
  readonly bar: {
    readonly state: string;
    readonly session?: BarControl;
    readonly start: BarControl;
    readonly stop: BarControl;
    readonly restart: BarControl;
    readonly debug: BarControl;
    readonly next?: string;
  } | null;
  readonly message: { readonly text: string; readonly failed: boolean } | null;
}

/** The real truST side panel, resolved into a view that keeps what it posts. */
function openSidebar(): {
  states(): SidebarState[];
  pickerItems(): Promise<Array<vscode.QuickPickItem & { id?: string }>>;
  select(id: string): Promise<void>;
  control(id: string, revision?: number): Promise<void>;
  redraw(): Promise<void>;
  /** Runs a command that the side panel registers, as its title menu runs it. */
  command(id: string): Promise<void>;
  dispose(): void;
} {
  const { registerTrustHome } = require("../../trustHomeView");
  const registerProvider = vscode.window.registerWebviewViewProvider;
  const registerCommand = vscode.commands.registerCommand;
  const subscriptions: vscode.Disposable[] = [];
  const none = new vscode.Disposable(() => undefined);
  let provider: any;
  const commands = new Map<string, () => unknown>();
  (vscode.window as any).registerWebviewViewProvider = (_id: string, value: unknown) => {
    provider = value;
    return none;
  };
  (vscode.commands as any).registerCommand = (id: string, handler: () => unknown) => {
    commands.set(id, handler);
    return none;
  };
  try {
    registerTrustHome({
      subscriptions,
      extensionMode: vscode.ExtensionMode.Test,
      extensionPath: EXTENSION_ROOT,
      extensionUri: vscode.Uri.file(EXTENSION_ROOT),
    } as unknown as vscode.ExtensionContext);
  } finally {
    (vscode.window as any).registerWebviewViewProvider = registerProvider;
    (vscode.commands as any).registerCommand = registerCommand;
  }
  assert.ok(provider, "the side panel registers its view");
  const posted: unknown[] = [];
  provider.resolveWebviewView({
    visible: true,
    webview: {
      html: "",
      options: {},
      cspSource: "vscode-webview://connect-target-test",
      asWebviewUri: (uri: vscode.Uri) => uri,
      postMessage: async (message: unknown) => {
        posted.push(message);
        return true;
      },
      onDidReceiveMessage: () => none,
    },
    onDidChangeVisibility: () => none,
  });
  const states = () => posted.filter((message): message is SidebarState => (message as { type?: string }).type === "state");
  return {
    states,
    pickerItems: async () => {
      const showQuickPick = vscode.window.showQuickPick;
      let items: Array<vscode.QuickPickItem & { id?: string }> = [];
      (vscode.window as any).showQuickPick = async (offered: typeof items) => {
        items = offered;
        return undefined;
      };
      try {
        await provider.onMessage({ type: "chooseTarget" });
      } finally {
        (vscode.window as any).showQuickPick = showQuickPick;
      }
      return items;
    },
    // The Target picker's choice, as the side panel's webview sends it.
    select: async (id: string) => provider.onMessage({ type: "select", id }),
    // A control of the controller bar, as the side panel's button sends it.
    control: async (id: string, controlRevision = states().pop()?.controlRevision) =>
      provider.onMessage({ type: "control", id, controlRevision }),
    redraw: async () => provider.onMessage({ type: "ready" }),
    command: async (id: string) => {
      const handler = commands.get(id);
      assert.ok(handler, `the side panel registers ${id}`);
      await handler();
    },
    dispose: () => subscriptions.forEach((subscription) => subscription.dispose()),
  };
}

/** Renders what Live Values posted in its real webview script. */
function renderLiveValues(posted: readonly unknown[]): { status: string; target: string; state: string } {
  const dom = new JSDOM(
    `<!doctype html><html><body>
      <span id="runtimeStatusText"></span><span id="targetLabel"></span>
      <div id="status"></div><div id="sections"></div>
    </body></html>`,
    { runScripts: "outside-only", url: "https://live-values.test/" },
  );
  try {
    dom.window.acquireVsCodeApi = () => ({ postMessage: () => undefined });
    dom.window.eval(fs.readFileSync(path.join(EXTENSION_ROOT, "src", "ioPanel.webview.js"), "utf8"));
    for (const data of posted) {
      dom.window.dispatchEvent(new dom.window.MessageEvent("message", { data }));
    }
    const document = dom.window.document;
    return {
      status: document.getElementById("status").textContent,
      target: document.getElementById("targetLabel").textContent,
      state: document.getElementById("runtimeStatusText").textContent,
    };
  } finally {
    dom.window.close();
  }
}

function lastStatus(panel: CapturedPanel): string | undefined {
  const statuses = panel.posted.filter((message) => (message as { type?: string }).type === "status");
  const last = statuses[statuses.length - 1] as { payload?: unknown } | undefined;
  return typeof last?.payload === "string" ? last.payload : undefined;
}

interface ShownRow {
  readonly address: string;
  readonly value: string;
}

/** The rows of the I/O state that the panel was sent last. */
function lastRows(panel: CapturedPanel): ShownRow[] {
  const states = panel.posted.filter((message) => (message as { type?: string }).type === "ioState");
  const last = states[states.length - 1] as { payload?: { inputs?: ShownRow[]; outputs?: ShownRow[] } } | undefined;
  return [...(last?.payload?.inputs ?? []), ...(last?.payload?.outputs ?? [])];
}

suite("Connect and the run target (spec 25 section 5.1)", function () {
  this.timeout(120_000);

  let folder: vscode.WorkspaceFolder;
  let fake: FakeRuntime;
  let restoreProject: (() => void) | undefined;
  let baseline: { readonly settings: Record<string, unknown>; readonly selected: string };
  const cleanups: Array<() => unknown> = [];

  suiteSetup(async () => {
    const workspaceFolder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(workspaceFolder, "the tests need a workspace folder");
    folder = workspaceFolder;
    assert.strictEqual(
      getTrustConfiguration().get<string>("runtime.controlAuthToken", "").trim(),
      "",
      "a plaintext fallback token would supply the token Connect must find missing",
    );
    fake = await startFakeRuntime();
    restoreProject = writeRootProject(folder.uri.fsPath, fake.endpoint);
    const config = getTrustConfiguration(folder.uri);
    baseline = {
      settings: Object.fromEntries(RUNTIME_SETTINGS.map((key) => [key, config.inspect<unknown>(key)?.workspaceFolderValue])),
      selected: getSelectedRuntimeId(),
    };
  });

  setup(async () => {
    // The extension's own panels close, so Devices & Connections and Live Values open into the captured ones.
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  teardown(async () => {
    for (const cleanup of cleanups.splice(0).reverse()) {
      await cleanup();
    }
    const config = getTrustConfiguration(folder.uri);
    for (const key of RUNTIME_SETTINGS) {
      await config.update(key, baseline.settings[key], vscode.ConfigurationTarget.WorkspaceFolder);
    }
    await setSelectedRuntimeId(baseline.selected);
    await setControlAuthToken(fake.endpoint, "");
    // The language server keeps the window's connection between tests (specification 25 §6.1).
    await projectRequest("trust-lsp.runTargets", { action: "controllerDisconnect" });
    if (!runtimeLifecycleService.getStructuredTextSession()) {
      // Clears what the lifecycle reported about the fake runtime.
      await runtimeLifecycleService.stopRuntime();
    }
  });

  suiteTeardown(async () => {
    restoreProject?.();
    await fake?.close();
  });

  test("failed connect leaves the target, settings and status bar unchanged", async () => {
    // This endpoint has no credential. The workspace's own controller has one.
    const remote = await startFakeRuntime();
    cleanups.push(() => remote.close());
    cleanups.push(() => setControlAuthToken(remote.endpoint, ""));
    // Catches a Connect that writes the endpoint and online mode before the runtime answers, so that after a refusal
    // the status bar says "<endpoint> connected" (acceptance finding F20).
    // The runtime needs a token and none is stored for its endpoint, so it refuses Connect.
    const before = await targetState(folder);
    assert.ok(
      !before.statusBar.includes(remote.hostPort) && !before.statusBar.includes(PROJECT_LABEL),
      `the status bar starts on another target: ${before.statusBar}`,
    );

    const result = await runtimeLifecycleService.connectRemote(remote.endpoint, "Cpu");
    if (result.ok) {
      assert.fail("a runtime that refuses the missing token must fail Connect");
    }
    assert.strictEqual(result.failure.message, MISSING_TOKEN);
    assert.deepStrictEqual(
      await targetState(folder),
      before,
      "a refused Connect changes neither the runtime settings, nor the selected target, nor the status bar",
    );
  });

  test("connect without a token keeps the node and offers the token action", async () => {
    // A project with an explicit TCP endpoint must configure a token. Select a second
    // online controller without a stored credential and retry using SecretStorage.
    const remote = await startFakeRuntime();
    cleanups.push(() => remote.close());
    cleanups.push(() => setControlAuthToken(remote.endpoint, ""));
    const config = getTrustConfiguration(folder.uri);
    const previous = config.inspect<string[]>("runtime.fleetEndpoints")?.workspaceValue;
    cleanups.push(() => config.update("runtime.fleetEndpoints", previous, vscode.ConfigurationTarget.Workspace));
    await config.update("runtime.fleetEndpoints", [remote.endpoint], vscode.ConfigurationTarget.Workspace);
    // Catches a failed Connect that leaves the runtime's node unchanged ("Stopped") with its issue aimed at a node that
    // is not in the graph, so no token action appears and only the plaintext fallback setting helps (F14, F19).
    const capture = captureWebviewPanels();
    cleanups.push(() => capture.restore());
    const canvas = await openCanvas(capture, remote.endpoint);

    const shown = postedGraphs(canvas).slice(-1)[0];
    const label = runtimeAt(shown, remote.endpoint)?.name;
    assert.ok(label, "the additional controller has a name before Connect");
    canvas.receive({ type: "runtimeConnect", controlRevision: shown.controlRevision, endpoint: remote.endpoint, label });
    const failed = await waitFor("the failed Connect in Devices & Connections", () =>
      postedGraphs(canvas).find((graph) => graph.faults.some((fault) => fault.label === MISSING_TOKEN)));
    const runtime = runtimeAt(failed, remote.endpoint);
    assert.ok(runtime, "the runtime's node stays in the graph after the failed Connect");
    assert.strictEqual(runtime.health, "error", "the node shows the failure");
    assert.strictEqual(runtime.detail, MISSING_TOKEN);
    assert.strictEqual(
      failed.faults.find((fault) => fault.label === MISSING_TOKEN)?.targetNodeId,
      runtime.id,
      "the issue focuses the runtime's node",
    );

    // The node's inspector offers the token action for this endpoint first, and Connect as the retry.
    const node = buildGraph(failed).nodes.find((candidate) => candidate.id === runtime.id);
    assert.ok(node, "the node is rendered");
    const inspector = await renderNodeInspector({ id: node.id, type: node.type, data: node.data as Record<string, unknown> });
    cleanups.push(() => inspector.close());
    assert.strictEqual(inspector.primary(), "Set auth token");
    await inspector.click("Set auth token");
    const setToken = inspector.posted[inspector.posted.length - 1];
    assert.deepStrictEqual(setToken, { type: "setRuntimeAuthToken", endpoint: remote.endpoint });

    // Storing a token through that action lets Connect be pressed again, and the runtime then answers.
    const showInputBox = vscode.window.showInputBox;
    (vscode.window as any).showInputBox = async () => TOKEN;
    cleanups.push(() => {
      (vscode.window as any).showInputBox = showInputBox;
    });
    canvas.receive(setToken);
    await waitFor("the token stored for the endpoint", async () => (await getControlAuthToken(remote.endpoint)) === TOKEN);
    await inspector.click("Connect");
    const connect = inspector.posted[inspector.posted.length - 1];
    assert.deepStrictEqual(connect, { type: "runtimeConnect", endpoint: remote.endpoint, label });
    canvas.receive({ ...connect as object, controlRevision: postedGraphs(canvas).slice(-1)[0].controlRevision });
    await waitFor("the runtime selected by the second Connect", () => getSelectedRuntimeId() === remote.endpoint);
    assert.strictEqual(
      runtimeLifecycleService.getStructuredTextSession(),
      undefined,
      "Connect from the inspector never attaches a debug session",
    );
  });

  test("inspector Connect ends the selected attachment or launch before selecting the new controller", async () => {
    // Specification 25 §§4.4 and 5.1. A focused third session must survive. No program
    // request goes to the new controller while the previous target is still attached.
    for (const owner of ["session", "simulator"]) {
      const h = lifecycleHarness();
      try {
        const endpoint = "tcp://127.0.0.1:9";
        const selected = owner === "session" ? endpoint : SIMULATOR_RUNTIME_ID;
        await setSelectedRuntimeId(selected);
        const previous = owner === "session" ? h.attach("original", endpoint) : h.start("launch");
        const unrelated = h.attach("other", "tcp://127.0.0.1:10");
        await h.idle();
        const calls: string[] = [];
        h.debug.stopDebugging = async (session: typeof previous) => {
          assert.strictEqual(session, previous);
          assert.strictEqual(getSelectedRuntimeId(), selected);
          calls.push("ended");
          h.end(session);
        };
        h.service.useOnlineEndpoint = async (address: string) => {
          assert.strictEqual(address, fake.endpoint);
          calls.push("settings");
        };
        const before = fake.requests.length;
        const result = await h.service.connectController({
          origin: "inspector", selectionId: selected, endpoint: fake.endpoint,
          previousTarget: {owner, endpoint}, authToken: TOKEN, targetLabel: "Cpu",
        });
        assert.ok(result.ok, JSON.stringify(result));
        assert.deepStrictEqual(calls, ["ended", "settings"]);
        assert.strictEqual(getSelectedRuntimeId(), fake.endpoint);
        assert.strictEqual(h.service.getStructuredTextSession(), unrelated);
        assert.ok(!fake.requests.slice(before).some((kind) => kind === "shutdown" || kind === "restart"));
        await projectRequest("trust-lsp.runTargets", { action: "controllerDisconnect", endpoint: fake.endpoint });
      } finally { h.dispose(); }
    }
  });

  test("inspector Connect with a rejected session end leaves the old target selected", async () => {
    const h = lifecycleHarness();
    try {
      const endpoint = "tcp://127.0.0.1:9";
      await setSelectedRuntimeId(endpoint);
      const old = h.attach("attached", endpoint);
      await h.idle();
      let settings = false;
      h.service.useOnlineEndpoint = async () => { settings = true; };
      h.service.stopSessionById = async (id: string) => {
        assert.strictEqual(id, old.id);
        return {ok:false, failure:{kind:"stale_runtime",message:"still attached"}};
      };
      const reply = await h.service.connectController({
        origin: "inspector", selectionId: endpoint, endpoint: fake.endpoint,
        previousTarget: {owner:"session", endpoint}, authToken: TOKEN, targetLabel: "Cpu",
      });
      assert.strictEqual(reply.ok, false);
      assert.strictEqual(settings, false);
      assert.strictEqual(getSelectedRuntimeId(), endpoint);
      assert.strictEqual(h.service.getStructuredTextSession(), old);
    } finally { h.dispose(); }
  });

  test("a delayed inspector Connect cannot reclaim the selection after the user switches targets", async () => {
    // Specification 25 §§5.1 and 6.1. Change selection while a successful reply is in flight.
    // The old reply cannot write settings, attach a debugger or keep a hidden connection.
    const before = (await targetState(folder)).settings;
    const execute = vscode.commands.executeCommand;
    let switched = false;
    (vscode.commands as any).executeCommand = async (command: string, ...args: unknown[]) => {
      const result = await execute(command, ...args);
      if (command === "trust-lsp.runTargets" && (args[0] as { action?: string })?.action === "controllerConnect") {
        assert.strictEqual((result as { outcome: string }).outcome, "authenticated");
        const staged = await execute("trust-lsp.runTargets", {
          action: "controller", owner: "session", endpoint: fake.endpoint, name: "Cpu",
        }) as { bar: { state: string } };
        assert.strictEqual(staged.bar.state, "Not connected", "an unaccepted reply cannot control a program");
        await setSelectedRuntimeId("tcp://127.0.0.1:9");
        switched = true;
      }
      return result;
    };
    cleanups.push(() => { (vscode.commands as any).executeCommand = execute; });
    const result = await runtimeLifecycleService.connectRemote(fake.endpoint, "Cpu", folder.uri);
    assert.ok(switched, "the selection changed during a real authenticated Connect");
    assert.strictEqual(result.ok, false);
    assert.strictEqual(getSelectedRuntimeId(), "tcp://127.0.0.1:9");
    assert.deepStrictEqual((await targetState(folder)).settings, before);
    assert.strictEqual(runtimeLifecycleService.getStructuredTextSession(), undefined);
    const read = await projectRequest<{ bar: { state: string } }>("trust-lsp.runTargets", {
      action: "controller", owner: "session", endpoint: fake.endpoint, name: "Cpu",
    });
    assert.ok(read.ok);
    assert.strictEqual(read.bar.state, "Not connected", "the stale connection was released");
  });

  test("successful connect selects the runtime in the side panel and the status bar", async () => {
    // Catches a Connect after which the side panel's Target still says Simulator and its picker lists only the
    // Simulator, while the status bar names the runtime (F20). The runtime is the project's own, so every surface names
    // it as that runtime, in one entry (F23).
    // Only the project supplies the credential, as in the packaged F23 TCP journey.
    assert.ok(!(await getControlAuthToken(fake.endpoint)), "no separately stored token");
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    const capture = captureWebviewPanels();
    cleanups.push(() => capture.restore());
    const canvas = await openCanvas(capture, fake.endpoint);

    canvas.receive({ type: "runtimeConnect", controlRevision: postedGraphs(canvas).slice(-1)[0].controlRevision, endpoint: fake.endpoint, label: "Cpu" });
    await waitFor("the runtime selected by Connect", () => getSelectedRuntimeId() === fake.endpoint);

    const state = await waitFor("the side panel's Target on the runtime", () =>
      sidebar.states().reverse().find((candidate) => candidate.selectedId === PROJECT_ID));
    assert.strictEqual(state.selected.label, PROJECT_LABEL, "the side panel's Target names the runtime");
    assert.ok(
      state.options.some((option) => option.id === PROJECT_ID && option.kind === "remote"),
      "the runtime is one of the side panel's targets",
    );
    assert.ok(
      !state.options.some((option) => option.id === fake.endpoint),
      `the runtime has one entry: ${JSON.stringify(state.options)}`,
    );
    const items = await sidebar.pickerItems();
    assert.ok(
      items.some((item) => item.id === PROJECT_ID && item.label === PROJECT_LABEL && item.description === "selected"),
      `the Target picker lists the runtime as selected: ${JSON.stringify(items)}`,
    );
    const statusBar = await statusBarText();
    assert.ok(statusBar.includes(PROJECT_LABEL), `the status bar names the same runtime: ${statusBar}`);
    assert.strictEqual(runtimeLifecycleService.getStructuredTextSession(), undefined, "Connect never attaches a debug session");
    assert.ok(fake.requests.includes("status"), "Connect authenticates against the runtime");
  });

  test("canvas Connect to a runtime with debugging enabled connects without starting a debug session", async () => {
    // Specification 25 §§5.1, 6.1: Connect is the engineering connection and never attaches a debugger, also when
    // the runtime allows debugging. Catches a canvas Connect that opens an attach session when debug_enabled is true.
    const debugging = await startFakeRuntime({ debugEnabled: true });
    cleanups.push(() => debugging.close());
    await setControlAuthToken(debugging.endpoint, TOKEN);
    cleanups.push(() => setControlAuthToken(debugging.endpoint, ""));
    const capture = captureWebviewPanels();
    cleanups.push(() => capture.restore());
    const canvas = await openCanvas(capture, fake.endpoint);

    canvas.receive({ type: "runtimeConnect", controlRevision: postedGraphs(canvas).slice(-1)[0].controlRevision, endpoint: debugging.endpoint, label: "Cpu" });
    await waitFor("the runtime selected by Connect", () => getSelectedRuntimeId() === debugging.endpoint);
    assert.strictEqual(runtimeLifecycleService.getStructuredTextSession(), undefined, "Connect never starts a debug session");
    assert.ok(debugging.requests.includes("status"), "Connect authenticates with the runtime's control endpoint");
  });

  test("the project's own runtime is offered while it answers, and selecting it follows the project", async () => {
    // Catches a runtime started from the command line that the Target picker never offers (acceptance run of
    // 29 October: the picker listed only the Simulator), and a selection that writes the runtime's endpoint of today into
    // the settings, so that a runtime restarted on another port is lost (specification 25, section 5.1).
    const config = getTrustConfiguration(folder.uri);
    await config.update("runtime.controlEndpoint", "tcp://127.0.0.1:9", vscode.ConfigurationTarget.WorkspaceFolder);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    const items = await waitFor("the project's runtime in the Target picker", async () => {
      const offered = await sidebar.pickerItems();
      return offered.some((item) => item.id === PROJECT_ID && item.label === PROJECT_LABEL) && offered;
    });
    assert.ok(
      !items.some((item) => item.id === PROJECT_ID && item.description === "selected"),
      "the project's runtime is offered, not yet selected",
    );

    await sidebar.select(PROJECT_ID);
    const state = await targetState(folder);
    assert.strictEqual(state.selected, PROJECT_ID);
    assert.strictEqual(state.settings["runtime.mode"], "online", "the runtime settings are online");
    assert.strictEqual(
      state.settings["runtime.controlEndpoint"],
      "",
      "the settings name no endpoint, so each connection asks trust-runtime for it",
    );
    const shown = await waitFor("the side panel's Target on the project's runtime", () =>
      sidebar.states().reverse().find((candidate) => candidate.selectedId === PROJECT_ID));
    assert.strictEqual(shown.selected.label, PROJECT_LABEL);
    assert.ok(
      !shown.options.some((option) => option.id === fake.endpoint),
      `the runtime has one entry: ${JSON.stringify(shown.options)}`,
    );
    // One state for one runtime: it answers without a session, so the side panel says "Not connected" with Connect,
    // and the status bar says the same instead of "connected" (specification 25, section 6.9; G12, 30 October).
    const notConnected = await waitFor("the side panel's Target not connected", () =>
      sidebar.states().reverse().find(
        (candidate) => candidate.selectedId === PROJECT_ID && candidate.bar?.state === "Not connected",
      ));
    assert.ok(notConnected.bar?.session?.enabled, "Connect is offered");
    const statusBar = await waitFor("the status bar with the side panel's state", async () => {
      const text = await statusBarText();
      return text.endsWith(`${PROJECT_LABEL} not connected`) && text;
    });
    assert.ok(!statusBar.includes("$(plug)"), `the status bar does not show the runtime connected: ${statusBar}`);
  });

  test("Connect on the project's own runtime connects with the endpoint and token trust-runtime reports", async () => {
    // Catches the side panel's Connect sending the target's id, "project", as the endpoint, so that Connect failed as not
    // reachable while the project's runtime answered (acceptance run of 30 October on the packaged 0.26.0 candidate;
    // specification 25, section 5.1), and a Connect that attaches a debug session, which arms every breakpoint of the
    // workspace on a runtime that may run a machine (section 6.1: a connection is not a debug session). The fake keeps
    // debugging disabled, so the bar shows its state with Debug disabled for that reason.
    const config = getTrustConfiguration(folder.uri);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    await waitFor("the project's runtime in the Target picker", async () =>
      (await sidebar.pickerItems()).some((item) => item.id === PROJECT_ID));
    await sidebar.select(PROJECT_ID);
    await sidebar.control("connect");
    const connected = await waitFor("the bar connected to the project's runtime", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.session?.id === "disconnect"));
    assert.strictEqual(connected.bar?.state, "Running");
    assert.strictEqual(connected.bar?.debug.reason, "Debugging is disabled on this runtime.");
    assert.strictEqual(connected.bar?.next, "Debugging is disabled on this runtime.");
    assert.strictEqual(runtimeLifecycleService.getStructuredTextSession(), undefined, "Connect attaches no debug session");
    assert.ok(fake.requests.includes("status"), "Connect asks the runtime's status with the token trust-runtime reports");
    assert.strictEqual(
      getTrustConfiguration(folder.uri).get<string>("runtime.controlEndpoint"),
      "",
      "the settings still name no endpoint, so the next Connect asks trust-runtime again",
    );
    assert.strictEqual(await statusBarText(), `$(circle-filled) truST: ${PROJECT_LABEL} running`);

    await sidebar.control("disconnect");
    const disconnected = await waitFor("the bar not connected again", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.session?.id === "connect"));
    assert.strictEqual(disconnected.bar?.state, "Not connected");
    assert.strictEqual(await statusBarText(), `$(circle-outline) truST: ${PROJECT_LABEL} not connected`);
  });

  test("Stop asks first and sends its request only when the user confirms", async () => {
    // Catches a Stop that stops a runtime's program without the confirmation that names the target and that its outputs
    // take their stop state, and one that the confirmation's Cancel still sends (specification 25, section 6.1).
    const config = getTrustConfiguration(folder.uri);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    await waitFor("the project's runtime in the Target picker", async () =>
      (await sidebar.pickerItems()).some((item) => item.id === PROJECT_ID));
    await sidebar.select(PROJECT_ID);
    await sidebar.control("connect");
    await waitFor("the bar connected to the project's runtime", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.stop.enabled));
    const asked: string[] = [];
    let answer: string | undefined;
    const showWarningMessage = vscode.window.showWarningMessage;
    (vscode.window as any).showWarningMessage = async (question: string, options: unknown, ...actions: string[]) => {
      asked.push(question);
      assert.deepStrictEqual(options, { modal: true }, "the question is modal");
      assert.deepStrictEqual(actions, ["Stop"]);
      return answer;
    };
    cleanups.push(() => {
      (vscode.window as any).showWarningMessage = showWarningMessage;
    });

    await sidebar.control("stop");
    assert.strictEqual(asked.length, 1, "Stop asks");
    assert.ok(asked[0].includes(PROJECT_LABEL), `the question names the target: ${asked[0]}`);
    assert.ok(/stop state/.test(asked[0]), `the question says what the outputs do: ${asked[0]}`);
    assert.ok(!fake.requests.includes("shutdown"), "a cancelled Stop sends nothing");

    // A selection made while the question is open must invalidate that pending Stop.
    const confirm = vscode.window.showWarningMessage;
    let changed = false;
    (vscode.window as any).showWarningMessage = async () => {
      await setSelectedRuntimeId(SIMULATOR_RUNTIME_ID);
      changed = true;
      return "Stop";
    };
    await sidebar.control("stop");
    assert.ok(changed, "the selection changed during confirmation");
    assert.ok(!fake.requests.includes("shutdown"), "no stale Stop was sent");

    // Restore the selection and confirm. This fake acknowledges the command but keeps
    // reporting running, so a second click must not send another Stop.
    await setSelectedRuntimeId(PROJECT_ID);
    await controllerModel.refresh();
    await sidebar.redraw();
    (vscode.window as any).showWarningMessage = confirm;
    answer = "Stop";
    await sidebar.control("stop");
    assert.strictEqual(fake.requests.filter((kind) => kind === "shutdown").length, 1, "a confirmed Stop is sent once");
    const pending = await waitFor("the pending Stop", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.state === "Stopping…"));
    assert.strictEqual(pending.bar?.stop.enabled, false);
    await sidebar.control("stop");
    assert.strictEqual(asked.length, 2, "a pending Stop cannot open another confirmation");
    assert.strictEqual(fake.requests.filter((kind) => kind === "shutdown").length, 1, "a queued Stop is never resent");
  });

  test("a delayed Stop from a previous launch cannot stop its replacement on the same target", async () => {
    // The host can post a new model while a click from the old webview contents is still on its way (§6.1).
    await setSelectedRuntimeId(SIMULATOR_RUNTIME_ID);
    const snapshot = runtimeLifecycleService.snapshot;
    const stop = runtimeLifecycleService.stopSimulatorSession;
    const base = await snapshot.call(runtimeLifecycleService);
    let launch = "first-launch";
    const stops: string[] = [];
    runtimeLifecycleService.snapshot = async () => ({ ...base, simulatorSessionId: launch });
    runtimeLifecycleService.stopSimulatorSession = async (id) => {
      stops.push(id);
      return { ok: true, message: "Runtime stopped." };
    };
    cleanups.push(() => {
      runtimeLifecycleService.snapshot = snapshot;
      runtimeLifecycleService.stopSimulatorSession = stop;
    });
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    await controllerModel.refresh();
    await sidebar.redraw();
    const first = sidebar.states().pop()!;
    assert.ok(first.bar?.stop.enabled);
    assert.ok(!JSON.stringify(first).includes(launch), "session handles stay out of the webview");
    launch = "next-launch";
    await controllerModel.refresh();
    await sidebar.redraw();
    const next = sidebar.states().pop()!;
    assert.notStrictEqual(next.controlRevision, first.controlRevision);
    await sidebar.control("stop", first.controlRevision);
    assert.deepStrictEqual(stops, [], "the delayed click was dropped");
    await sidebar.redraw();
    await sidebar.control("stop", next.controlRevision);
    assert.deepStrictEqual(stops, ["next-launch"], "an identical redraw keeps the click valid");
  });

  test("changing the target during Compile cancels the pending Simulator Start", async () => {
    await setSelectedRuntimeId(SIMULATOR_RUNTIME_ID);
    // §6.6 counts every file in the window's Problems, including invalid sources opened by other suites.
    // Isolate only that editor input and exercise both answers of the real Rust gate before clicking.
    const getDiagnostics = vscode.languages.getDiagnostics;
    const previousGate = controllerModel.current()?.target.gate;
    const source = vscode.Uri.joinPath(folder.uri, "src", "StartDuringCompile.st");
    const error = new vscode.Diagnostic(new vscode.Range(0, 0, 0, 1), "Unfinished declaration", vscode.DiagnosticSeverity.Error);
    const problems: [vscode.Uri, vscode.Diagnostic[]][] = [[source, [error]]];
    (vscode.languages as any).getDiagnostics = (uri?: vscode.Uri) => uri ? getDiagnostics(uri) : problems;
    cleanups.push(async () => {
      (vscode.languages as any).getDiagnostics = getDiagnostics;
      if (previousGate) controllerModel.setGate(previousGate);
      await controllerModel.refresh();
    });
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    const drawAfterGate = async () => {
      // The first render requests a refresh when the gate changes. Draw its resulting controls.
      await sidebar.redraw();
      await controllerModel.refresh();
      await sidebar.redraw();
      return sidebar.states().pop()!;
    };
    const blocked = await drawAfterGate();
    assert.strictEqual(blocked.bar?.start.enabled, false);
    assert.strictEqual(blocked.bar?.start.reason, "Fix 1 error to start.");
    problems.length = 0;
    const shown = await drawAfterGate();
    assert.strictEqual(shown.selectedId, SIMULATOR_RUNTIME_ID);
    assert.ok(shown.bar?.start.enabled, shown.bar?.start.reason);
    const execute = vscode.commands.executeCommand;
    const start = runtimeLifecycleService.startLocalSimulator;
    let starts = 0;
    let compiled = false;
    runtimeLifecycleService.startLocalSimulator = async () => {
      starts++;
      return { ok: true, message: "Simulator running." };
    };
    (vscode.commands as any).executeCommand = async (command: string, ...args: unknown[]) => {
      if (command === "trust-lsp.checkProgram") {
        await setSelectedRuntimeId(PROJECT_ID);
        compiled = true;
        return { ok: true, status: "ok", errors: 0, warnings: 0, issues: [], source_count: 1 };
      }
      return execute(command, ...args);
    };
    cleanups.push(() => {
      (vscode.commands as any).executeCommand = execute;
      runtimeLifecycleService.startLocalSimulator = start;
    });
    await sidebar.control("start", shown.controlRevision);
    assert.ok(compiled, "Compile ran before the attempted launch");
    assert.strictEqual(starts, 0, "the initial selection is no longer current");
  });

  test("Simulator Stop bypasses a slow poll and a later tick cannot displace the termination", async () => {
    // Specification 25 §6.1. Hold a real controller-bar refresh at its command boundary. The
    // Stop click must reach the launch before that read returns, and its reply is then stale.
    await setSelectedRuntimeId(SIMULATOR_RUNTIME_ID);
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    const snapshot = runtimeLifecycleService.snapshot;
    const stop = runtimeLifecycleService.stopSimulatorSession;
    const execute = vscode.commands.executeCommand;
    const base = await snapshot.call(runtimeLifecycleService);
    let launch: string | undefined = "launch-1";
    const stops: string[] = [];
    runtimeLifecycleService.snapshot = async () => ({ ...base, simulatorSessionId: launch });
    runtimeLifecycleService.stopSimulatorSession = async (id) => {
      stops.push(id);
      launch = undefined;
      return { ok: true, message: "Runtime stopped." };
    };
    cleanups.push(() => {
      runtimeLifecycleService.snapshot = snapshot;
      runtimeLifecycleService.stopSimulatorSession = stop;
      (vscode.commands as any).executeCommand = execute;
    });
    await controllerModel.refresh();
    await waitFor("a launch with Stop", () => sidebar.states().find((state) => state.bar?.stop.enabled));
    const poll = controllerModel as unknown as { followUp(): Promise<void>; follow?: NodeJS.Timeout };
    const running = controllerModel.current();
    assert.ok(running?.bar?.stop.enabled);
    let release!: () => void;
    const held = new Promise<void>((resolve) => { release = resolve; });
    let mode: "error" | "delay" | "normal" = "error";
    let delayed = false;
    (vscode.commands as any).executeCommand = async (command: string, ...args: unknown[]) => {
      const arg = args[0] as { action?: string; owner?: string } | undefined;
      if (command === "trust-lsp.runTargets" && arg?.action === "controller" && arg.owner === "simulator") {
        if (mode === "error") return { ok: false, error: "temporary read failure" };
        if (mode === "delay") {
          delayed = true;
          await held;
          return { ok: true, bar: { ...running.bar, line: "late answer" }, expected: running.expected };
        }
      }
      return execute(command, ...args);
    };
    await poll.followUp();
    assert.strictEqual(controllerModel.current()?.error, "temporary read failure");
    assert.ok(controllerModel.current()?.bar?.stop.enabled, "the same launch keeps Stop");
    assert.ok(poll.follow, "the failed read did not end polling");
    mode = "normal";
    await poll.followUp();
    assert.strictEqual(controllerModel.current()?.error, undefined, "the next tick recovered");
    const seen: string[] = [];
    const changes = controllerModel.onDidChange((view) => seen.push(view.bar?.line ?? ""));
    cleanups.push(() => changes.dispose());
    mode = "delay";
    const reading = poll.followUp();
    try {
      await waitFor("the pending controller read", () => delayed);
      const click = sidebar.control("stop");
      assert.deepStrictEqual(stops, ["launch-1"], "Stop did not wait for the poll");
      const ended = controllerModel.refresh();
      const tick = poll.followUp();
      mode = "normal";
      release();
      await Promise.all([reading, click, ended, tick]);
      assert.strictEqual(controllerModel.current()?.bar?.state, "Stopped");
      assert.ok(!seen.includes("late answer"), "a superseded poll cannot overwrite the session change");
      assert.deepStrictEqual(stops, ["launch-1"], "one Stop went to the exact launch");
    } finally {
      mode = "normal";
      release();
    }
  });

  test("Devices Stop and switching away from Simulator address the captured launch", async () => {
    // A focused attach and an id in a webview message cannot stand in for the launch.
    await setSelectedRuntimeId("removed-controller");
    const snapshot = runtimeLifecycleService.snapshot;
    const simulator = runtimeLifecycleService.stopSimulatorSession;
    const byId = runtimeLifecycleService.stopSessionById;
    let launch = "first-launch";
    const stopped: string[] = [];
    const base = await snapshot.call(runtimeLifecycleService);
    runtimeLifecycleService.snapshot = async () => ({
      ...base,
      status: { ...base.status, runtimeMode: "online", runtimeState: "connected", endpoint: fake.endpoint },
      sessionId: "focused-attach", sessionEndpoint: fake.endpoint, simulatorSessionId: launch,
    });
    runtimeLifecycleService.stopSimulatorSession = async (id) => {
      stopped.push("canvas:" + id);
      return { ok: true, message: "Runtime stopped." };
    };
    runtimeLifecycleService.stopSessionById = async (id) => {
      stopped.push(id);
      return { ok: true, message: "Runtime stopped." };
    };
    cleanups.push(() => {
      runtimeLifecycleService.snapshot = snapshot;
      runtimeLifecycleService.stopSimulatorSession = simulator;
      runtimeLifecycleService.stopSessionById = byId;
    });
    await controllerModel.refresh();
    assert.strictEqual(controllerModel.current()?.targets.selected.id, SIMULATOR_RUNTIME_ID, "a missing target fell back");
    const capture = captureWebviewPanels();
    cleanups.push(() => capture.restore());
    const canvas = await openCanvas(capture, fake.endpoint);
    const revision = () => postedGraphs(canvas).slice(-1)[0]?.controlRevision;
    const first = revision();
    assert.ok(first);
    launch = "captured-launch";
    canvas.receive({ type: "search", query: "" });
    const controlRevision = await waitFor("the replacement launch", () => revision() !== first && revision());
    assert.ok(!JSON.stringify(postedGraphs(canvas)).includes(launch), "no session handle crosses the webview boundary");
    const stop = { type: "action", action: "stopLocalSimulator", sessionId: "not-the-launch" };
    canvas.receive({ ...stop, controlRevision: first });
    canvas.receive(stop);
    canvas.receive({ ...stop, controlRevision });
    await waitFor("the captured canvas Stop", () => stopped.length > 0);
    const before = postedGraphs(canvas).length;
    canvas.receive({ type: "runtimeDisconnect", controlRevision, endpoint: "tcp://127.0.0.1:99" });
    await waitFor("an unrelated disconnect refresh", () => postedGraphs(canvas).length > before);
    assert.deepStrictEqual(stopped, ["canvas:captured-launch"], "another endpoint cannot end this attachment");
    canvas.receive({ type: "runtimeDisconnect", controlRevision: first, endpoint: fake.endpoint });
    canvas.receive({ type: "runtimeDisconnect", controlRevision, endpoint: fake.endpoint, sessionId: "not-the-attachment" });
    await waitFor("the captured attachment", () => stopped.length > 1);
    assert.ok(await selectRunTarget("another-controller"));
    assert.deepStrictEqual(stopped, ["canvas:captured-launch", "focused-attach", "captured-launch"]);
  });

  test("Warm Restart and Cold Restart of the side panel's title menu ask first and send their restart", async () => {
    // Specification 25, section 6.1: the bar's Restart menu, `Warm restart` and `Cold restart`, is in the side panel's
    // title menu, available exactly when the language server's Restart is, and each restart is confirmed with what it
    // resets. Catches menu items that stay available on a target that cannot be restarted, a restart that says nothing
    // when the target cannot be restarted, a restart sent without its confirmation or after its Cancel, and a Cold
    // Restart sent as a warm one.
    const config = getTrustConfiguration(folder.uri);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    const available: boolean[] = [];
    const lastAvailable = () => available[available.length - 1];
    const executeCommand = vscode.commands.executeCommand;
    (vscode.commands as any).executeCommand = (command: string, ...args: unknown[]) => {
      if (command === "setContext" && args[0] === "trust-lsp.controller.restartAvailable") {
        available.push(args[1] === true);
      }
      return executeCommand(command, ...args);
    };
    cleanups.push(() => {
      (vscode.commands as any).executeCommand = executeCommand;
    });
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    await waitFor("the project's runtime in the Target picker", async () =>
      (await sidebar.pickerItems()).some((item) => item.id === PROJECT_ID));
    await sidebar.select(PROJECT_ID);
    // The context key is set when it changes; unset, the restarts are unavailable.
    await waitFor("the restarts unavailable before Connect", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID) && lastAvailable() !== true);
    await sidebar.command("trust-lsp.controller.coldRestart");
    assert.deepStrictEqual(fake.restarts, [], "a runtime that is not connected is not restarted");
    assert.deepStrictEqual(
      sidebar.states().reverse().find((state) => state.message)?.message,
      { text: "Connect to the target first.", failed: true },
      "the side panel says why the restart did not run",
    );

    await sidebar.control("connect");
    await waitFor("the restarts available once connected", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.restart.enabled) &&
      lastAvailable() === true);
    const asked: Array<{ readonly question: string; readonly actions: string[] }> = [];
    let answer: string | undefined;
    const showWarningMessage = vscode.window.showWarningMessage;
    (vscode.window as any).showWarningMessage = async (question: string, options: unknown, ...actions: string[]) => {
      asked.push({ question, actions });
      assert.deepStrictEqual(options, { modal: true }, "the question is modal");
      return answer;
    };
    cleanups.push(() => {
      (vscode.window as any).showWarningMessage = showWarningMessage;
    });

    await sidebar.command("trust-lsp.controller.coldRestart");
    assert.strictEqual(asked.length, 1, "Cold Restart asks");
    assert.deepStrictEqual(asked[0].actions, ["Cold restart"]);
    assert.ok(asked[0].question.includes(PROJECT_LABEL), `the question names the target: ${asked[0].question}`);
    assert.ok(/RETAIN included/.test(asked[0].question), `the question says RETAIN is reset too: ${asked[0].question}`);
    assert.deepStrictEqual(fake.restarts, [], "a cancelled Cold Restart sends nothing");

    answer = "Cold restart";
    await sidebar.command("trust-lsp.controller.coldRestart");
    assert.deepStrictEqual(
      sidebar.states().reverse().find((state) => state.message)?.message,
      { text: "Cold restart queued.", failed: false },
      "the reply acknowledges a queued cold restart",
    );
    answer = "Warm restart";
    await sidebar.command("trust-lsp.controller.warmRestart");
    assert.deepStrictEqual(
      sidebar.states().reverse().find((state) => state.message)?.message,
      { text: "Warm restart queued.", failed: false },
      "the reply acknowledges a queued warm restart",
    );
    assert.deepStrictEqual(asked[2].actions, ["Warm restart"]);
    assert.ok(
      /RETAIN variables keep their values/.test(asked[2].question),
      `the warm question says RETAIN keeps its values: ${asked[2].question}`,
    );
    assert.deepStrictEqual(fake.restarts, ["cold", "warm"], "each confirmed restart is sent once, in its mode");

    await sidebar.control("disconnect");
    await waitFor("the restarts unavailable after Disconnect", () => lastAvailable() === false);
  });

  test("a project runtime that stops outside VS Code is not running in the side panel", async () => {
    // Catches a side panel that keeps a stopped runtime as answering until some other event refreshes it (acceptance run
    // of 30 October on the packaged 0.26.0 candidate: unchanged 30 s after the runtime stopped; specification 25, section
    // 5.1). A second fake runtime is the project's for this test and stops while the side panel shows it.
    const second = await startFakeRuntime();
    const restore = writeRootProject(folder.uri.fsPath, second.endpoint);
    cleanups.push(() => restore());
    cleanups.push(() => second.close().catch(() => undefined));
    const config = getTrustConfiguration(folder.uri);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    await config.update("runtime.controlEndpoint", "", vscode.ConfigurationTarget.WorkspaceFolder);
    await setSelectedRuntimeId(PROJECT_ID);
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    await waitFor("the project's runtime answering in the side panel", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.selected.status === "disconnected"));

    await second.close();
    const stopped = await waitFor("the stopped runtime in the side panel", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.state === "Not running"));
    assert.strictEqual(stopped.bar?.session?.enabled, false, "Connect waits for the runtime to run again");
    assert.strictEqual(stopped.bar?.session?.reason, "The selected runtime is not running.");
    assert.strictEqual(stopped.bar?.next, "The selected runtime is not running.");
  });

  test("the online watch tells the surfaces its first read, so a runtime that stopped before it is not shown answering", () => {
    // Catches a watch that keeps its first read after arming to itself: a project runtime that stopped between the side
    // panel's last read and that first read stayed shown as answering, and the test above waited in vain (CI of the
    // 0.28.0 release pull request, 1 November 2026, checklist W18; specification 25, section 5.1).
    const report = new OnlineStatusReport();
    const answering = { endpoint: "", endpointReachable: false, projectEndpoint: "tcp://127.0.0.1:1", projectReachable: true };
    const stopped = { ...answering, projectReachable: false };
    assert.strictEqual(report.changed(stopped), true, "the first read after arming is news");
    assert.strictEqual(report.changed(stopped), false, "the same status again is not");
    assert.strictEqual(report.changed(answering), true, "a runtime that answers again is");
    report.reset();
    assert.strictEqual(report.changed(answering), true, "after a rest the first read is news again");
  });

  test("a runtime no probe asked is not connected, not unreachable", async () => {
    // Catches the side panel calling a runtime not reachable, with Connect disabled, when Live Values did not probe it
    // because its endpoint is switched off, and an extension that does not pass on whether it probed (specification 25,
    // section 5.1). Nothing listens on port 9, so the probe fails while the endpoint is on.
    const config = getTrustConfiguration(folder.uri);
    const silent = "tcp://127.0.0.1:9";
    await config.update("runtime.controlEndpoint", silent, vscode.ConfigurationTarget.WorkspaceFolder);
    await config.update("runtime.controlEndpointEnabled", true, vscode.ConfigurationTarget.WorkspaceFolder);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    await setSelectedRuntimeId(silent);
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    const probed = await waitFor("the failed probe in the side panel", () =>
      sidebar.states().reverse().find((state) => state.selectedId === silent && state.bar?.state === "Not reachable"));
    assert.strictEqual(probed.bar?.session?.enabled, false, "Connect waits for a runtime that answers");

    await config.update("runtime.controlEndpointEnabled", false, vscode.ConfigurationTarget.WorkspaceFolder);
    const unprobed = await waitFor("the unprobed runtime in the side panel", () =>
      sidebar.states().reverse().find((state) => state.selectedId === silent && state.bar?.state === "Not connected"));
    assert.strictEqual(unprobed.bar?.session?.enabled, true, "Connect, which probes first, stays available");
  });

  test("selecting the Simulator after Connect puts every surface back on the Simulator", async () => {
    // Catches a selection that changes only the side panel: the runtime settings stay online, the status bar keeps
    // naming the runtime and HMI Live keeps operating it while the side panel shows the Simulator (found while fixing
    // F20; specification 25, section 5.1).
    await setControlAuthToken(fake.endpoint, TOKEN);
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    const connected = await runtimeLifecycleService.connectRemote(fake.endpoint, "Cpu");
    assert.ok(connected.ok, "the runtime answers Connect");
    // As the node's Connect does after a successful Connect.
    await setSelectedRuntimeId(fake.endpoint);
    // The fake keeps debugging disabled, so Connect holds no session: the runtime answers online. It is the project's
    // own, so HMI Live names it as the status bar and the side panel do (specification 25, section 6.9; specification
    // 39, section 11 item 6). Catches HMI Live naming it "tcp://..." (G26).
    assert.deepStrictEqual(
      await resolveHmiRunTarget(await runtimeLifecycleService.snapshot()),
      { endpoint: fake.endpoint, label: PROJECT_LABEL, simulator: false },
      "after Connect HMI Live operates the runtime under the status bar's name",
    );
    assert.strictEqual(
      await statusBarText(),
      `$(circle-filled) truST: ${PROJECT_LABEL} running`,
      "the status bar gives the runtime the same name, and its state now that the window is connected to it",
    );

    await sidebar.select(SIMULATOR_RUNTIME_ID);
    const state = await targetState(folder);
    assert.strictEqual(state.selected, SIMULATOR_RUNTIME_ID);
    assert.strictEqual(state.settings["runtime.mode"], "simulate", "the runtime settings leave online mode");
    assert.ok(
      !state.statusBar.includes(fake.hostPort) && !state.statusBar.includes(PROJECT_LABEL),
      `the status bar no longer names the runtime: ${state.statusBar}`,
    );
    const snapshot = await runtimeLifecycleService.snapshot();
    assert.strictEqual(
      await resolveHmiRunTarget(snapshot),
      undefined,
      "HMI Live has no runtime to operate until the Simulator starts",
    );
    assert.strictEqual(snapshot.failure, undefined, "the runtime's disabled debugging is no reason of the Simulator's");

    // A window connection survives End Debug, but changing targets must release it even
    // without an attached debugger. Selecting the old target again cannot reconnect it.
    await sidebar.select(PROJECT_ID);
    await controllerModel.refresh();
    await sidebar.redraw();
    const returned = sidebar.states().pop();
    assert.strictEqual(returned?.selectedId, PROJECT_ID);
    assert.strictEqual(returned?.bar?.session?.id, "connect");
    assert.strictEqual(returned?.bar?.state, "Not connected");
  });

  test("live values asks to connect to a selected runtime without a session", async () => {
    // Catches Live Values telling the user to Start a selected online runtime that it has no session with, which only
    // Connect can give it (specification 25, section 4.4). The language server words it; the extension shows it.
    const config = getTrustConfiguration(folder.uri);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    await config.update("runtime.controlEndpoint", fake.endpoint, vscode.ConfigurationTarget.WorkspaceFolder);
    await setSelectedRuntimeId(fake.endpoint);
    const capture = captureWebviewPanels();
    cleanups.push(() => capture.restore());

    await vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
    const live = await waitFor("Live Values", () => capture.panels.find((panel) => panel.viewType === "trust-io-panel"));
    const connect = "Connect to the selected runtime to see live values.";
    await waitFor("the guidance in Live Values", () => (lastStatus(live) === connect ? connect : undefined));
    // Live Values republishes its unavailable state at 100 and 500 ms; the guidance stays.
    await new Promise((resolve) => setTimeout(resolve, 700));
    assert.strictEqual(lastStatus(live), connect);
    const rendered = renderLiveValues(live.posted);
    assert.strictEqual(rendered.status, connect, "the panel shows the guidance");
    assert.notStrictEqual(rendered.state, "Debugging disabled", "no Connect has found debugging disabled");
  });

  test("live values reads a connected runtime that keeps debugging disabled", async () => {
    // Specification 25, sections 4.1, 4.4 and 5.1: a runtime that answered Connect is the window's connection, and Live
    // Values reads it over that connection without a debug session, also when it keeps debugging disabled. Catches Live
    // Values asking to Connect to, or to debug, a runtime the window is connected to (F21), a read that waits for a
    // session the runtime never gives, and a canvas issue that tells the user to open Devices & Connections from
    // inside it.
    await setControlAuthToken(fake.endpoint, TOKEN);
    const capture = captureWebviewPanels();
    cleanups.push(() => capture.restore());
    const canvas = await openCanvas(capture, fake.endpoint);
    canvas.receive({ type: "runtimeConnect", controlRevision: postedGraphs(canvas).slice(-1)[0].controlRevision, endpoint: fake.endpoint, label: "Cpu" });
    await waitFor("the runtime selected by Connect", () => getSelectedRuntimeId() === fake.endpoint);

    // Live Values shows the runtime's own scan, which it reads with io.read over the window's connection.
    await vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
    const live = await waitFor("Live Values", () => capture.panels.find((panel) => panel.viewType === "trust-io-panel"));
    const shown = () => lastRows(live).map((row) => [row.address, row.value]);
    const scan = [["%IX0.0", "TRUE"], ["%QX0.0", "FALSE"]];
    await waitFor("the runtime's values in Live Values", () => JSON.stringify(shown()) === JSON.stringify(scan));
    assert.ok(fake.requests.includes("io.read"), `Live Values asks the runtime: ${fake.requests.join(", ")}`);
    // Live Values republishes its state without values at 100 and 500 ms; the values must survive all of it.
    await new Promise((resolve) => setTimeout(resolve, 700));
    await waitFor("the runtime's values after the republishing", () => JSON.stringify(shown()) === JSON.stringify(scan));
    const rendered = renderLiveValues(live.posted);
    // The header names the connection and the runtime it reads (sections 4.4 and 6.9; G14), and no message asks for a
    // session, Connect or debugging: the wait for values ended when they arrived.
    assert.strictEqual(rendered.state, "Connected", "the window is connected to the runtime it reads");
    assert.strictEqual(rendered.target, PROJECT_LABEL, "beside the runtime it is about");
    assert.strictEqual(rendered.status, "", "no guidance once the values arrived");
    // The window is connected to the runtime that runs: the status bar shows its state, as the side panel's bar does.
    const statusBar = await statusBarText();
    assert.strictEqual(statusBar, `$(circle-filled) truST: ${PROJECT_LABEL} running`, "the status bar names the state");

    // Devices & Connections says why the runtime gives no debug session, without sending the user to itself.
    const issue = await waitFor("the reason in Devices & Connections", () =>
      postedGraphs(canvas).flatMap((graph) => graph.faults).find((fault) => /debugging is disabled/i.test(fault.label)));
    for (const part of ["debug_enabled", "[runtime.control]", "runtime.toml"]) {
      assert.ok(issue.label.includes(part), `the issue names ${part}: ${issue.label}`);
    }
    assert.ok(!issue.label.includes("Devices & Connections"), `the issue does not point at its own view: ${issue.label}`);
  });

  test("the bar's Disconnect clears the rows Live Values read over the window's connection", async () => {
    // Specification 25, section 4.4: a disconnected path clears stale values through the one unavailable route, whose
    // guidance for an online runtime that the lifecycle does not name connected is to Connect. Live Values is hidden
    // when the bar disconnects, so that the runtime status is all that tells it the connection ended: no read of the
    // reader can find the connection gone first. Catches Live Values that keeps the rows, scan and forced badges it
    // read over the window's connection after a status ended that connection, with no guidance, under a header that
    // no longer says Connected.
    const config = getTrustConfiguration(folder.uri);
    await config.update("runtime.mode", "online", vscode.ConfigurationTarget.WorkspaceFolder);
    const capture = captureWebviewPanels();
    cleanups.push(() => capture.restore());
    const sidebar = openSidebar();
    cleanups.push(() => sidebar.dispose());
    await waitFor("the project's runtime in the Target picker", async () =>
      (await sidebar.pickerItems()).some((item) => item.id === PROJECT_ID));
    await sidebar.select(PROJECT_ID);
    await sidebar.control("connect");
    await waitFor("the bar connected to the project's runtime", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.session?.id === "disconnect"));

    const canvas = await openCanvas(capture, fake.endpoint);
    const notice = () => postedGraphs(canvas).slice(-1)[0]?.faults.some((fault) => /debugging is disabled/i.test(fault.label));
    await waitFor("the same capability notice after sidebar Connect", () => notice());

    await vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
    const live = await waitFor("Live Values", () => capture.panels.find((panel) => panel.viewType === "trust-io-panel"));
    const shown = () => lastRows(live).map((row) => [row.address, row.value]);
    const scan = [["%IX0.0", "TRUE"], ["%QX0.0", "FALSE"]];
    await waitFor("the runtime's values in Live Values", () => JSON.stringify(shown()) === JSON.stringify(scan));

    live.setVisible(false);
    await sidebar.control("disconnect");
    await waitFor("the bar not connected again", () =>
      sidebar.states().reverse().find((state) => state.selectedId === PROJECT_ID && state.bar?.session?.id === "connect"));
    await waitFor("the previous controller notice to clear", () => notice() === false);
    live.setVisible(true);
    const connect = "Connect to the selected runtime to see live values.";
    await waitFor("the guidance in Live Values", () => (lastStatus(live) === connect ? connect : undefined));
    // Live Values republishes its unavailable state at 100 and 500 ms, and no read of the ended connection may follow it.
    await new Promise((resolve) => setTimeout(resolve, 700));
    assert.deepStrictEqual(shown(), [], "the rows read over the ended connection are gone");
    const rendered = renderLiveValues(live.posted);
    assert.strictEqual(rendered.status, connect, "the panel asks to connect");
    assert.notStrictEqual(rendered.state, "Connected", "the window is no longer connected");
  });

  test("debug attach starts its session in the folder whose settings named the runtime", async () => {
    // Specification 25, section 5.1, and G347: Debug attach resolves the runtime for runtimeConfigTarget(), here the
    // active editor's folder, the second of a multi-root workspace; its attach session starts in that folder, with it as
    // the working folder and the runtime root. Catches a session started in the workspace's first folder, whose runtime
    // root and attach record then name another project than the runtime's, so inline values fail closed.
    const debugging = await startFakeRuntime({ debugEnabled: true });
    cleanups.push(() => debugging.close());
    await setControlAuthToken(debugging.endpoint, TOKEN);
    cleanups.push(() => setControlAuthToken(debugging.endpoint, ""));

    // A second folder after the first, which keeps the extension host running.
    const second = vscode.Uri.file(fs.mkdtempSync(path.join(os.tmpdir(), "trust-connect-second-")));
    const source = vscode.Uri.joinPath(second, "src", "Main.st");
    fs.mkdirSync(path.dirname(source.fsPath));
    fs.writeFileSync(source.fsPath, "PROGRAM Main\nEND_PROGRAM\n");
    const index = vscode.workspace.workspaceFolders?.length ?? 1;
    assert.ok(vscode.workspace.updateWorkspaceFolders(index, 0, { uri: second }), "the second folder is added");
    cleanups.push(async () => {
      const added = vscode.workspace.workspaceFolders?.findIndex((candidate) => candidate.uri.fsPath === second.fsPath);
      if (added !== undefined && added >= 0) {
        vscode.workspace.updateWorkspaceFolders(added, 1);
        await waitFor("the second folder to go", () => !vscode.workspace.getWorkspaceFolder(second) || undefined);
      }
      fs.rmSync(second.fsPath, { recursive: true, force: true });
    });
    await waitFor("the second folder", () => vscode.workspace.getWorkspaceFolder(second));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(source));
    assert.strictEqual(runtimeLifecycleService.runtimeConfigTarget()?.fsPath, second.fsPath, "the editor's folder is the target");

    // Records the session Debug attach starts, after the extension's own provider, and cancels it: the fake answers no
    // debug requests. VS Code gave the providers no folder for a folder added during the run (it gives the first), so
    // the test reads what the extension sets: the session's working folder and runtime root.
    const started: Array<{ cwd?: unknown; runtimeRoot?: unknown }> = [];
    const recorder = vscode.debug.registerDebugConfigurationProvider("structured-text", {
      resolveDebugConfiguration(_folder, configuration) {
        if (configuration.request === "attach" && configuration.endpoint === debugging.endpoint) {
          started.push({ cwd: configuration.cwd, runtimeRoot: configuration.runtimeRoot });
          return undefined;
        }
        return configuration;
      },
    });
    cleanups.push(() => recorder.dispose());

    const result = await runtimeLifecycleService.attachRemote(debugging.endpoint, "Cpu");
    assert.strictEqual(result.ok, false, "the cancelled session does not attach");
    assert.deepStrictEqual(
      started,
      [{ cwd: second.fsPath, runtimeRoot: second.fsPath }],
      "the session's working folder and runtime root are the second folder, the target's",
    );

    // Specification 25 §6.8: a caller that knows the runtime's project names its folder, as a managed runtime's Start
    // does, and it wins over the active editor's folder. Catches a Debug attach that took runtimeConfigTarget() whatever
    // the caller knew, so a managed runtime of the first folder started its session in the second.
    const first = vscode.workspace.workspaceFolders?.[0]?.uri;
    assert.ok(first && first.fsPath !== second.fsPath, "the first folder is another one");
    const named = await runtimeLifecycleService.attachRemote(debugging.endpoint, "Cpu", first);
    assert.strictEqual(named.ok, false, "the cancelled session does not attach");
    assert.deepStrictEqual(
      started[1],
      { cwd: first.fsPath, runtimeRoot: first.fsPath },
      "the session starts in the folder the caller named",
    );
  });
});
