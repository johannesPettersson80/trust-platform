import { Info } from "lucide-react";
import React, { useEffect, useRef, useState } from "react";

import type { PlantDraft } from "./editorModel";
import {
  numberText,
  type PlantEditAction,
  type PlantEditorIssue,
  type PlantEditorView,
  type PlantEditResult,
  type PlantFieldView,
} from "./editorSession";
import { PlantPiecewiseEditor } from "./PlantPiecewiseEditor";
import { PlantStateSpaceEditor } from "./PlantStateSpaceEditor";

/**
 * The model's dynamics fields as Rust lays them out (specification 47 §9). What the user types is
 * read into the draft by Rust (`set_dynamics_text`, §20.1), whose checks say whether it is valid.
 */
export function PlantDynamicsEditor({
  draft,
  view,
  issues,
  onChange,
  onAction,
}: {
  draft: PlantDraft;
  view: PlantEditorView;
  issues: readonly PlantEditorIssue[];
  onChange: (draft: PlantDraft) => void;
  onAction: (action: PlantEditAction) => Promise<PlantEditResult>;
}) {
  const [texts, setTexts] = useState<Record<string, string>>({});
  const [modelDetailsOpen, setModelDetailsOpen] = useState(false);
  const [activeHelpKey, setActiveHelpKey] = useState<string>();
  const [summaryHelpKey, setSummaryHelpKey] = useState<string>();
  const helpButtons = useRef(new Map<string, HTMLButtonElement>());
  const temperatureView = Boolean(view.temperature);
  const { fields, details } = view.dynamics;
  const issueFor = (key: string) =>
    issues.find((issue) => issue.target.kind === "dynamics" && issue.target.key === key)?.message;
  const valueFor = (key: string): unknown => valueIn(draft, key);
  // Rust reads each typed text into the draft. A field keeps its text while it is typed in, and
  // afterwards while the draft holds the value Rust read from that text; another value, as after an
  // edit of the temperature example's fields, is shown instead.
  const textsRef = useRef(texts);
  textsRef.current = texts;
  const readValues = useRef<Record<string, string>>({});
  const [readCount, setReadCount] = useState(0);
  const enter = (field: PlantFieldView, text: string) => {
    setTexts((current) => ({ ...current, [field.key]: text }));
    void onAction({ kind: "set_dynamics_text", key: field.key, text }).then((result) => {
      if (!result.ok || result.answer.outcome?.kind !== "applied" || textsRef.current[field.key] !== text) return;
      readValues.current[field.key] = comparable(valueIn(result.answer.draft, field.key));
      setReadCount((count) => count + 1);
    });
  };
  const [focused, setFocused] = useState<string>();
  useEffect(() => {
    setTexts((current) => {
      const kept = Object.entries(current).filter(([key]) => {
        const read = readValues.current[key];
        return key === focused || read === undefined || read === comparable(valueIn(draft, key));
      });
      return kept.length === Object.keys(current).length ? current : Object.fromEntries(kept);
    });
  }, [draft, focused, readCount]);
  const textFor = (field: PlantFieldView) => {
    const value = valueFor(field.key);
    return texts[field.key] ??
      (field.valueKind === "number" ? numberText(value) : value === undefined ? "" : JSON.stringify(value));
  };
  const input = (field: PlantFieldView, issue: string | undefined) => {
    const common = {
      name: `plant-dynamics-${field.key}`,
      "data-plant-dynamics-field": field.key,
      "aria-invalid": Boolean(issue),
      "aria-describedby": issue ? `plant-dynamics-error-${field.key}` : undefined,
      value: textFor(field),
      onFocus: () => setFocused(field.key),
      onBlur: () => setFocused((current) => (current === field.key ? undefined : current)),
    };
    return field.valueKind === "number" ? (
      <input
        {...common}
        type="text"
        inputMode="decimal"
        placeholder={field.defaultValue !== undefined ? `Default: ${field.defaultValue}`
          : field.optional ? "Unbounded" : undefined}
        onChange={(event) => enter(field, event.target.value)}
        className="input"
      />
    ) : (
      <textarea
        {...common}
        rows={field.valueKind === "matrix" ? 3 : 2}
        onChange={(event) => enter(field, event.target.value)}
        spellCheck={false}
        className="input mono"
      />
    );
  };
  const error = (key: string, issue: string | undefined) => issue && (
    <span id={`plant-dynamics-error-${key}`} data-plant-dynamics-error={key} className="field-error">
      {issue}
    </span>
  );

  return (
    <section className="plant-section">
      {!temperatureView && <h3>Dynamics</h3>}
      {view.stateSpace && <p data-plant-model-size className="field-help">
        {count(view.model.states, "state")} · {count(view.model.inputs, "input")} · {count(view.model.outputs, "output")}
      </p>}
      {view.piecewise ? (
        <PlantPiecewiseEditor draft={draft} facts={view.piecewise} issues={issues} onChange={onChange} onAction={onAction} />
      ) : view.stateSpace ? (
        <PlantStateSpaceEditor draft={draft} facts={view.stateSpace} issues={issues} onChange={onChange} onAction={onAction} />
      ) : (
      <>
      <div style={{ display: "grid", gridTemplateColumns: "minmax(0, 1fr)", gap: 8 }}>
        {fields.map((field) => {
          const issue = issueFor(field.key);
          return (
            <label key={field.key} className="field">
              <span className="plant-help-line">
                <span className="plant-label">{field.label}</span>
                <button
                  ref={(button) => {
                    if (button) helpButtons.current.set(field.key, button);
                    else helpButtons.current.delete(field.key);
                  }}
                  type="button"
                  data-plant-parameter-help={field.key}
                  aria-label={`Help for ${field.label}`}
                  aria-expanded={activeHelpKey === field.key}
                  aria-describedby={summaryHelpKey === field.key ? `plant-parameter-help-summary-${field.key}` : undefined}
                  title={`${field.plainTerm}: ${field.effect}`}
                  onFocus={() => setSummaryHelpKey(field.key)}
                  onBlur={() => setSummaryHelpKey(undefined)}
                  onMouseEnter={() => setSummaryHelpKey(field.key)}
                  onMouseLeave={(event) => {
                    if (document.activeElement !== event.currentTarget) setSummaryHelpKey(undefined);
                  }}
                  onKeyDown={(event) => {
                    if (event.key !== "Enter") return;
                    event.preventDefault();
                    setSummaryHelpKey(undefined);
                    setActiveHelpKey(field.key);
                  }}
                  onClick={(event) => {
                    event.preventDefault();
                    setSummaryHelpKey(undefined);
                    setActiveHelpKey((current) => current === field.key ? undefined : field.key);
                  }}
                  className="quiet-icon plant-help-button"
                >
                  <Info size={14} aria-hidden="true" />
                </button>
              </span>
              {field.help && <span className="field-help">{field.help}</span>}
              {summaryHelpKey === field.key && activeHelpKey !== field.key && (
                <span
                  id={`plant-parameter-help-summary-${field.key}`}
                  data-plant-parameter-help-summary={field.key}
                  role="tooltip"
                  className="plant-help"
                >
                  <strong>{field.plainTerm}</strong>
                  <span>{field.effect}</span>
                </span>
              )}
              {activeHelpKey === field.key && (
                <span
                  data-plant-parameter-help-popover={field.key}
                  role="dialog"
                  aria-label={`Help for ${field.label}`}
                  tabIndex={-1}
                  autoFocus
                  onKeyDown={(event) => {
                    if (event.key !== "Escape") return;
                    event.preventDefault();
                    setActiveHelpKey(undefined);
                    helpButtons.current.get(field.key)?.focus();
                  }}
                  className="plant-help"
                >
                  <strong>{field.plainTerm}</strong>
                  <span>{field.controlTerm} · {field.unit}</span>
                  <span>{field.effect}</span>
                  <code>{field.storedKey}</code>
                </span>
              )}
              {input(field, issue)}
              {error(field.key, issue)}
            </label>
          );
        })}
      </div>
      {details.length > 0 && (
        <div>
          <button type="button" className="button small" data-plant-model-details aria-expanded={modelDetailsOpen} onClick={() => setModelDetailsOpen((open) => !open)}>Model details</button>
          {modelDetailsOpen && <div style={{ display: "grid", gridTemplateColumns: "minmax(0, 1fr)", gap: 8, marginTop: 8 }}>
            {view.temperature && <div data-plant-temperature-equation className="field-help" style={{ overflowWrap: "anywhere" }}>
              {view.temperature.equation.map((line) => <div key={line}>{line}</div>)}
            </div>}
            {details.map((field) => {
              const issue = issueFor(field.key);
              return <label key={field.key} className="field">
                <span className="plant-label">{field.label}</span>
                {input(field, issue)}
                {error(field.key, issue)}
              </label>;
            })}
          </div>}
        </div>
      )}
      </>
      )}
    </section>
  );
}

/** The draft's value of a Dynamics field. */
function valueIn(draft: PlantDraft, key: string): unknown {
  return key === "initial_state" ? draft.initialState : draft.parameters[key];
}

/** A draft value as text that two values can be compared by; no value is empty text. */
function comparable(value: unknown): string {
  return value === undefined ? "" : JSON.stringify(value);
}

function count(value: number, label: string): string {
  return `${value} ${label}${value === 1 ? "" : "s"}`;
}
