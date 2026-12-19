import type * as vscode from "vscode";

import type { CommCapabilitiesResponse } from "../communication/capability";
import type { CommSchemaResponse } from "../communication/schemaForm";
import { fetchCommSchema } from "../communication/runtimeComm";
import type { ManagedRuntime } from "../localRuntimeModel";
import type { RuntimeTarget } from "../runtimeTarget";
import { sendRuntimeControlRequest } from "../runtimeControlClient";
import type { CanvasAnswer, CanvasGatheredReports, CanvasRuntimeReport } from "./canvasCommands";
import { fetchConnectorStatus } from "./connectorsStatus";
import { fetchFleetTopology, type FleetTopologyResponse } from "./fleetTopology";
import { offlineCommSchema, offlineCommTopology } from "./offlineComm";

export interface NetworkCanvasRefreshData {
  /** Extension host transport only. Never include these targets in gathered reports or webview messages. */
  readonly targets: readonly RuntimeTarget[];
  readonly schema?: CommSchemaResponse;
  readonly capabilities?: CommCapabilitiesResponse;
  /** What the runtimes and the project's configuration answered this round. */
  readonly gathered: CanvasGatheredReports;
  readonly runtimeSetupMessage?: string;
  readonly managed: Array<ManagedRuntime & { project?: FleetTopologyResponse }>;
}

/**
 * Gathers one round of answers: the project's configuration, the runtime that serves the live data
 * and every other configured runtime. `trust-lsp.devicesTopology` merges them with the extension's
 * own facts each time the canvas draws (specification 25 §5.6). Nothing here merges, matches or
 * judges a report.
 */
export async function loadNetworkCanvasRefreshData(options: {
  readonly context?: vscode.ExtensionContext;
  readonly programs?: Promise<ManagedRuntime[]>;
  readonly projectDir?: string;
  readonly runtime: RuntimeTarget;
  /** The endpoint of the extension's own simulator while it serves the live data. */
  readonly simulatorEndpoint?: string;
  /** Every other configured runtime target, probed. */
  readonly loadPeers: () => Promise<readonly RuntimeTarget[]>;
}): Promise<NetworkCanvasRefreshData> {
  const [offline, live, managed, peers] = await Promise.all([
    loadOfflineData(options.context, options.projectDir),
    loadLiveData(options.runtime),
    managedReports(options.context, options.programs),
    options.loadPeers().then(async (targets) => ({
      targets,
      reports: await Promise.all(targets.map(async (target) => {
        const report = await runtimeReport(target);
        // Keep exchanges sequential on a serial controller.
        if (target.status !== "online_reachable") return report;
        const schema = await fetchCommSchema(target).catch(() => undefined);
        return schema ? { ...report, schema } : report;
      })),
    })),
  ]);
  const schema = live.schema ?? offline.schema;
  return {
    schema,
    targets: [options.runtime, ...peers.targets],
    capabilities: live.capabilities,
    gathered: {
      project: offline.topology,
      offline_schema: offline.schema,
      primary: live.report && live.schema ? { ...live.report, schema: live.schema } : live.report,
      peers: peers.reports,
      simulator_endpoint: options.simulatorEndpoint,
    },
    runtimeSetupMessage: schema ? undefined : live.schemaError,
    managed,
  };
}

async function managedReports(context?: vscode.ExtensionContext, managed?: Promise<ManagedRuntime[]>) {
  if (!context || !managed) return [];
  const programs = await managed;
  return Promise.all(programs.map(async (program) => ({
    ...program,
    project: program.projectPath
      ? await offlineCommTopology(context, program.projectPath).catch(() => undefined)
      : undefined,
  })));
}

async function loadOfflineData(
  context: vscode.ExtensionContext | undefined,
  projectDir: string | undefined,
): Promise<{
  readonly schema?: CommSchemaResponse;
  readonly topology?: FleetTopologyResponse;
}> {
  if (!context) {
    return {};
  }
  const [schema, topology] = await Promise.all([
    offlineCommSchema(context),
    projectDir
      ? offlineCommTopology(context, projectDir)
      : Promise.resolve(undefined),
  ]);
  return { schema, topology };
}

async function loadLiveData(runtime: RuntimeTarget): Promise<{
  readonly schema?: CommSchemaResponse;
  readonly capabilities?: CommCapabilitiesResponse;
  readonly report?: CanvasRuntimeReport;
  readonly schemaError?: string;
}> {
  if (runtime.status !== "online_reachable" || !runtime.endpoint) {
    // The target's probe alone: the server words the project's runtime by it (specification 25,
    // 5.5 and 5.15).
    return { report: await runtimeReport(runtime) };
  }
  const [capabilities, schema, report] = await Promise.allSettled([
    sendRuntimeControlRequest<CommCapabilitiesResponse>(
      runtime.endpoint,
      runtime.authToken,
      "comm.capabilities",
      undefined,
      { timeoutMs: 2000 },
    ),
    fetchCommSchema(runtime),
    runtimeReport(runtime),
  ]);
  return {
    capabilities:
      capabilities.status === "fulfilled" ? capabilities.value : undefined,
    schema: schema.status === "fulfilled" ? schema.value : undefined,
    report: report.status === "fulfilled" ? report.value : undefined,
    schemaError:
      schema.status === "rejected" ? errorMessage(schema.reason) : undefined,
  };
}

/** What one target answered: its probe as `runTargets` reported it, and while it answers its topology, connector
 * and status reports. */
async function runtimeReport(target: RuntimeTarget): Promise<CanvasRuntimeReport> {
  const report = {
    endpoint: target.endpoint ?? "",
    label: target.label,
    status: target.status,
    auth_failure_kind: target.authFailureKind,
  };
  if (target.status !== "online_reachable") {
    return report;
  }
  // Keep one exchange in flight per target, including a chip on a single serial line.
  // Distinct targets still refresh concurrently.
  const controlStatus = await answerOf(fetchRuntimeStatus(target));
  const topology = await answerOf(fetchFleetTopology(target));
  const connectors = await answerOf(fetchConnectorStatus(target));
  return { ...report, topology, connectors, control_status: controlStatus };
}

/** The target's `status` answer, which says what its program does (specification 25, 5.5). */
async function fetchRuntimeStatus(target: RuntimeTarget): Promise<unknown> {
  if (!target.endpoint) {
    return undefined;
  }
  return await sendRuntimeControlRequest<unknown>(
    target.endpoint,
    target.authToken,
    "status",
    undefined,
    { timeoutMs: 2000 },
  );
}

async function answerOf(request: Promise<unknown>): Promise<CanvasAnswer> {
  try {
    return { ok: (await request) ?? null };
  } catch (error) {
    return { error: errorMessage(error) };
  }
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
