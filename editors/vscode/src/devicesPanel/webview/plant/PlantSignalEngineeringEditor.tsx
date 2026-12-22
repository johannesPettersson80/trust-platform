import React from "react";

import type { PlantDraft } from "./editorModel";
import {
  numberText,
  typedNumber,
  type PlantEditorIssue,
  type PlantEditorView,
} from "./editorSession";

type VectorKey = "initialInput" | "inputScale" | "inputOffset" | "outputScale" | "outputOffset";

/**
 * The signal conversions and the plant step (specification 47 §8). Values go into the draft as
 * typed; a conversion the draft does not hold shows Rust's effective value.
 */
export function PlantSignalEngineeringEditor({
  draft,
  rows,
  issues,
  onChange,
}: {
  draft: PlantDraft;
  rows: PlantEditorView["signals"];
  issues: readonly PlantEditorIssue[];
  onChange: (draft: PlantDraft) => void;
}) {
  const issue = (key: string) =>
    issues.find((candidate) => candidate.target.kind === "signal" && candidate.target.key === key)?.message;
  const valueOf = (key: VectorKey, index: number, effective: number | null | undefined): string => {
    const own = draft[key];
    return numberText(own && index < own.length ? own[index] : effective);
  };
  const updateVector = (key: VectorKey, index: number, value: number) => {
    const current = [...(draft[key] ?? [])];
    current[index] = value;
    onChange({ ...draft, [key]: current });
  };
  return (
    <section className="plant-section">
      <h3>Signal engineering</h3>
      <p className="field-help">
        Convert ordinary PLC values to and from model engineering values. Defaults are explicit and stored with the plant.
      </p>
      <label className="field">
        <span className="plant-label">Plant step override (ms, optional)</span>
        <input
          data-plant-engineering-field="step_ms"
          type="number"
          min={1}
          step={1}
          value={draft.stepMs ?? ""}
          placeholder="Use runtime default"
          aria-invalid={Boolean(issue("step_ms"))}
          aria-describedby={issue("step_ms") ? "plant-engineering-error-step_ms" : undefined}
          onChange={(event) => onChange({
            ...draft,
            stepMs: event.target.value.trim() ? Number(event.target.value) : undefined,
          })}
          className="input"
        />
        {issue("step_ms") && (
          <span id="plant-engineering-error-step_ms" className="field-error">{issue("step_ms")}</span>
        )}
      </label>
      {draft.commandSources.map((address, index) => (
        <div key={`command:${address}:${index}`} className="plant-group">
          <strong>Command {index + 1} · <code>{address}</code></strong>
          <div className="plant-pair">
            <VectorField label="Initial input" field="initial_input" index={index} value={valueOf("initialInput", index, rows.commands[index]?.initialInput)} issue={issue("initial_input")} onChange={(value) => updateVector("initialInput", index, value)} />
            <VectorField label="Input scale" field="input_scale" index={index} value={valueOf("inputScale", index, rows.commands[index]?.inputScale)} issue={issue("input_scale")} onChange={(value) => updateVector("inputScale", index, value)} />
            <VectorField label="Input offset" field="input_offset" index={index} value={valueOf("inputOffset", index, rows.commands[index]?.inputOffset)} issue={issue("input_offset")} onChange={(value) => updateVector("inputOffset", index, value)} />
          </div>
        </div>
      ))}
      {draft.feedbackTargets.map((address, index) => (
        <div key={`feedback:${address}:${index}`} className="plant-group">
          <strong>Feedback {index + 1} · <code>{address}</code></strong>
          <div className="plant-pair">
            <VectorField label="Output scale" field="output_scale" index={index} value={valueOf("outputScale", index, rows.feedbacks[index]?.outputScale)} issue={issue("output_scale")} onChange={(value) => updateVector("outputScale", index, value)} />
            <VectorField label="Output offset" field="output_offset" index={index} value={valueOf("outputOffset", index, rows.feedbacks[index]?.outputOffset)} issue={issue("output_offset")} onChange={(value) => updateVector("outputOffset", index, value)} />
          </div>
        </div>
      ))}
    </section>
  );
}

function VectorField({
  label,
  field,
  index,
  value,
  issue,
  onChange,
}: {
  label: string;
  field: string;
  index: number;
  value: string;
  issue?: string;
  onChange: (value: number) => void;
}) {
  return (
    <label className="field">
      <span className="plant-label">{label}</span>
      <input
        data-plant-engineering-field={`${field}.${index}`}
        type="number"
        step="any"
        value={value}
        aria-invalid={Boolean(issue)}
        aria-describedby={issue ? `plant-engineering-error-${field}` : undefined}
        onChange={(event) => onChange(typedNumber(event.target.value))}
        className="input"
      />
      {issue && <span id={`plant-engineering-error-${field}`} className="field-error">{issue}</span>}
    </label>
  );
}
