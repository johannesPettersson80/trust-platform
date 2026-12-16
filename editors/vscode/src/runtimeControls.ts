import * as vscode from "vscode";

import { controllerModel, type ControllerBar, type ControllerView } from "./controllerBar";
import {
  runtimeLifecycleService,
  type RuntimeLifecycleSnapshot,
} from "./runtimeLifecycle";
import { LatestRefreshCoordinator } from "./networkCanvas/refreshCoordinator";
import {
  SIMULATOR_RUNTIME_ID,
  type SelectedRuntime,
} from "./trustHomeModel";
import { workspaceHasReadableTrustProject } from "./workspaceProject";
import {
  announceSimulationSpeedRead,
  isRunningSimulator,
  latestSimulatorSpeedRead,
  onDidChangeSimulationSpeed,
  readSelectedSimulatorSpeed,
  SPEED_REFRESH_INTERVAL_MS,
  type SimulatorStatusRead,
} from "./simulationSpeed";

/** What the status bar shows: its text, whether a simulator runs under the selected target, and whether its speed is behind. */
export interface StatusBarView {
  readonly text: string;
  readonly simulatorRunning: boolean;
  readonly speedBehind: boolean;
}

// §UX (reset 2026-06-22) — the status bar is PASSIVE. It shows the ACTIVE runtime's honest state and,
// on click, reveals the truST sidebar. It contributes NO Start/Stop command: there is exactly ONE
// run surface (the sidebar's controller bar / canvas runtime node). Never fabricate running/connected.

export function registerRuntimeControls(context: vscode.ExtensionContext): void {
  const item = vscode.window.createStatusBarItem(
    vscode.StatusBarAlignment.Left,
    100
  );
  // Click reveals the truST sidebar, whose Run section shows the speed and Change…. It is never a run control.
  item.command = "trust.home.focus";
  item.tooltip = "Open the truST sidebar";
  context.subscriptions.push(item);

  let speedTimer: NodeJS.Timeout | undefined;

  const refresh = statusRefresher(
    async () => statusText(await runtimeLifecycleService.snapshot(), controllerModel.current()),
    (view) => {
      item.text = view.text;
      item.command = "trust.home.focus";
      item.tooltip = view.simulatorRunning ? "Open the truST sidebar to see or change the simulation speed" : "Open the truST sidebar";
      item.backgroundColor = view.speedBehind
        ? new vscode.ThemeColor("statusBarItem.warningBackground")
        : undefined;
      item.show();
      followSpeed(view.simulatorRunning);
    }
  );

  // While a simulator runs, its achieved speed is read at the existing 1.5 s canvas cadence; the timer stops with the run.
  function followSpeed(running: boolean): void {
    if (running && speedTimer === undefined) {
      speedTimer = setInterval(() => {
        void refresh();
      }, SPEED_REFRESH_INTERVAL_MS);
    } else if (!running && speedTimer !== undefined) {
      clearInterval(speedTimer);
      speedTimer = undefined;
    }
  }
  context.subscriptions.push({
    dispose: () => {
      if (speedTimer !== undefined) clearInterval(speedTimer);
    },
  });
  context.subscriptions.push(
    onDidChangeSimulationSpeed(() => {
      void refresh();
    })
  );

  // The controller model follows the lifecycle, the shared selection and the managed runtimes, and reads the bar.
  context.subscriptions.push(
    controllerModel.onDidChange(() => {
      void refresh();
    })
  );
  context.subscriptions.push(
    vscode.workspace.onDidChangeWorkspaceFolders(() => {
      void refresh();
    })
  );
  for (const pattern of ["**/trust-lsp.toml", "**/runtime.toml"]) {
    const watcher = vscode.workspace.createFileSystemWatcher(pattern);
    context.subscriptions.push(
      watcher,
      watcher.onDidCreate(() => {
        void refresh();
      }),
      watcher.onDidChange(() => {
        void refresh();
      }),
      watcher.onDidDelete(() => {
        void refresh();
      })
    );
  }

  void refresh();
}

/** Reads the status bar's view with `read` and shows it with `show`, one read at a time: a read asked for while another
 * runs waits for it, and a burst of asks comes to one more read. So an older read never shows after a newer one, and the
 * bar ends on the state of the last change. Reads that overlapped could answer out of order and leave the bar on an older
 * state: "not connected" after Connect had attached a session (specification 25 §6.9; W51). */
export function statusRefresher(
  read: () => Promise<StatusBarView>,
  show: (view: StatusBarView) => void
): () => Promise<void> {
  const refreshes = new LatestRefreshCoordinator();
  return () => refreshes.request(async () => show(await read()));
}

/** What the status bar shows for a lifecycle snapshot and the controller bar of the selected target: the target's name
 * and the bar's state, as the sidebar shows them (specification 25 §6.9). */
export async function statusText(
  snapshot: RuntimeLifecycleSnapshot,
  view: ControllerView | undefined
): Promise<StatusBarView> {
  if (!(await workspaceHasReadableTrustProject())) {
    return { text: "$(circle-outline) truST: No project", simulatorRunning: false, speedBehind: false };
  }
  if (!view) {
    return { text: "$(circle-outline) truST", simulatorRunning: false, speedBehind: false };
  }
  const selected = view.targets.selected;
  const speed = isRunningSimulator(selected) ? await readSelectedSimulatorSpeed(snapshot) : undefined;
  // Each read that gets a status announces it. This read is the only source of the speed event: no timer of its own.
  if (speed) announceSimulationSpeedRead({ runtimeId: selected.id, ...speed });
  else if (selected.id === SIMULATOR_RUNTIME_ID && !isRunningSimulator(selected) && latestSimulatorSpeedRead()?.configured !== 1) {
    // A stopped simulator runs at no speed: its labels drop the speed and keep "Simulation" (specification 35, B9.2).
    announceSimulationSpeedRead({ runtimeId: selected.id, simulated: true, configured: 1, speedText: "", speedBehind: false });
  }
  if (speed || !view.bar) {
    return selectedStatusView(selected, speed);
  }
  return { text: barStatusText(selected, view.bar), simulatorRunning: isRunningSimulator(selected), speedBehind: false };
}

/** The bar's state after the target's name; the bar's tone picks the icon. */
export function barStatusText(selected: SelectedRuntime, bar: ControllerBar): string {
  const icon =
    selected.status === "starting"
      ? "$(sync~spin)"
      : bar.tone === "running"
        ? "$(circle-filled)"
        : bar.tone === "paused"
          ? "$(debug-pause)"
          : bar.tone === "faulted"
            ? "$(error)"
            : bar.session?.id === "disconnect"
              ? "$(plug)"
              : "$(circle-outline)";
  return `${icon} truST: ${statusTargetLabel(selected)} ${bar.state.toLowerCase()}`;
}

/** The selected target's status, with the simulator's speed while it runs (specification 35, B9.2: "Simulator ×10"). The words,
 * the behind flag and the paused state are the runtime's: a scan held at a breakpoint is "paused", not behind. */
export function selectedStatusView(
  selected: SelectedRuntime,
  speed?: Pick<SimulatorStatusRead, "speedText" | "speedBehind" | "paused">
): StatusBarView {
  const running = isRunningSimulator(selected);
  if (!running || speed === undefined) {
    return { text: selectedStatusText(selected), simulatorRunning: running, speedBehind: false };
  }
  const text = speed.speedText;
  const [icon, state] = speed.paused ? ["$(debug-pause)", "paused"] : ["$(circle-filled)", "running"];
  return {
    text: `${icon} truST: ${statusTargetLabel(selected)}${text ? ` ${text}` : ""} ${state}`,
    simulatorRunning: true,
    speedBehind: !speed.paused && speed.speedBehind,
  };
}

// The words are the language server's status label (specification 25, section 6.9), so the status bar says what the side
// panel says; the status picks only the icon.
function selectedStatusText(selected: SelectedRuntime): string {
  const icon =
    selected.status === "starting"
      ? "$(sync~spin)"
      : selected.status === "running"
        ? "$(circle-filled)"
        : selected.status === "connected"
          ? "$(plug)"
          : selected.status === "unreachable"
            ? "$(warning)"
            : "$(circle-outline)";
  const words = selected.statusLabel.charAt(0).toLowerCase() + selected.statusLabel.slice(1);
  return `${icon} truST: ${statusTargetLabel(selected)} ${words}`;
}

/** The selected target's name in the status bar: a managed runtime by its name, any other by its label. */
function statusTargetLabel(selected: SelectedRuntime): string {
  return selected.kind === "local" ? selected.id : selected.label;
}
