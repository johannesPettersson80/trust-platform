import * as vscode from "vscode";

import { sendRuntimeControlRequest } from "../runtimeControlClient";
import type { CanvasLiveRuntime } from "./canvasCommands";
import { getBinaryPath } from "../binary";
import {
  createPlantSessionRegistry,
  plantEditorClient,
  type PlantEditorClient,
  PlantSessionRegistry,
  ProjectPlantTopologyService,
  removePlantCandidate,
  savePlantCandidate,
} from "./plant/service";
import { ConfirmedPlants } from "./plant/projection";
import type { NCPlant } from "./webview/types";

const plantSessions = new WeakMap<vscode.ExtensionContext, PlantSessionRegistry>();

const confirmedPlants = new ConfirmedPlants();

export function savedProjectPlantTopology(projectDir: string): NCPlant[] | undefined {
  return confirmedPlants.savedFor(projectDir);
}

/**
 * The project's simulated plants for the canvas (specification 47): their saved configuration through the
 * project's command session and, while the runtime is reachable, their live status. When a load fails, the last
 * confirmed saved configuration (§20.6); undefined when there is none, so the ordinary canvas stays usable.
 */
export async function loadProjectPlantTopology(
  context: vscode.ExtensionContext,
  projectDir: string,
  runtime: CanvasLiveRuntime | undefined
): Promise<NCPlant[] | undefined> {
  const stopped = plantSessionRegistry(context).forProject(projectDir);
  const liveRequest =
    runtime?.endpoint
      ? async (operation: string, params: Record<string, unknown>) =>
          await sendRuntimeControlRequest(
            runtime.endpoint,
            runtime.token,
            operation,
            params,
            { timeoutMs: 2_000 }
          )
      : async (operation: string, params: Record<string, unknown>) =>
          await stopped.request(operation, params);
  return await confirmedPlants.load(projectDir, new ProjectPlantTopologyService(stopped, liveRequest), (error) => {
    // Keep the ordinary canvas usable, but do not make a missing plant
    // capability invisible during extension-host diagnosis.
    console.warn(
      "[truST] Simulated plant configuration is unavailable:",
      error instanceof Error ? error.message : String(error)
    );
  });
}

function plantSessionRegistry(context: vscode.ExtensionContext): PlantSessionRegistry {
  const existing = plantSessions.get(context);
  if (existing) return existing;
  const registry = createPlantSessionRegistry(
    getBinaryPath(context, "trust-runtime", "runtime.cli.path")
  );
  plantSessions.set(context, registry);
  context.subscriptions.push(registry);
  return registry;
}

/** Saves through the same per-project session already used to populate the canvas. */
export async function saveProjectPlant(
  context: vscode.ExtensionContext,
  projectDir: string,
  candidate: Record<string, unknown>,
  operationId: string,
  expectedRevision?: string
) {
  return await savePlantCandidate(
    plantSessionRegistry(context).forProject(projectDir),
    candidate,
    operationId,
    expectedRevision
  );
}

/** Removes through the same per-project session already used to populate and save the canvas. */
export async function removeProjectPlant(
  context: vscode.ExtensionContext,
  projectDir: string,
  plantId: string,
  operationId: string,
  expectedRevision?: string
) {
  return await removePlantCandidate(
    plantSessionRegistry(context).forProject(projectDir),
    plantId,
    operationId,
    expectedRevision
  );
}

/**
 * The plant setup editor's requests (`plant.edit`, `plant.signals` and the editor tables) through the
 * same per-project session (specification 47 §20.1).
 */
export function projectPlantEditor(
  context: vscode.ExtensionContext,
  projectDir: string
): PlantEditorClient {
  return plantEditorClient(plantSessionRegistry(context).forProject(projectDir));
}

/** Reads plant configuration through the canvas' existing per-project command session. */
export async function readProjectPlants(
  context: vscode.ExtensionContext,
  projectDir: string
) {
  return await plantSessionRegistry(context).forProject(projectDir).request("plant.read", {
    contract: "trust.plant",
    schema_version: 1,
  });
}
