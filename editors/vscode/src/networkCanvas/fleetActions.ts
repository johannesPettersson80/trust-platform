import * as vscode from "vscode";

import { getTrustConfiguration } from "../configuration";
import { setControlAuthToken } from "../runtimeAuth";
import { getRuntimeLabels, storeRuntimeLabels } from "../runtimeLabels";
import { presentCanvasReply, requestCanvasAct, type CanvasReply } from "./canvasCommands";
import { offlineFleetRuntimeAdd } from "./offlineComm";

export interface FleetActionDependencies {
  readonly extensionContext: () => vscode.ExtensionContext | undefined;
  readonly focusEndpoint: (nodeId: string) => void;
  readonly refresh: () => Promise<void>;
}

export class NetworkCanvasFleetActions {
  constructor(private readonly dependencies: FleetActionDependencies) {}

  /**
   * `Add runtime` of `Connect existing runtime`: `trust-lsp.devicesCanvasAct` normalizes the typed
   * address and answers the fleet's endpoints with it, and the workspace's saved runtime names with
   * the typed name (specification 25 §5.1, §5.2); this stores the typed token and those names,
   * focuses the runtime the answer names, and writes the fleet setting.
   */
  async addHost(message: Record<string, unknown>): Promise<void> {
    const authToken =
      typeof message.authToken === "string" ? message.authToken.trim() : "";
    const reply = await requestAddHost(
      typeof message.endpoint === "string" ? message.endpoint : "",
      authToken.length > 0,
      typeof message.label === "string" ? message.label : ""
    );
    const added = addedHost(reply);
    const endpoint = typeof added?.endpoint === "string" ? added.endpoint : undefined;
    if (endpoint) {
      if (authToken) {
        await setControlAuthToken(endpoint, authToken);
      }
      if (isRecord(added?.endpoint_labels)) {
        await storeRuntimeLabels(added.endpoint_labels as Record<string, string>);
      }
      if (typeof added?.focus === "string") {
        this.dependencies.focusEndpoint(added.focus);
      }
      await writeFleetEndpoints(added);
    }
    await presentCanvasReply(reply);
    if (reply.refresh) {
      await this.dependencies.refresh();
    }
  }

  async addRuntime(message: Record<string, unknown>): Promise<void> {
    const name = typeof message.name === "string" ? message.name.trim() : "";
    const template = message.template === "empty" ? "empty" : "simulate";
    const context = this.dependencies.extensionContext();
    if (!name || !context) {
      return;
    }
    const fleetRoot = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    if (!fleetRoot) {
      await vscode.window.showWarningMessage(
        "Open a workspace folder to add a runtime."
      );
      return;
    }
    const result = await offlineFleetRuntimeAdd(
      context,
      fleetRoot,
      name,
      template
    );
    if (!result) {
      await vscode.window.showWarningMessage(
        `Could not create runtime "${name}" (it may already exist, or needs a newer trust-runtime).`
      );
      return;
    }
    await joinFleet(result.control_endpoint, false);
    await vscode.window.showInformationMessage(
      `Created runtime "${result.name}" at ${result.path} (${result.control_endpoint}). Start it to see it on the canvas.`
    );
    await this.dependencies.refresh();
  }
}

/**
 * An endpoint joins the fleet by the rule of `add_host` (specification 25 §5.2): Rust gives the fleet's endpoints with
 * it, and an endpoint already there is not added twice. `token` says that a token goes with the endpoint, so that
 * Rust does not ask the canvas to focus its node. Answers Rust's reply, whose notice the caller shows.
 */
export async function joinFleet(endpoint: string, token: boolean): Promise<CanvasReply> {
  const reply = await requestAddHost(endpoint, token);
  await writeFleetEndpoints(addedHost(reply));
  return reply;
}

/**
 * Asks `add_host` to add `endpoint` to the fleet that the setting holds. With the name typed for the runtime, `label`,
 * the request carries the workspace's saved runtime names, which the reply hands back with that name (specification 25
 * §5.1, §5.2).
 */
async function requestAddHost(endpoint: string, token: boolean, label?: string): Promise<CanvasReply> {
  const names = label === undefined ? {} : { label, endpoint_labels: getRuntimeLabels() };
  return requestCanvasAct("add_host", {
    ...names,
    endpoint,
    fleet_endpoints: trustConfig().get<string[]>("runtime.fleetEndpoints", []) ?? [],
    token,
  });
}

/** What `add_host` answered when it named the endpoint. */
function addedHost(reply: CanvasReply): Record<string, unknown> | undefined {
  return isRecord(reply.result) ? reply.result : undefined;
}

/** Writes the fleet's endpoints that `add_host` answered, unless the fleet held the endpoint already. */
async function writeFleetEndpoints(added: Record<string, unknown> | undefined): Promise<void> {
  if (added?.already !== true && Array.isArray(added?.fleet_endpoints)) {
    await trustConfig().update(
      "runtime.fleetEndpoints",
      added.fleet_endpoints,
      configurationTarget()
    );
  }
}

function trustConfig(): vscode.WorkspaceConfiguration {
  return getTrustConfiguration(vscode.workspace.workspaceFolders?.[0]?.uri);
}

function configurationTarget(): vscode.ConfigurationTarget {
  return vscode.workspace.workspaceFolders?.length
    ? vscode.ConfigurationTarget.Workspace
    : vscode.ConfigurationTarget.Global;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}
