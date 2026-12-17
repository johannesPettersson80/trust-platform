import * as vscode from "vscode";

// The names that the user gives runtimes in Devices & Connections (the name of `Connect existing runtime`, or of a runtime
// that Discover found), saved for this workspace by control endpoint (specification 25 §5.1). The language server decides
// each saved name and every label of the Target list; this module only keeps what it answered.

const KEY = "trust.home.runtimeLabels";
let store: vscode.Memento | undefined;
const changed = new vscode.EventEmitter<void>();

/** Fires when the saved names change. */
export const onDidChangeRuntimeLabels = changed.event;

export function initRuntimeLabels(context: vscode.ExtensionContext): void {
  store = context.workspaceState;
  context.subscriptions.push(changed);
}

/** The saved names, by control endpoint. */
export function getRuntimeLabels(): Readonly<Record<string, string>> {
  return store?.get<Record<string, string>>(KEY) ?? {};
}

/** Saves the names as the language server answered them. */
export async function storeRuntimeLabels(labels: Readonly<Record<string, string>>): Promise<void> {
  await store?.update(KEY, labels);
  changed.fire();
}
