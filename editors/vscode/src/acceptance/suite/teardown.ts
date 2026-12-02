// The end of an acceptance session, before VS Code exits (specification 22, "Acceptance journeys on the packaged
// extension"): the journey's editors and webviews close while the workbench still runs, and each DevTools session the
// journey opened detaches and closes, so that VS Code shuts down with no webview left to tear down and no DevTools client
// attached (checklist W50: VS Code ended with a Chromium CHECK, SIGTRAP, after the hmi-equipment journey had passed).
import * as vscode from "vscode";

/** The part of a DevTools connection that the teardown uses. */
export type Closable = {
  send(method: string, params?: Record<string, unknown>, sessionId?: string): Promise<unknown>;
  close(): void;
};

/** A DevTools connection to the workbench and the session of its workbench page. */
export type OpenWorkbench = { connection: Closable; pageSession: string };

/** How long the workbench gets to dispose the closed webviews before their DevTools sessions go. */
const SETTLE_MS = 1_000;

const open: OpenWorkbench[] = [];

/** Notes a workbench connection that the session opened, for the teardown to close. */
export function remember(workbench: OpenWorkbench): void {
  open.push(workbench);
}

/** Closes every editor, gives the workbench a moment to dispose their webviews, then detaches each workbench page that a
 * session opened and closes its connection, once. A step that fails is passed over: the teardown never fails a journey,
 * whose own steps decide its result. */
export async function closeWorkbench(settleMs = SETTLE_MS): Promise<void> {
  await Promise.resolve(vscode.commands.executeCommand("workbench.action.closeAllEditors")).catch(() => undefined);
  await new Promise((resolve) => setTimeout(resolve, settleMs));
  for (const workbench of open.splice(0)) {
    await workbench.connection.send("Target.detachFromTarget", { sessionId: workbench.pageSession }).catch(() => undefined);
    try {
      workbench.connection.close();
    } catch {
      // A connection that the shutdown already closed has nothing left to close.
    }
  }
}
