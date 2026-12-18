// Live Values over the window's connection (specification 25 §4.1). Without a debug session, the panel asks the language
// server for the I/O state of the runtime that the window is connected to, and sends Write, Force and Release through
// it (`trust-lsp.runTargets`, actions `liveIo` and `liveIoAct`). The language server decides which runtime that is,
// what each operation sends and how the values are shown; this module asks, forwards and keeps the reading's pace.

import { projectRequest } from "../projectRequest";
import type { NetworkCanvasRuntimeFailure } from "../networkCanvas/runtimeFailures";

/** How often the panel asks while it is visible (§4.1): one request at a time, the next this long after an answer. */
export const CONNECTION_READ_INTERVAL_MS = 250;

/** The target as the runtime status names it, which the language server reads the window's connection to. */
export interface ConnectionTarget {
  readonly runtimeMode: string;
  readonly endpoint: string;
  readonly projectEndpoint?: string;
  /** The language server's word that the window is connected to this target without a session. */
  readonly windowConnection?: boolean;
}

/** The language server's answer to `liveIo`. */
export type ConnectionRead =
  | { readonly connected: false }
  | { readonly connected: true; readonly state: unknown }
  | { readonly connected: true; readonly failure: NetworkCanvasRuntimeFailure };

/** Whether two statuses name the same target, as the language server is asked about it. */
export function sameTarget(first: ConnectionTarget, second: ConnectionTarget): boolean {
  return (
    first.runtimeMode === second.runtimeMode &&
    first.endpoint === second.endpoint &&
    (first.projectEndpoint ?? "") === (second.projectEndpoint ?? "")
  );
}

function target(status: ConnectionTarget): object {
  return {
    runtimeMode: status.runtimeMode,
    endpoint: status.endpoint,
    projectEndpoint: status.projectEndpoint ?? "",
  };
}

/** The I/O state of the runtime that the window is connected to, as the language server reads it. */
export async function readOverConnection(status: ConnectionTarget): Promise<ConnectionRead> {
  const answer = await projectRequest<ConnectionRead>("trust-lsp.runTargets", { action: "liveIo", ...target(status) });
  return answer.ok ? answer : { connected: true, failure: { kind: "request_failed", message: answer.error } };
}

/** Sends `act` on the row at `address` to the runtime that the window is connected to; throws the refusal. */
export async function actOverConnection(
  status: ConnectionTarget,
  act: "write" | "force" | "release",
  address: string,
  value?: string
): Promise<void> {
  const answer = await projectRequest<object>("trust-lsp.runTargets", {
    action: "liveIoAct",
    ...target(status),
    act,
    address,
    ...(value === undefined ? {} : { value }),
  });
  if (!answer.ok) {
    throw new Error(answer.error);
  }
}

/**
 * Reads the window's connection while its view is visible and the runtime status says the window is connected: the
 * Live Values panel's I/O state (`R` the panel's read), and a source's running values (specification 14 §7.1.3).
 */
export class ConnectionReader<R = ConnectionRead> {
  private timer: NodeJS.Timeout | undefined;
  private following: ConnectionTarget | undefined;
  /** Counts the stops and the changes of target, so that a request that ran across one neither shows its answer nor
   * reads again. */
  private generation = 0;

  constructor(
    private readonly read: (status: ConnectionTarget) => Promise<R>,
    private readonly onRead: (read: R) => void,
    private readonly interval = CONNECTION_READ_INTERVAL_MS
  ) {}

  /** The target it reads, while it reads one. */
  target(): ConnectionTarget | undefined {
    return this.following;
  }

  /** Follows `status`: reads while it says the window is connected and the panel is `visible`; else rests. */
  follow(status: ConnectionTarget | undefined, visible: boolean): void {
    this.observe(visible && status?.windowConnection === true ? status : undefined);
  }

  /** Pace the reader of a visible target. Running values also follow launches and managed runtimes,
   * for which the language server selects a different link from the panel's window connection. */
  observe(status: ConnectionTarget | undefined): void {
    if (!status) {
      this.stop();
      return;
    }
    // Another runtime: the answer in flight is the old one's, so it is dropped as a stop drops it, and the reading
    // starts again on the new one.
    if (this.following && !sameTarget(this.following, status)) {
      this.stop();
    }
    this.following = status;
    if (!this.timer) {
      this.schedule(0);
    }
  }

  stop(): void {
    if (this.timer) {
      clearTimeout(this.timer);
    }
    this.timer = undefined;
    this.following = undefined;
    this.generation += 1;
  }

  private schedule(delay: number): void {
    const generation = this.generation;
    this.timer = setTimeout(() => void this.tick(generation), delay);
  }

  private async tick(generation: number): Promise<void> {
    const status = this.following;
    if (!status || generation !== this.generation) {
      return;
    }
    const read = await this.read(status);
    if (generation !== this.generation) {
      return;
    }
    this.onRead(read);
    if (generation === this.generation) {
      this.schedule(this.interval);
    }
  }
}
