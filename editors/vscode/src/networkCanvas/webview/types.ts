// Data contract sent from the extension panel to the React Flow webview.
import type { RuntimeNodeControl } from "./runtimeNodeControls";
import type { CanvasAddGroup } from "../canvasCommands";
import type { CommSchemaResponse } from "../../communication/schemaForm";
import type {
  CanvasAdsClientSummary,
  CanvasControlRoute,
  CanvasLook,
  CanvasMeshBus,
  CanvasPill,
  CanvasSummaryRow,
  CanvasTone,
  SocketTrafficTarget,
} from "../fleetModel";

// One canvas, fed from the graph that `trust-lsp.devicesTopology` answers.

// The local simulator runtime node's stable id — the contract for "this is the process we own"
// (Start/Stop), vs. a remote/fleet runtime (Connect/Disconnect). Shared so the inspector, layout, and
// graph builder don't each hardcode the literal.
export const LOCAL_RUNTIME_NODE_ID = "runtime:local";

export function runtimeEmptyMessage(): string {
  return "No devices or simulated plants yet";
}

// v4 (§10.2): one slave/module of a fieldbus segment (e.g. an EtherCAT terminal).
export interface NCFieldSlave {
  id: string;
  kind: string; // "field_slave"
  slot: number;
  name: string;
  model?: string;
  profile?: string;
  channels?: number;
  source?: string; // "config" | "observed"
  health?: string;
  detail?: string;
}

export interface NCConnectorStatus {
  connector_id: string;
  state: string;
  health: string;
  confidence: string;
  point_counts: {
    total: number;
    good: number;
    degraded: number;
    unavailable: number;
  };
}

// The tags of one ADS port, as the server answers them (`trust-lsp.devicesTopology` and
// `trust-lsp.devicesCanvasAct`): each port once, its paths sorted.
export interface AdsTagPortSelection {
  readonly port: number;
  readonly paths: readonly string[];
}

// One tag of one ADS port, which the tag browser removes.
export interface AdsTagPortPath {
  readonly port: number;
  readonly path: string;
}

// One port's part of an ADS tag add or removal, as the server answers it.
export interface AdsTagPortImportResult {
  readonly port: number;
  readonly paths: readonly string[];
  readonly applied: boolean;
  readonly addedCount: number;
  readonly message: string;
}

// The result of an ADS tag add or removal, with the summary the tag browser shows.
export interface AdsTagBatchImportResult {
  readonly operation?: "add" | "remove";
  readonly applied: boolean;
  readonly addedCount: number;
  readonly removedCount?: number;
  readonly restartRequired: boolean;
  readonly ports: readonly AdsTagPortImportResult[];
  readonly summary: string;
}

export interface NCEndpoint {
  id: string;
  kind: string;
  protocol: string;
  // The protocol's product name, which its tile shows, as the server words it (specification 25 §5.15); the add
  // flow's draft holds the name of the protocol dropped.
  protocolName?: string;
  name: string;
  role?: string;
  health: string;
  runtimeHealth?: string;
  detail: string;
  // Whether it is a connection of the open project's own runtime, which the inspector's form may change (server's
  // answer, specification 25 §5.9).
  project?: boolean;
  dimmed?: boolean;
  // The target the browse pane opens with, for an ADS or OPC UA client connection (server's answer).
  browseTarget?: Record<string, unknown>;
  // For a socket block, the traffic its inspector's `Traffic` opens (server's answer, specification 25 §5.13).
  traffic?: SocketTrafficTarget;
  // Whether a filter that hides it reports it (server's answer).
  attention?: boolean;
  // The ADS client's summary (server's answer).
  adsSummary?: CanvasAdsClientSummary;
  // The summary of its settings (server's answer).
  summary?: readonly CanvasSummaryRow[];
  // Whether it is a draft, the word of its status pill and its hover text, as the server words them (specification
  // 25 §5.15). Required, so that every endpoint the canvas builds itself carries them too.
  draft: boolean;
  stateWord: string;
  hoverText: string;
  // Its role words and its hover card's rows, as the server words them (specification 25 §5.15).
  roleWord?: string;
  roleCaption?: string;
  hover?: readonly CanvasSummaryRow[];
  live?: {
    value?: unknown;
    last_seen_ms?: number;
    rtt_ms?: number;
  };
  connector?: NCConnectorStatus;
  params?: Record<string, unknown>;
  // The configuration that the open project's files hold for it (server's view, specification 25 §5.9).
  projectParams?: Record<string, unknown>;
  // The parameters that the inspector's form shows and edits, and what it says above them (server's view, §5.9).
  formParams?: Record<string, unknown>;
  formNote?: string;
  // v4 (§10.2)
  category?: string;
  profile?: string;
  display_name?: string;
  children?: NCFieldSlave[];
}

export interface NCRuntime {
  id: string;
  name: string;
  emptyHint?: string;
  icon?: "simulator" | "computer" | "chip";
  cycle?: string;
  mode: string;
  health: string;
  // Authoritative managed lifecycle state, kept separate from semantic health/tone.
  lifecycleState?: string;
  detail: string;
  // Per-runtime control endpoint (remote runtimes only; the local simulator has none).
  controlEndpoint?: string;
  controlAddress?: string;
  // Honest "does the extension hold a live connection to THIS runtime?" — distinct from `health`,
  // which is the runtime's OWN reported health. Drives Connect vs Disconnect / Start vs Stop.
  attached?: boolean;
  // A managed local runtime (fleet.toml project on this computer we own — Phase 9). When true, the node
  // gets Start/Stop/Logs via the fleet lifecycle (managedName), not Connect/Disconnect.
  managed?: boolean;
  managedName?: string;
  // Projection of the shared selected run target store. This is visual feedback only; the sidebar
  // remains the lifecycle/action owner.
  runTarget?: boolean;
  // Its state and inspector rows as the server words them, by the panel's rules (specification 25 §5.2
  // and §5.15); the simulator's Mode row names its speed words while it runs (specification 35 B9.2).
  stateWord?: string;
  statePill?: CanvasPill;
  look?: CanvasLook;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
  endpoints: NCEndpoint[];
  plants?: NCPlant[];
  // `Identify`: whether it can be asked now, and why not (server's answer).
  identify?: { enabled: boolean; reason?: string };
  // The controls the language server gives the node, the primary one first (specification 25 §5.5).
  controls?: RuntimeNodeControl[];
  // Whether a search can start from the runtime, and why not (specification 25 §2).
  discovery?: { ready: boolean; reason?: string };
}

export type NCPlantState =
  | "Draft"
  | "Configured"
  | "Disabled"
  | "Waiting for samples"
  | "Running"
  | "Restart required"
  | "Faulted"
  | "Status unavailable";

export interface NCPlantLiveSample {
  command: number[];
  feedback: number[];
}

/** A simulation process owned by one runtime, distinct from communication and I/O endpoints. */
export interface NCPlant {
  id: string;
  projectId?: string;
  displayName: string;
  model: string;
  startingPointName?: string;
  enabled: boolean;
  commandSources: string[];
  feedbackTargets: string[];
  mappedSymbols?: string[];
  draft?: boolean;
  statusAvailability: "not_requested" | "available" | "unavailable";
  activeOperatingState?: "running" | "faulted";
  hasCompletedSample?: boolean;
  liveSample?: NCPlantLiveSample;
  savedConfigurationRevision?: string;
  activeConfigurationRevision?: string;
  /** Every true state of the saved plant, primary first, as `plant.topology` answers them. */
  states?: NCPlantState[];
  configuration?: {
    preservedConfiguration?: Record<string, unknown>;
    description: string;
    parameters: Record<string, number | number[] | number[][]>;
    initialState: number[];
    enabledDefaulted?: boolean;
    initialStateDefaulted?: boolean;
    stepMs?: number;
    initialInput?: number[];
    inputScale?: number[];
    inputOffset?: number[];
    outputScale?: number[];
    outputOffset?: number[];
    actuator?: Record<string, number>;
    uncertainties?: Array<Record<string, unknown>>;
    scenarioEvents?: Array<{
      enabled: boolean;
      /** Null for a saved time that is not a number (Rust's `plant.topology`). */
      atMs: number | null;
      kind: string;
      channel?: number;
      parameter?: string;
      value?: number;
    }>;
  };
}

export interface NCContainer {
  id: string;
  name: string;
  image: string;
  status: string;
  runtimes: NCRuntime[];
  // What its inspector calls it, and its inspector and hover rows, as the server words them
  // (specification 25 §5.15).
  kindLabel?: string;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
}

export interface NCHost {
  id: string;
  computerId?: string;
  computerAddress?: string;
  localSetup?: boolean;
  controlRoute?: CanvasControlRoute;
  platform?: string;
  hostname: string;
  label: string;
  health: string;
  containers: NCContainer[];
  runtimes: NCRuntime[];
  // Its band's word and tone, what its inspector calls it and its inspector rows, as the server words
  // them (specification 25 §5.15).
  reachabilityWord?: string;
  reachabilityTone?: CanvasTone;
  look?: CanvasLook;
  kindLabel?: string;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
}

export interface NCLink {
  id: string;
  from: string;
  to: string;
  protocol: string;
  protocolName?: string;
  proven?: boolean;
  tone?: CanvasTone;
  statePill?: CanvasPill;
  role: string;
  status: string;
  detail?: string;
  secure: boolean;
  // Its hover text and the end its arrow points at, as the server gives them (specification 25 §5.7 and §5.15).
  hoverText?: string;
  arrow?: "from" | "to" | "none";
  dimmed?: boolean;
}

// The connection that the add flow places on a runtime before Apply, as the server words it (specification 25 §5.13).
export interface NCAddDraft {
  name: string;
  role: string;
  health: string;
  detail: string;
  draft: boolean;
  stateWord: string;
  hoverText: string;
  roleWord: string;
  roleCaption: string;
  hover: readonly CanvasSummaryRow[];
}

export interface NCExternal {
  id: string;
  name: string;
  kind: string;
  statePill?: CanvasPill;
  // Its label, what it presents and its inspector rows as the server words them (specification 25 §5.15).
  label?: string;
  presents?: string;
  kindLabel?: string;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
  dimmed?: boolean;
}

export interface NCFault {
  id: string;
  label: string;
  targetNodeId: string;
  severity: "warning" | "error";
  // The fault of the add form's refused result, hidden while the form is edited (server's answer).
  form?: boolean;
}

export interface NCEmptyAction {
  label: string;
  action: string;
}

// The options for one destination, supplied by the server (§5.14).
export interface NCAddOptions {
  readonly menu: boolean;
  readonly destination: string;
  readonly schema?: CommSchemaResponse;
  readonly reachable?: boolean;
  readonly can_save?: boolean;
  readonly groups: readonly CanvasAddGroup[];
  readonly plant: boolean;
  readonly connections: Readonly<Record<string, string>>;
}

export interface NCGraph {
  addOptions?: Readonly<Record<string, NCAddOptions>>;
  editUnavailable?: Readonly<Record<string, string>>;
  discoveryProtocols?: Readonly<Record<string, readonly string[]>>;
  defaultRuntimeId?: string;
  plantRuntimeId?: string;
  /** The host's opaque revision of the sessions shown by this graph. */
  controlRevision?: number;
  kind: "graph";
  title: string;
  summary: string;
  // Thin inline strip: a neutral hint ("info") or a start-failure ("error", default).
  banner?: { text: string; actions: NCEmptyAction[]; kind?: "error" | "info" };
  hosts: NCHost[];
  links: NCLink[];
  meshBus?: CanvasMeshBus | null;
  external: NCExternal[];
  faults: NCFault[];
  searchQuery?: string;
  // The add flow's draft connection, from the server's answer; absent without one.
  addDraft?: NCAddDraft;
}

export function canvasGraphSummary(graph: NCGraph): string {
  const runtimes = graph.hosts.flatMap((host) => [
    ...host.runtimes,
    ...host.containers.flatMap((container) => container.runtimes),
  ]);
  const runtimeCount = runtimes.length;
  const endpointCount = runtimes.reduce((sum, runtime) => sum + runtime.endpoints.length, 0);
  const plantCount = runtimes.reduce(
    (sum, runtime) => sum + (runtime.plants?.length ?? 0),
    0
  );
  const base = `${graph.hosts.length} host${graph.hosts.length === 1 ? "" : "s"} · ${runtimeCount} runtime${runtimeCount === 1 ? "" : "s"}`;
  if (plantCount > 0) {
    return `${base} · ${endpointCount} device${endpointCount === 1 ? "" : "s"} · ${plantCount} simulated plant${plantCount === 1 ? "" : "s"}`;
  }
  return `${base} · ${endpointCount} endpoint${endpointCount === 1 ? "" : "s"}`;
}

// Custom-node payloads --------------------------------------------------------
export interface HostNodeData extends Record<string, unknown> {
  label: string;
  computerId?: string;
  computerAddress?: string;
  localSetup?: boolean;
  platform?: string;
  sub: string;
  health: string;
  runtimeCount: number;
  endpointCount: number;
  reachabilityWord?: string;
  reachabilityTone?: CanvasTone;
  look?: CanvasLook;
  kindLabel?: string;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
}
export interface ContainerNodeData extends Record<string, unknown> {
  label: string;
  image: string;
  status: string;
  kindLabel?: string;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
}
export interface RuntimeNodeData extends Record<string, unknown> {
  label: string;
  editUnavailable?: string;
  emptyHint?: string;
  portX?: number;
  icon?: "simulator" | "computer" | "chip";
  cycle?: string;
  mode: string;
  health: string;
  detail: string;
  endpointCount: number;
  plantCount: number;
  container?: string;
  // Per-runtime control inputs for the inspector (see NCRuntime).
  controlEndpoint?: string;
  controlAddress?: string;
  attached?: boolean;
  managed?: boolean;
  managedName?: string;
  runTarget?: boolean;
  // The controls the language server gives the node (specification 25 §5.5 and §6.1).
  controls?: RuntimeNodeControl[];
  // Its state, the state's tone and pulse, and its inspector and hover rows as the server words them
  // (see NCRuntime).
  stateWord?: string;
  statePill?: CanvasPill;
  look?: CanvasLook;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
  plantSimulationSupported: boolean;
  plantDropState?: "eligible" | "current" | "ineligible";
  plantDropLabel?: string;
}
export interface EndpointNodeData extends Record<string, unknown> {
  name: string;
  addLabel?: string;
  protocol: string;
  // The protocol's product name, which the tile's title shows (server's word, specification 25 §5.15).
  protocolName?: string;
  kind: string;
  role: string;
  detail: string;
  health: string;
  // Whether it is a connection of the open project's own runtime, which its inspector's form posts (server's answer).
  project?: boolean;
  draft?: boolean;
  stateWord?: string;
  roleWord?: string;
  roleCaption?: string;
  hover?: readonly CanvasSummaryRow[];
  dimmed: boolean;
  browseTarget?: Record<string, unknown>;
  // For a socket block, the traffic its inspector's `Traffic` opens (server's answer, specification 25 §5.13).
  traffic?: SocketTrafficTarget;
  live?: {
    value?: unknown;
    last_seen_ms?: number;
    rtt_ms?: number;
  };
  connector?: NCConnectorStatus;
  params?: Record<string, unknown>;
  // The configuration that the open project's files hold for it (server's view, specification 25 §5.9).
  projectParams?: Record<string, unknown>;
  // The parameters that the inspector's form shows and edits, and what it says above them (server's view, §5.9).
  formParams?: Record<string, unknown>;
  formNote?: string;
  // v4 (§10.2)
  category?: string;
  profile?: string;
  display_name?: string;
  children?: NCFieldSlave[];
}
export interface ExternalNodeData extends Record<string, unknown> {
  label: string;
  sub: string;
  dimmed: boolean;
  statePill?: CanvasPill;
  summary?: readonly CanvasSummaryRow[];
  hover?: readonly CanvasSummaryRow[];
}
/** Destination of an Edit slot. A remote connection always identifies its chosen computer. */
export type AddSlotRequest =
  | { add: "setup" }
  | { add: "runtime"; targetId: string; computerId?: string; computerAddress?: string }
  | { add: "device" | "browse"; targetId: string };

// v4 (§0.4): an empty-slot placeholder rendered in Edit mode (dashed ghost cell).
export interface SlotNodeData extends Record<string, unknown> {
  label: string;
  destination: string;
  slot: AddSlotRequest;
}
