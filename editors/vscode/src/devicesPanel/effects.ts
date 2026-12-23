// What Rust asks of VS Code (specification 25 §5.11): the Simulator, the window's connection, the
// side panel's controls, the secret store, settings, files and messages. Each effect is carried
// out by the one function that the rest of the extension uses for it, and says in one line what
// happened when there is something to say.

import { randomUUID } from "crypto";
import { homedir } from "os";
import { join } from "path";

import * as vscode from "vscode";

import {
  type ChipInstall,
  forgetInstallation,
  installOnChip,
  installOnComputer,
  type Joined,
} from "../computerInstall";
import { getTrustConfiguration } from "../configuration";
import type { ControlOutcome } from "../controllerActions";
import { controllerModel } from "../controllerBar";
import type { PlantControlStudioHandoff } from "../controlStudio/handoff";
import { CONTROL_STUDIO_OPEN_COMMAND } from "../controlStudio/panel";
import { debugChannel } from "../debug/configuration";
import {
  restartManagedRuntime,
  showManagedRuntimeLogs,
  startManagedRuntime,
  stopManagedRuntime,
} from "../localRuntime";
import type { ManagedLifecycleResult } from "../localRuntimeModel";
import {
  attachManagedRuntimeAfterStart,
  disconnectManagedRuntimeAfterStop,
} from "../managedRuntimeSession";
import { projectRequest } from "../projectRequest";
import { setControlAuthToken } from "../runtimeAuth";
import { getRuntimeLabels, storeRuntimeLabels } from "../runtimeLabels";
import { runtimeLifecycleService, type RuntimeLifecycleResult } from "../runtimeLifecycle";
import { during } from "../runtimeTransitions";
import { openRuntimePane } from "../runtimeTarget";
import { selectRunTarget } from "../runTargetSelection";
import { getSelectedRuntimeId } from "../selectedRuntime";
import { SIMULATOR_RUNTIME_ID } from "../trustHomeModel";
import { runControllerControl } from "../trustHomeView";

interface Target {
  readonly id: string;
  readonly endpoint?: string;
  readonly label: string;
}

/** The effects as Rust names them (`crates/trust-devices/src/view/types/mod.rs`, `HostEffect`). */
export type HostEffect =
  | { kind: "start_simulator" | "stop_simulator" | "restart_simulator" }
  | { kind: "managed"; name: string; action: "start" | "stop" | "restart" | "logs" }
  | { kind: "connect"; endpoint: string; label: string }
  | { kind: "disconnect"; endpoint: string }
  | { kind: "control"; target: Target; control: string }
  | { kind: "set_run_target"; target: Target }
  | { kind: "install_computer"; computer: string; ssh: string; name: string }
  | { kind: "update_computer"; ssh: string }
  | { kind: "install_chip"; computer: string; chip: ChipInstall }
  | { kind: "forget_installation"; computer: string }
  | { kind: "new_project" | "open_folder" | "open_example" }
  /** Opens a page of the user's guide. */
  | { kind: "open_guide"; page: string }
  | { kind: "prompt_token"; endpoint: string }
  | { kind: "store_secret"; endpoint: string; field: string }
  | { kind: "store_label"; endpoint: string; label: string }
  | { kind: "write_setting"; key: string; value: unknown; target: "workspace" | "global" }
  | {
      kind: "open_control_studio";
      project_id: string;
      runtime_id: string;
      plant_id: string;
      saved_configuration_revision: string;
      active_configuration_digest?: string;
    }
  | { kind: "open_live_values"; connect?: { endpoint: string; label: string } }
  | { kind: "open_runtime_settings" | "open_debug_log" }
  | { kind: "show_output"; channel: string; lines: readonly string[] }
  | { kind: "open_document"; path: string; line?: number }
  | { kind: "copy"; text: string }
  | { kind: "save_file"; title: string; name: string; base64: string }
  | { kind: "open_settings"; query: string }
  | { kind: "notify"; severity: "error" | "warning" | "info"; text: string }
  /** The panel's own: it brings the item into view. */
  | { kind: "select"; item: string };

/** What came of an effect: what to say about it, and whether it failed. */
export interface Outcome {
  readonly text?: string;
  readonly failed?: boolean;
  /** The runtime's card and panel say why. */
  readonly told?: boolean;
}

const DONE: Outcome = {};
/** The user's guide. */
const GUIDE = "https://johannespettersson80.github.io/trust-platform";
const MANAGED = {
  start: { run: startManagedRuntime, step: "starting" },
  stop: { run: stopManagedRuntime, step: "stopping" },
  restart: { run: restartManagedRuntime, step: "restarting" },
} as const;
/** The effects after which the side panel's bar reads its target again; the others leave it as it is. */
const CHANGES_TARGET: ReadonlySet<HostEffect["kind"]> = new Set([
  "stop_simulator",
  "managed",
  "connect",
  "disconnect",
  "prompt_token",
  "store_secret",
  "write_setting",
  "open_live_values",
]);
const channels = new Map<string, vscode.OutputChannel>();

export class Effects {
  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly project: () => string | undefined,
    /** What puts a runtime that was installed on the canvas. */
    private readonly joined: Joined,
  ) {}

  /** Carries out `effect`; `values` is what the user typed into the form that led to it. */
  async run(effect: HostEffect, values: Record<string, unknown> = {}): Promise<Outcome> {
    try {
      const outcome = await this.perform(effect, values);
      if (CHANGES_TARGET.has(effect.kind)) {
        void controllerModel.refresh();
      }
      return outcome;
    } catch (error) {
      return { text: error instanceof Error ? error.message : String(error), failed: true };
    }
  }

  private async perform(effect: HostEffect, values: Record<string, unknown>): Promise<Outcome> {
    switch (effect.kind) {
      case "start_simulator":
        return during(undefined, "starting", () => this.startSimulator());
      case "stop_simulator":
        return during(undefined, "stopping", stopSimulator);
      case "restart_simulator":
        return during(undefined, "restarting", async () => {
          const stopped = await stopSimulator();
          return stopped.failed ? stopped : this.startSimulator();
        });
      case "managed":
        return this.managed(effect.name, effect.action);
      case "connect":
        return this.connect(effect.endpoint, effect.label);
      case "disconnect":
        return disconnect(effect.endpoint);
      case "control":
        return this.control(effect.target, effect.control);
      case "set_run_target":
        return select(effect.target.id, effect.target.endpoint);
      case "install_computer":
        // It takes minutes: the computer's card says how far it is, and why it failed.
        void installOnComputer(this.context, effect, this.joined);
        return DONE;
      case "update_computer":
        // It takes minutes, and its notification says how far it is.
        void vscode.commands.executeCommand("trust-lsp.computer.update", { ssh: effect.ssh });
        return DONE;
      case "install_chip":
        void installOnChip(this.context, effect, String(values.password ?? ""), this.joined);
        return DONE;
      case "forget_installation":
        forgetInstallation(effect.computer);
        return DONE;
      case "new_project":
        await vscode.commands.executeCommand("trust-lsp.newProject");
        return DONE;
      case "open_folder":
        await vscode.commands.executeCommand("vscode.openFolder");
        return DONE;
      case "open_example":
        await vscode.commands.executeCommand("trust.examples.start");
        return DONE;
      case "open_guide":
        await vscode.env.openExternal(vscode.Uri.parse(`${GUIDE}/${effect.page}`));
        return DONE;
      case "prompt_token":
        await vscode.commands.executeCommand("trust-lsp.runtime.setAuthToken", {
          endpoint: effect.endpoint,
        });
        return DONE;
      case "store_secret": {
        const secret = values[effect.field];
        if (typeof secret !== "string" || secret === "") {
          // An empty one would be sent from now on, and refused.
          return { failed: true, text: "The access token was not kept. Enter it again." };
        }
        await setControlAuthToken(effect.endpoint, secret);
        return DONE;
      }
      case "store_label":
        await storeRuntimeLabels({ ...getRuntimeLabels(), [effect.endpoint]: effect.label });
        return DONE;
      case "write_setting":
        await getTrustConfiguration(this.folder()).update(
          effect.key.replace(/^trust\./, ""),
          effect.value,
          effect.target === "global"
            ? vscode.ConfigurationTarget.Global
            : vscode.ConfigurationTarget.Workspace,
        );
        return DONE;
      case "open_control_studio": {
        const handoff: PlantControlStudioHandoff = {
          schemaVersion: 1,
          handoffId: randomUUID(),
          projectId: effect.project_id,
          runtimeId: effect.runtime_id,
          plantId: effect.plant_id,
          savedConfigurationRevision: effect.saved_configuration_revision,
          activeConfigurationDigest: effect.active_configuration_digest,
          source: "Simulation",
          requestedContext: { mode: "Monitor", selection: "plant_summary" },
        };
        await vscode.commands.executeCommand(CONTROL_STUDIO_OPEN_COMMAND, handoff);
        return DONE;
      }
      case "open_live_values": {
        const { connect } = effect;
        const connected = connect ? await this.connect(connect.endpoint, connect.label) : DONE;
        if (!connected.failed) {
          await vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
        }
        return connected;
      }
      case "open_runtime_settings":
        await openRuntimePane();
        return DONE;
      case "open_debug_log":
        debugChannel().show(true);
        return DONE;
      case "show_output":
        this.showOutput(effect.channel, effect.lines);
        return DONE;
      case "open_document":
        await vscode.window.showTextDocument(vscode.Uri.file(effect.path), {
          selection: effect.line
            ? new vscode.Range(effect.line - 1, 0, effect.line - 1, 0)
            : undefined,
        });
        return DONE;
      case "copy":
        await vscode.env.clipboard.writeText(effect.text);
        return DONE;
      case "save_file": {
        const file = await vscode.window.showSaveDialog({
          title: effect.title,
          defaultUri: vscode.Uri.file(join(homedir(), effect.name)),
        });
        if (file === undefined) {
          return DONE;
        }
        await vscode.workspace.fs.writeFile(file, Buffer.from(effect.base64, "base64"));
        return { text: `Saved as ${file.fsPath}.` };
      }
      case "open_settings":
        await vscode.commands.executeCommand("workbench.action.openSettings", effect.query);
        return DONE;
      case "notify":
        void (effect.severity === "error"
          ? vscode.window.showErrorMessage(effect.text)
          : effect.severity === "warning"
            ? vscode.window.showWarningMessage(effect.text)
            : vscode.window.showInformationMessage(effect.text));
        return DONE;
      case "select":
        return DONE;
    }
  }

  private folder(): vscode.Uri | undefined {
    const project = this.project();
    return project ? vscode.Uri.file(project) : undefined;
  }

  private async startSimulator(): Promise<Outcome> {
    const selected = await select(SIMULATOR_RUNTIME_ID);
    return selected.failed
      ? selected
      : outcomeOf(await runControllerControl("start", { project: this.project() }));
  }

  private async managed(
    name: string,
    action: "start" | "stop" | "restart" | "logs",
  ): Promise<Outcome> {
    const project = this.project();
    if (action === "logs") {
      await showManagedRuntimeLogs(this.context, name, project);
      return DONE;
    }
    const { run, step } = MANAGED[action];
    return during(name, step, () => this.runManaged(name, action, run, project));
  }

  private async runManaged(
    name: string,
    action: keyof typeof MANAGED,
    run: typeof startManagedRuntime,
    project: string | undefined,
  ): Promise<Outcome> {
    const result: ManagedLifecycleResult = await run(this.context, name, project);
    if (!result.ok) {
      return {
        text: result.message ?? `${name} did not ${action}.`,
        failed: true,
        told: result.told,
      };
    }
    if (action !== "start") {
      await disconnectManagedRuntimeAfterStop(name, result);
    }
    if (action === "stop") {
      return DONE;
    }
    const attached = await attachManagedRuntimeAfterStart(name, result);
    return attached.ok ? DONE : { text: attached.message, failed: true };
  }

  private async connect(endpoint: string, label: string): Promise<Outcome> {
    return lifecycleOutcome(
      await runtimeLifecycleService.connectRemote(
        endpoint,
        label,
        this.folder(),
        controllerModel.current()?.target,
      ),
    );
  }

  /** A control of the side panel's bar, on the runtime that the user pointed at. */
  private async control(target: Target, control: string): Promise<Outcome> {
    const selected = await select(target.id, target.endpoint);
    if (selected.failed) {
      return selected;
    }
    const origin = { project: this.project(), endpoint: target.endpoint };
    if (controllerModel.current()?.bar?.session?.id === "connect") {
      const connected = outcomeOf(await runControllerControl("connect", origin));
      if (connected.failed) {
        return connected;
      }
    }
    return outcomeOf(await runControllerControl(control, origin));
  }

  private showOutput(name: string, lines: readonly string[]): void {
    let channel = channels.get(name);
    if (channel === undefined) {
      channel = vscode.window.createOutputChannel(name);
      channels.set(name, channel);
      this.context.subscriptions.push(channel);
    }
    channel.clear();
    channel.append(lines.join("\n"));
    channel.show(true);
  }
}

/** Makes a runtime the run target, so that the side panel and this panel mean the same one. */
async function select(id: string, endpoint?: string): Promise<Outcome> {
  if (getSelectedRuntimeId() !== id) {
    // A selection that is refused says why itself.
    if (!(await selectRunTarget(id, endpoint))) {
      return { failed: true };
    }
  }
  await controllerModel.refresh();
  return DONE;
}

async function stopSimulator(): Promise<Outcome> {
  const session = runtimeLifecycleService.getSimulatorSession();
  return session === undefined
    ? DONE
    : lifecycleOutcome(await runtimeLifecycleService.stopSimulatorSession(session.id));
}

/** Ends the debug session with the runtime, then the window's connection to it. */
async function disconnect(endpoint: string): Promise<Outcome> {
  const session = runtimeLifecycleService.getAttachedSession(endpoint);
  if (session !== undefined) {
    const ended = lifecycleOutcome(await runtimeLifecycleService.stopSessionById(session.id));
    if (ended.failed) {
      return ended;
    }
  }
  const answer = await projectRequest<object>("trust-lsp.runTargets", {
    action: "controllerDisconnect",
    endpoint,
    expected: controllerModel.current()?.expected,
  });
  return answer.ok ? DONE : { text: answer.error, failed: true };
}

/** A success needs no words: the canvas shows the new state. */
function lifecycleOutcome(result: RuntimeLifecycleResult): Outcome {
  return result.ok ? DONE : { text: result.failure.message, failed: true };
}

function outcomeOf(outcome: ControlOutcome | undefined): Outcome {
  return outcome === undefined
    ? DONE
    : { text: outcome.message, failed: outcome.failed, told: outcome.told };
}
