// One setting on the settings page (specification 25 §5.9): its name, its value, the sentence that says what
// it does, and why its value was refused. More about it, and its key in the file, open at its name.

import React from "react";
import { Info, RotateCcw, Trash2 } from "lucide-react";

import { fitSideBySide, Suggestions, ValueInput } from "./Field";
import { keyOf, type Settings } from "./settings";
import type { Setting, SettingsSection } from "./settingsTypes";

/** The most characters of a text that stands beside the name of its setting; a longer one has a line of its own. */
const BESIDE_ITS_NAME = 20;

/** What a part of the page needs: the settings, and the section that its settings are in. */
export interface Part {
  settings: Settings;
  section: SettingsSection;
}

/** The setting that the user was led to, by its name on the page. */
export const Sought = React.createContext<string | undefined>(undefined);

/** Marks what a setting is drawn as, so that the page can lead to it. */
export function useMark(section: SettingsSection, setting: Setting) {
  const name = keyOf(section.document, setting.id);
  return { "data-setting": name, "data-sought": React.useContext(Sought) === name || undefined };
}

/** The name of a setting with the button that says more about it: where it stands in the file, and what a
 *  sentence cannot say. */
export function About({
  setting,
  children,
}: {
  setting: Setting;
  /** The name. */
  children: React.ReactNode;
}) {
  const [open, setOpen] = React.useState(false);
  const { details, key, label } = setting;
  return (
    <>
      <div className="setting-label">
        {children}
        <button
          type="button"
          className="quiet-icon help"
          aria-label={`More about ${label}`}
          title="More about it"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          <Info size={13} aria-hidden="true" />
        </button>
      </div>
      {open && (
        <div className="setting-details">
          {details !== undefined && <p>{details}</p>}
          <code>{key}</code>
        </div>
      )}
    </>
  );
}

/** One setting: its name at the left, its value at the right, and below them what it does. */
export function Row({
  settings,
  section,
  setting,
  place,
}: Part & {
  setting: Setting;
  /** Where it is, when the search shows it. */
  place?: string;
}) {
  const id = React.useId();
  const mark = useMark(section, setting);
  const { kind, label, help, choices = [] } = setting;
  const value = settings.valueOf(section, setting);
  const problem = settings.problemOf(section, setting);
  const inList = label === "";
  const name = inList ? setting.key.split(".").slice(-2, -1).join("") : label;
  const choice = choices.find((one) => one.value === (value || setting.default));
  const says = [choice?.help, help].filter(Boolean).join(" ");
  const [helpId, errorId] = [`${id}-help`, `${id}-error`];
  // Decided once: the row does not change its shape while the user types.
  const [long] = React.useState(() => kind === "text" && value.length > BESIDE_ITS_NAME);
  const described =
    [problem === undefined ? "" : errorId, says === "" ? "" : helpId].filter(Boolean).join(" ") || undefined;
  return (
    <div
      className="setting"
      {...mark}
      data-kind={kind}
      data-invalid={problem !== undefined}
      data-changed={settings.isChanged(section, setting)}
      data-wide={long || (kind === "choice" && takesALine(choices))}
    >
      {place !== undefined && <span className="setting-place">{place}</span>}
      {!inList && (
        <About setting={setting}>
          <label htmlFor={id}>{label}</label>
        </About>
      )}
      <div className="setting-value">
        {kind === "secret" ? (
          <Secret
            id={id}
            name={name}
            described={described}
            settings={settings}
            section={section}
            setting={setting}
          />
        ) : (
          <Value
            id={id}
            name={inList ? name : undefined}
            described={described}
            invalid={problem !== undefined}
            settings={settings}
            section={section}
            setting={setting}
          />
        )}
      </div>
      {kind === "text" && (
        <Suggestions
          options={choices}
          value={value}
          onChoose={(next) => settings.set(section, setting, next)}
        />
      )}
      {problem !== undefined && (
        <p id={errorId} className="field-error" role="alert">
          {problem}
        </p>
      )}
      {says !== "" && (
        <p id={helpId} className="setting-help">
          {says}
        </p>
      )}
    </div>
  );
}

/** Whether choices that stand side by side leave no room for the name beside them. */
function takesALine(choices: { label: string }[]): boolean {
  const width = choices.reduce((sum, { label }) => sum + label.length + 3, 0);
  return fitSideBySide(choices) && width > 24;
}

/** The value, with the way back to the default, or out of its list. */
function Value({
  id,
  name,
  described,
  invalid,
  settings,
  section,
  setting,
}: Part & {
  id: string;
  /** Its name, when nothing beside it says it. */
  name?: string;
  described?: string;
  invalid: boolean;
  setting: Setting;
}) {
  const { kind, label, unit, default: usual = "" } = setting;
  const value = settings.valueOf(section, setting);
  const inList = name !== undefined;
  const shown = setting.choices?.find((one) => one.value === usual)?.label ?? usual;
  const takeOut = () => settings.restructure(section, setting.id, "remove");
  return (
    <>
      {setting.removable && !setting.required && !inList && (
        <button
          type="button"
          className="quiet-icon reset"
          aria-label={`Use the default for ${label}`}
          title={
            setting.default === undefined
              ? "Take this setting out"
              : `Use the default: ${[shown, unit].filter(Boolean).join(" ")}`
          }
          onClick={takeOut}
        >
          <RotateCcw size={13} aria-hidden="true" />
        </button>
      )}
      <ValueInput
        id={id}
        kind={kind === "number" || kind === "boolean" || kind === "choice" ? kind : "text"}
        value={
          kind === "boolean"
            ? (value || usual) === "true"
            : kind === "choice"
              ? value || usual
              : value
        }
        options={setting.choices ?? []}
        placeholder={shown || (setting.required ? "" : "Not set")}
        name={name}
        described={described}
        invalid={invalid}
        onChange={(next) => settings.set(section, setting, String(next))}
      />
      {unit !== undefined && <span className="unit">{unit}</span>}
      {inList && (
        <button
          type="button"
          className="quiet-icon"
          aria-label={`Remove ${value || name}`}
          title="Remove"
          onClick={takeOut}
        >
          <Trash2 size={14} aria-hidden="true" />
        </button>
      )}
    </>
  );
}

/** A credential: whether one is stored, and a way to replace or remove it. It is never shown. */
function Secret({
  id,
  name,
  described,
  settings,
  section,
  setting,
}: Part & { id: string; name: string; described?: string; setting: Setting }) {
  const changed = settings.isChanged(section, setting);
  const [replacing, setReplacing] = React.useState(false);
  if (setting.present && !changed && !replacing) {
    return (
      <span className="secret-saved">
        <span>Saved</span>
        <button
          type="button"
          id={id}
          className="link"
          aria-label={`Replace ${name}`}
          onClick={() => setReplacing(true)}
        >
          Replace
        </button>
        {setting.removable && (
          <button
            type="button"
            className="link"
            aria-label={`Remove ${name}`}
            onClick={() => settings.restructure(section, setting.id, "remove")}
          >
            Remove
          </button>
        )}
      </span>
    );
  }
  return (
    <ValueInput
      id={id}
      kind="secret"
      value={settings.valueOf(section, setting)}
      options={[]}
      placeholder={setting.present ? "Type the new one" : "Not set"}
      described={described}
      invalid={settings.problemOf(section, setting) !== undefined}
      name={name}
      onChange={(next) => settings.set(section, setting, String(next))}
    />
  );
}
