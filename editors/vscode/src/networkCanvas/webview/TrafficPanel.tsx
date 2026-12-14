import React from "react";

import { iconBtn, PANEL_STYLE } from "./inspectorChrome";
import { t, tint } from "./theme";
import type { SocketTrafficRow, SocketTrafficView } from "./useSocketTraffic";

/** The drawer's width: a row's time, direction and length on one line, and sixteen bytes of hexadecimal on the next. */
export const TRAFFIC_DRAWER_WIDTH = 440;

/**
 * A socket block's traffic (specification 25 §5.13): a row for each piece, oldest first, with its time in UTC, `in` or
 * `out`, its length and its bytes in hexadecimal and as text; an event's row shows its time and its members. `Refresh`
 * reads the kept traffic again, and `Save capture…` saves the block's capture. The rows and the errors are the
 * language server's (`trust-lsp.devicesTraffic`).
 */
export function TrafficPanel({
  view,
  onRefresh,
  onSave,
  onClose,
}: {
  view: SocketTrafficView;
  onRefresh: () => void;
  onSave: () => void;
  onClose: () => void;
}) {
  const busy = view.reading || view.saving;
  return (
    <aside className="trust-inspector" style={{ ...PANEL_STYLE, width: TRAFFIC_DRAWER_WIDTH }} aria-label="Traffic">
      <header className="trust-inspector__header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <span className="trust-inspector__eyebrow" style={{ display: "block", marginBottom: 2 }}>
            Devices & Connections / Traffic
          </span>
          <strong className="trust-inspector__title" style={ELLIPSIS}>{view.name}</strong>
          <span style={{ ...ELLIPSIS, fontSize: 11, color: t.textMuted, fontFamily: MONO }}>{view.target.link}</span>
        </div>
        <button onClick={onClose} aria-label="Close" style={iconBtn}>✕</button>
      </header>
      <div className="trust-section" style={{ display: "flex", gap: 8 }}>
        <button className="trust-button" disabled={busy} onClick={onRefresh}>
          {view.reading ? "Reading…" : "Refresh"}
        </button>
        <button className="trust-button" disabled={busy} onClick={onSave}>
          {view.saving ? "Saving capture…" : "Save capture…"}
        </button>
      </div>
      {view.error !== undefined ? (
        <div role="alert" style={WARNING_BAR}>{view.error}</div>
      ) : (
        view.lost && <div style={WARNING_BAR}>Pieces were displaced before they were read: the list has a gap.</div>
      )}
      <div role="list" aria-label="Pieces" style={{ flex: 1, overflow: "auto", padding: "4px 0 12px" }}>
        {view.error !== undefined ? null : view.rows === undefined ? (
          <p className="trust-empty" style={EMPTY}>Reading the traffic…</p>
        ) : view.rows.length === 0 ? (
          <p className="trust-empty" style={EMPTY}>The block has no traffic yet.</p>
        ) : (
          view.rows.map((row) => <TrafficRow key={row.seq} row={row} />)
        )}
      </div>
    </aside>
  );
}

function TrafficRow({ row }: { row: SocketTrafficRow }) {
  if (row.event !== undefined) {
    return (
      <div role="listitem" style={ROW}>
        <div style={ROW_HEAD}>
          <span>{row.time}</span>
          <span style={{ ...TAG, color: t.warn, background: tint(t.warn, 0.14) }}>event</span>
        </div>
        <div style={{ ...BYTES, color: t.textMuted }}>{row.event}</div>
      </div>
    );
  }
  const incoming = row.direction === "in";
  const tone = incoming ? t.ok : t.accent;
  return (
    <div role="listitem" style={ROW}>
      <div style={ROW_HEAD}>
        <span>{row.time}</span>
        <span style={{ ...TAG, color: tone, background: tint(tone, 0.14) }}>{row.direction}</span>
        <span style={{ marginLeft: "auto" }}>{row.length} B</span>
      </div>
      <div style={BYTES}>{row.hex}</div>
      <div style={{ ...BYTES, color: t.textMuted }}>|{row.text}|</div>
    </div>
  );
}

const MONO = "var(--vscode-editor-font-family, ui-monospace, monospace)";
const ELLIPSIS: React.CSSProperties = {
  display: "block",
  whiteSpace: "nowrap",
  overflow: "hidden",
  textOverflow: "ellipsis",
};
const WARNING_BAR: React.CSSProperties = {
  padding: "9px 14px",
  fontSize: 11.5,
  lineHeight: 1.45,
  color: t.warn,
  background: tint(t.warn, 0.12),
  borderBottom: `1px solid ${tint(t.warn, 0.4)}`,
  overflowWrap: "anywhere",
};
const EMPTY: React.CSSProperties = { padding: "8px 14px", textAlign: "left" };
const ROW: React.CSSProperties = {
  padding: "6px 14px",
  borderBottom: `1px solid ${t.borderSubtle}`,
  fontFamily: MONO,
  fontSize: 11,
  lineHeight: 1.5,
};
const ROW_HEAD: React.CSSProperties = { display: "flex", alignItems: "center", gap: 8, color: t.textMuted };
const TAG: React.CSSProperties = { borderRadius: 4, padding: "0 6px", fontSize: 10.5, fontWeight: 600 };
const BYTES: React.CSSProperties = { color: t.text, whiteSpace: "pre-wrap", overflowWrap: "anywhere" };
