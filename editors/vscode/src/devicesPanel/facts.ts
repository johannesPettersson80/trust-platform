// What only VS Code knows (specification 25 §5.11): the settings, the stored tokens, the selected
// target, the window's connection and the Simulator's launch. Each question of the panel carries
// it to the language server, which decides what it means.

import * as vscode from "vscode";

import { getBinaryPath } from "../binary";
import { installations, lastSshUser } from "../computerInstall";
import { getTrustConfiguration } from "../configuration";
import { controllerModel } from "../controllerBar";
import { getControlAuthToken } from "../runtimeAuth";
import { getRuntimeLabels } from "../runtimeLabels";
import { runtimeLifecycleService } from "../runtimeLifecycle";
import { transitions } from "../runtimeTransitions";
import { getSelectedRuntimeId } from "../selectedRuntime";
import { localSimControl } from "../simControl";
import { installingToolchain } from "../toolchain";

/** The control endpoint of the runtime that the window is connected to. */
export function connectedEndpoint(): string | undefined {
  const view = controllerModel.current();
  return view?.bar?.session?.id === "disconnect" ? view.target.endpoint : undefined;
}

/** The Simulator's launch, while there is one or while the last one's failure still stands. */
function launchFacts(): object | undefined {
  const { sessionId, starting, failure } = runtimeLifecycleService.simulatorLaunch();
  return sessionId === undefined && !starting && failure === undefined
    ? undefined
    : {
        kind: "launch",
        starting,
        ...(failure ? { failure: { kind: failure.kind, message: failure.message } } : {}),
      };
}

/** The facts for the project folder `project`. */
export async function hostFacts(
  context: vscode.ExtensionContext,
  project: string | undefined,
): Promise<object> {
  const configuration = getTrustConfiguration(project ? vscode.Uri.file(project) : undefined);
  const controlEndpoint = configuration.get<string>("runtime.controlEndpoint", "").trim();
  const added = configuration.get<string[]>("runtime.fleetEndpoints", []);
  const connected = connectedEndpoint();
  const session = runtimeLifecycleService.getSimulatorSession();
  const endpoints = [...new Set([controlEndpoint, ...added, connected ?? ""])].filter(Boolean);
  const [simulator, ...tokens] = await Promise.all([
    session ? localSimControl(session.workspaceFolder?.uri.fsPath ?? project) : undefined,
    ...endpoints.map(async (endpoint) => ({
      endpoint,
      authToken: await getControlAuthToken(endpoint),
    })),
  ]);
  const values = runtimeLifecycleService.simulatorValues();
  return {
    runtime_executable: getBinaryPath(context, "trust-runtime", "runtime.cli.path"),
    settings: {
      mode: configuration.get<string>("runtime.mode", "simulate"),
      control_endpoint: controlEndpoint,
      use_control_endpoint: configuration.get<boolean>("runtime.controlEndpointEnabled", true),
      additional_endpoints: added,
      ads_discovery_ports: configuration.get<number[]>("ads.discoveryPorts", []),
    },
    tokens: tokens.filter((stored) => Boolean(stored.authToken)),
    endpoint_labels: getRuntimeLabels(),
    run_target: getSelectedRuntimeId(),
    connected,
    debugged: runtimeLifecycleService.attachedEndpoints(),
    debug_session: launchFacts(),
    simulator: simulator && { ...simulator, program: session?.configuration.program },
    transitions: transitions(),
    preparing_compiler: installingToolchain(),
    ssh_user: lastSshUser(context),
    installs: installations(),
    io_state: [...values.inputs, ...values.outputs, ...values.memory].map((entry) => ({
      name: entry.name ?? "",
      address: entry.address,
      value: entry.value,
    })),
  };
}
