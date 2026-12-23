import React, { useCallback, useEffect, useRef, useState } from "react";
import { X } from "lucide-react";

import { Badge, protocolLook } from "../look";
import type { PlantDraft } from "./editorModel";
import {
  type AskPlant,
  type PlantEditorIssue,
  type PlantEditorTables,
  usePlantEditor,
} from "./editorSession";
import { PlantActuatorEditor } from "./PlantActuatorEditor";
import { PlantDynamicsEditor } from "./PlantDynamicsEditor";
import { PlantImperfectionsEditor } from "./PlantImperfectionsEditor";
import { PlantModelSchematic } from "./PlantModelSchematic";
import { type PlantOptionalDestination, PlantOptionalSettings } from "./PlantOptionalSettings";
import { PlantScenarioEventsEditor } from "./PlantScenarioEventsEditor";
import { PlantSignalEngineeringEditor } from "./PlantSignalEngineeringEditor";
import { PlantSignalPicker } from "./PlantSignalPicker";
import { PlantStartingConditionsEditor } from "./PlantStartingConditionsEditor";
import { PlantTemperatureExampleEditor } from "./PlantTemperatureExampleEditor";
import type { PlantSignalCatalog } from "./signalCatalog";

type ValidationItem = {
  message: string;
  selector: string;
  destination?: PlantOptionalDestination;
  effect?: number;
};

/** Where the editor shows an issue Rust reported: the field to focus and its optional section. */
function validationItem(
  issue: PlantEditorIssue,
  startingState: "scalar" | "fields" | "vector" | undefined,
): ValidationItem {
  const target = issue.target;
  const item = (
    selector: string,
    destination?: PlantOptionalDestination,
    effect?: number,
  ): ValidationItem => ({ message: issue.summary, selector, destination, effect });
  switch (target.kind) {
    case "identity":
      return item(target.field === "id" ? '[name="plant-id"]' : '[name="plant-display-name"]');
    case "port": {
      const base = target.direction === "command" ? "plant-command-source" : "plant-feedback-target";
      return item(`[name="${base}${target.index === 0 ? "" : `-${target.index}`}"]`);
    }
    case "dynamics":
      if (target.key === "initial_state" && startingState === "scalar") {
        return item('[data-plant-dynamics-field="starting_value"]');
      }
      if (target.key === "initial_state" && startingState === "fields") {
        return item(`[data-plant-starting-state="${target.index ?? 0}"]`);
      }
      return item(`[data-plant-dynamics-field="${target.key}"]`);
    case "input_delay":
      return item(`[data-plant-input-delay-cell="${target.column ?? 0}"]`);
    case "matrix":
      return item(
        target.matrix === "initial_state"
          ? `[data-plant-initial-state-cell="${target.column}"]`
          : `[data-plant-matrix-cell="${target.matrix}:${target.row}:${target.column}"]`,
      );
    case "piecewise":
      return item(
        `[data-plant-piecewise-row="${target.row}"] [data-plant-piecewise-${target.field}]`,
      );
    case "actuator":
      return item(`[data-plant-actuator-field="${target.key}"]`, "actuator");
    case "signal":
      return item(
        `[data-plant-engineering-field="${target.key === "step_ms" ? "step_ms" : `${target.key}.0`}"]`,
        "signals",
      );
    case "effect":
      return item(
        `[data-plant-uncertainty-row="${target.row}"] [data-plant-uncertainty-field="${target.field}"]`,
        "realism",
        target.row,
      );
    case "event":
      return item(
        `[data-plant-scenario-event-row="${target.row}"] [data-plant-scenario-event-field="${
          target.field === "at_ms" ? "at_s" : target.field
        }"]`,
        "scenarios",
      );
    case "temperature_units":
      return item('[name="plant-temperature-units-confirmed"]');
    case "configuration":
      return item("[data-plant-validation-summary]");
  }
}

/**
 * The setup of one plant (specification 47 §6 to §12): its model, its signals, where it starts, and
 * what makes it less ideal. Rust lays the fields out and checks every change; the panel keeps the
 * draft and shows the answer.
 */
export function PlantDraftPanel({
  draft,
  signalCatalog,
  tables,
  ask,
  onChange,
  onOpened,
  onCancel,
  onSave,
  saving = false,
  children,
}: {
  draft: PlantDraft;
  signalCatalog: PlantSignalCatalog;
  tables: PlantEditorTables;
  ask: AskPlant;
  onChange: (draft: PlantDraft) => void;
  onOpened: (draft: PlantDraft) => void;
  onCancel: () => void;
  onSave: (candidate: Record<string, unknown>) => void;
  saving?: boolean;
  /** What came of the last save, above the buttons. */
  children?: React.ReactNode;
}) {
  const nameRef = useRef<HTMLInputElement>(null);
  const [optionalDestination, setOptionalDestination] = useState<PlantOptionalDestination>();
  const [activeEffectIndex, setActiveEffectIndex] = useState(0);
  const [technicalOpen, setTechnicalOpen] = useState(false);
  const [modelRevision, setModelRevision] = useState(0);
  const [pendingStartingPoint, setPendingStartingPoint] = useState<{ id: string; message: string }>();
  const [rawInputIssues, setRawInputIssues] = useState<Record<string, string>>({});
  const startingPointTrigger = useRef<HTMLElement | null>(null);
  const editor = draft;
  const { answer, current, busy, failure, run, edit } = usePlantEditor({
    draft,
    ask,
    signals: signalCatalog,
    onDraft: onChange,
    onOpened,
  });
  // Every field edit of this render, onto the draft as it is now.
  const change = (next: PlantDraft) => edit(next, editor);
  const view = answer?.view;
  // Only the answer for the draft as it is now has issues to show; an older one only lays out.
  const issues = current && answer ? answer.issues : [];
  const updateRawIssue = useCallback(
    (field: string, message?: string) =>
      setRawInputIssues((existing) => {
        const next = { ...existing };
        if (message) next[field] = message;
        else delete next[field];
        return next;
      }),
    [],
  );
  const issueFor = (field: "id" | "displayName") =>
    issues.find((issue) => issue.target.kind === "identity" && issue.target.field === field);
  const startingIssue = issues.find(
    (issue) => issue.target.kind === "dynamics" && issue.target.key === "initial_state",
  )?.message;
  // An issue of the whole starting state; one of a single value shows at its own field.
  const wholeStartingIssue = issues.find(
    (issue) =>
      issue.target.kind === "dynamics" &&
      issue.target.key === "initial_state" &&
      issue.target.index === undefined,
  )?.message;
  const validationItems: ValidationItem[] = [];
  for (const [field, message] of Object.entries(rawInputIssues)) {
    validationItems.push({ message, selector: `[data-plant-dynamics-field="${field}"]` });
  }
  for (const issue of issues) validationItems.push(validationItem(issue, view?.startingState.kind));
  const valid =
    current && !busy && answer?.can_save === true && Object.keys(rawInputIssues).length === 0;
  const canSave = valid && !saving;
  const resetModelState = () => {
    setRawInputIssues({});
    setModelRevision((revision) => revision + 1);
  };
  const applyStartingPoint = async (startingPoint: string) => {
    setPendingStartingPoint(undefined);
    const result = await run({ kind: "apply_starting_point", startingPoint });
    if (result.ok && result.answer.outcome?.kind === "applied") resetModelState();
  };
  const requestStartingPoint = async (startingPoint: string, trigger: HTMLElement) => {
    startingPointTrigger.current = trigger;
    const result = await run({ kind: "choose_starting_point", startingPoint });
    if (!result.ok) return;
    const outcome = result.answer.outcome;
    if (outcome?.kind === "confirm") {
      setPendingStartingPoint({ id: startingPoint, message: outcome.message });
    } else if (outcome?.kind === "applied") resetModelState();
  };
  const closeStartingPointConfirmation = () => {
    setPendingStartingPoint(undefined);
    requestAnimationFrame(() => startingPointTrigger.current?.focus());
  };
  const focusValidationItem = (item: ValidationItem) => {
    if (item.destination) setOptionalDestination(item.destination);
    if (item.effect !== undefined) setActiveEffectIndex(item.effect);
    if (item.selector.includes("plant-id")) setTechnicalOpen(true);
    requestAnimationFrame(() => {
      const target = document.querySelector<HTMLElement>(item.selector);
      target?.scrollIntoView({ block: "center" });
      target?.focus({ preventScroll: true });
    });
  };
  // The first field takes the focus once Rust's first answer lets the draft be shown.
  const ready = view !== undefined;
  useEffect(() => {
    if (ready) nameRef.current?.focus();
  }, [ready]);

  return (
    <>
      <header className="window-head" data-plant-dirty={String(editor.dirty)}>
        <Badge look={protocolLook("plant")} size="l" />
        <div className="card-text">
          <h2>{editor.persisted ? editor.displayName || editor.plantId : "Add a simulated plant"}</h2>
          <span className="card-sub">
            Your program controls it as it would the real one. It runs on {editor.runtimeName}.
          </span>
        </div>
        <span className="spacer" />
        <button type="button" className="quiet-icon" aria-label="Close" title="Close" onClick={onCancel}>
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      {view === undefined ? (
        <p role="status" className="plant-waiting" data-plant-editor-loading>
          {failure ?? "Preparing the plant…"}
        </p>
      ) : (
        <div className="plant-columns">
          <div className="plant-column">
            <section data-plant-section data-plant-setup-section="model-behavior" className="plant-section">
              <label className="field">
                <span className="plant-label">Name</span>
                <input
                  ref={nameRef}
                  name="plant-display-name"
                  value={editor.displayName}
                  aria-invalid={Boolean(issueFor("displayName"))}
                  onChange={(event) => change({ ...editor, displayName: event.target.value })}
                  className="input"
                />
                {issueFor("displayName") && (
                  <span className="field-error">{issueFor("displayName")?.message}</span>
                )}
              </label>
              <label className="field">
                <span className="plant-label">What it is</span>
                <select
                  name="plant-model"
                  data-plant-model-select
                  value={editor.model}
                  onChange={(event) => {
                    const choice = tables.models.find((model) => model.kind === event.target.value);
                    void requestStartingPoint(
                      choice?.startingPoint ?? "custom_state_space",
                      event.currentTarget,
                    );
                  }}
                  className="input"
                >
                  {tables.models.map((model) => (
                    <option key={model.kind} value={model.kind}>
                      {model.productName}
                    </option>
                  ))}
                </select>
                <span data-plant-model-explanation className="field-help">
                  {view.model.purpose}
                </span>
              </label>
              <PlantModelSchematic model={editor.model} productName={view.model.productName} />
              {view.temperatureExampleAvailable && (
                <button
                  type="button"
                  className="button small"
                  data-plant-temperature-example
                  onClick={(event) =>
                    void requestStartingPoint("temperature_example", event.currentTarget)
                  }
                >
                  Use temperature example
                </button>
              )}
              {pendingStartingPoint && (
                <div
                  data-plant-starting-point-confirmation
                  role="alertdialog"
                  aria-labelledby="plant-starting-point-confirmation-message"
                  onKeyDown={(event) => {
                    if (event.key === "Escape") {
                      event.preventDefault();
                      closeStartingPointConfirmation();
                    }
                  }}
                  className="question"
                >
                  <span id="plant-starting-point-confirmation-message">
                    {pendingStartingPoint.message}
                  </span>
                  <span className="row">
                    <button
                      type="button"
                      autoFocus
                      className="button small primary"
                      onClick={() => void applyStartingPoint(pendingStartingPoint.id)}
                    >
                      Replace values
                    </button>
                    <button
                      type="button"
                      className="button small"
                      onClick={closeStartingPointConfirmation}
                    >
                      Keep current values
                    </button>
                  </span>
                </div>
              )}
              {view.temperature && (
                <PlantTemperatureExampleEditor
                  key={modelRevision}
                  temperature={view.temperature}
                  onSet={async (field, text) => {
                    const result = await run({ kind: "set_temperature_value", field, text });
                    if (!result.ok) return result.message;
                    return result.answer.outcome?.kind === "rejected"
                      ? result.answer.outcome.message
                      : undefined;
                  }}
                  onRawValidityChange={updateRawIssue}
                />
              )}
              <PlantDynamicsEditor
                key={`${editor.startingPoint}:${editor.model}:${modelRevision}`}
                draft={editor}
                view={view}
                issues={issues}
                onChange={(next) => change({ ...editor, ...next })}
                onAction={run}
              />
            </section>
          </div>
          <div className="plant-column">
            <section className="plant-section" data-plant-setup-section="connections">
              <h3>What it is connected to</h3>
              <p className="field-help">
                The plant takes its command from an output or a memory of your program, and writes what
                it measures to an input.
              </p>
              <PlantSignalPicker
                catalog={signalCatalog}
                commandSources={editor.commandSources}
                feedbackTargets={editor.feedbackTargets}
                labels={view.ports}
                onBind={async (direction, index, address) => {
                  const result = await run({ kind: "bind_port", direction, index, address });
                  if (!result.ok) return result.message;
                  return result.answer.outcome?.kind === "rejected"
                    ? result.answer.outcome.message
                    : undefined;
                }}
              />
              {view.temperature && (
                <div className="field-help" data-plant-temperature-assumptions>
                  <p>{view.temperature.commandAssumption}</p>
                  <p>{view.temperature.feedbackAssumption}</p>
                  <label className="plant-check">
                    <input
                      type="checkbox"
                      name="plant-temperature-units-confirmed"
                      checked={view.temperature.unitsConfirmed}
                      onChange={(event) =>
                        void run({ kind: "confirm_temperature_units", confirmed: event.target.checked })
                      }
                    />
                    My signals use these units.
                  </label>
                  <p>Signals with raw counts are converted under “Signal conversions”.</p>
                </div>
              )}
            </section>
            <section className="plant-section" data-plant-setup-section="starting-conditions">
              <h3>Where it starts</h3>
              {view.startingState.kind === "scalar" ? (
                <PlantStartingConditionsEditor
                  key={`${editor.model}:${editor.startingPoint}:${modelRevision}`}
                  value={Array.isArray(editor.initialState) ? editor.initialState[0] : undefined}
                  label={view.startingState.fields[0]?.label}
                  description={view.startingState.fields[0]?.description}
                  issue={startingIssue}
                  onChange={(value) =>
                    change({ ...editor, initialState: [value], modelValuesTouched: true })
                  }
                />
              ) : view.startingState.kind === "fields" ? (
                <>
                  {view.startingState.fields.map(({ label, description }, index) => (
                    <PlantStartingConditionsEditor
                      key={`${editor.model}:${modelRevision}:${index}`}
                      stateIndex={index}
                      value={
                        Array.isArray(editor.initialState) ? editor.initialState[index] : undefined
                      }
                      label={label}
                      description={description}
                      issue={
                        issues.find(
                          (issue) =>
                            issue.target.kind === "dynamics" &&
                            issue.target.key === "initial_state" &&
                            issue.target.index === index,
                        )?.message
                      }
                      onChange={(value) => {
                        const initialState = Array.isArray(editor.initialState)
                          ? [...editor.initialState]
                          : [];
                        initialState[index] = value;
                        change({ ...editor, initialState, modelValuesTouched: true });
                      }}
                    />
                  ))}
                  {wholeStartingIssue && (
                    <span role="alert" className="field-error">
                      {wholeStartingIssue}
                    </span>
                  )}
                </>
              ) : (
                <p className="field-help">{view.startingState.text}</p>
              )}
              {view.temperature?.nonEquilibrium && (
                <p className="field-help">
                  It starts at another temperature than the one it rests at, so it moves at once.
                </p>
              )}
              {view.temperature && <p className="field-help">{view.temperature.heaterRange}</p>}
              <p className="field-help">{view.stepText}</p>
            </section>
            <PlantOptionalSettings
              summaries={view.summaries}
              active={optionalDestination}
              onActiveChange={setOptionalDestination}
            />
            {optionalDestination && (
              <div data-plant-optional-editor={optionalDestination}>
                {optionalDestination === "actuator" && (
                  <PlantActuatorEditor
                    value={editor.actuator ?? {}}
                    fields={tables.actuatorFields}
                    issues={issues}
                    onChange={(actuator) => change({ ...editor, actuator })}
                  />
                )}
                {optionalDestination === "signals" && (
                  <PlantSignalEngineeringEditor
                    draft={editor}
                    rows={view.signals}
                    issues={issues}
                    onChange={(next) => change({ ...editor, ...next })}
                  />
                )}
                {optionalDestination === "realism" && (
                  <PlantImperfectionsEditor
                    rows={editor.uncertainties ?? []}
                    facts={view.effects}
                    tables={tables}
                    parameters={view.parameters}
                    issues={issues}
                    activeIndex={activeEffectIndex}
                    onActiveIndexChange={setActiveEffectIndex}
                    onChange={(uncertainties) => change({ ...editor, uncertainties })}
                    onAction={run}
                  />
                )}
                {optionalDestination === "scenarios" && (
                  <PlantScenarioEventsEditor
                    rows={editor.scenarioEvents ?? []}
                    facts={view.events}
                    kinds={tables.scenarioEventKinds}
                    parameters={view.parameters}
                    issues={issues}
                    onChange={(scenarioEvents) => change({ ...editor, scenarioEvents })}
                    onAction={run}
                  />
                )}
              </div>
            )}
            <details
              data-plant-technical-details
              className="plant-section"
              open={technicalOpen}
              onToggle={(event) => setTechnicalOpen(event.currentTarget.open)}
            >
              <summary>Name in the project, description, on or off</summary>
              <label className="field">
                <span className="plant-label">ID</span>
                <input
                  name="plant-id"
                  value={editor.plantId}
                  aria-invalid={Boolean(issueFor("id"))}
                  aria-describedby={issueFor("id") ? "plant-id-error" : undefined}
                  onChange={(event) => change({ ...editor, plantId: event.target.value })}
                  className="input mono"
                />
                {issueFor("id") && (
                  <span id="plant-id-error" data-field-error="plant-id" className="field-error">
                    {issueFor("id")?.message}
                  </span>
                )}
              </label>
              <label className="field">
                <span className="plant-label">Description</span>
                <textarea
                  name="plant-description"
                  value={editor.description}
                  rows={2}
                  onChange={(event) => change({ ...editor, description: event.target.value })}
                  className="input"
                />
              </label>
              <label className="plant-check">
                <input
                  name="plant-enabled"
                  type="checkbox"
                  checked={editor.enabled}
                  onChange={(event) => change({ ...editor, enabled: event.target.checked })}
                />
                Runs with the program
              </label>
            </details>
          </div>
        </div>
      )}
      <footer className="plant-foot">
        {children}
        <div data-plant-validation-summary tabIndex={-1} role="status" className="plant-verdict">
          {view === undefined ? null : valid ? (
            <span>Ready to save.</span>
          ) : !current && validationItems.length === 0 ? (
            <span>{failure ?? "Checking…"}</span>
          ) : (
            validationItems[0] && (
              <button
                type="button"
                className="link"
                data-plant-focus-first-error
                onClick={() => focusValidationItem(validationItems[0])}
              >
                {validationItems[0].message}
                {validationItems.length > 1 && ` (and ${validationItems.length - 1} more)`}
              </button>
            )
          )}
        </div>
        <button type="button" className="button" onClick={onCancel}>
          Cancel
        </button>
        <button
          type="button"
          className="button primary"
          disabled={!canSave}
          onClick={() => answer && onSave(answer.candidate)}
        >
          {saving ? "Saving…" : "Save"}
        </button>
      </footer>
    </>
  );
}
