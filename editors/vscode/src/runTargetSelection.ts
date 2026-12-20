import * as vscode from "vscode";

import { controllerModel } from "./controllerBar";
import { projectRequest } from "./projectRequest";
import { runtimeLifecycleService } from "./runtimeLifecycle";
import { getSelectedRuntimeId, setSelectedRuntimeId } from "./selectedRuntime";
import { toModelSnapshot } from "./trustHomeModel";

/** What selecting a target does, as the language server answers it (`trust-lsp.runTargets`, action `select`). */
interface Selecting {
  /** It is another target than the one the runtime settings are on. */
  readonly changesTarget: boolean;
  readonly endSessionId?: string | null;
  /** The previous runtime's control endpoint to disconnect when selecting another target. */
  readonly disconnectEndpoint?: string | null;
  /** `online` at `endpoint` (empty for the project's own runtime), `simulate`, or `keep`. */
  readonly settings: "online" | "simulate" | "keep";
  readonly endpoint: string;
}

/**
 * Selects run target `id` from the side panel's Target or a Devices & Connections node's `Set as run target`, so that
 * Start, the status bar, Live Values and HMI Live all act on the target the side panel shows (specification 25,
 * section 5.1). `endpoint` is the target's control endpoint when it has one: a remote's, or a managed runtime's; the
 * Simulator and the project's own runtime have none. The language server answers what selecting does: a session with
 * another target ends first, as Disconnect or Stop ends it, and a failure reported for another target is forgotten;
 * the runtime settings then name the selected endpoint in online mode, follow the project's own runtime online, or
 * leave online mode for a target without an endpoint. Selecting opens no session: only Start or Connect does. A
 * session that does not end keeps the previous target selected.
 */
export async function selectRunTarget(id: string, endpoint?: string): Promise<boolean> {
  const storedId = getSelectedRuntimeId();
  const current = controllerModel.current();
  const view = current?.selectionId === storedId ? current : undefined;
  const snapshot = await runtimeLifecycleService.snapshot();
  const answer = await projectRequest<Selecting>("trust-lsp.runTargets", {
    action: "select",
    previousId: view?.targets.selected.id ?? storedId,
    previousEndpoint: view?.target.endpoint,
    sessionId: snapshot.sessionId,
    snapshot: toModelSnapshot(snapshot),
    id,
    endpoint,
  });
  if (!answer.ok) {
    void vscode.window.showWarningMessage(`The target stays as it was: ${answer.error}`);
    return false;
  }
  if (storedId !== getSelectedRuntimeId()) return false;
  if (answer.changesTarget) {
    if (answer.endSessionId) {
      const ended = await runtimeLifecycleService.stopSessionById(answer.endSessionId);
      if (storedId !== getSelectedRuntimeId()) return false;
      if (!ended.ok) {
        void vscode.window.showWarningMessage(`The target stays as it was: ${ended.failure.message}`);
        return false;
      }
    }
    if (answer.disconnectEndpoint) {
      const disconnected = await projectRequest<object>("trust-lsp.runTargets", {
        action: "controllerDisconnect",
        endpoint: answer.disconnectEndpoint,
      });
      if (storedId !== getSelectedRuntimeId()) return false;
      if (!disconnected.ok) {
        void vscode.window.showWarningMessage(`The target stays as it was: ${disconnected.error}`);
        return false;
      }
    }
    runtimeLifecycleService.clearFailure();
  }
  if (answer.settings === "online") {
    await runtimeLifecycleService.useOnlineEndpoint(answer.endpoint);
  } else if (answer.settings === "simulate") {
    await runtimeLifecycleService.setRuntimeMode("simulate");
  }
  await setSelectedRuntimeId(id);
  return true;
}
