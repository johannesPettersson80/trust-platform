// One setting (specification 25 §5.4 and §5.9): its name, its input, what it means and, when Rust
// refused its value, why. Every input is tied to its name, its help and its error, so that a
// screen reader reads them together.

import React from "react";
import { Eye, EyeOff } from "lucide-react";

import type { FieldKind, FieldOption } from "./formTypes";

/** Up to this many choices are shown side by side. */
const SIDE_BY_SIDE = 3;

/** A value as the text of its input. */
export function textOf(value: unknown): string {
  if (value === undefined || value === null) {
    return "";
  }
  return typeof value === "object" ? JSON.stringify(value, null, 2) : String(value);
}

interface InputProps {
  id: string;
  kind: FieldKind;
  value: unknown;
  options: FieldOption[];
  placeholder?: string;
  disabled?: boolean;
  /** The ids of the texts that describe the input. */
  described?: string;
  invalid?: boolean;
  /** The input's name, when no visible label names it. */
  name?: string;
  onChange: (value: unknown) => void;
}

/** The input of a value, by its kind. */
export function ValueInput({
  id,
  kind,
  value,
  options,
  placeholder,
  disabled = false,
  described,
  invalid = false,
  name,
  onChange,
}: InputProps) {
  const [shown, setShown] = React.useState(false);
  const common = {
    id,
    disabled,
    "aria-describedby": described,
    "aria-invalid": invalid || undefined,
    "aria-label": name,
  };
  switch (kind) {
    case "boolean":
      return (
        <span className="switch">
          <input
            {...common}
            type="checkbox"
            role="switch"
            checked={value === true}
            onChange={(event) => onChange(event.target.checked)}
          />
          <span aria-hidden="true" />
        </span>
      );
    case "choice":
      if (options.length <= SIDE_BY_SIDE && options.every((option) => option.label.length <= 16)) {
        return (
          <div
            id={id}
            className="segments choices"
            role="radiogroup"
            aria-label={name}
            aria-describedby={described}
          >
            {options.map((option) => (
              <button
                key={option.value}
                type="button"
                role="radio"
                disabled={disabled}
                aria-checked={textOf(value) === option.value}
                aria-pressed={textOf(value) === option.value}
                onClick={() => onChange(option.value)}
              >
                {option.label}
              </button>
            ))}
          </div>
        );
      }
      return (
        <select
          {...common}
          className="input"
          value={textOf(value)}
          onChange={(event) => onChange(event.target.value)}
        >
          {!options.some((option) => option.value === textOf(value)) && (
            <option value={textOf(value)}>{textOf(value)}</option>
          )}
          {options.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
      );
    case "secret":
      return (
        <span className="secret">
          <input
            {...common}
            className="input"
            type={shown ? "text" : "password"}
            autoComplete="off"
            spellCheck={false}
            value={textOf(value)}
            placeholder={placeholder}
            onChange={(event) => onChange(event.target.value)}
          />
          <button
            type="button"
            className="quiet-icon"
            aria-label={shown ? "Hide what I typed" : "Show what I typed"}
            onClick={() => setShown(!shown)}
          >
            {shown ? <EyeOff size={15} aria-hidden="true" /> : <Eye size={15} aria-hidden="true" />}
          </button>
        </span>
      );
    case "object":
      return (
        <textarea
          {...common}
          className="input mono"
          rows={5}
          spellCheck={false}
          value={textOf(value)}
          placeholder={placeholder}
          onChange={(event) => onChange(event.target.value)}
        />
      );
    default:
      return (
        <input
          {...common}
          className="input"
          type="text"
          inputMode={kind === "number" ? "decimal" : undefined}
          autoComplete="off"
          spellCheck={false}
          value={textOf(value)}
          placeholder={placeholder}
          onChange={(event) => onChange(event.target.value)}
        />
      );
  }
}

/** A setting with its name, its input, its help and its error. */
export function Field({
  id,
  label,
  required,
  help,
  error,
  mark,
  switchLike = false,
  children,
}: {
  id: string;
  label: string;
  required?: string;
  help?: string;
  error?: string;
  /** What stands beside the name, such as that the value differs from the default. */
  mark?: React.ReactNode;
  /** Whether the input stands beside its name. */
  switchLike?: boolean;
  children: (described: string | undefined) => React.ReactNode;
}) {
  const [helpId, errorId] = [`${id}-help`, `${id}-error`];
  const described =
    [error === undefined ? undefined : errorId, help === undefined || help === "" ? undefined : helpId]
      .filter(Boolean)
      .join(" ") || undefined;
  return (
    <div className="field" data-switch={switchLike} data-invalid={error !== undefined}>
      <div className="field-name">
        <label htmlFor={id}>{label}</label>
        {required !== undefined && <span className="required">{required}</span>}
        {mark}
      </div>
      {children(described)}
      {error !== undefined && (
        <p id={errorId} className="field-error" role="alert">
          {error}
        </p>
      )}
      {help !== undefined && help !== "" && (
        <p id={helpId} className="field-help">
          {help}
        </p>
      )}
    </div>
  );
}
