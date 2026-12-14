import { useCallback, useRef, useState } from "react";

import type { SocketTrafficTarget } from "../fleetModel";

/** A row of a socket block's traffic, as the language server gives it (specification 25 §5.15): a piece of bytes or an
 * event, whose members the server gives as `event`. */
export interface SocketTrafficRow {
  readonly seq: number;
  readonly time: string;
  readonly cycle?: number;
  readonly direction?: string;
  readonly length?: number;
  readonly hex?: string;
  readonly text?: string;
  readonly event?: string;
}

/** The traffic drawer of one socket block (specification 25 §5.13). */
export interface SocketTrafficView {
  /** The node whose inspector opened it; the drawer closes when another node is selected. */
  readonly nodeId: string;
  /** The connection's name, which the drawer's header shows. */
  readonly name: string;
  readonly target: SocketTrafficTarget;
  /** The rows of the last read, until a read answers; none before the first answer. */
  readonly rows?: readonly SocketTrafficRow[];
  /** Whether pieces were displaced before the last read took them. */
  readonly lost: boolean;
  /** The server's error text in place of the list: the runtime's refusal, or why it cannot be reached. */
  readonly error?: string;
  readonly reading: boolean;
  readonly saving: boolean;
}

type Post = (message: Record<string, unknown>) => void;

/**
 * The traffic drawer's state: it opens on a socket block's traffic, reads it at once and on Refresh, and saves its
 * capture through the extension (`trafficRead`, `trafficSave`). An answer to a request that a later request or a close
 * replaced is dropped.
 */
export function useSocketTraffic(post: Post) {
  const [view, setView] = useState<SocketTrafficView>();
  const viewRef = useRef<SocketTrafficView | undefined>(undefined);
  const requestRef = useRef(0);
  const show = useCallback((next: SocketTrafficView | undefined) => {
    viewRef.current = next;
    setView(next);
  }, []);
  const ask = useCallback(
    (type: "trafficRead" | "trafficSave", target: SocketTrafficTarget) => {
      requestRef.current += 1;
      post({ type, request: requestRef.current, link: target.link, endpoint: target.controlEndpoint });
    },
    [post],
  );

  const open = useCallback(
    (nodeId: string, name: string, target: SocketTrafficTarget) => {
      show({ nodeId, name, target, lost: false, reading: true, saving: false });
      ask("trafficRead", target);
    },
    [ask, show],
  );
  const refresh = useCallback(() => {
    const current = viewRef.current;
    if (!current || current.reading || current.saving) return;
    show({ ...current, reading: true });
    ask("trafficRead", current.target);
  }, [ask, show]);
  const save = useCallback(() => {
    const current = viewRef.current;
    if (!current || current.reading || current.saving) return;
    show({ ...current, saving: true });
    ask("trafficSave", current.target);
  }, [ask, show]);
  const close = useCallback(() => {
    requestRef.current += 1;
    show(undefined);
  }, [show]);

  const handleMessage = useCallback(
    (message: unknown): boolean => {
      const answer = message as { type?: unknown; request?: unknown; part?: unknown; error?: unknown } | undefined;
      if (answer?.type !== "trafficRows" && answer?.type !== "trafficSaved") return false;
      const current = viewRef.current;
      if (!current || answer.request !== requestRef.current) return true;
      if (answer.type === "trafficSaved") {
        show({ ...current, saving: false });
        return true;
      }
      const part = answer.part as { rows?: unknown; lost?: unknown } | undefined;
      show({
        ...current,
        reading: false,
        rows: Array.isArray(part?.rows) ? (part.rows as SocketTrafficRow[]) : undefined,
        lost: part?.lost === true,
        error: typeof answer.error === "string" ? answer.error : undefined,
      });
      return true;
    },
    [show],
  );

  return { view, open, refresh, save, close, handleMessage };
}
