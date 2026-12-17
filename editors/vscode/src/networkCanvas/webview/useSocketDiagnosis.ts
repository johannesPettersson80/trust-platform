import { useCallback, useRef, useState } from "react";

import type { SocketTrafficTarget } from "../fleetModel";

/** A step of a socket block's diagnosis, as the language server words it (specification 25 §5.13): its name, `ok` or
 * `failed`, its time and its result, as `trust-runtime ctl diagnose` prints them, and whether it is what a working link
 * gives. */
export interface SocketDiagnosisStep {
  readonly step: string;
  readonly outcome: string;
  readonly time: string;
  readonly result: string;
  readonly ok: boolean;
}

/** The diagnosis drawer of one socket block (specification 25 §5.13). */
export interface SocketDiagnosisView {
  /** The node whose inspector opened it; the drawer closes when another node is selected. */
  readonly nodeId: string;
  /** The connection's name, which the drawer's header shows. */
  readonly name: string;
  readonly target: SocketTrafficTarget;
  /** The steps of the last answer, until a test answers; none before the first answer. */
  readonly steps?: readonly SocketDiagnosisStep[];
  /** The sentence that names the cause. */
  readonly cause?: string;
  /** Whether no step failed. */
  readonly ok?: boolean;
  /** The server's error text in place of the steps: the runtime's refusal, or why it cannot be reached. */
  readonly error?: string;
  /** Whether a test runs. */
  readonly testing: boolean;
}

type Post = (message: Record<string, unknown>) => void;

/**
 * The diagnosis drawer's state: it opens on a socket block's link, tests it at once and on `Diagnose again`, through
 * the extension (`diagnoseSocket`). An answer to a request that a later request or a close replaced is dropped.
 */
export function useSocketDiagnosis(post: Post) {
  const [view, setView] = useState<SocketDiagnosisView>();
  const viewRef = useRef<SocketDiagnosisView | undefined>(undefined);
  const requestRef = useRef(0);
  const show = useCallback((next: SocketDiagnosisView | undefined) => {
    viewRef.current = next;
    setView(next);
  }, []);
  const ask = useCallback(
    (target: SocketTrafficTarget) => {
      requestRef.current += 1;
      post({ type: "diagnoseSocket", request: requestRef.current, link: target.link, endpoint: target.controlEndpoint });
    },
    [post],
  );

  const open = useCallback(
    (nodeId: string, name: string, target: SocketTrafficTarget) => {
      show({ nodeId, name, target, testing: true });
      ask(target);
    },
    [ask, show],
  );
  const again = useCallback(() => {
    const current = viewRef.current;
    if (!current || current.testing) return;
    show({ ...current, testing: true });
    ask(current.target);
  }, [ask, show]);
  const close = useCallback(() => {
    requestRef.current += 1;
    show(undefined);
  }, [show]);

  const handleMessage = useCallback(
    (message: unknown): boolean => {
      const answer = message as { type?: unknown; request?: unknown; result?: unknown } | undefined;
      if (answer?.type !== "diagnosis") return false;
      const current = viewRef.current;
      if (!current || answer.request !== requestRef.current) return true;
      const result = (answer.result ?? {}) as { steps?: unknown; cause?: unknown; ok?: unknown; error?: unknown };
      show({
        nodeId: current.nodeId,
        name: current.name,
        target: current.target,
        testing: false,
        steps: Array.isArray(result.steps) ? (result.steps as SocketDiagnosisStep[]) : undefined,
        cause: typeof result.cause === "string" ? result.cause : undefined,
        ok: typeof result.ok === "boolean" ? result.ok : undefined,
        error: typeof result.error === "string" ? result.error : undefined,
      });
      return true;
    },
    [show],
  );

  return { view, open, again, close, handleMessage };
}
