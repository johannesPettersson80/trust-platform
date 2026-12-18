import React from "react";

import { iconBtn, PANEL_STYLE } from "./inspectorChrome";
import { t, tint } from "./theme";
import type { SocketDiagnosisStep, SocketDiagnosisView } from "./useSocketDiagnosis";

/** The drawer's width: a step's name, outcome and time on one line, and its result below them. */
export const DIAGNOSIS_DRAWER_WIDTH = 440;

/**
 * A socket block's diagnosis (specification 25 §5.13): a row for each step, with its name, `ok` or `failed`, its time
 * and its result, then the sentence that names the cause. `Diagnose again` tests the link once more. The steps, their
 * words and the errors are the language server's (`trust-lsp.devicesCanvasAct` `diagnose`).
 */
export function DiagnosisPanel({
  view,
  onAgain,
  onClose,
}: {
  view: SocketDiagnosisView;
  onAgain: () => void;
  onClose: () => void;
}) {
  const causeTone = view.ok ? t.ok : t.danger;
  return (
    <aside className="trust-inspector" style={{ ...PANEL_STYLE, width: DIAGNOSIS_DRAWER_WIDTH }} aria-label="Diagnosis">
      <header className="trust-inspector__header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <span className="trust-inspector__eyebrow" style={{ display: "block", marginBottom: 2 }}>
            Devices & Connections / Diagnose
          </span>
          <strong className="trust-inspector__title" style={ELLIPSIS}>{view.name}</strong>
          <span style={{ ...ELLIPSIS, fontSize: 11, color: t.textMuted, fontFamily: MONO }}>{view.target.link}</span>
        </div>
        <button onClick={onClose} aria-label="Close" style={iconBtn}>✕</button>
      </header>
      <div className="trust-section" style={{ display: "flex", gap: 8 }}>
        <button className="trust-button" disabled={view.testing} onClick={onAgain}>
          {view.testing ? "Diagnosing…" : "Diagnose again"}
        </button>
      </div>
      {view.error !== undefined && <div role="alert" style={WARNING_BAR}>{view.error}</div>}
      <div style={{ flex: 1, overflow: "auto", padding: "4px 0 12px" }}>
        <div role="list" aria-label="Steps">
          {view.error !== undefined ? null : view.steps === undefined ? (
            <p className="trust-empty" style={EMPTY}>Testing the link…</p>
          ) : (
            view.steps.map((step, index) => <StepRow key={`${index}:${step.step}`} step={step} />)
          )}
        </div>
        {view.error === undefined && view.cause !== undefined && (
          <p
            role="status"
            style={{ ...CAUSE, color: causeTone, background: tint(causeTone, 0.1), borderColor: tint(causeTone, 0.4) }}
          >
            {view.cause}
          </p>
        )}
      </div>
    </aside>
  );
}

function StepRow({ step }: { step: SocketDiagnosisStep }) {
  const tone = step.ok ? t.ok : t.danger;
  return (
    <div role="listitem" style={ROW}>
      <div style={ROW_HEAD}>
        <span style={{ color: t.text, fontWeight: 600 }}>{step.step}</span>
        <span style={{ ...TAG, color: tone, background: tint(tone, 0.14) }}>{step.outcome}</span>
        <span style={{ marginLeft: "auto" }}>{step.time}</span>
      </div>
      <div style={RESULT}>{step.result}</div>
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
const RESULT: React.CSSProperties = { color: t.text, whiteSpace: "pre-wrap", overflowWrap: "anywhere" };
const CAUSE: React.CSSProperties = {
  margin: "10px 14px 0",
  padding: "8px 10px",
  border: "1px solid",
  borderRadius: 4,
  fontSize: 12,
  lineHeight: 1.45,
  overflowWrap: "anywhere",
};
