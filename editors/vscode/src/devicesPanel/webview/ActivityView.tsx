// What a socket block sent and received (specification 25 §5.13; specification 49 §8): the pieces that
// its runtime keeps, newest at the end, and the capture of them as a file. The runtime keeps them for
// as long as it runs; the panel reads on from the last one it has.

import React from "react";
import { ArrowDownLeft, ArrowUpRight, Save } from "lucide-react";

import type { Bridge } from "./bridge";

/** One piece of traffic, or something that happened to the connection. */
interface Piece {
  seq: number;
  time: string;
  direction?: "in" | "out";
  peer?: string;
  length?: number;
  hex?: string;
  text?: string;
  event?: string;
}

interface Pieces {
  rows: Piece[];
  /** Where the next question goes on. */
  next: number;
  /** Whether pieces were displaced before they were read. */
  lost: boolean;
  /** The name that a file of them gets. */
  capture_name: string;
  error?: { message: string };
}

const EVERY_MS = 1_000;
/** How many pieces the panel keeps in view. */
const MOST = 2_000;

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The time of day of a piece, to the millisecond. */
function clock(time: string): string {
  return time.slice(11, 23);
}

function PieceRow({ piece }: { piece: Piece }) {
  if (piece.event !== undefined) {
    return (
      <li className="piece" data-kind="event">
        <time>{clock(piece.time)}</time>
        <span className="piece-text">{piece.event}</span>
      </li>
    );
  }
  const received = piece.direction === "in";
  const Icon = received ? ArrowDownLeft : ArrowUpRight;
  return (
    <li className="piece" data-kind={received ? "in" : "out"}>
      <time>{clock(piece.time)}</time>
      <span className="piece-head">
        <Icon size={14} aria-hidden="true" />
        {received ? "Received" : "Sent"}
        <span className="piece-size">
          {piece.length} {piece.length === 1 ? "byte" : "bytes"}
          {piece.peer !== undefined && ` ${received ? "from" : "to"} ${piece.peer}`}
        </span>
      </span>
      <code className="piece-text">{piece.text}</code>
      <code className="piece-hex">{piece.hex}</code>
    </li>
  );
}

export function ActivityView({ bridge, item }: { bridge: Bridge; item: string }) {
  const [pieces, setPieces] = React.useState<Piece[] | undefined>(undefined);
  const [gap, setGap] = React.useState(false);
  const [trouble, setTrouble] = React.useState<string | undefined>(undefined);
  const [name, setName] = React.useState<string | undefined>(undefined);
  const [saved, setSaved] = React.useState<string | undefined>(undefined);
  const list = React.useRef<HTMLOListElement>(null);
  /** Whether the newest piece is in view, so that the next one is shown too. */
  const atEnd = React.useRef(true);
  React.useEffect(() => {
    let timer = 0;
    let left = false;
    let next: number | undefined;
    const read = async () => {
      try {
        const reply = await bridge.call<Pieces>("traffic", { item, after: next });
        if (left) {
          return;
        }
        setTrouble(reply.error?.message);
        if (reply.error === undefined) {
          const { rows } = reply;
          next = reply.next;
          setName(reply.capture_name);
          setGap((before) => before || reply.lost);
          setPieces((before) =>
            before !== undefined && rows.length === 0 ? before : [...(before ?? []), ...rows].slice(-MOST),
          );
        }
      } catch (error) {
        if (left) {
          return;
        }
        setTrouble(reasonOf(error));
      }
      timer = window.setTimeout(() => void read(), EVERY_MS);
    };
    void read();
    return () => {
      left = true;
      window.clearTimeout(timer);
    };
  }, [bridge, item]);
  React.useEffect(() => {
    if (atEnd.current) {
      list.current?.scrollTo({ top: list.current.scrollHeight });
    }
  }, [pieces]);
  const capture = async () => {
    try {
      const reply = await bridge.call<{ saved?: string; error?: { message: string } }>("traffic", {
        item,
        save: name,
      });
      setTrouble(reply.error?.message);
      setSaved(reply.saved);
    } catch (error) {
      setTrouble(reasonOf(error));
    }
  };
  return (
    <section className="activity">
      <div className="row">
        <button
          type="button"
          className="button small"
          disabled={(pieces ?? []).length === 0}
          onClick={() => void capture()}
        >
          <Save size={14} aria-hidden="true" />
          Save capture…
        </button>
        <span className="hint">Opens in Wireshark.</span>
      </div>
      {trouble !== undefined && (
        <p className="field-error" role="alert">
          {trouble}
        </p>
      )}
      {saved !== undefined && (
        <p className="hint" role="status">
          Saved in {saved}
        </p>
      )}
      {gap && <p className="hint">Older pieces are gone: the runtime keeps only the newest.</p>}
      {pieces === undefined ? (
        trouble === undefined && (
          <p className="working" role="status">
            Reading the traffic…
          </p>
        )
      ) : pieces.length === 0 ? (
        <p className="empty">Nothing was sent or received yet.</p>
      ) : (
        <ol
          ref={list}
          className="pieces"
          tabIndex={0}
          aria-label="Traffic, newest at the end"
          onScroll={({ currentTarget: { scrollHeight, scrollTop, clientHeight } }) => {
            atEnd.current = scrollHeight - scrollTop - clientHeight < 24;
          }}
        >
          {pieces.map((piece) => (
            <PieceRow key={piece.seq} piece={piece} />
          ))}
        </ol>
      )}
    </section>
  );
}
