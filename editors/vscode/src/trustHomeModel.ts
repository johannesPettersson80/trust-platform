// The sidebar's run targets and the one action of the selected target are the language server's answer
// (`trust-lsp.runTargets`, action `selection`, specification 25 §5.1 and §6.1): the Simulator, the managed runtimes, the
// project's own runtime while it runs outside VS Code, the configured runtimes and the runtime the extension is online
// with; Start and Stop for the processes the extension owns, Connect and Disconnect for the runtimes whose session it
// owns, a remote never stopped. The sidebar, the status bar and the speed chooser render this answer.

import { getTrustConfiguration } from "./configuration";
import type { ManagedRuntime } from "./localRuntimeModel";
import { projectRequest } from "./projectRequest";
import { getRuntimeLabels } from "./runtimeLabels";
import type { RuntimeLifecycleSnapshot } from "./runtimeLifecycle";

export type RuntimeKind = "simulator" | "local" | "remote";

export type RuntimeStatus =
  | "stopped"
  | "starting"
  | "running"
  | "stopping"
  | "connected"
  | "disconnected"
  | "unreachable"
  | "unavailable";

export const SIMULATOR_RUNTIME_ID = "simulator";

export interface RuntimeOption {
  readonly id: string;
  readonly label: string;
  readonly kind: RuntimeKind;
  /** The control endpoint that selecting the target points the runtime settings at; none for the Simulator, a managed
   * runtime that does not run and the project's own runtime. */
  readonly runEndpoint?: string;
  /** Whether this is the workspace project's own runtime. */
  readonly project?: boolean;
}

export interface SelectedRuntime {
  readonly id: string;
  readonly label: string;
  readonly kind: RuntimeKind;
  readonly status: RuntimeStatus;
  readonly statusLabel: string;
  readonly runEndpoint?: string;
  /** What the controller bar reads the target from (specification 25 §6.1): who owns its process, the endpoint the bar
   * reads and the process's state. */
  readonly controller?: SelectedController;
}

export interface SelectedController {
  readonly simulatorSessionId?: string;
  readonly owner: "simulator" | "managed" | "session";
  readonly endpoint?: string | null;
  readonly process?: string | null;
  /** A runtime known not to answer: the state in words and why Connect waits (§5.1). */
  readonly absent?: { readonly state: string; readonly reason: string };
  /** Why the Simulator's last start failed, while it stays stopped. */
  readonly failure?: string;
  /** Whether the target is the project's own runtime, whose bar names its resource (§6.1). */
  readonly projectRuntime?: boolean;
  /** The folder of a managed runtime's own project, whatever project is open (§5.2). */
  readonly folder?: string;
}

export interface RemoteRuntime {
  readonly id: string; // the control endpoint string — its identity
  readonly label: string; // friendly host name
}

// The slice of the lifecycle status the language server needs, plus the starting flag.
export interface RuntimeModelSnapshot {
  readonly simulatorSessionId?: string;
  readonly runtimeMode: "simulate" | "online";
  readonly runtimeState: "running" | "connected" | "stopped";
  readonly endpoint: string;
  /** Whether Live Values probed the configured endpoint in this refresh, so that `endpointReachable` is its answer. */
  readonly endpointProbed: boolean;
  readonly endpointReachable: boolean;
  readonly starting: boolean;
  /** The workspace project's own control endpoint, as trust-runtime reports it; empty when it reports none. */
  readonly projectEndpoint: string;
  /** Whether the project's own runtime answers at that endpoint. */
  readonly projectReachable: boolean;
  /** The name of the project's own runtime, as Live Values reported it. */
  readonly projectLabel?: string;
  /** The debug session's target name, as the Simulator's launch or a Connect gave it. */
  readonly targetLabel?: string;
  /** The lifecycle's failure; a runtime that answered Connect but keeps debugging disabled has its endpoint and the
   * name Connect was given. */
  readonly failure?: RuntimeLifecycleSnapshot["failure"];
}

export interface RunTargets {
  readonly error?: string;
  readonly options: readonly RuntimeOption[];
  readonly remotes: readonly RemoteRuntime[];
  readonly selected: SelectedRuntime;
  /** Whether the stored selection names one of the options; when not, the Simulator is selected. */
  readonly selectionValid: boolean;
}

export interface RunTargetsInput {
  readonly snapshot: RuntimeModelSnapshot;
  readonly managed: ReadonlyArray<ManagedRuntime>;
  readonly selectedId: string;
}

/** The slice of a lifecycle snapshot that the language server needs. */
export function toModelSnapshot(snapshot: RuntimeLifecycleSnapshot): RuntimeModelSnapshot {
  return {
    simulatorSessionId: snapshot.simulatorSessionId ?? "",
    runtimeMode: snapshot.status.runtimeMode,
    runtimeState: snapshot.status.runtimeState,
    endpoint: snapshot.status.endpoint,
    endpointProbed: snapshot.status.endpointProbed ?? false,
    endpointReachable: snapshot.status.endpointReachable,
    starting: snapshot.starting,
    projectEndpoint: snapshot.status.projectEndpoint ?? "",
    projectReachable: snapshot.status.projectReachable ?? false,
    projectLabel: snapshot.status.projectLabel,
    targetLabel: snapshot.status.targetLabel,
    failure: snapshot.failure,
  };
}

/** The run targets and the selected one, as the language server answers them. Without its answer the Simulator is shown
 * with its status unavailable; the controller bar says why. */
export async function resolveRunTargets(input: RunTargetsInput): Promise<RunTargets> {
  const answer = await projectRequest<RunTargets>("trust-lsp.runTargets", {
    action: "selection",
    snapshot: input.snapshot,
    fleetEndpoints: getTrustConfiguration().get<string[]>("runtime.fleetEndpoints", []) ?? [],
    managed: input.managed.map(({ name, controlEndpoint, state, projectPath }) => ({ name, controlEndpoint, state, projectPath })),
    selectedId: input.selectedId,
    endpointLabels: getRuntimeLabels(),
  });
  if (answer.ok) {
    return {
      options: answer.options.map(withoutNulls),
      remotes: answer.remotes,
      selected: withoutNulls(answer.selected),
      selectionValid: answer.selectionValid,
    };
  }
  const simulator: RuntimeOption = { id: SIMULATOR_RUNTIME_ID, label: "Simulator", kind: "simulator" };
  return {
    error: answer.error,
    options: [simulator],
    remotes: [],
    selected: {
      ...simulator,
      status: "unavailable",
      statusLabel: "Status unavailable",
    },
    selectionValid: input.selectedId === SIMULATOR_RUNTIME_ID,
  };
}

/** `value` without the members the language server sent as `null`. */
function withoutNulls<T extends object>(value: T): T {
  return Object.fromEntries(Object.entries(value).filter(([, member]) => member !== null)) as T;
}
