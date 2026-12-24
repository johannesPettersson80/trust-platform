// What VS Code does to a runtime of this computer at this moment (specification 25 §5.5): no answer
// of the runtime tells a restart from a stop, so Devices & Connections passes this on to Rust.

import * as vscode from "vscode";

export type TransitionStep = "starting" | "stopping" | "restarting";

/** By the name of the managed runtime; the Simulator has none. */
const steps = new Map<string | undefined, TransitionStep>();
const emitter = new vscode.EventEmitter<void>();
export const onDidChangeTransitions = emitter.event;

/** Does `work`, and says until it is done that the runtime takes `step`. The stop and the start that
 * belong to a restart are part of the restart. */
export async function during<T>(
  managed: string | undefined,
  step: TransitionStep,
  work: () => Promise<T>,
): Promise<T> {
  if (steps.has(managed)) {
    return work();
  }
  steps.set(managed, step);
  emitter.fire();
  try {
    return await work();
  } finally {
    steps.delete(managed);
    emitter.fire();
  }
}

export function transitions(): { managed?: string; step: TransitionStep }[] {
  return [...steps].map(([managed, step]) => (managed === undefined ? { step } : { managed, step }));
}
