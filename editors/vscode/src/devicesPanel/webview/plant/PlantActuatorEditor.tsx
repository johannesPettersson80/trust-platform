import React, { useRef, useState } from "react";

import type { PlantActuatorSettings } from "./editorModel";
import type { PlantEditorIssue, PlantEditorTables } from "./editorSession";

/** The actuator settings with Rust's field help and checks (specification 47 §10). */
export function PlantActuatorEditor({
  value,
  fields,
  issues,
  onChange,
}: {
  value: PlantActuatorSettings;
  fields: PlantEditorTables["actuatorFields"];
  issues: readonly PlantEditorIssue[];
  onChange: (value: PlantActuatorSettings) => void;
}) {
  const [activeHelpKey, setActiveHelpKey] = useState<string>();
  const [summaryHelpKey, setSummaryHelpKey] = useState<string>();
  const helpButtons = useRef(new Map<string, HTMLButtonElement>());
  return (
    <section className="plant-section">
      <h3>Actuator</h3>
      <p className="field-help">
        Optional limits and dynamics between the PLC command and the process. Empty rates are unbounded; zero prevents movement in that direction.
      </p>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 8 }}>
        {fields.map((field) => {
          const key = field.key as keyof PlantActuatorSettings;
          const issue = issues.find((candidate) =>
            candidate.target.kind === "actuator" && candidate.target.key === field.key);
          return (
            <label key={field.key} style={{ display: "grid", gap: 4 }}>
              <span className="plant-help-line">
                <span className="plant-label">{field.label}</span>
                <button
                  ref={(button) => {
                    if (button) helpButtons.current.set(field.key, button);
                    else helpButtons.current.delete(field.key);
                  }}
                  type="button"
                  data-plant-actuator-help={field.key}
                  aria-label={`Help for ${field.label}`}
                  aria-expanded={activeHelpKey === field.key}
                  aria-describedby={summaryHelpKey === field.key ? `plant-actuator-help-summary-${field.key}` : undefined}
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
                  className="plant-help-button"
                >?</button>
              </span>
              {summaryHelpKey === field.key && activeHelpKey !== field.key && (
                <span id={`plant-actuator-help-summary-${field.key}`} role="tooltip" className="plant-help">
                  <strong>{field.plainTerm}</strong>
                  <span>{field.effect}</span>
                </span>
              )}
              {activeHelpKey === field.key && (
                <span
                  data-plant-actuator-help-popover={field.key}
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
              <input
                type="number"
                step="any"
                data-plant-actuator-field={field.key}
                value={value[key] ?? ""}
                aria-invalid={Boolean(issue)}
                aria-describedby={issue ? `plant-actuator-error-${field.key}` : undefined}
                placeholder={field.blankMeaning}
                onChange={(event) => {
                  // An empty field leaves the setting out; Rust says what that means.
                  const next = { ...value };
                  if (event.target.value.trim() === "") delete next[key];
                  else next[key] = Number(event.target.value);
                  onChange(next);
                }}
                className="input"
              />
              <span data-plant-actuator-blank-meaning={field.key} className="field-help">
                Empty: {field.blankMeaning}
              </span>
              {issue && (
                <span
                  id={`plant-actuator-error-${field.key}`}
                  data-plant-actuator-error={field.key}
                  className="field-error"
                >
                  {issue.message}
                </span>
              )}
            </label>
          );
        })}
      </div>
    </section>
  );
}
