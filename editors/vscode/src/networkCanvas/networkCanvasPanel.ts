import * as vscode from "vscode";
import * as path from "path";
import { randomUUID } from "crypto";

import { controllerModel, type ControllerView } from "../controllerBar";
import { performInspectorControl } from "../controllerActions";
import { getTrustConfiguration } from "../configuration";
import { debugChannel } from "../debug/configuration";
import type { CommCapabilitiesResponse } from "../communication/capability";
import type {
  CommApplyResponse,
  CommSchemaResponse,
} from "../communication/schemaForm";
import {
  openRuntimePane,
  resolveRuntimeTarget,
  resolveRuntimeTargetFromSettings,
  type RuntimeTarget,
} from "../runtimeTarget";
import { getControlAuthToken } from "../runtimeAuth";
import { getRuntimeLabels } from "../runtimeLabels";
import { projectRequest } from "../projectRequest";
import { RuntimeControlError } from "../runtimeControlClient";
import { localSimControl } from "../simControl";
import {
  runtimeLifecycleService,
  type RuntimeLifecycleSnapshot,
  type RuntimeStartFailure,
} from "../runtimeLifecycle";
import type { IoState } from "../io-panel/types";
import { getSelectedRuntimeId, setSelectedRuntimeId } from "../selectedRuntime";
import { latestSimulatorSpeedRead } from "../simulationSpeed";
import { selectRunTarget } from "../runTargetSelection";
import { SIMULATOR_RUNTIME_ID } from "../trustHomeModel";
import {
  listManagedRuntimes,
  onDidChangeManagedRuntimes,
  showManagedRuntimeLogs,
  startManagedRuntime,
  stopManagedRuntime,
} from "../localRuntime";
import { formRoutes, type RouteFor } from "./formRoutes";
import {
  attachManagedRuntimeAfterStart,
  disconnectManagedRuntimeAfterStop,
} from "../managedRuntimeSession";
import type { FleetTopologyResponse } from "./fleetTopology";
import {
  presentCanvasReply,
  requestCanvasAct,
  requestCanvasTopology,
  type CanvasGatheredReports,
  type CanvasLiveRuntime,
  type CanvasTopologyRequest,
  type DiscoveredAdsFacts,
} from "./canvasCommands";
import { diagnoseSocket } from "./socketDiagnosis";
import { readSocketTraffic, replyToAsker, saveSocketCapture, trafficMessageOf } from "./socketTraffic";
import {
  isNetworkCanvasStage,
  nextNetworkCanvasStage,
  type NetworkCanvasStage,
} from "./model";
import { attachPlantsToRuntime, canvasGraph, projectPlantRuntimeId } from "./graphData";
import {
  DiscoveryRequestTracker,
  isActiveWebviewSession,
} from "./discoverySession";
import {
  parseDiscoveryEnvelope,
  runNetworkCanvasDiscovery,
  type DiscoveryMessageEnvelope,
} from "./discoveryController";
import { NetworkCanvasProtocolActions } from "./protocolActions";
import { networkCanvasWebviewHtml } from "./webviewHtml";
import { NetworkCanvasFleetActions } from "./fleetActions";
import { NetworkCanvasConfigurationActions } from "./configurationActions";
import { becameVisible } from "./panelVisibility";
import {
  LatestRefreshCoordinator,
  type LatestRefreshContext,
} from "./refreshCoordinator";
import { loadNetworkCanvasRefreshData, type NetworkCanvasRefreshData } from "./refreshData";
import {
  loadProjectPlantTopology,
  savedProjectPlantTopology,
  projectPlantEditor,
  removeProjectPlant,
  saveProjectPlant,
} from "./canvasDataService";
import { decodeCanvasMessage, decodeOpenControlStudioMessage } from "./canvasMessageRouter";
import { CONTROL_STUDIO_OPEN_COMMAND } from "../controlStudio/panel";
import { listSerialPorts, bindComputer, installHostRuntime, addComputer, workspaceComputers } from "./computers";
import { EquipmentHardwareHandoff } from "./equipmentHandoff";
import {
  type PlantSignalCatalog,
  unavailablePlantSignals,
} from "./plant/signalCatalog";
import { decodePlantContractError } from "./plant/contract";
import { plantSaveResultLabel } from "./plant/service";
import { DeviceSearch } from "./deviceSearch";
import { installChip } from "./chipInstall";
import type { NCGraph, NCPlant } from "./webview/types";

export const NETWORK_CANVAS_COMMAND = "trust-lsp.networkCanvas.open";

const NETWORK_CANVAS_VIEW_TYPE = "trust-network-canvas";
const REFRESH_INTERVAL_MS = 1500;
const IO_RENDER_INTERVAL_MS = 100;

let panel: vscode.WebviewPanel | undefined;
const deviceSearch = new DeviceSearch();
let addOptions: NCGraph["addOptions"];
const equipmentHandoff = new EquipmentHardwareHandoff((message) => {
  void panel?.webview.postMessage(message);
});
let extensionContext: vscode.ExtensionContext | undefined;
let currentStage: NetworkCanvasStage = "welcome";
let deviceRequested = false;
let lastFailure: RuntimeStartFailure | undefined;
let refreshTimer: NodeJS.Timeout | undefined;
let refreshPollRunning = false;
let refreshPollGeneration = 0;
let ioRenderTimer: NodeJS.Timeout | undefined;
let pendingIoState: IoState | undefined;
let activeProtocol = "simulated";
let activeSchema: CommSchemaResponse | undefined;
let lastCapabilities: CommCapabilitiesResponse | undefined;
let lastSnapshot: RuntimeLifecycleSnapshot | undefined;
// The sessions shown by the graph, never a session id supplied by the webview.
let drawnSnapshot: RuntimeLifecycleSnapshot | undefined;
let drawnController: ControllerView | undefined;
let controlRevision = 0;
let lastTopology: FleetTopologyResponse | undefined;
// What the runtimes and the project's configuration answered in the last round; the server merges it
// with the extension's own facts each time the canvas draws.
let lastGathered: CanvasGatheredReports & { project_dir?: string } = { peers: [] };
// The simulator target adopted in the last round, which a simulator node's Identify asks.
let lastSimulatorTarget: RuntimeTarget | undefined;
let graphPostSequence = 0;
let graphFocusDue = false;
let lastTopologyError: string | undefined;
// The candidates of the last search, which the server matches against the configured ADS devices.
let lastDiscovered: readonly unknown[] = [];
let lastDiscoveredAds: readonly DiscoveredAdsFacts[] = [];
let lastManagedRuntimes: NetworkCanvasRefreshData["managed"] = [];
let lastTransports: NetworkCanvasRefreshData["targets"] = [];
let routeFor: RouteFor = () => ({});
let activeRuntimeTarget: RuntimeTarget | undefined;
let lastApplyResult: CommApplyResponse | undefined;
let searchQuery = "";
let pinnedNodeId: string | undefined;
let pendingFocusNodeId: string | undefined;
let quickAddOpen = false;
let runtimeSetupMessage: string | undefined;
let getLanguageClient:
  | (() => { sendRequest(method: string, params: unknown): Promise<unknown> } | undefined)
  | undefined;
let compiledBindings: unknown;
let compiledBindingsRoot: string | undefined;
let lastPlantTopology: NCPlant[] | undefined;
let lastPlantEndpoint: string | undefined;
let lastPlantSignals: PlantSignalCatalog | undefined;
let lastPlantEditorTables: Record<string, unknown> | undefined;
const refreshCoordinator = new LatestRefreshCoordinator();
const discoveryRequests = new DiscoveryRequestTracker<vscode.WebviewPanel>();
let activeDiscoveryRequest:
  | { readonly sessionId: string; readonly requestId: number }
  | undefined;
let activeWebviewSessionId: string | undefined;

const protocolActions = new NetworkCanvasProtocolActions({
  route: (message) => routeFor(message),
  panel: () => panel,
  extensionContext: () => extensionContext,
  runtimeTarget: () => activeRuntimeTarget,
  refresh: refreshNetworkCanvasPanel,
  startRuntime: startConfiguredRuntime,
});
const fleetActions = new NetworkCanvasFleetActions({
  extensionContext: () => extensionContext,
  focusEndpoint: (nodeId) => {
    pendingFocusNodeId = nodeId;
    pinnedNodeId = nodeId;
  },
  refresh: refreshNetworkCanvasPanel,
});
const configurationActions = new NetworkCanvasConfigurationActions({
  route: (message) => routeFor(message),
  commit: (protocol, result) => {
    activeProtocol = protocol;
    lastApplyResult = result;
  },
  refresh: refreshNetworkCanvasPanel,
  // With the request's result: the refresh's own post of it can be overtaken by a newer drawing, and
  // the forms' actions work again only where the canvas holds it (specification 25 §5.9).
  answered: (result) => {
    void panel?.webview.postMessage({ type: "formAnswered", applyResult: result });
  },
});

export function registerNetworkCanvasPanel(
  context: vscode.ExtensionContext,
  deps: {
    getClient: () =>
      | { sendRequest(method: string, params: unknown): Promise<unknown> }
      | undefined;
  }
): void {
  getLanguageClient = deps.getClient;
  context.subscriptions.push(
    vscode.commands.registerCommand(NETWORK_CANVAS_COMMAND, async (request?: unknown) => {
      if (isRecord(request) && typeof request.focusNodeId === "string") {
        pendingFocusNodeId = request.focusNodeId;
        pinnedNodeId = request.focusNodeId;
      }
      await showNetworkCanvasPanel(context);
      await equipmentHandoff.open(request);
    })
  );
  context.subscriptions.push(
    controllerModel.onDidChange(() => {
      void refreshNetworkCanvasPanel();
    }),
    runtimeLifecycleService.onDidChange(() => {
      void refreshNetworkCanvasPanel();
    })
  );
  context.subscriptions.push(
    runtimeLifecycleService.onDidIoStateChange((ioState) => {
      renderNetworkCanvasIoState(ioState);
    })
  );
  // A managed runtime starting/stopping (here or from the Run bar) re-renders its node state.
  context.subscriptions.push(
    onDidChangeManagedRuntimes(() => {
      void refreshNetworkCanvasPanel();
    })
  );
  // A saved program changes the compiled signals a plant can bind to.
  context.subscriptions.push(
    vscode.workspace.onDidSaveTextDocument((document) => {
      if (document.languageId !== "structured-text") return;
      compiledBindings = undefined;
      void refreshNetworkCanvasPanel();
    })
  );
}

async function showNetworkCanvasPanel(
  context: vscode.ExtensionContext
): Promise<void> {
  extensionContext = context;
  if (panel) {
    panel.reveal(vscode.ViewColumn.Beside);
  } else {
    panel = vscode.window.createWebviewPanel(
      NETWORK_CANVAS_VIEW_TYPE,
      "Devices & Connections",
      vscode.ViewColumn.Beside,
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [
          vscode.Uri.file(path.join(context.extensionPath, "media")),
        ],
      }
    );
    panel.webview.html = networkCanvasWebviewHtml(panel.webview, context);
    let wasVisible = panel.visible;
    panel.onDidDispose(() => {
      deviceSearch.dispose();
      addOptions = undefined;
      equipmentHandoff.dispose();
      refreshCoordinator.invalidate();
      discoveryRequests.invalidate();
      activeDiscoveryRequest = undefined;
      activeWebviewSessionId = undefined;
      panel = undefined;
      currentStage = "welcome";
      deviceRequested = false;
      lastFailure = undefined;
      activeProtocol = "simulated";
      activeSchema = undefined;
      lastTopology = undefined;
      configurationActions.dismissResult();
      lastApplyResult = undefined;
      searchQuery = "";
      pinnedNodeId = undefined;
      pendingFocusNodeId = undefined;
      quickAddOpen = false;
      runtimeSetupMessage = undefined;
      activeRuntimeTarget = undefined;
      activeSchema = undefined;
      lastCapabilities = undefined;
      lastSnapshot = undefined;
      drawnSnapshot = undefined;
      drawnController = undefined;
      lastTopology = undefined;
      lastGathered = { peers: [] };
      lastSimulatorTarget = undefined;
      lastTopologyError = undefined;
      lastDiscovered = [];
      lastDiscoveredAds = [];
      routeFor = () => ({});
      lastTransports = [];
      lastManagedRuntimes = [];
      lastPlantTopology = undefined;
      lastPlantEndpoint = undefined;
      lastPlantSignals = undefined;
      lastPlantEditorTables = undefined;
      pendingIoState = undefined;
      if (ioRenderTimer) {
        clearTimeout(ioRenderTimer);
        ioRenderTimer = undefined;
      }
      stopPolling();
    });
    panel.onDidChangeViewState(({ webviewPanel }) => {
      const panelBecameVisible = becameVisible(
        wasVisible,
        webviewPanel.visible
      );
      wasVisible = webviewPanel.visible;
      if (panelBecameVisible) {
        deviceSearch.observe(context, () => void refreshNetworkCanvasPanel());
        startPolling();
        discoveryRequests.invalidate();
        activeDiscoveryRequest = undefined;
        if (activeWebviewSessionId) {
          void webviewPanel.webview.postMessage({
            type: "discoverReset",
            sessionId: activeWebviewSessionId,
          });
        }
        void webviewPanel.webview.postMessage({ type: "browseReset" });
        void refreshNetworkCanvasPanel();
      } else if (!webviewPanel.visible) {
        stopPolling();
        deviceSearch.suspend();
        refreshCoordinator.invalidate();
        discoveryRequests.invalidate();
        activeDiscoveryRequest = undefined;
      }
    });
    panel.webview.onDidReceiveMessage((message: unknown) => {
      void handleWebviewMessage(message);
    });
    context.subscriptions.push(panel);
  }
  startPolling();
  void refreshNetworkCanvasPanel();
}

async function refreshNetworkCanvasPanel(): Promise<void> {
  const panelRef = panel;
  if (!panelRef || !panelRef.visible) {
    return;
  }
  await refreshCoordinator.request((context) =>
    refreshNetworkCanvasPanelOnce(panelRef, context)
  );
}

async function refreshNetworkCanvasPanelOnce(
  panelRef: vscode.WebviewPanel,
  refreshContext: LatestRefreshContext
): Promise<void> {
  const refreshDelayMs = networkCanvasRefreshDelayMs();
  if (refreshDelayMs > 0) {
    await new Promise((resolve) => setTimeout(resolve, refreshDelayMs));
    if (!refreshContext.isCurrent() || panel !== panelRef || !panelRef.visible) {
      return;
    }
  }
  const [snapshot, resolvedRuntime] = await Promise.all([
    runtimeLifecycleService.snapshot(),
    resolveRuntimeTarget(workspaceConfigResource()),
  ]);
  let runtime = resolvedRuntime;
  // The canvas SHOWS the local simulator as a node in the host but NEVER auto-starts it —
  // the user starts it on demand (the node's Start action). The graph below renders it
  // stopped until the lifecycle service proves it is running.
  // The local simulator's debug adapter serves the full control API on its own Unix socket
  // (pinned + token-protected via the launch config, see simControl). If the configured target
  // isn't a reachable online runtime but a local sim session is live, adopt the sim's control
  // endpoint so the add-device flow (comm.schema/comm.apply) + fleet.topology work zero-config.
  // Probe-gated via resolveRuntimeTargetFromSettings — only adopted when the socket actually
  // answers with the token, so reachability stays honest (never green from "a session exists").
  // The simulator adopted below serves the live data under its own endpoint, which its node never
  // shows: the extension starts and stops it (specification 25 §5.1).
  let simulatorEndpoint: string | undefined;
  let simulatorTarget: RuntimeTarget | undefined;
  if (
    runtime.status !== "online_reachable" &&
    snapshot.simulatorSessionId
  ) {
    const launch = runtimeLifecycleService.getSimulatorSession();
    const sim = await localSimControl(launch?.workspaceFolder?.uri.fsPath ?? workspaceConfigResource()?.fsPath);
    if (sim) {
      const simTarget = await resolveRuntimeTargetFromSettings({
        mode: "online",
        endpoint: sim.endpoint,
        authToken: sim.authToken,
        endpointEnabled: true,
        label: "Simulator",
      });
      if (simTarget.status === "online_reachable") {
        runtime = simTarget;
        simulatorEndpoint = simTarget.endpoint;
        simulatorTarget = simTarget;
      }
    }
  }
  if (!refreshContext.isCurrent() || panel !== panelRef || !panelRef.visible) {
    return;
  }
  lastSnapshot = snapshot;
  activeRuntimeTarget = runtime;
  lastSimulatorTarget = simulatorTarget;
  void postNetworkCanvasGraph(panelRef, false);

  const projectDir = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  const programs = extensionContext ? listManagedRuntimes(extensionContext) : Promise.resolve([]);
  const refreshData = await loadNetworkCanvasRefreshData({
    programs,
    context: extensionContext,
    projectDir,
    runtime,
    simulatorEndpoint,
    loadPeers: async () =>
      (await resolveFleetTargets(runtime, await programs)).filter(
        (target) => target.endpoint && target.endpoint !== runtime.endpoint
      ),
  });
  if (!refreshContext.isCurrent() || panel !== panelRef || !panelRef.visible) {
    return;
  }
  activeSchema = refreshData.schema;
  lastCapabilities = refreshData.capabilities;
  if (lastGathered.project_dir !== projectDir) {
    lastPlantTopology = undefined;
    lastPlantEndpoint = undefined;
  }
  lastGathered = { ...refreshData.gathered, project_dir: projectDir };
  runtimeSetupMessage = refreshData.runtimeSetupMessage;
  lastManagedRuntimes = refreshData.managed;
  lastTransports = refreshData.targets;
  // The server merges the round with the extension's facts; the plants below read the project's
  // merged topology.
  const drawing = await postNetworkCanvasGraph(panelRef, false);
  if (!drawing || !refreshContext.isCurrent() || panel !== panelRef || !panelRef.visible) {
    return;
  }
  // The project's simulated plants and the signals they can bind to (specification 47).
  const [plants, plantSignals, plantEditorTables] = await Promise.all([
    extensionContext && projectDir
      ? loadProjectPlantTopology(extensionContext, projectDir, drawing.plantRuntime)
      : Promise.resolve(undefined),
    currentPlantSignals(projectDir, snapshot.ioState, refreshData.schema, lastTopology),
    currentPlantEditorTables(projectDir),
  ]);
  if (!refreshContext.isCurrent() || panel !== panelRef || !panelRef.visible) {
    return;
  }
  lastPlantTopology = plants;
  lastPlantEndpoint = drawing.plantRuntime?.endpoint;
  lastPlantSignals = plantSignals;
  lastPlantEditorTables = plantEditorTables;
  await postNetworkCanvasGraph(panelRef, true);
}

/**
 * Draws the canvas: `trust-lsp.devicesTopology` merges the last round's answers with the extension's
 * own facts (the simulator's lifecycle, the last failure, the catalog, the managed runtimes, the
 * session and the add flow) and answers the graph (specification 25 §5.15). Only the latest request
 * draws; a pending focus waits for the next drawing after a refresh.
 */
async function postNetworkCanvasGraph(
  panelRef: vscode.WebviewPanel,
  applyPendingFocus: boolean,
): Promise<{ plantRuntime?: CanvasLiveRuntime } | undefined> {
  const snapshot = lastSnapshot;
  if (!snapshot || panel !== panelRef || !panelRef.visible) {
    return;
  }
  graphFocusDue = graphFocusDue || applyPendingFocus;
  const sequence = ++graphPostSequence;
  const controller = controllerModel.current();
  const answer = await requestCanvasTopology(canvasTopologyRequest(snapshot, controller));
  if (sequence !== graphPostSequence || panel !== panelRef || !panelRef.visible) {
    return;
  }
  routeFor = formRoutes(answer, lastTransports);
  lastTopology = answer.local;
  lastTopologyError = answer.topology_error;
  lastDiscoveredAds = answer.discovered;
  const graph = canvasGraph(answer.fleet, {
    searchQuery,
    topologyError: answer.topology_error,
  });
  graph.discoveryProtocols = answer.discovery_protocols;
  graph.defaultRuntimeId = answer.default_runtime_id;
  graph.plantRuntimeId = answer.plant_runtime_id;
  graph.addOptions = addOptions = answer.add_options;
  graph.editUnavailable = answer.edit_unavailable;
  const plantRuntimeId = projectPlantRuntimeId(graph);
  const plantRuntime = routeFor({ runtimeId: plantRuntimeId }).runtime;
  if (plantRuntimeId && lastGathered.project_dir) {
    const plants = answer.plant_status_current
      ? lastPlantTopology
      : savedProjectPlantTopology(lastGathered.project_dir);
    if (plants) attachPlantsToRuntime(graph, plantRuntimeId, plants);
  }
  // Reuse the revision across polls of the same sessions so ordinary redraws do not lose clicks.
  if (!drawnSnapshot || drawnSnapshot.simulatorSessionId !== snapshot.simulatorSessionId ||
      drawnSnapshot.sessionId !== snapshot.sessionId ||
      drawnController?.target.endpoint !== controller?.target.endpoint ||
      drawnController?.selectionId !== controller?.selectionId ||
      JSON.stringify(drawnController?.expected) !== JSON.stringify(controller?.expected)) {
    controlRevision = sequence;
  }
  graph.controlRevision = controlRevision;
  drawnSnapshot = snapshot;
  drawnController = controller;
  void panelRef.webview.postMessage({ type: "graph", graph });
  void panelRef.webview.postMessage({
    type: "meta",
    schema: activeSchema,
    applyResult: lastApplyResult,
    reachable: activeRuntimeTarget?.status === "online_reachable",
    setupMessage: runtimeSetupMessage,
    plantSignals: lastPlantSignals,
    plantEditor: lastPlantEditorTables,
    discoveredAds: lastDiscoveredAds,
  });
  if (graphFocusDue) {
    graphFocusDue = false;
    if (pendingFocusNodeId) {
      void panelRef.webview.postMessage({
        type: "focusNode",
        nodeId: pendingFocusNodeId,
      });
      pendingFocusNodeId = undefined;
    }
  }
  return { plantRuntime };
}

function renderNetworkCanvasIoState(ioState: IoState): void {
  pendingIoState = ioState;
  if (ioRenderTimer) {
    return;
  }
  ioRenderTimer = setTimeout(() => {
    ioRenderTimer = undefined;
    const nextIoState = pendingIoState;
    pendingIoState = undefined;
    if (!nextIoState || !lastSnapshot || !panel?.visible) {
      return;
    }
    lastSnapshot = { ...lastSnapshot, ioState: nextIoState };
    void postNetworkCanvasGraph(panel, false);
  }, IO_RENDER_INTERVAL_MS);
}

/** The PLC signals a plant can bind to, as Rust builds them (`plant.signals`, specification 47 §8). */
async function currentPlantSignals(
  projectDir: string | undefined,
  live: import("../io-panel/types").IoState,
  communicationSchema?: CommSchemaResponse,
  communicationTopology?: import("./fleetTopology").FleetTopologyResponse
): Promise<PlantSignalCatalog> {
  const rootUri = vscode.workspace.workspaceFolders?.[0]?.uri.toString();
  const client = getLanguageClient?.();
  if (!extensionContext || !projectDir || !rootUri || !client) {
    return unavailablePlantSignals("Compiled PLC signals are not available yet.");
  }
  if (compiledBindings === undefined || compiledBindingsRoot !== rootUri) {
    compiledBindingsRoot = rootUri;
    try {
      compiledBindings = await client.sendRequest("workspace/executeCommand", {
        command: "trust-lsp.hmiBindings",
        arguments: [{ root_uri: rootUri }],
      });
    } catch (error) {
      compiledBindings = {
        ok: false,
        error: error instanceof Error ? error.message : String(error),
      };
    }
  }
  try {
    return (await projectPlantEditor(extensionContext, projectDir).signals({
      compiled: compiledBindings,
      live,
      communicationSchema,
      communicationTopology,
    })) as unknown as PlantSignalCatalog;
  } catch (error) {
    return unavailablePlantSignals(error instanceof Error ? error.message : String(error));
  }
}

/** The plant editor's tables from `plant.capabilities`, or none while the session cannot answer. */
async function currentPlantEditorTables(
  projectDir: string | undefined
): Promise<Record<string, unknown> | undefined> {
  if (!extensionContext || !projectDir) return undefined;
  try {
    return await projectPlantEditor(extensionContext, projectDir).tables();
  } catch (error) {
    console.warn(
      "[truST] The plant editor is unavailable:",
      error instanceof Error ? error.message : String(error)
    );
    return undefined;
  }
}

// §12.10 hybrid source: the primary runtime plus any configured fleet peers, each probed.
// Peers that don't resolve to a reachable online runtime contribute nothing to the merge.
async function resolveFleetTargets(
  primary: RuntimeTarget,
  programs: readonly { liveControlEndpoint?: string }[],
): Promise<RuntimeTarget[]> {
  const fleetEndpointLabels = new Map(Object.entries(getRuntimeLabels()));
  const extra = trustConfig().get<string[]>("runtime.fleetEndpoints", []);
  const endpoints = [
    ...new Set(
      [...(extra ?? []), ...programs.map(program => program.liveControlEndpoint ?? "")]
        .map((endpoint) => endpoint.trim())
        .filter((endpoint) => endpoint.length > 0 && endpoint !== primary.endpoint)
    ),
  ];
  if (endpoints.length === 0) {
    return [primary];
  }
  const peers = await Promise.all(
    endpoints.map(async (endpoint) =>
      resolveRuntimeTargetFromSettings({
        mode: "online",
        endpoint,
        authToken: await getControlAuthToken(endpoint),
        endpointEnabled: true,
        label: fleetEndpointLabels.get(endpoint),
      }).catch(() => undefined)
    )
  );
  return [primary, ...peers.filter((peer): peer is RuntimeTarget => peer !== undefined)];
}

function workspaceConfigResource(): vscode.Uri | undefined {
  return vscode.workspace.workspaceFolders?.[0]?.uri;
}

function trustConfig(): vscode.WorkspaceConfiguration {
  return getTrustConfiguration(workspaceConfigResource());
}

// §0.5 Discover: run `comm.discover` for each selected protocol IN SEQUENCE (clear per-row
// progress), then post the combined candidates. Degrades gracefully if the verb isn't there yet.
async function handleDiscover(message: Record<string, unknown>): Promise<void> {
  const panelRef = panel;
  const contextRef = extensionContext;
  const envelope = parseDiscoveryEnvelope(message);
  if (
    !panelRef ||
    !contextRef ||
    !envelope ||
    !isActiveWebviewSession(envelope.sessionId, activeWebviewSessionId)
  ) {
    return;
  }
  const token = discoveryRequests.start(panelRef);
  activeDiscoveryRequest = {
    sessionId: envelope.sessionId,
    requestId: envelope.requestId,
  };
  const discoveryRuntimeTarget = await resolveDiscoveryRuntimeTarget(envelope);
  if (!discoveryRequests.isCurrent(token, panelRef)) {
    return;
  }
  await runNetworkCanvasDiscovery(envelope, {
    panel: panelRef,
    extensionContext: contextRef,
    runtimeTarget: discoveryRuntimeTarget,
    tracker: discoveryRequests,
    token,
    adsPorts: trustConfig().get<unknown[]>("ads.discoveryPorts"),
    onCandidates: (candidates) => {
      lastDiscovered = candidates;
      void refreshNetworkCanvasPanel();
    },
  });
}

async function resolveDiscoveryRuntimeTarget(
  envelope: DiscoveryMessageEnvelope
): Promise<RuntimeTarget | undefined> {
  if (envelope.request.origin === "this_host") {
    return undefined;
  }
  const endpoint = envelope.request.originEndpoint?.trim();
  if (endpoint && endpoint === activeRuntimeTarget?.endpoint) {
    // The workspace runtime: its token came from trust-runtime with the endpoint (spec 11
    // §6.8.0a), which SecretStorage, keyed by endpoint text, may not hold after a restart.
    return activeRuntimeTarget;
  }
  if (endpoint) {
    return resolveRuntimeTargetFromSettings({
      mode: "online",
      endpoint,
      authToken: await getControlAuthToken(endpoint),
      endpointEnabled: true,
      label: envelope.request.origin,
    }).catch(() => undefined);
  }
  return envelope.request.origin === "runtime:local"
    ? activeRuntimeTarget
    : undefined;
}

function networkCanvasRefreshDelayMs(): number {
  const value = Number(
    process.env.TRUST_VSCODE_NETWORK_CANVAS_REFRESH_DELAY_MS ?? 0
  );
  if (!Number.isFinite(value) || value <= 0) {
    return 0;
  }
  return Math.min(Math.floor(value), 10_000);
}
async function handleWebviewMessage(value: unknown): Promise<void> {
  if (await equipmentHandoff.handle(value)) return;
  const message = decodeCanvasMessage(value);
  if (!message) {
    return;
  }
  switch (message.type) {
    case "ready":
      deviceSearch.dispose();
      if (extensionContext && panel?.visible) deviceSearch.observe(extensionContext, () => void refreshNetworkCanvasPanel());
      discoveryRequests.invalidate();
      activeDiscoveryRequest = undefined;
      activeWebviewSessionId =
        typeof message.sessionId === "string" ? message.sessionId : undefined;
      if (panel && activeWebviewSessionId) {
        void panel.webview.postMessage({
          type: "discoverReset",
          sessionId: activeWebviewSessionId,
        });
      }
      await refreshNetworkCanvasPanel();
      break;
    case "search":
      searchQuery = typeof message.query === "string" ? message.query : "";
      await refreshNetworkCanvasPanel();
      break;
    case "focus":
    case "selectNode":
      pinnedNodeId =
        typeof message.nodeId === "string" && message.nodeId.length > 0
          ? message.nodeId
          : pinnedNodeId;
      await refreshNetworkCanvasPanel();
      break;
    case "action":
      if (message.action === "stopLocalSimulator" && message.controlRevision !== controlRevision) break;
      await handleCanvasAction(
        typeof message.action === "string" ? message.action : ""
      );
      break;
    case "startLocalSimulator":
      await handleCanvasAction("startLocalSimulator");
      break;
    case "addSimulatedDevice":
      currentStage = "connected";
      deviceRequested = true;
      {
        const result = await runtimeLifecycleService.requestIoState();
        lastFailure = result.ok ? undefined : result.failure;
      }
      await refreshNetworkCanvasPanel();
      break;
    case "nextStep":
      currentStage = nextNetworkCanvasStage(currentStage);
      await refreshNetworkCanvasPanel();
      break;
    case "setupProtocol":
    case "adoptDiscovered":
      {
        // devicesTopology resolves driver aliases and the runtime catalog's protocol IDs.
        if (typeof message.protocol !== "string") return;
        activeProtocol = message.protocol;
        currentStage = "add_device";
        quickAddOpen = false;
        configurationActions.dismissResult();
        lastApplyResult = undefined;
        await refreshNetworkCanvasPanel();
      }
      break;
    case "commApply":
      await configurationActions.apply(message);
      break;
    case "commSave":
      // The inspector's Save or Enable, or the add form's Save: written to disk (works stopped/offline).
      await configurationActions.save(message);
      break;
    case "commRemove":
      await configurationActions.save(message, "remove");
      break;
    case "commDisable":
      await configurationActions.save(message, "disable");
      break;
    case "commApplyLive":
      // Explicit "push to the running runtime now" — control channel, online only.
      await configurationActions.apply(message);
      break;
    case "commTest":
      await configurationActions.test(message);
      break;
    case "clearApplyResult":
      configurationActions.dismissResult();
      lastApplyResult = undefined;
      await refreshNetworkCanvasPanel();
      break;
    case "listSerialPorts": {
      const current = panel;
      const ports = extensionContext ? await listSerialPorts(extensionContext).catch(() => undefined) : undefined;
      void current?.webview.postMessage({ type: "serialPorts", ports });
      break;
    }
    case "addHost":
    case "addRuntime": {
      const current = panel;
      const context = extensionContext;
      const bind = context && message.computerId !== undefined
        ? (endpoint: string) => bindComputer(context, message.computerId, endpoint, localRuntimeAddresses())
        : undefined;
      let ok = false;
      try {
        ok = message.type === "addHost" ? await fleetActions.addHost(message, bind) : await fleetActions.addRuntime(message);
        if (ok) deviceSearch.refresh();
      } finally {
        void current?.webview.postMessage({
          type: message.type === "addHost" ? "existingRuntimeAdded" : "localRuntimeAdded", ok,
        });
      }
      break;
    }
    case "discover":
      await handleDiscover(message);
      break;
    case "cancelDiscover":
      if (
        activeDiscoveryRequest &&
        message.sessionId === activeDiscoveryRequest.sessionId &&
        message.requestId === activeDiscoveryRequest.requestId
      ) {
        discoveryRequests.invalidate();
        activeDiscoveryRequest = undefined;
      }
      break;
    case "browseSymbols":
      await protocolActions.browseSymbols(message);
      break;
    case "createRoute":
      // The browse pane owns the visible recovery instructions. Keep this notification aligned with
      // that in-canvas flow; do not send users to retired ADS panels.
      await vscode.window.showInformationMessage(
        "Run the generated ADS route PowerShell as Administrator on the TwinCAT computer, then reopen Browse."
      );
      break;
    case "addTags":
      await protocolActions.addTags(message);
      break;
    case "addAdsTagsBatch":
      await protocolActions.addAdsTagsBatch(message);
      break;
    case "removeAdsTag":
      await protocolActions.removeAdsTag(message);
      break;
    case "checkAdsPort":
      await protocolActions.checkAdsPort(message);
      break;
    case "openAdsDiscoverySettings":
      await vscode.commands.executeCommand(
        "workbench.action.openSettings",
        "trust.ads.discoveryPorts"
      );
      break;
    case "addEthercatChannels":
      await protocolActions.addEthercatChannels(message);
      break;
    case "addExpose":
      await protocolActions.addExpose(message);
      break;
    case "addOpcuaConnection":
      await protocolActions.addOpcuaConnection(message);
      break;
    case "copyText":
      if (typeof message.text === "string" && message.text.length > 0) {
        await vscode.env.clipboard.writeText(message.text);
        await vscode.window.showInformationMessage("Copied to clipboard.");
      }
      break;
    case "setSearch":
      searchQuery = typeof message.query === "string" ? message.query : "";
      await refreshNetworkCanvasPanel();
      break;
    case "setPinnedNode":
    case "focusFault":
      pinnedNodeId =
        typeof message.nodeId === "string" && message.nodeId.length > 0
          ? message.nodeId
          : pinnedNodeId;
      await refreshNetworkCanvasPanel();
      break;
    case "openQuickAdd":
      quickAddOpen = !quickAddOpen;
      await refreshNetworkCanvasPanel();
      break;
    case "setStage":
      if (isNetworkCanvasStage(message.stage)) {
        currentStage = message.stage;
        if (currentStage === "welcome") {
          deviceRequested = false;
          lastFailure = undefined;
        }
        await refreshNetworkCanvasPanel();
      }
      break;
    case "openRuntimePane":
      await openRuntimePane();
      break;
    case "openRuntimeSettings":
      await vscode.commands.executeCommand(
        "trust-lsp.debug.openIoPanelSettings"
      );
      break;
    case "openRuntimeLogs":
      debugChannel().show(true);
      break;
    case "identifyRuntime":
      await identifyRuntime(message);
      break;
    case "trafficRead":
      await socketTraffic(message, false);
      break;
    case "trafficSave":
      await socketTraffic(message, true);
      break;
    case "diagnoseSocket":
      await socketDiagnosis(message);
      break;
    case "runtimeController": {
      if (!drawnController || message.controlRevision !== controlRevision) break;
      const result = await performInspectorControl(drawnController, message.endpoint, message.control);
      if (result?.failed) void vscode.window.showWarningMessage(result.message);
      await controllerModel.refresh();
      await refreshNetworkCanvasPanel();
      break;
    }
    case "runtimeConnect":
      if (message.controlRevision !== controlRevision) break;
      // Connect authenticates without attaching a debugger. A failed
      // Connect changed nothing; its failure stays on this runtime's node (spec 25 §5.1).
      {
        const endpoint =
          typeof message.endpoint === "string" ? message.endpoint : "";
        const label =
          typeof message.label === "string" ? message.label : undefined;
        const selection = getSelectedRuntimeId();
        // Resolve credentials in the scope of the workspace that drew the inspector.
        const result = await runtimeLifecycleService.connectRemote(
          endpoint,
          label,
          workspaceConfigResource()
        );
        if (selection !== getSelectedRuntimeId()) break;
        lastFailure = result.ok ? undefined : result.failure;
        // Connecting also makes this runtime the active Run target (§0.5.11) — one source of truth.
        if (result.ok && endpoint) {
          await setSelectedRuntimeId(endpoint);
        }
      }
      await controllerModel.refresh();
      await refreshNetworkCanvasPanel();
      break;
    case "runtimeDisconnect": {
      if (message.controlRevision !== controlRevision) break;
      const endpoint = typeof message.endpoint === "string" ? message.endpoint.trim() : "";
      if (!endpoint) break;
      // Use the same Rust attachment check as a managed Stop, matching only the endpoint.
      const shown = drawnSnapshot;
      const expected = drawnController?.expected;
      if (shown?.sessionId) {
        const match = await projectRequest<{ ends: boolean }>("trust-lsp.runTargets", {
          action: "managedStopEndsSession",
          stoppedEndpoint: endpoint,
          attached: { mode: shown.status.runtimeMode, state: shown.status.runtimeState, endpoint: shown.sessionEndpoint },
        });
        if (match.ok && match.ends) {
          const ended = await runtimeLifecycleService.stopSessionById(shown.sessionId);
          if (!ended.ok) {
            lastFailure = ended.failure;
            await refreshNetworkCanvasPanel();
            break;
          }
        }
      }
      await projectRequest("trust-lsp.runTargets", { action: "controllerDisconnect", endpoint, expected });
      lastFailure = undefined;
      await controllerModel.refresh();
      await refreshNetworkCanvasPanel();
      break;
    }
    case "setRuntimeAuthToken":
      {
        const endpoint =
          typeof message.endpoint === "string" ? message.endpoint : "";
        await vscode.commands.executeCommand(
          "trust-lsp.runtime.setAuthToken",
          { endpoint }
        );
      }
      await refreshNetworkCanvasPanel();
      break;
    case "setAsRunTarget":
      // Select this runtime for the Run bar WITHOUT connecting (§0.5.11). Managed node → its name;
      // local sim node → the Simulator; remote → its endpoint.
      {
        const managedName =
          typeof message.managedName === "string" ? message.managedName : "";
        const endpoint =
          typeof message.endpoint === "string" ? message.endpoint : "";
        // A remote node without a control endpoint cannot be selected; it is never the Simulator.
        if (!managedName && !message.isLocal && !endpoint) {
          void vscode.window.showWarningMessage(
            "This runtime has no control endpoint, so it cannot be selected as the run target."
          );
          break;
        }
        const target = managedName ? managedName : message.isLocal ? SIMULATOR_RUNTIME_ID : endpoint;
        // The target everything acts on from now (spec 25 §5.1): a session with another target ends.
        await selectRunTarget(target, target === SIMULATOR_RUNTIME_ID ? undefined : endpoint || undefined);
      }
      await refreshNetworkCanvasPanel();
      break;
    case "runtimeManagedStart":
    case "runtimeManagedStop":
      // Managed local runtime lifecycle — SAME service the Run bar uses (one lifecycle model).
      {
        const name = typeof message.name === "string" ? message.name : "";
        if (extensionContext && name) {
          const starting = message.type === "runtimeManagedStart";
          const result =
            starting
              ? await startManagedRuntime(extensionContext, name)
              : await stopManagedRuntime(extensionContext, name);
          if (!result.ok) {
            void vscode.window.showWarningMessage(
              result.message ||
                `Could not ${starting ? "start" : "stop"} ${name}.`
            );
          } else if (starting) {
            const attach = await attachManagedRuntimeAfterStart(name, result);
            lastFailure = undefined;
            if (!attach.ok) {
              void vscode.window.showWarningMessage(
                attach.message || `Runtime started, but Live Values could not connect.`
              );
            }
          } else {
            await disconnectManagedRuntimeAfterStop(name, result);
          }
        }
      }
      await refreshNetworkCanvasPanel();
      break;
    case "runtimeManagedLogs":
      {
        const name = typeof message.name === "string" ? message.name : "";
        if (extensionContext && name) {
          await showManagedRuntimeLogs(extensionContext, name);
        }
      }
      break;
    case "plantEdit":
      await handlePlantEdit(message);
      break;
    case "plantSave":
      await handlePlantSave(message);
      break;
    case "plantRemove":
      await handlePlantRemove(message);
      break;
    case "searchDevices": {
      const current = panel;
      const context = extensionContext;
      if (context && current) deviceSearch.start(context, () => ({
        computers: workspaceComputers(context),
        endpoints: trustConfig().get<string[]>("runtime.fleetEndpoints", []),
        activeEndpoint: activeRuntimeTarget?.endpoint,
        add_options: addOptions,
      }), (data) => void current.webview.postMessage(data));
      break;
    }
    case "dismissSearch":
      deviceSearch.dismiss();
      break;
    case "addComputer":
      if (extensionContext && await addComputer(extensionContext,
        typeof message.name === "string" ? message.name : undefined,
        typeof message.ssh === "string" ? message.ssh : undefined
      )) {
        deviceSearch.refresh();
        await refreshNetworkCanvasPanel();
      }
      break;
    case "installChip":
      if (extensionContext) await installChip(extensionContext);
      break;
    case "installHostRuntime":
      if (extensionContext) {
        await installHostRuntime(extensionContext, message.computerId, localRuntimeAddresses());
        await refreshNetworkCanvasPanel();
      }
      break;
    case "openControlStudio":
      {
        const request = decodeOpenControlStudioMessage(message);
        if (!request) return;
        await vscode.commands.executeCommand(CONTROL_STUDIO_OPEN_COMMAND, {
          schemaVersion: 1,
          handoffId: randomUUID(),
          projectId: request.projectId,
          runtimeId: request.runtimeId,
          plantId: request.plantId,
          savedConfigurationRevision: request.savedConfigurationRevision,
          ...(request.activeConfigurationDigest
            ? { activeConfigurationDigest: request.activeConfigurationDigest }
            : {}),
          ...(request.loopId ? { loopId: request.loopId } : {}),
          source: "Simulation",
          requestedContext: { mode: "Monitor", selection: "plant_summary" },
        });
      }
      break;
  }
}

/** Forwards one plant editor request to Rust (`plant.edit`) and answers the webview that asked. */
async function handlePlantEdit(message: Record<string, unknown>): Promise<void> {
  const requestId = message.requestId;
  if (!panel || typeof requestId !== "number") return;
  const projectDir = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  if (!extensionContext || !projectDir) {
    void panel.webview.postMessage({
      type: "plantEditResult",
      requestId,
      ok: false,
      message: "Open the project folder to edit its simulated plants.",
    });
    return;
  }
  try {
    const answer = await projectPlantEditor(extensionContext, projectDir).edit({
      draft: message.draft,
      action: message.action,
      signals: message.signals ?? lastPlantSignals,
    });
    void panel?.webview.postMessage({ type: "plantEditResult", requestId, ok: true, answer });
  } catch (error) {
    void panel?.webview.postMessage({
      type: "plantEditResult",
      requestId,
      ok: false,
      message: error instanceof Error ? error.message : String(error),
    });
  }
}

async function handlePlantSave(message: Record<string, unknown>): Promise<void> {
  const projectDir = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  const candidate = isRecord(message.candidate) ? message.candidate : undefined;
  const runtimeId = typeof message.runtimeId === "string" ? message.runtimeId : "";
  const expectedRevision = typeof message.expectedRevision === "string"
    ? message.expectedRevision
    : undefined;
  const plantId = candidate && typeof candidate.id === "string" ? candidate.id : "";
  if (!panel || !extensionContext || !projectDir || !candidate || !runtimeId || !plantId) return;
  try {
    const saved = await saveProjectPlant(
      extensionContext,
      projectDir,
      candidate,
      `vscode-plant-${Date.now()}-${Math.random().toString(16).slice(2)}`,
      expectedRevision
    );
    void vscode.window.showInformationMessage(plantSaveResultLabel(saved));
    const nodeId = `plant:${runtimeId}:${plantId}`;
    pendingFocusNodeId = nodeId;
    await refreshNetworkCanvasPanel();
    void panel?.webview.postMessage({
      type: "plantSaveResult",
      ok: true,
      nodeId,
    });
  } catch (error) {
    if (error instanceof RuntimeControlError) {
      const decoded = decodePlantContractError({ code: error.code, result: error.result });
      if (decoded.kind === "accepted_error" && decoded.code === "revision_conflict") {
        await refreshNetworkCanvasPanel();
        void panel?.webview.postMessage({
          type: "plantSaveResult",
          ok: false,
          code: decoded.code,
          message: "The saved plant changed since this editor was opened.",
          currentRevision: decoded.message.configuration_revision,
          currentPlant: decoded.message.current_plant,
        });
        return;
      }
    }
    void panel.webview.postMessage({
      type: "plantSaveResult",
      ok: false,
      message: error instanceof Error ? error.message : String(error),
    });
  }
}

async function handlePlantRemove(message: Record<string, unknown>): Promise<void> {
  const projectDir = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  const runtimeId = typeof message.runtimeId === "string" ? message.runtimeId : "";
  const plantId = typeof message.plantId === "string" ? message.plantId : "";
  const expectedRevision = typeof message.expectedRevision === "string"
    ? message.expectedRevision
    : "";
  if (!panel || !extensionContext || !projectDir || !runtimeId || !plantId || !expectedRevision) {
    return;
  }
  try {
    await removeProjectPlant(
      extensionContext,
      projectDir,
      plantId,
      `vscode-plant-remove-${Date.now()}-${Math.random().toString(16).slice(2)}`,
      expectedRevision
    );
    pendingFocusNodeId = runtimeId;
    await refreshNetworkCanvasPanel();
    void panel?.webview.postMessage({
      type: "plantRemoveResult",
      ok: true,
      runtimeId,
    });
  } catch (error) {
    void panel.webview.postMessage({
      type: "plantRemoveResult",
      ok: false,
      message: error instanceof Error ? error.message : String(error),
    });
  }
}

/**
 * The runtime that a node's request reaches (specification 25 §5.12 and §5.13): the control endpoint
 * that the message names, with the token stored for it, or, for the simulator, whose node names no
 * endpoint, the simulator target of the last round.
 */
async function liveRuntimeOf(message: Record<string, unknown>): Promise<CanvasLiveRuntime | undefined> {
  const endpoint =
    typeof message.endpoint === "string" && message.endpoint.length > 0
      ? message.endpoint
      : undefined;
  return endpoint
    ? { endpoint, token: await getControlAuthToken(endpoint) }
    : lastSimulatorTarget?.endpoint
      ? { endpoint: lastSimulatorTarget.endpoint, token: lastSimulatorTarget.authToken }
      : undefined;
}

/** `Identify` of a runtime node (specification 25 §5.12): the server asks the runtime, and the canvas shows its answer. */
async function identifyRuntime(message: Record<string, unknown>): Promise<void> {
  const name = typeof message.name === "string" ? message.name : "";
  await presentCanvasReply(await requestCanvasAct("identify", { name }, { runtime: await liveRuntimeOf(message) }));
}

/** The traffic drawer's list and `Save capture…` of a socket block (specification 25 §5.13). */
async function socketTraffic(message: Record<string, unknown>, save: boolean): Promise<void> {
  const traffic = trafficMessageOf(message);
  if (!traffic) {
    return;
  }
  // The answer goes to the panel that asked, while it is open (`replyToAsker`).
  const post = replyToAsker(panel, () => panel);
  const runtime = await liveRuntimeOf(message);
  if (save) {
    await saveSocketCapture(traffic, runtime, vscode.workspace.workspaceFolders?.[0]?.uri, post);
  } else {
    await readSocketTraffic(traffic, runtime, post);
  }
}

/**
 * A socket block's `Diagnose` (specification 25 §5.13): the server tests the block's link at the block's runtime,
 * reached as its traffic is, and the drawer that asked shows the answer.
 */
async function socketDiagnosis(message: Record<string, unknown>): Promise<void> {
  const request = trafficMessageOf(message);
  if (!request) {
    return;
  }
  // The answer, which can take the block's whole `Timeout`, goes to the panel that asked, while it is open.
  const post = replyToAsker(panel, () => panel);
  await diagnoseSocket(request, await liveRuntimeOf(message), post);
}

function localRuntimeAddresses() {
  return {
    simulator_endpoint: lastGathered.simulator_endpoint,
    managed: lastManagedRuntimes.map((runtime) => ({
      name: runtime.name,
      control_endpoint: runtime.controlEndpoint,
      project_dir: runtime.projectPath,
      project: runtime.project,
      state: runtime.state,
    })),
  };
}

/** The request that draws the canvas: the last round's answers and the extension's own facts. */
export function canvasTopologyRequest(
  snapshot: RuntimeLifecycleSnapshot,
  controller = controllerModel.current()
): CanvasTopologyRequest {
  const status = snapshot.status;
  const io = snapshot.ioState;
  const failure = lastFailure ?? snapshot.failure ?? controller?.notice;
  return {
    ...lastGathered,
    computers: workspaceComputers(extensionContext),
    plant_available: lastPlantTopology !== undefined,
    plant_status_endpoint: lastPlantEndpoint,
    runtime_inventory: deviceSearch.inventory,
    run_mode: trustConfig().get<string>("runtime.mode", "simulate") ?? "simulate",
    search_query: searchQuery,
    discovered: lastDiscovered,
    simulator: {
      simulator_session_id: snapshot.simulatorSessionId ?? "",
      running: status.running,
      runtime_state: status.runtimeState,
      starting: snapshot.starting === true,
      io_values: Boolean(io && io.inputs.length + io.outputs.length + io.memory.length > 0),
      speed_text: latestSimulatorSpeedRead()?.speedText ?? "",
    },
    failure: failure
      ? {
          kind: failure.kind,
          message: failure.message,
          detail: failure.detail,
          endpoint: failure.endpoint,
        }
      : undefined,
    schema: activeSchema,
    capabilities: lastCapabilities,
    ...localRuntimeAddresses(),
    controller: controller?.bar && controller.target.endpoint ? {
      endpoint: controller.target.endpoint,
      expected: controller.expected,
      bar: controller.bar,
    } : undefined,
    session: {
      attached_endpoint: snapshot.sessionEndpoint,
      run_target: getSelectedRuntimeId(),
    },
    setup: {
      stage: currentStage,
      active_protocol: activeProtocol,
      device_requested: deviceRequested,
      apply_result: lastApplyResult,
    },
    now_ms: Date.now(),
  };
}

async function handleCanvasAction(action: string): Promise<void> {
  switch (action) {
    case "startLocalSimulator":
      currentStage = "runtime_live";
      lastFailure = undefined;
      await refreshNetworkCanvasPanel();
      {
        const result = await runtimeLifecycleService.startLocalSimulator();
        lastFailure = result.ok ? undefined : result.failure;
      }
      await refreshNetworkCanvasPanel();
      break;
    case "stopLocalSimulator": {
      const result = await runtimeLifecycleService.stopSimulatorSession(drawnSnapshot?.simulatorSessionId ?? "");
      lastFailure = result.ok ? undefined : result.failure;
      await refreshNetworkCanvasPanel();
      break;
    }
    case "openRuntimePane":
      await openRuntimePane();
      break;
    case "openRuntimeLogs":
      debugChannel().show(true);
      break;
    case "openRuntimeSettings":
      await vscode.commands.executeCommand(
        "trust-lsp.debug.openIoPanelSettings"
      );
      break;
  }
}

async function startConfiguredRuntime(): Promise<void> {
  currentStage = "runtime_live";
  lastFailure = undefined;
  await refreshNetworkCanvasPanel();
  const result = await runtimeLifecycleService.startRuntime();
  lastFailure = result.ok ? undefined : result.failure;
  await refreshNetworkCanvasPanel();
}

function startPolling(): void {
  if (refreshTimer || refreshPollRunning || !panel?.visible) {
    return;
  }
  const generation = refreshPollGeneration;
  refreshTimer = setTimeout(() => {
    refreshTimer = undefined;
    void runRefreshPoll(generation);
  }, REFRESH_INTERVAL_MS);
}

async function runRefreshPoll(generation: number): Promise<void> {
  if (generation !== refreshPollGeneration || !panel?.visible) {
    return;
  }
  refreshPollRunning = true;
  try {
    await refreshNetworkCanvasPanel();
  } finally {
    refreshPollRunning = false;
    if (generation === refreshPollGeneration && panel?.visible) {
      startPolling();
    }
  }
}

function stopPolling(): void {
  refreshPollGeneration += 1;
  if (refreshTimer) {
    clearTimeout(refreshTimer);
    refreshTimer = undefined;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}
