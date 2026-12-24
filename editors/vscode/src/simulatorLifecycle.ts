// Ordered transport for the language server's simulatorLifecycle reducer (specification 25 §6.1).
// The state is returned to Rust unchanged. Only the displayed fields are read in the extension.
import { projectRequest } from "./projectRequest";
import type { RuntimeLifecycleResult, RuntimeStartFailure } from "./runtimeLifecycle";

type State = {
  readonly simulatorSessionId?: string;
  readonly attachments?: Readonly<Record<string, string>>;
  readonly starting?: boolean;
  readonly failure?: RuntimeStartFailure;
};

type Event =
  | { kind: "started"; sessionId: string; request: string; endpoint?: string; launchId?: string; existing?: boolean }
  | { kind: "ended"; sessionId: string }
  | { kind: "begin" | "ready" | "stable"; launchId: string }
  | { kind: "observe"; launchId: string; command: string; failure?: RuntimeStartFailure; timedOut: boolean; installing: boolean }
  | { kind: "io" | "failed"; launchId: string; failure?: RuntimeStartFailure }
  | { kind: "stop"; sessionId: string; simulator: boolean; present: boolean }
  | { kind: "stopped"; sessionId: string; present: boolean; failure?: RuntimeStartFailure }
  | { kind: "setFailure"; failure: RuntimeStartFailure }
  | { kind: "clearFailure" };

export type SimulatorDirective =
  /** `watchMs`: the Simulator runs, and the event `stable` follows after that time. */
  | { operation: "done"; result: RuntimeLifecycleResult; watchMs?: number }
  | { operation: "readIo" | "stop"; sessionId: string }
  | { operation: "none" | "launch" | "wait" };

/** Serialize only reducer messages. A start, a stop, its DAP events and the controller's
 * background status requests never have to wait for a VS Code operation in this queue. */
export class SimulatorLifecycle {
  private tail = Promise.resolve();
  private state: State = {};
  private readonly pending: Event[] = [];
  private retry?: NodeJS.Timeout;
  private disposed = false;

  constructor(private readonly changed: () => void, private readonly report: (error: string) => void) {}

  current(): State { return this.state; }
  idle(): Promise<void> { return this.tail; }
  dispose(): void {
    this.disposed = true;
    clearTimeout(this.retry);
  }

  /** Editor notifications have already happened. Retain them in order across an unavailable
   * language server. An arriving command can flush the queue without waiting for a retry timer. */
  notify(event: Event): void {
    void this.enqueue(async () => {
      this.pending.push(event);
      await this.flush(true);
    });
  }

  send(event: Event): Promise<SimulatorDirective> {
    return this.enqueue(async () => {
      await this.flush(false);
      return this.reduce(event);
    });
  }

  private enqueue<T>(work: () => Promise<T>): Promise<T> {
    const sent = this.tail.then(work);
    this.tail = sent.then(() => undefined, () => undefined);
    return sent;
  }

  private async flush(retry: boolean): Promise<void> {
    while (this.pending.length && !this.disposed) {
      try {
        await this.reduce(this.pending[0]);
        this.pending.shift();
      } catch (error) {
        if (!retry) throw error;
        if (!this.retry && !this.disposed) {
          this.report(String(error));
          this.retry = setTimeout(() => {
            this.retry = undefined;
            void this.enqueue(() => this.flush(true));
          }, 1_000);
        }
        return;
      }
    }
  }

  private async reduce(event: Event): Promise<SimulatorDirective> {
    const reply = await projectRequest<SimulatorDirective & { state: State }>(
      "trust-lsp.runTargets", { action: "simulatorLifecycle", state: this.state, event }, { wait: false }
    );
    if (!reply.ok) throw new Error(reply.error);
    const changed = JSON.stringify(this.state) !== JSON.stringify(reply.state);
    this.state = reply.state;
    if (changed && !this.disposed) this.changed();
    return reply;
  }
}
