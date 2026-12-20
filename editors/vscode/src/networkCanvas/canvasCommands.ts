// The canvas's requests to the truST language server (specification 25 §5.15):
// `trust-lsp.devicesTopology` merges what the runtimes answered into the topology and the fleet view
// the canvas draws, `trust-lsp.devicesCanvasAct` performs one action of the canvas, and
// `trust-lsp.devicesTraffic` reads a socket block's traffic and saves its capture. Every rule is the
// server's (`crates/trust-devices/src/canvas`); this module forwards each request through the
// command the language client registers, and shows or applies the server's answer.

import * as vscode from "vscode";

import type { FleetTopologyResponse } from "./fleetTopology";
import type { CanvasFleet } from "./fleetModel";

export const DEVICES_TOPOLOGY_COMMAND = "trust-lsp.devicesTopology";
export const DEVICES_CANVAS_ACT_COMMAND = "trust-lsp.devicesCanvasAct";
export const DEVICES_TRAFFIC_COMMAND = "trust-lsp.devicesTraffic";

/** Shown when the language server does not answer, for example while it starts. */
const SERVER_NOT_RUNNING = "The truST language server is not running yet.";

/** One request's answer as the canvas gathered it: its result, or why it failed. */
export type CanvasAnswer = { readonly ok: unknown } | { readonly error: string };

/** What one runtime target answered this round. */
export interface CanvasRuntimeReport {
  readonly endpoint: string;
  readonly label: string;
  /** The target's probe result as `trust-lsp.runTargets` reported it; Rust reads it (specification 25, 5.1). */
  readonly status: string;
  readonly auth_failure_kind?: string;
  readonly topology?: CanvasAnswer;
  readonly connectors?: CanvasAnswer;
  readonly schema?: import("../communication/schemaForm").CommSchemaResponse;
  /** The target's `status` answer; Rust words the runtime's card from it (specification 25, 5.5). */
  readonly control_status?: CanvasAnswer;
}

/** What the canvas gathered from the runtimes this round. */
export interface CanvasGatheredReports {
  readonly project?: unknown;
  readonly offline_schema?: unknown;
  readonly primary?: CanvasRuntimeReport;
  readonly peers: readonly CanvasRuntimeReport[];
  readonly simulator_endpoint?: string;
}

/** One round of the canvas's answers and the extension's own facts, which the server merges. */
export interface CanvasTopologyRequest extends CanvasGatheredReports {
  readonly project_dir?: string;
  /** Workspace hosts exist even before the first runtime is installed. */
  readonly computers?: readonly unknown[];
  readonly plant_available?: boolean;
  readonly plant_status_endpoint?: string;
  readonly runtime_inventory?: readonly string[];
  readonly run_mode: string;
  readonly search_query: string;
  readonly discovered: readonly unknown[];
  /** The local simulator as the extension's lifecycle reports it. */
  readonly simulator?: {
    readonly simulator_session_id?: string;
    readonly running: boolean;
    readonly runtime_state: string;
    readonly starting: boolean;
    readonly io_values: boolean;
    /** The speed words of the simulator's latest status read (specification 35 B9.2): `×10`, or empty at 1×. */
    readonly speed_text: string;
  };
  /** The last failure of a start or a Connect. */
  readonly failure?: {
    readonly kind: string;
    readonly message: string;
    readonly detail?: string;
    readonly endpoint?: string;
  };
  readonly schema?: unknown;
  readonly capabilities?: unknown;
  readonly managed?: ReadonlyArray<{
    readonly name: string;
    readonly control_endpoint: string;
    readonly project_dir?: string;
    readonly project?: FleetTopologyResponse;
    readonly state: string;
  }>;
  /** Only the Rust controller projection, never the target's credentials. */
  readonly controller?: { readonly endpoint: string; readonly expected: unknown; readonly bar: unknown };
  readonly session?: { readonly attached_endpoint?: string; readonly run_target?: string };
  readonly setup?: {
    readonly stage: string;
    readonly active_protocol: string;
    readonly device_requested: boolean;
    readonly apply_result?: unknown;
  };
  /** The extension's clock, in milliseconds since the Unix epoch, which the server words a system's last-seen time against. */
  readonly now_ms?: number;
}

/** The tags already imported from a device, per ADS port. */
export interface AdsPortSelection {
  readonly port: number;
  readonly paths: readonly string[];
}

/** What the merged topology says about one result of the last search. */
export interface DiscoveredAdsFacts {
  readonly id: string;
  readonly on_canvas: boolean;
  readonly imported_ads_symbols: readonly AdsPortSelection[];
  /** Why the result cannot be added now. */
  readonly disabled_reason?: string;
  /** The runtime a found device is added to; none when the runtime that found it is gone. */
  readonly draft_runtime_id?: string;
  /** The host the canvas adds for a found runtime. */
  readonly host?: { readonly endpoint: string; readonly label: string };
}

/** A group of the add picker, as the server groups the catalog (specification 25 §5.9). */
export interface CanvasAddGroup {
  readonly label: string;
  readonly advanced: boolean;
  readonly entries: ReadonlyArray<{
    readonly protocol: string;
    readonly title: string;
    readonly badge: string;
    readonly purpose: string;
  }>;
}

/** Host-only routing facts. The webview supplies a node ID, never a path or a control address. */
export interface CanvasFormScope {
  readonly runtime_id: string;
  readonly connections: Readonly<Record<string, string>>;
  readonly endpoint?: string | null;
  readonly project_dir?: string | null;
}

/** The server's merged topology and fleet view. */
export interface CanvasTopologyAnswer {
  readonly form_scope?: CanvasFormScope;
  readonly form_scopes?: Readonly<Record<string, CanvasFormScope>>;
  readonly edit_unavailable?: Readonly<Record<string, string>>;
  readonly discovery_protocols?: Readonly<Record<string, readonly string[]>>;
  readonly default_runtime_id?: string;
  readonly plant_runtime_id?: string;
  readonly plant_status_current?: boolean;
  readonly add_options?: import("./webview/types").NCGraph["addOptions"];
  readonly local?: FleetTopologyResponse;
  readonly fleet?: CanvasFleet;
  readonly topology_error?: string;
  readonly discovered: readonly DiscoveredAdsFacts[];
  /** The add picker's groups; none while the canvas holds no catalog. */
  readonly add_groups?: readonly CanvasAddGroup[];
}

/** What the canvas tells the user after an action. */
export interface CanvasNotice {
  readonly tone: "info" | "warning";
  readonly text: string;
  readonly detail?: string;
  readonly modal: boolean;
  readonly actions?: ReadonlyArray<{ readonly id: string; readonly label: string }>;
}

/** The server's reply to one action of the canvas. */
export interface CanvasReply {
  readonly applied: boolean;
  readonly notice?: CanvasNotice;
  readonly refresh: boolean;
  readonly open_documents?: readonly string[];
  readonly result?: unknown;
}

/** The runtime that serves the canvas's live data, while it answers. */
export interface CanvasLiveRuntime {
  readonly endpoint: string;
  readonly token?: string;
}

/** Merges one round of answers; an answer the server could not give is the banner's error. */
export async function requestCanvasTopology(
  request: CanvasTopologyRequest,
): Promise<CanvasTopologyAnswer> {
  const answer = await executeServerCommand(DEVICES_TOPOLOGY_COMMAND, request);
  if (!isRecord(answer) || isRecord(answer.error) || answer.error !== undefined) {
    return { topology_error: serverError(answer), discovered: [] };
  }
  return {
    form_scope: answer.form_scope as CanvasFormScope | undefined,
    form_scopes: answer.form_scopes as CanvasTopologyAnswer["form_scopes"],
    edit_unavailable: answer.edit_unavailable as CanvasTopologyAnswer["edit_unavailable"],
    add_options: answer.add_options as CanvasTopologyAnswer["add_options"],
    discovery_protocols: answer.discovery_protocols as CanvasTopologyAnswer["discovery_protocols"],
    default_runtime_id: typeof answer.default_runtime_id === "string" ? answer.default_runtime_id : undefined,
    plant_status_current: answer.plant_status_current === true,
    plant_runtime_id: typeof answer.plant_runtime_id === "string" ? answer.plant_runtime_id : undefined,
    local: isRecord(answer.local) ? (answer.local as unknown as FleetTopologyResponse) : undefined,
    fleet: isRecord(answer.fleet) ? (answer.fleet as unknown as CanvasFleet) : undefined,
    topology_error: typeof answer.topology_error === "string" ? answer.topology_error : undefined,
    discovered: Array.isArray(answer.discovered)
      ? (answer.discovered as DiscoveredAdsFacts[])
      : [],
    add_groups: Array.isArray(answer.add_groups)
      ? (answer.add_groups as CanvasAddGroup[])
      : undefined,
  };
}

/** Performs one action of the canvas; a reply the server could not give warns why. */
export async function requestCanvasAct(
  op: string,
  args: Record<string, unknown>,
  context: { readonly project?: string; readonly runtime?: CanvasLiveRuntime } = {},
): Promise<CanvasReply> {
  const answer = await executeServerCommand(DEVICES_CANVAS_ACT_COMMAND, {
    op,
    args,
    ...(context.project ? { project: context.project } : {}),
    ...(context.runtime ? { runtime: context.runtime } : {}),
  });
  if (!isRecord(answer) || answer.error !== undefined || typeof answer.applied !== "boolean") {
    return {
      applied: false,
      refresh: false,
      notice: { tone: "warning", text: serverError(answer), modal: false },
    };
  }
  return answer as unknown as CanvasReply;
}

/** A request of `trust-lsp.devicesTraffic` (specification 25 §5.15). */
export interface CanvasTrafficRequest {
  readonly action: "read" | "capture" | "name";
  readonly link?: string;
  /** The absolute path that a capture is saved to. */
  readonly file?: string;
  readonly runtime?: CanvasLiveRuntime;
}

/** The answer of `trust-lsp.devicesTraffic`: its result, or the server's error text. */
export async function requestCanvasTraffic(request: CanvasTrafficRequest): Promise<CanvasAnswer> {
  const answer = await executeServerCommand(DEVICES_TRAFFIC_COMMAND, request);
  return isRecord(answer) && answer.error === undefined ? { ok: answer } : { error: serverError(answer) };
}

/**
 * Shows a reply's notice and opens the generated documents it names, so that their diagnostics
 * refresh (specification 25 §5.4). Answers the ID of the notice action the user chose.
 */
export async function presentCanvasReply(reply: CanvasReply): Promise<string | undefined> {
  for (const file of reply.open_documents ?? []) {
    try {
      await vscode.workspace.openTextDocument(vscode.Uri.file(file));
    } catch {
      // The write that produced the document already succeeded; opening it only refreshes faster.
    }
  }
  const notice = reply.notice;
  if (!notice) {
    return undefined;
  }
  const labels = (notice.actions ?? []).map((action) => action.label);
  const options = { modal: notice.modal, detail: notice.detail };
  const chosen =
    notice.tone === "warning"
      ? await vscode.window.showWarningMessage(notice.text, options, ...labels)
      : await vscode.window.showInformationMessage(notice.text, options, ...labels);
  return (notice.actions ?? []).find((action) => action.label === chosen)?.id;
}

async function executeServerCommand(command: string, argument: unknown): Promise<unknown> {
  try {
    return await vscode.commands.executeCommand<unknown>(command, argument);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    // VS Code refuses a command that no client registered: the server has not started or stopped.
    return { error: { message: message.includes("not found") ? SERVER_NOT_RUNNING : message } };
  }
}

function serverError(answer: unknown): string {
  const error = isRecord(answer) ? answer.error : undefined;
  return isRecord(error) && typeof error.message === "string" && error.message.length > 0
    ? error.message
    : SERVER_NOT_RUNNING;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
