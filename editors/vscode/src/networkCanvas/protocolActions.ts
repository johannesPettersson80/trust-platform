import * as vscode from "vscode";

import { resourceProjectDir } from "../runtimeConnection";
import type { RouteFor } from "./formRoutes";
import { getSelectedRuntimeId } from "../selectedRuntime";
import type { RuntimeTarget } from "../runtimeTarget";
import {
  presentCanvasReply,
  requestCanvasAct,
  type CanvasLiveRuntime,
  type CanvasReply,
} from "./canvasCommands";
import { offlineBrowseSymbols, type BrowseSymbolsCommand } from "./offlineComm";

export interface ProtocolActionDependencies {
  readonly route?: RouteFor;
  readonly panel: () => vscode.WebviewPanel | undefined;
  readonly extensionContext: () => vscode.ExtensionContext | undefined;
  readonly runtimeTarget: () => RuntimeTarget | undefined;
  readonly refresh: () => Promise<void>;
  readonly startRuntime: () => Promise<void>;
}

/** The notice action that starts the project's runtime. */
const START_RUNTIME = "start_runtime";

/**
 * The browse panes' actions. Each one forwards the pane's choice to `trust-lsp.devicesCanvasAct`,
 * which plans the connection, imports or removes the tags, and writes the project's files or asks
 * the runtime that serves the live data (specification 25 §5.4 and §5.8); the canvas shows the
 * server's answer.
 */
export class NetworkCanvasProtocolActions {
  constructor(private readonly dependencies: ProtocolActionDependencies) {}

  async addAdsDevice(message: Record<string, unknown>): Promise<void> {
    await this.perform("ads_add_device", {
      target: record(message.target),
      label: typeof message.label === "string" ? message.label : "",
    });
  }

  async browseSymbols(message: Record<string, unknown>): Promise<void> {
    const panel = this.dependencies.panel();
    const context = this.dependencies.extensionContext();
    if (!panel || !context) {
      return;
    }
    const browseSessionId =
      typeof message.browseSessionId === "string" &&
      message.browseSessionId.length > 0
        ? message.browseSessionId
        : undefined;
    const browseRequestId =
      typeof message.browseRequestId === "number" &&
      Number.isSafeInteger(message.browseRequestId) &&
      message.browseRequestId >= 0
        ? message.browseRequestId
        : undefined;
    if (!browseSessionId || browseRequestId === undefined) {
      return;
    }
    // The runtime project of the active file's workspace folder, as the language server finds it,
    // in its `bundle` folder too: its files name the bus, and its certificate store is the one that
    // the runtime trusts (specification 11). A folder without one stays the canvas's project.
    const origin = source(record(message.source));
    const projectDir = origin.connection && this.dependencies.route
      ? this.dependencies.route(origin).project
      : (await resourceProjectDir(vscode.window.activeTextEditor?.document.uri)) ??
        vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    // The browse that the pane runs is the server's (specification 25 §5.8 and §5.15): its
    // protocol, kind, target, connection name and EtherCAT bus, or why the pane lists nothing.
    const decided = await requestCanvasAct(
      "browse_request",
      {
        protocol: message.protocol,
        kind: message.kind,
        target: record(message.target),
        ...origin,
      },
      { project: projectDir }
    );
    void presentCanvasReply(decided);
    const answer = record(decided.result);
    const request = isRecord(answer.request)
      ? (answer.request as unknown as BrowseSymbolsCommand)
      : undefined;
    const result = request ? await offlineBrowseSymbols(context, request, projectDir) : undefined;
    // The recovery that a failed browse offers is the server's (specification 25 §5.4 and §11.2).
    const errorView =
      request && result?.error
        ? (await requestCanvasAct("browse_error", { protocol: request.protocol, error: result.error }))
            .result
        : answer.error;
    if (this.dependencies.panel() !== panel || !panel.visible) {
      return;
    }
    void panel.webview.postMessage({
      type: "symbolTree",
      browseSessionId,
      browseRequestId,
      tree: result?.tree ?? [],
      routeMissing: result?.route?.status === "missing",
      routePlan: result?.route?.route_plan,
      errorView,
    });
  }

  async addExpose(message: Record<string, unknown>): Promise<void> {
    await this.perform("expose", {
      protocol: typeof message.protocol === "string" ? message.protocol : "",
      paths: Array.isArray(message.paths) ? message.paths : [],
      writable: Boolean(message.writable),
      ...source(message),
    });
  }

  async addOpcuaConnection(message: Record<string, unknown>): Promise<void> {
    await this.perform("opcua_add", {
      target: record(message.target),
      label: typeof message.label === "string" ? message.label : "",
      ...source(message),
      nodes: Array.isArray(message.nodes) ? message.nodes : [],
      writable: Boolean(message.writable),
    });
  }

  async addEthercatChannels(message: Record<string, unknown>): Promise<void> {
    await this.perform("ethercat_channels", {
      target: record(message.target),
      paths: Array.isArray(message.paths) ? message.paths : [],
      ...source(message),
    });
  }

  async addTags(message: Record<string, unknown>): Promise<void> {
    await this.perform(
      "ads_tags_import",
      {
        ...source(message),
        protocol: typeof message.protocol === "string" ? message.protocol : "",
        target: record(message.target),
        paths: Array.isArray(message.paths) ? message.paths : [],
        writable: Boolean(message.writable),
      },
      true
    );
  }

  async addAdsTagsBatch(message: Record<string, unknown>): Promise<void> {
    await this.tagsBatch(message, "ads_tags_add", {
      ...source(message),
      target: record(message.target),
      selections: Array.isArray(message.selections) ? message.selections : [],
      writable: Boolean(message.writable),
      changed_path: typeof message.changedPath === "string" ? message.changedPath : undefined,
    });
  }

  async removeAdsTag(message: Record<string, unknown>): Promise<void> {
    await this.tagsBatch(message, "ads_tag_remove", {
      ...source(message),
      target: record(message.target),
      selection: record(message.selection),
    });
  }

  /** The ADS port that the text typed into a browse pane names, or why it names none. */
  async checkAdsPort(message: Record<string, unknown>): Promise<void> {
    const panel = this.dependencies.panel();
    const text = typeof message.text === "string" ? message.text : "";
    if (!panel || typeof message.requestId !== "number") {
      return;
    }
    const reply = await requestCanvasAct("ads_port", { text });
    const result = record(reply.result);
    if (this.dependencies.panel() === panel && panel.visible) {
      void panel.webview.postMessage({
        type: "adsPortChecked",
        requestId: message.requestId,
        text,
        port: typeof result.port === "number" ? result.port : undefined,
        error:
          typeof result.error === "string"
            ? result.error
            : reply.notice?.text,
      });
    }
  }

  /** A tag browser's add or removal, whose result goes back to the pane that asked for it. */
  private async tagsBatch(
    message: Record<string, unknown>,
    op: string,
    args: Record<string, unknown>
  ): Promise<void> {
    const panel = this.dependencies.panel();
    const browseSessionId =
      typeof message.browseSessionId === "string"
        ? message.browseSessionId
        : undefined;
    const adsImportRequestId =
      typeof message.adsImportRequestId === "number" &&
      Number.isSafeInteger(message.adsImportRequestId)
        ? message.adsImportRequestId
        : undefined;
    if (!panel || !browseSessionId || adsImportRequestId === undefined) {
      return;
    }
    const reply = await this.request(op, args, true);
    await presentCanvasReply(reply);
    if (reply.refresh) {
      await this.dependencies.refresh();
    }
    if (reply.result !== undefined && this.dependencies.panel() === panel && panel.visible) {
      void panel.webview.postMessage({
        type: "adsTagsResult",
        browseSessionId,
        adsImportRequestId,
        result: reply.result,
      });
    }
  }

  /** One action: the server's answer is shown, and its notice may offer to start the runtime. */
  private async perform(
    op: string,
    args: Record<string, unknown>,
    live = false
  ): Promise<CanvasReply> {
    const reply = await this.request(op, args, live);
    const chosen = await presentCanvasReply(reply);
    if (reply.refresh) {
      await this.dependencies.refresh();
    }
    if (chosen === START_RUNTIME) {
      await this.dependencies.startRuntime();
    }
    return reply;
  }

  private request(op: string, args: Record<string, unknown>, live: boolean) {
    // A discovery starts outside a connection. A node action always carries Rust's
    // own route, including an empty reply when the connection disappeared.
    const route = args.connection !== undefined ? this.dependencies.route?.(args) : undefined;
    const context = route
      ? { project: route.project, runtime: live ? route.runtime : undefined }
      : this.context(live);
    return requestCanvasAct(op, {
      ...args,
      form_scope: route?.scope ?? null,
      run_target: getSelectedRuntimeId(),
    }, context);
  }

  /** The open project, and the runtime that serves the live data while it answers. */
  private context(live = true): { project?: string; runtime?: CanvasLiveRuntime } {
    const runtime = this.dependencies.runtimeTarget();
    return {
      project: vscode.workspace.workspaceFolders?.[0]?.uri.fsPath,
      runtime:
        live && runtime?.status === "online_reachable" && runtime.endpoint
          ? { endpoint: runtime.endpoint, token: runtime.authToken }
          : undefined,
    };
  }
}

/**
 * The connection whose node a browse pane came from, as the server's view gave it to that node: the
 * node, the view's word on whether it is the open project's, and the parameters that the running
 * runtime reported and that the project's files hold. Rust decides which connection the pane's
 * channels or globals are written on and from which parameters (specification 25 §5.8).
 */
function source(message: Record<string, unknown>): Record<string, unknown> {
  return {
    connection: typeof message.connection === "string" ? message.connection : undefined,
    project: message.project === true,
    expected_params: isRecord(message.expectedParams) ? message.expectedParams : undefined,
    project_params: isRecord(message.projectParams) ? message.projectParams : undefined,
  };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function record(value: unknown): Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}
