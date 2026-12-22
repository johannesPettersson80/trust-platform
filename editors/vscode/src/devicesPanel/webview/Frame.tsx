// What stands around the canvas (specification 25 §5.4 and §5.11): the panel at the right with
// its edge, the results of actions whose pane is closed, and the strip under the canvas.

import React from "react";
import { LoaderCircle } from "lucide-react";

import type { Notice } from "./formTypes";
import { NoticeBox } from "./ItemPanel";
import { Dot } from "./look";
import type { Action, DevicesView } from "./types";

/** The width of the panel at the right, in pixels. */
export const WIDTH = { least: 320, normal: 380, most: 720 };
const STEP = 24;
/** How long a good result without a pane stays. */
const SHOWN_MS = 8_000;

/** The panel at the right; its left edge changes its width. */
export function SidePanel({
  width,
  onWidth,
  children,
}: {
  width: number;
  onWidth: (width: number) => void;
  children: React.ReactNode;
}) {
  const [dragged, setDragged] = React.useState<number | undefined>(undefined);
  const clamp = (value: number) => Math.round(Math.min(WIDTH.most, Math.max(WIDTH.least, value)));
  const now = dragged ?? width;
  return (
    <aside className="side" style={{ width: now }}>
      <div
        className="grip"
        role="separator"
        aria-orientation="vertical"
        aria-label="Width of the panel"
        aria-valuenow={now}
        aria-valuemin={WIDTH.least}
        aria-valuemax={WIDTH.most}
        tabIndex={0}
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture(event.pointerId);
          setDragged(now);
        }}
        onPointerMove={(event) => {
          if (dragged !== undefined) {
            setDragged(clamp(window.innerWidth - event.clientX));
          }
        }}
        onPointerUp={() => {
          if (dragged !== undefined) {
            onWidth(dragged);
          }
          setDragged(undefined);
        }}
        onKeyDown={(event) => {
          const step = event.key === "ArrowLeft" ? STEP : event.key === "ArrowRight" ? -STEP : 0;
          if (step !== 0) {
            event.preventDefault();
            onWidth(clamp(width + step));
          }
        }}
      />
      {children}
    </aside>
  );
}

/** Whether a result goes by itself. Only a failure waits for the user. */
function passes(notice: Notice): boolean {
  return notice.tone === "ok" || notice.tone === "neutral";
}

/** The results of actions whose pane is closed: every failure, and the newest of the others. */
export function Toasts({
  notices,
  onAction,
  onDismiss,
}: {
  notices: Notice[];
  onAction: (action: Action) => void;
  onDismiss: (notice: Notice) => void;
}) {
  const newest = notices.filter(passes).at(-1);
  React.useEffect(() => {
    // One that was only hidden would come back when the newest has gone.
    for (const notice of notices) {
      if (passes(notice) && notice !== newest) {
        onDismiss(notice);
      }
    }
  }, [newest, notices, onDismiss]);
  const shown = notices.filter((notice) => !passes(notice) || notice === newest);
  return shown.length === 0 ? null : (
    <div className="toasts">
      {shown.map((notice) => (
        <Toast key={notice.pane} notice={notice} onAction={onAction} onDismiss={onDismiss} />
      ))}
    </div>
  );
}

/** One result. One that passes goes after a while, unless the user reads it. */
function Toast({
  notice,
  onAction,
  onDismiss,
}: {
  notice: Notice;
  onAction: (action: Action) => void;
  onDismiss: (notice: Notice) => void;
}) {
  const [held, setHeld] = React.useState(false);
  const goes = passes(notice) && !held;
  React.useEffect(() => {
    if (!goes) {
      return undefined;
    }
    const timer = window.setTimeout(() => onDismiss(notice), SHOWN_MS);
    return () => window.clearTimeout(timer);
  }, [goes, notice, onDismiss]);
  return (
    <div
      onPointerEnter={() => setHeld(true)}
      onPointerLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <NoticeBox notice={notice} onAction={onAction} onDismiss={() => onDismiss(notice)} />
    </div>
  );
}

/** The strip under the canvas: how the plant is, at a glance. */
export function Strip({
  view,
  trouble,
  onAction,
}: {
  view: DevicesView;
  trouble?: string;
  onAction: (action: Action) => void;
}) {
  const { summary } = view;
  return (
    <footer className="strip">
      <span>
        <Dot tone={summary.running > 0 ? "ok" : "neutral"} live={summary.running > 0} />
        {summary.text}
      </span>
      {(
        [
          [summary.faults, summary.faults_text, "error"],
          [summary.warnings, summary.warnings_text, "warning"],
        ] as const
      ).map(([number, text, tone]) =>
        number === 0 ? (
          <span key={tone}>{text}</span>
        ) : (
          <button
            key={tone}
            type="button"
            data-tone={tone}
            onClick={() => onAction(summary.open_issues)}
          >
            {text}
          </button>
        ),
      )}
      {trouble !== undefined && (
        <span className="end" data-tone="warning" title={trouble}>
          <Dot tone="warning" />
          {trouble}
        </span>
      )}
    </footer>
  );
}

/** Keeps a mistake in drawing from leaving an empty window: it says what happened and tries again. */
export class Guard extends React.Component<{ children: React.ReactNode }, { trouble?: string }> {
  override state: { trouble?: string } = {};

  static getDerivedStateFromError(error: unknown): { trouble: string } {
    return { trouble: error instanceof Error ? error.message : String(error) };
  }

  override render() {
    const { trouble } = this.state;
    return trouble === undefined ? (
      this.props.children
    ) : (
      <main className="dc">
        <Waiting trouble={trouble} onAgain={() => this.setState({ trouble: undefined })} />
      </main>
    );
  }
}

/** What stands in place of the plant until it is known, or why it cannot be shown. */
export function Waiting({ trouble, onAgain }: { trouble?: string; onAgain?: () => void }) {
  return (
    <div className="waiting" role="status">
      {trouble === undefined ? (
        <LoaderCircle className="spin" size={22} aria-label="Loading" />
      ) : (
        <>
          <strong>Devices &amp; Connections cannot be shown</strong>
          <p>{trouble}</p>
          {onAgain !== undefined && (
            <button type="button" className="button" onClick={onAgain}>
              Try again
            </button>
          )}
        </>
      )}
    </div>
  );
}
