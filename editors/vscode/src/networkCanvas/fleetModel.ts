// The graph that the canvas draws, as `trust-lsp.devicesTopology` answers it
// (`crates/trust-devices/src/canvas`; specification 25 §5.5, §5.6 and §5.15): computer headings,
// health roll-ups, the drawn simulator and its connections, the managed runtimes, the session's
// marks, product names, the search's dimming, the browse targets, Identify, the ADS client
// summaries, the connections' settings summaries, the faults, the banner and the summary are all
// the server's. The canvas maps the
// answer into its graph without deciding anything.

import type { FleetTopologyConnectorStatus, FleetTopologySlave } from "./fleetTopology";

/** A socket block's traffic: its link, and the control endpoint of its runtime, none for the simulator. */
export interface SocketTrafficTarget {
  readonly link: string;
  readonly controlEndpoint?: string;
}

export interface CanvasFleetEndpoint {
  readonly id: string;
  readonly kind: string;
  readonly protocol: string;
  // The protocol's product name, which the connection's tile shows (specification 25 §5.15).
  readonly protocolName?: string;
  readonly name: string;
  readonly role?: string;
  readonly health: string;
  readonly detail: string;
  readonly owned: boolean;
  /** Whether it is a connection of the open project's own runtime, which the inspector's form may change; the
   * server refuses a form on any other runtime's connection (specification 25 §5.9). */
  readonly project: boolean;
  readonly live?: { value?: unknown; last_seen_ms?: number; rtt_ms?: number };
  readonly connector?: FleetTopologyConnectorStatus;
  readonly params?: Record<string, unknown>;
  /** The configuration that the open project's files hold for it, which the inspector's writes into those files name
   * (specification 25 §5.9); while the project's runtime runs, `params` are the ones that it reported. */
  readonly projectParams?: Record<string, unknown>;
  /** The parameters that the inspector's form shows and edits, as Rust chose them (specification 25 §5.9). */
  readonly formParams?: Record<string, unknown>;
  /** What the inspector's form says above its fields while the running runtime runs other settings for it. */
  readonly formNote?: string;
  readonly children?: readonly FleetTopologySlave[];
  readonly dimmed: boolean;
  /** The target the browse pane opens with, for an ADS or OPC UA client connection. */
  readonly browseTarget?: Record<string, unknown>;
  /** For a socket block, the traffic its inspector's `Traffic` opens (specification 25 §5.13). */
  readonly traffic?: SocketTrafficTarget;
  /** Whether a filter that hides it reports it. */
  readonly attention: boolean;
  /** The ADS client's summary. */
  readonly adsSummary?: CanvasAdsClientSummary;
  /** The summary the panel's inspector shows for it: of its settings when the catalog describes its protocol, else
   * its protocol, role and state. */
  readonly summary?: readonly CanvasSummaryRow[];
  /** Whether it is a draft that nothing has applied yet (specification 25 §5.3). */
  readonly draft: boolean;
  /** Its state as the panel words it, `DRAFT` for a draft: the word of its node's band. */
  readonly stateWord: string;
  /** Its state and detail as a link to it shows them on hover. */
  readonly hoverText: string;
  /** The role word of its band, `DRAFT` for a draft. */
  readonly roleWord: string;
  /** Its role word as its inspector's kind writes it, such as `Pub/Sub`. */
  readonly roleCaption: string;
  /** The facts its hover card shows, as the panel's hover card of the connection shows them. */
  readonly hover: readonly CanvasSummaryRow[];
}

/** A row of a connection's summary, as the server words it. */
export interface CanvasSummaryRow {
  readonly label: string;
  readonly value: string;
  /** Whether the value takes the whole width, such as a list of connections. */
  readonly wide: boolean;
}

/** The ADS client's summary, as the server words it. */
export interface CanvasAdsClientSummary {
  readonly devices: ReadonlyArray<{
    readonly address: string;
    readonly amsNetId: string;
    readonly ports: ReadonlyArray<{ readonly port: number; readonly tagCount: number }>;
  }>;
  readonly status: string;
  readonly statusKind: "ok" | "neutral" | "error";
  readonly enabled: boolean;
  readonly configPath: string;
  readonly updateIntervalMs: number;
}

/** Whether an action can run now, and why not. */
export interface CanvasActionState {
  readonly enabled: boolean;
  readonly reason?: string;
}

export interface CanvasFleetRuntime {
  readonly emptyHint?: string;
  readonly id: string;
  readonly name: string;
  readonly icon?: "simulator" | "computer" | "chip";
  readonly cycle?: string;
  readonly mode: string;
  readonly health: string;
  readonly detail: string;
  readonly endpointCount: number;
  /** The control endpoint the runtime is reached through; none for the extension's own simulator. */
  readonly controlEndpoint?: string;
  /** The display address supplied by Rust, without local socket paths. */
  readonly controlAddress?: string;
  readonly endpoints: readonly CanvasFleetEndpoint[];
  readonly managed: boolean;
  readonly managedName?: string;
  readonly lifecycleState?: string;
  readonly attached: boolean;
  readonly runTarget: boolean;
  readonly identify: CanvasActionState;
  /** The controls of its node, the primary one first (specification 25 §5.5). */
  readonly controls: readonly CanvasRuntimeControl[];
  /** Whether a search can start from it, and why not (specification 25 §2). */
  readonly discovery: { readonly ready: boolean; readonly reason?: string };
  /** Its state as the panel words it, which its node's band shows (specification 25 §5.2). */
  readonly stateWord: string;
  /** Its state's pill as the panel draws it: only a running runtime's tone is `ok`, and only its dot pulses. */
  readonly statePill: CanvasPill;
  /** How its card is drawn: `pending` (dashed) while its state is not proven. */
  readonly look: CanvasLook;
  /** Its inspector's rows as the panel's inspector words them (specification 25 §5.15). */
  readonly summary: readonly CanvasSummaryRow[];
  /** The facts its hover card shows, as the panel's hover card of the runtime shows them. */
  readonly hover: readonly CanvasSummaryRow[];
}

/** One control of a runtime node, as the language server gives it. */
export interface CanvasRuntimeControl {
  readonly action: string;
  readonly label: string;
  readonly kind: "primary" | "secondary" | "controller";
  readonly enabled: boolean;
  /** Why a disabled control cannot run now. */
  readonly reason?: string;
}

export interface CanvasFleetContainer {
  readonly id: string;
  readonly name: string;
  readonly image: string;
  readonly status: string;
  readonly runtimes: readonly CanvasFleetRuntime[];
  /** What its inspector calls it, as the panel's does. */
  readonly kindLabel: string;
  /** Its inspector's rows as the panel's container inspector words them (specification 25 §5.12). */
  readonly summary: readonly CanvasSummaryRow[];
  /** The facts its hover card shows: its image and state. */
  readonly hover: readonly CanvasSummaryRow[];
}

/** The colour role of a status word, as the server gives it; the canvas draws each in its theme's colour. */
export type CanvasTone = "ok" | "warning" | "error" | "neutral" | "muted";
/** A status word with its tone and whether its dot pulses, as the server gives it. */
export interface CanvasPill {
  readonly word: string;
  readonly tone: CanvasTone;
  readonly live: boolean;
}
/** How an item is drawn, as the server gives it: solid, dashed while not proven, or as a draft. */
export type CanvasLook = "normal" | "pending" | "draft";

/** The editor's route to the runtimes on one computer or chip (§5.2). */
export interface CanvasControlRoute {
  readonly from: string;
  readonly label: string;
  readonly state: string;
  readonly tone: CanvasTone;
  readonly established: boolean;
}

export interface CanvasFleetHost {
  readonly id: string;
  /** Workspace computer and display address supplied by Rust (§5.2). */
  readonly computerId?: string;
  readonly computerAddress?: string;
  readonly localSetup?: boolean;
  readonly controlRoute?: CanvasControlRoute;
  readonly platform?: string;
  readonly hostname: string;
  readonly label: string;
  readonly health: string;
  readonly runtimeCount: number;
  readonly endpointCount: number;
  readonly containers: readonly CanvasFleetContainer[];
  readonly runtimes: readonly CanvasFleetRuntime[];
  /** Its reachability as the panel words it, which its node's band shows. */
  readonly reachabilityWord: string;
  /** The tone of that word. */
  readonly reachabilityTone: CanvasTone;
  /** How its frame is drawn. */
  readonly look: CanvasLook;
  /** What its inspector calls it, as the panel's does: `Computer` or `Chip`. */
  readonly kindLabel: string;
  /** Its inspector's rows as the panel's computer inspector words them (specification 25 §5.15). */
  readonly summary: readonly CanvasSummaryRow[];
  /** The facts its hover card shows, as the panel's hover card of the computer shows them. */
  readonly hover: readonly CanvasSummaryRow[];
}

export interface CanvasFleetLink {
  readonly id: string;
  readonly from: string;
  readonly to: string;
  readonly protocol: string;
  readonly protocolName?: string;
  readonly proven?: boolean;
  readonly tone?: CanvasTone;
  readonly statePill?: CanvasPill;
  readonly role: string;
  readonly status: string;
  readonly detail?: string;
  readonly secure: boolean;
  /** Its status and detail as the panel's hover shows them. */
  readonly hoverText: string;
  /** The end its arrow points at, by its direction: `to` the counterpart, `from` it, or `none`. */
  readonly arrow: "from" | "to" | "none";
}

/** The bus and its individual drops as projected by Rust (specification 25 §5.7). */
export interface CanvasMeshBus {
  readonly id: string;
  readonly label?: string | null;
  readonly draft: boolean;
  readonly drops: readonly {
    readonly item: string;
    readonly proven: boolean;
    readonly tone: CanvasTone;
    readonly hover_text?: string | null;
  }[];
}

/** The connection that the add flow places on a runtime before Apply, as the server words it (specification 25 §5.13). */
export interface CanvasAddDraft {
  readonly name: string;
  readonly role: string;
  readonly health: string;
  readonly detail: string;
  readonly draft: boolean;
  readonly stateWord: string;
  readonly hoverText: string;
  /** Its band's role word, its inspector's kind word and its hover card's rows. */
  readonly roleWord: string;
  readonly roleCaption: string;
  readonly hover: readonly CanvasSummaryRow[];
}

export interface CanvasFleetExternal {
  readonly id: string;
  readonly name: string;
  readonly kind: string;
  readonly statePill?: CanvasPill;
  /** Its label, as the panel's card of the system names it from its link. */
  readonly label: string;
  /** What it presents to the runtime, such as `OPC UA server`. */
  readonly presents: string;
  /** What its inspector calls it, as the panel's does: `Shared system` or `External system`. */
  readonly kindLabel: string;
  /** Its inspector's rows as the panel's system card words them (specification 25 §5.13). */
  readonly summary: readonly CanvasSummaryRow[];
  /** The facts its hover card shows, as the panel's hover card of the system shows them. */
  readonly hover: readonly CanvasSummaryRow[];
}

export interface CanvasFleetFault {
  readonly id: string;
  readonly label: string;
  readonly targetNodeId: string;
  readonly severity: "warning" | "error";
  /** The fault of the add form's refused result, which the canvas hides while the form is edited. */
  readonly form?: boolean;
}

export interface CanvasBanner {
  readonly kind: "info" | "error";
  readonly text: string;
  readonly actions: ReadonlyArray<{ readonly label: string; readonly action: string }>;
}

export interface CanvasFleet {
  readonly hosts: readonly CanvasFleetHost[];
  readonly links: readonly CanvasFleetLink[];
  readonly meshBus?: CanvasMeshBus | null;
  /** The shared systems, then the external systems, as the nodes the canvas draws for them. */
  readonly external: readonly CanvasFleetExternal[];
  readonly externalCount: number;
  readonly sharedCount: number;
  readonly summary: string;
  readonly faults: readonly CanvasFleetFault[];
  readonly banner?: CanvasBanner;
  /** The connection that the add flow places before Apply, worded as a draft. */
  readonly addDraft: CanvasAddDraft;
}
