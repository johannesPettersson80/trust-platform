// What stands around the canvas (specification 25 §5.10 and §5.11): the panel at the right with
// its edge, and the bar at the bottom with the state of the plant and the results of actions whose
// pane is closed.

import React from "react";
import { Check, LoaderCircle, X } from "lucide-react";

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

/** A good result, in a word or two; it goes after a while, unless the user reads it. */
function Said({
  notice,
  onAction,
  onDismiss,
}: {
  notice: Notice;
  onAction: (action: Action) => void;
  onDismiss: (notice: Notice) => void;
}) {
  const [held, setHeld] = React.useState(false);
  React.useEffect(() => {
    if (held) {
      return undefined;
    }
    const timer = window.setTimeout(() => onDismiss(notice), SHOWN_MS);
    return () => window.clearTimeout(timer);
  }, [held, notice, onDismiss]);
  return (
    <div
      className="said"
      role="status"
      title={notice.detail ?? notice.text}
      onPointerEnter={() => setHeld(true)}
      onPointerLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <Check size={14} aria-hidden="true" />
      <span>{notice.text}</span>
      {notice.actions.map((action) => (
        <button
          key={action.id}
          type="button"
          className="link"
          disabled={!action.enabled}
          title={action.reason}
          onClick={() => onAction(action)}
        >
          {action.label}
        </button>
      ))}
      <button
        type="button"
        className="quiet-icon"
        aria-label="Close this message"
        onClick={() => onDismiss(notice)}
      >
        <X size={13} aria-hidden="true" />
      </button>
    </div>
  );
}

/** The bar at the bottom: how the plant is, at a glance, and what has just happened. A failure stands above
 *  it until the user closes it, and takes its room from the canvas instead of covering it. */
export function BottomBar({
  view,
  notices,
  trouble,
  onAction,
  onDismiss,
}: {
  view: DevicesView;
  /** The results of actions whose pane is closed. */
  notices: Notice[];
  trouble?: string;
  onAction: (action: Action) => void;
  onDismiss: (notice: Notice) => void;
}) {
  const { summary } = view;
  const { problems } = summary;
  const newest = notices.filter(passes).at(-1);
  React.useEffect(() => {
    // One that was only hidden would come back when the newest has gone.
    for (const notice of notices) {
      if (passes(notice) && notice !== newest) {
        onDismiss(notice);
      }
    }
  }, [newest, notices, onDismiss]);
  const failures = notices.filter((notice) => !passes(notice));
  return (
    <footer className="bottom">
      {failures.length > 0 && (
        <div className="failures">
          {failures.map((notice) => (
            <NoticeBox
              key={notice.pane}
              notice={notice}
              onAction={onAction}
              onDismiss={() => onDismiss(notice)}
            />
          ))}
        </div>
      )}
      <div className="strip">
        <span className="strip-state">
          <Dot tone={summary.running > 0 ? "ok" : "neutral"} live={summary.running > 0} />
          {summary.text}
        </span>
        {summary.faults + summary.warnings === 0 ? (
          <span>{problems.word}</span>
        ) : (
          <button
            type="button"
            className="problems"
            data-tone={problems.tone}
            onClick={() => onAction(summary.open_issues)}
          >
            <Dot tone={problems.tone} />
            {problems.word}
          </button>
        )}
        {newest !== undefined && (
          <Said key={newest.text} notice={newest} onAction={onAction} onDismiss={onDismiss} />
        )}
        {trouble !== undefined && (
          <span className="end" data-tone="warning" title={trouble}>
            <Dot tone="warning" />
            {trouble}
          </span>
        )}
      </div>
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
