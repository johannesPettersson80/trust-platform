// One setting (specification 25 §5.9 and §5.14): its name, its input, what it means and, when Rust
// refused its value, why. Every input is tied to its name, its help and its error, so that a
// screen reader reads them together.

import React from "react";
import { Eye, EyeOff } from "lucide-react";

import type { FieldKind, FieldOption } from "./formTypes";

/** So many choices are shown side by side, as long as their words fit in one line. */
const SIDE_BY_SIDE = 3;
/** The most characters of all choices together, each counted with its margins. */
const IN_ONE_LINE = 34;

/** Whether the choices stand side by side in one line; more of them make a list. */
export function fitSideBySide(options: { label: string }[]): boolean {
  const width = options.reduce((sum, { label }) => sum + label.length + 3, 0);
  return options.length <= SIDE_BY_SIDE && width <= IN_ONE_LINE;
}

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
  /** Whether it shares its line with others, where choices have no room side by side. */
  narrow?: boolean;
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
  narrow = false,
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
    case "text":
      return (
        <TextInput
          {...common}
          value={textOf(value)}
          options={options}
          placeholder={placeholder}
          onChange={onChange}
        />
      );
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
      if (!narrow && fitSideBySide(options)) {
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
          {!options.some((option) => option.value === textOf(value)) &&
            (textOf(value) === "" ? (
              <option value="" disabled>
                Choose…
              </option>
            ) : (
              <option value={textOf(value)}>{textOf(value)}</option>
            ))}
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

/** A text field. A value that goes by a name among what the field offers, as the port `mock` does by `Without
 *  hardware`, is shown by that name, and what the user types takes its place. */
function TextInput({
  value,
  options,
  placeholder,
  onChange,
  ...common
}: Omit<React.ComponentProps<"input">, "value" | "onChange"> & {
  value: string;
  options: FieldOption[];
  onChange: (value: string) => void;
}) {
  const [state, setState] = React.useState<"away" | "here" | "typing">("away");
  const label = options.find((option) => option.value === value)?.label;
  const name = label === undefined || label.includes(value) ? undefined : label;
  const named = name !== undefined && state !== "typing";
  return (
    <input
      {...common}
      className="input"
      type="text"
      autoComplete="off"
      spellCheck={false}
      value={named ? (state === "here" ? "" : name) : value}
      placeholder={named ? name : placeholder}
      onFocus={() => setState("here")}
      onBlur={() => setState("away")}
      onChange={(event) => {
        setState("typing");
        onChange(event.target.value);
      }}
    />
  );
}

/** What a text field offers below it, beside anything else that the user types. */
export function Suggestions({
  options,
  value,
  disabled = false,
  onChoose,
}: {
  options: FieldOption[];
  /** The value of the field, which marks the one that it holds. */
  value?: unknown;
  disabled?: boolean;
  onChoose: (value: string) => void;
}) {
  if (options.length === 0) {
    return null;
  }
  return (
    <div className="suggestions">
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          className="button small"
          aria-pressed={value === undefined ? undefined : textOf(value) === option.value}
          disabled={disabled}
          onClick={() => onChoose(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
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
