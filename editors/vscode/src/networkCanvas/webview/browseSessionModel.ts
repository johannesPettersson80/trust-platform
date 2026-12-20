import type { RoutePlan, SymbolNode } from "../offlineComm";
import { browseAction } from "./browseActions";
import type { BrowseErrorView } from "./browseErrorModel";
import type { AdsTagBatchImportResult } from "./types";

/**
 * The connection whose node a browse pane was opened from, as the server's view gave it to that
 * node: the pane's channels and globals name it, and Rust decides which connection they are
 * written on and from which parameters (specification 25 §5.8). A discovery names the runtime
 * projected by Rust before a connection exists (§2).
 */
export type BrowseSource = { readonly runtimeId: string; readonly connection?: never } | {
  readonly runtimeId?: never;
  readonly connection: string;
  readonly project: boolean;
  readonly expectedParams?: Record<string, unknown>;
  readonly projectParams?: Record<string, unknown>;
};

/**
 * The connection that a browse pane opened from the canvas node `node` names: the node, the server's
 * word on whether it is the open project's, and the parameters that the server's view gave it, the
 * running runtime's and the project's files' (specification 25 §5.8).
 */
export function browseSourceOf(node: {
  readonly id: string;
  readonly data: Record<string, unknown>;
}): BrowseSource {
  return {
    connection: node.id,
    project: node.data.project === true,
    expectedParams: isRecord(node.data.params) ? node.data.params : undefined,
    projectParams: isRecord(node.data.projectParams) ? node.data.projectParams : undefined,
  };
}

export interface BrowsePanelState {
  readonly label: string;
  readonly protocol: string;
  readonly target: Record<string, unknown>;
  readonly title: string;
  readonly actionLabel: string;
  readonly mode: "tags" | "expose";
  readonly source?: BrowseSource;
}

export interface BrowseSymbolsRequest {
  readonly protocol: string;
  readonly target: Record<string, unknown>;
  readonly kind: "symbols" | "channels" | "nodes";
  /** The connection whose node the pane came from: Rust names the bus that an EtherCAT pane lists (specification 25 §5.8). */
  readonly source?: BrowseSource;
}

export interface BrowseMessageIdentity {
  readonly browseSessionId: string;
  readonly browseRequestId: number;
}

export function isCurrentBrowseMessage(
  message: unknown,
  sessionId: string,
  requestId: number
): message is Record<string, unknown> & BrowseMessageIdentity {
  return (
    isRecord(message) &&
    message.browseSessionId === sessionId &&
    message.browseRequestId === requestId
  );
}

export interface BrowseSessionState {
  readonly panel?: BrowsePanelState;
  readonly tree?: SymbolNode[];
  readonly routeMissing: boolean;
  readonly routePlan?: RoutePlan;
  readonly error?: BrowseErrorView;
  readonly loading: boolean;
  readonly adsImportLoading: boolean;
  readonly adsImportResult?: AdsTagBatchImportResult;
}

export type BrowseSessionAction =
  | {
      readonly type: "open";
      readonly panel: BrowsePanelState;
      readonly loading: boolean;
    }
  | { readonly type: "request"; readonly target: Record<string, unknown> }
  | {
      readonly type: "result";
      readonly tree: SymbolNode[];
      readonly routeMissing: boolean;
      readonly routePlan?: RoutePlan;
      readonly error?: BrowseErrorView;
    }
  | { readonly type: "adsImportStarted" }
  | {
      readonly type: "adsImportResult";
      readonly result: AdsTagBatchImportResult;
    }
  | { readonly type: "close" }
  | { readonly type: "reset" };

export interface BrowseOpenPlan {
  readonly panel: BrowsePanelState;
  readonly loading: boolean;
  readonly request?: BrowseSymbolsRequest;
}

export const EMPTY_BROWSE_SESSION: BrowseSessionState = {
  routeMissing: false,
  loading: false,
  adsImportLoading: false,
};

export function reduceBrowseSessionState(
  state: BrowseSessionState,
  action: BrowseSessionAction
): BrowseSessionState {
  switch (action.type) {
    case "open":
      return {
        panel: action.panel,
        routeMissing: false,
        loading: action.loading,
        adsImportLoading: false,
      };
    case "request":
      if (!state.panel) {
        return state;
      }
      return {
        ...state,
        panel: { ...state.panel, target: action.target },
        tree: undefined,
        routeMissing: false,
        routePlan: undefined,
        error: undefined,
        loading: true,
      };
    case "result":
      return {
        ...state,
        tree: action.tree,
        routeMissing: action.routeMissing,
        routePlan: action.routePlan,
        error: action.error,
        loading: false,
      };
    case "adsImportStarted":
      return state.panel
        ? { ...state, adsImportLoading: true, adsImportResult: undefined }
        : state;
    case "adsImportResult":
      return state.panel
        ? {
            ...state,
            adsImportLoading: false,
            adsImportResult: action.result,
          }
        : state;
    case "close":
      return state.panel ? { ...state, panel: undefined } : state;
    case "reset":
      return EMPTY_BROWSE_SESSION;
  }
}

export function planBrowseOpen(
  protocol: string,
  target: Record<string, unknown>,
  label: string,
  source?: BrowseSource
): BrowseOpenPlan | undefined {
  const action = browseAction(protocol);
  if (!action) {
    return undefined;
  }
  const normalizedTarget: Record<string, unknown> = action.local ? { local: true } : target;
  const panel: BrowsePanelState = {
    label,
    protocol,
    target: normalizedTarget,
    title: action.title,
    actionLabel: action.actionLabel,
    mode: action.mode,
    source,
  };
  // A search that already browsed the device's ports answered their trees with the target.
  const hasAdsDiscoveryEvidence =
    protocol === "ads" &&
    Array.isArray(normalizedTarget.ads_port_browse_results) &&
    normalizedTarget.ads_port_browse_results.length > 0;
  return {
    panel,
    loading: protocol !== "ads" || !hasAdsDiscoveryEvidence,
    request:
      hasAdsDiscoveryEvidence
        ? undefined
        : browseRequestFor(panel, normalizedTarget),
  };
}

/**
 * The message that posts the leaves `nodes`, chosen in the browse pane `panel`, to the extension:
 * an OPC UA client connection built from them, channels of an EtherCAT bus, globals to expose, or
 * tags. The channels and the globals name the connection whose node the pane came from
 * (specification 25 §5.8).
 */
export function browseAddMessage(
  panel: BrowsePanelState,
  nodes: readonly SymbolNode[],
  writable: boolean
): Record<string, unknown> {
  const paths = nodes.map((node) => node.path);
  if (panel.protocol === "opcua_client") {
    return {
      type: "addOpcuaConnection",
      ...panel.source,
      target: panel.target,
      label: panel.label,
      nodes,
      writable,
    };
  }
  if (panel.protocol === "ethercat") {
    return { type: "addEthercatChannels", target: panel.target, paths, ...panel.source };
  }
  if (panel.mode === "expose") {
    return {
      type: "addExpose",
      protocol: panel.protocol,
      target: panel.target,
      paths,
      writable,
      ...panel.source,
    };
  }
  return { type: "addTags", protocol: panel.protocol, target: panel.target, paths, writable, ...panel.source };
}

export function browseRequestFor(
  panel: BrowsePanelState,
  target: Record<string, unknown>
): BrowseSymbolsRequest | undefined {
  const action = browseAction(panel.protocol);
  return action
    ? {
        protocol: panel.protocol,
        target,
        kind: action.kind,
        ...(panel.source ? { source: panel.source } : {}),
      }
    : undefined;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
