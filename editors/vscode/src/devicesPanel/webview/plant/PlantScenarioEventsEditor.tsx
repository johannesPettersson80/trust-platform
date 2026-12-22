import React from "react";

import type { PlantScenarioEventDraft } from "./scenarioEventEditor";
import {
  numberText,
  typedNumber,
  type PlantEditAction,
  type PlantEditorIssue,
  type PlantEditorTables,
  type PlantEditorView,
  type PlantEditResult,
} from "./editorSession";

/**
 * The scheduled scenario events (specification 47 §12). Rust adds, duplicates, moves and removes
 * events, changes their action with its defaults, reads each time from its seconds text and checks
 * them; plain values go into the draft as typed.
 */
export function PlantScenarioEventsEditor({ rows, facts, kinds, parameters, issues, onChange, onAction }: {
  rows: PlantScenarioEventDraft[];
  facts: PlantEditorView["events"];
  kinds: PlantEditorTables["scenarioEventKinds"];
  parameters: readonly string[];
  issues: readonly PlantEditorIssue[];
  onChange: (rows: PlantScenarioEventDraft[]) => void;
  onAction: (action: PlantEditAction) => Promise<PlantEditResult>;
}) {
  const update = (index: number, patch: Partial<PlantScenarioEventDraft>) =>
    onChange(rows.map((row, candidate) => candidate === index ? { ...row, ...patch } : row));
  const issue = (index: number, field: string) =>
    issues.find((candidate) =>
      candidate.target.kind === "event" && candidate.target.row === index && candidate.target.field === field)?.message;
  return (
    <section className="plant-section" data-plant-scenario-events>
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <h3>Scenario events</h3>
        <button type="button" className="button small" data-plant-scenario-event-add onClick={() => void onAction({ kind: "add_event" })}>+ Add</button>
      </div>
      <p className="field-help">Schedule deliberate changes and faults at simulation time. Equal-time events run in the displayed order.</p>
      <p className="field-help">Times use seconds with 0.001 s precision. For example, 1.001 s is stored as exactly 1001 ms; finer values are not rounded.</p>
      {rows.length === 0 && <p className="field-help">No scheduled events.</p>}
      <div style={{ display: "grid", gap: 8 }}>
        {rows.map((row, index) => {
          const fact = facts[index];
          const known = kinds.some((kind) => kind.kind === row.kind);
          return (
          <div key={index} data-plant-scenario-event-row={index} className="plant-card">
            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <strong style={{ flex: 1 }}>Event {index + 1}</strong>
              <label className="plant-check"><input type="checkbox" checked={row.enabled} onChange={(event) => update(index, { enabled: event.target.checked })} /> Include</label>
              <button type="button" className="button small" aria-label={`Move event ${index + 1} up`} disabled={!fact?.canMoveUp} onClick={() => void onAction({ kind: "move_event", index, delta: -1 })}>↑</button>
              <button type="button" className="button small" aria-label={`Move event ${index + 1} down`} disabled={!fact?.canMoveDown} onClick={() => void onAction({ kind: "move_event", index, delta: 1 })}>↓</button>
            </div>
            <div className="plant-pair">
              <label className="field">
                <span className="plant-label">Time (s)</span>
                <input type="text" inputMode="decimal" data-plant-scenario-event-field="at_s"
                  value={row.timeSecondsText ?? fact?.timeText ?? ""}
                  aria-invalid={Boolean(issue(index, "at_ms"))}
                  aria-describedby={issue(index, "at_ms") ? `plant-scenario-time-error-${index}` : undefined}
                  onChange={(event) => update(index, { timeSecondsText: event.target.value })} className="input" />
                {issue(index, "at_ms") && <span id={`plant-scenario-time-error-${index}`} role="alert" className="field-error">{issue(index, "at_ms")}</span>}
              </label>
              <label className="field"><span className="plant-label">Action</span><select data-plant-scenario-event-field="kind" value={row.kind} aria-invalid={Boolean(issue(index, "kind"))} onChange={(event) => void onAction({ kind: "set_event_kind", index, eventKind: event.target.value })} className="input">
                {!known && <option value={row.kind}>{row.kind || "Unknown action"}</option>}
                {kinds.map((kind) => <option key={kind.kind} value={kind.kind}>{kind.label}</option>)}
              </select>{issue(index, "kind") && <span className="field-error">{issue(index, "kind")}</span>}</label>
              {fact?.showsChannel && (
                <label className="field">
                  <span className="plant-label">{fact.channelLabel}</span>
                  <select data-plant-scenario-event-field="channel" value={row.channel ?? 0}
                    aria-invalid={Boolean(issue(index, "channel"))}
                    onChange={(event) => update(index, { channel: Number(event.target.value) })} className="input">
                    {issue(index, "channel") && <option value={row.channel ?? ""}>Choose a valid quantity</option>}
                    {fact.channelOptions.map((option) => (
                      <option key={option.value} value={option.value}>{option.label}</option>
                    ))}
                  </select>
                  {issue(index, "channel") && <span role="alert" className="field-error">{issue(index, "channel")}</span>}
                </label>
              )}
              {fact?.showsParameter && <label className="field"><span className="plant-label">Parameter</span><select data-plant-scenario-event-field="parameter" value={row.parameter ?? ""} aria-invalid={Boolean(issue(index, "parameter"))} onChange={(event) => update(index, { parameter: event.target.value })} className="input">{parameters.map((parameter) => <option key={parameter} value={parameter}>{parameter}</option>)}</select>{issue(index, "parameter") && <span className="field-error">{issue(index, "parameter")}</span>}</label>}
              {fact?.showsValue && <NumberField label="Value" field="value" value={row.value} error={issue(index, "value")} onChange={(value) => update(index, { value })} />}
            </div>
            <div style={{ display: "flex", gap: 6, justifyContent: "flex-end" }}>
              <button type="button" className="button small" data-plant-scenario-event-duplicate onClick={() => void onAction({ kind: "duplicate_event", index })}>Duplicate</button>
              <button type="button" className="button small" data-plant-scenario-event-remove onClick={() => void onAction({ kind: "remove_event", index })}>Remove</button>
            </div>
          </div>
          );
        })}
      </div>
    </section>
  );
}

function NumberField({ label, field, value, error, onChange }: { label: string; field: string; value?: number; error?: string; onChange: (value: number) => void }) {
  return <label className="field"><span className="plant-label">{label}</span><input type="number" step="any" data-plant-scenario-event-field={field} value={numberText(value)} aria-invalid={Boolean(error)} onChange={(event) => onChange(typedNumber(event.target.value))} className="input" />{error && <span className="field-error">{error}</span>}</label>;
}
