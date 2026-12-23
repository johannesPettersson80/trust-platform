// The settings of an item (specification 25 §5.9): one section at a time, each setting with its name
// and its value, and what it means while the user is at it. Rust gives the settings, their words
// and their problems, and writes them; this side shows them.

import React from "react";
import {
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  Info,
  LoaderCircle,
  Plus,
  RotateCcw,
  Search,
  Trash2,
  Undo2,
} from "lucide-react";

import { Actions } from "./ActionButton";
import type { Bridge } from "./bridge";
import { ValueInput } from "./Field";
import { Parts } from "./look";
import { findSettings, keyOf, type Settings, type SettingsDrafts, useSettings } from "./settings";
import type { Setting, SettingsProblem, SettingsSection } from "./settingsTypes";
import type { Action } from "./types";

/** From this many settings on, a search helps more than it takes room. */
const MANY = 9;

/** What a part of the view needs: the settings, and the section that its settings are in. */
interface Part {
  settings: Settings;
  section: SettingsSection;
}

export function SettingsView({
  bridge,
  item,
  drafts,
  find,
  onWritten,
  onAction,
}: {
  bridge: Bridge;
  /** The item; absent for the project itself. */
  item?: string;
  drafts: SettingsDrafts;
  /** The setting that brought the user here. */
  find?: string;
  onWritten: (item?: string) => void;
  onAction: (action: Action) => void;
}) {
  const settings = useSettings(bridge, item, drafts, onWritten);
  const { answer, draft, arrange } = settings;
  const root = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    if (find !== undefined) {
      arrange({ query: find });
    }
    // Only a new request to find something changes what the user looks at.
  }, [find]);
  if (answer === undefined) {
    return settings.trouble === undefined ? (
      <p className="working" role="status">
        Reading the settings…
      </p>
    ) : (
      <p className="notice" data-tone="error" role="alert">
        {settings.trouble}
      </p>
    );
  }
  const only = answer.sections.length === 1 ? answer.sections[0] : undefined;
  const section = only ?? answer.sections.find(({ id }) => id === draft.section);
  const searching = draft.query.trim() !== "";
  const many = only === undefined || count(only.nodes) >= MANY;
  return (
    <div
      ref={root}
      className="settings"
      onKeyDown={(event) => {
        if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
          event.preventDefault();
          if (canSave(settings)) {
            settings.save();
          }
        } else if (event.key === "Escape" && (searching || (section !== undefined && only === undefined))) {
          // Escape leaves what the user went into last, not the whole panel.
          event.preventDefault();
          arrange(searching ? { query: "" } : { section: undefined });
        }
      }}
    >
      {many && (
        <label className="find-setting">
          <Search size={14} aria-hidden="true" />
          <input
            className="input"
            type="search"
            placeholder="Find a setting"
            aria-label="Find a setting"
            value={draft.query}
            onChange={(event) => arrange({ query: event.target.value })}
          />
        </label>
      )}
      {settings.trouble !== undefined && (
        <p className="notice" data-tone="error" role="alert">
          {settings.trouble}
        </p>
      )}
      {settings.problems.map(({ document, text }) => (
        <p key={`${document}-${text}`} className="notice" data-tone="error" role="alert">
          {document === "" ? text : `${document}: ${text}`}
        </p>
      ))}
      {searching ? (
        <Found settings={settings} />
      ) : section === undefined ? (
        <Sections settings={settings} />
      ) : (
        <>
          {only === undefined && (
            <header className="section-head">
              <button
                type="button"
                className="quiet-icon"
                aria-label="All settings"
                title="All settings"
                onClick={() => arrange({ section: undefined })}
              >
                <ChevronLeft size={18} aria-hidden="true" />
              </button>
              <div>
                <h3>{section.title}</h3>
                {section.help !== undefined && <p>{section.help}</p>}
              </div>
            </header>
          )}
          <Rows settings={settings} section={section} nodes={section.nodes} at={section.id} />
        </>
      )}
      <SaveBar settings={settings} root={root} onAction={onAction} />
    </div>
  );
}

/** The sections of an item with many settings, each with what it holds now. */
function Sections({ settings }: { settings: Settings }) {
  const { answer, arrange } = settings;
  const groups = new Map<string, SettingsSection[]>();
  for (const section of answer?.sections ?? []) {
    const group = section.group ?? "";
    groups.set(group, [...(groups.get(group) ?? []), section]);
  }
  return (
    <>
      {[...groups].map(([group, sections]) => (
        <section key={group} className="setting-group">
          {group !== "" && <h3>{group}</h3>}
          <div className="setting-list">
            {sections.map((section) => (
              <button
                key={section.id}
                type="button"
                className="setting-line"
                onClick={() => arrange({ section: section.id })}
              >
                <span className="setting-label">
                  {section.title}
                  <Marks settings={settings} section={section} nodes={section.nodes} />
                </span>
                <Parts className="setting-summary" line={section.summary} />
                <ChevronRight size={15} aria-hidden="true" />
              </button>
            ))}
          </div>
        </section>
      ))}
      {answer?.choose_registry === true && (
        <button type="button" className="button flat" onClick={settings.chooseRegistry}>
          Open the settings of a package registry…
        </button>
      )}
    </>
  );
}

/** Says at something closed that it holds a change or a problem. */
function Marks({ settings, section, nodes }: Part & { nodes: Setting[] }) {
  const all = flat(nodes);
  if (all.some((setting) => settings.problemOf(section, setting) !== undefined)) {
    return <CircleAlert className="mark-problem" size={14} aria-label="Needs a correction" />;
  }
  return all.some((setting) => settings.isChanged(section, setting)) ? (
    <span className="mark-changed" role="img" aria-label="Changed" />
  ) : null;
}

/** What the search finds, wherever it is, ready to be changed. */
function Found({ settings }: { settings: Settings }) {
  const found = findSettings(settings.answer?.sections ?? [], settings.draft.query);
  if (found.length === 0) {
    return <p className="empty">No setting has this in its name or its description.</p>;
  }
  const shown = found.slice(0, 40);
  return (
    <div className="setting-list">
      {shown.map(({ section, setting, within }) => (
        <Row
          key={keyOf(section.document, setting.id)}
          settings={settings}
          section={section}
          setting={setting}
          place={[section.title, ...within].filter(Boolean).join(" › ")}
        />
      ))}
      {found.length > shown.length && (
        <p className="setting-note">{`${found.length - shown.length} more. Type more of the name.`}</p>
      )}
    </div>
  );
}

/** The settings of a section, an entry or a group: the usual ones, then the others on request. */
function Rows({
  settings,
  section,
  nodes,
  at,
}: Part & {
  nodes: Setting[];
  /** What the settings belong to. */
  at: string;
}) {
  const more = `more:${at}`;
  const applies = nodes.filter((node) => means(settings, section, node, nodes));
  const usual = applies.filter((node) => !node.advanced);
  const others = applies.filter((node) => node.advanced);
  const open =
    settings.draft.open[more] ??
    others.some((node) => flat([node]).some((part) => settings.problemOf(section, part)));
  const draw = (node: Setting) => (
    <Node key={node.id} settings={settings} section={section} setting={node} />
  );
  return (
    <>
      {usual.length > 0 && <div className="setting-list">{usual.map(draw)}</div>}
      {others.length > 0 && (
        <>
          <button
            type="button"
            className="more-settings"
            aria-expanded={open}
            onClick={() =>
              settings.arrange({ open: { ...settings.draft.open, [more]: !open } })
            }
          >
            <ChevronRight size={14} aria-hidden="true" />
            More settings
            <Marks settings={settings} section={section} nodes={others} />
          </button>
          {open && <div className="setting-list">{others.map(draw)}</div>}
        </>
      )}
    </>
  );
}

function Node(part: Part & { setting: Setting }) {
  switch (part.setting.kind) {
    case "list":
    case "map":
      return <Entries {...part} />;
    case "entry":
    case "group":
      return <Foldout {...part} />;
    default:
      return <Row {...part} />;
  }
}

/** The entries of a list, or of a table of names, and the button that adds one. */
function Entries({ settings, section, setting }: Part & { setting: Setting }) {
  const [naming, setNaming] = React.useState<string | undefined>(undefined);
  const entries = setting.nodes ?? [];
  const problem = settings.problemOf(section, setting);
  const add = (name?: string) => {
    settings.restructure(section, setting.id, "add", name);
    setNaming(undefined);
  };
  return (
    <div className="setting-entries">
      <div className="setting-entries-head">
        <strong>{setting.label}</strong>
        <Help text={setting.help} />
      </div>
      {entries.map((entry) => (
        <Node key={entry.id} settings={settings} section={section} setting={entry} />
      ))}
      {problem !== undefined && <p className="field-error">{problem}</p>}
      {naming === undefined ? (
        <button
          type="button"
          className="button small"
          onClick={() => (setting.names === undefined ? add() : setNaming(""))}
        >
          <Plus size={14} aria-hidden="true" />
          {setting.add ?? "Add"}
        </button>
      ) : (
        <form
          className="setting-name"
          onSubmit={(event) => {
            event.preventDefault();
            if (naming.trim() !== "") {
              add(naming.trim());
            }
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.preventDefault();
              event.stopPropagation();
              setNaming(undefined);
            }
          }}
        >
          <input
            className="input"
            autoFocus
            spellCheck={false}
            placeholder={setting.names || "Name"}
            aria-label={setting.names || "Name"}
            value={naming}
            onChange={(event) => setNaming(event.target.value)}
          />
          <button type="submit" className="button" disabled={naming.trim() === ""}>
            Add
          </button>
          <button type="button" className="button" onClick={() => setNaming(undefined)}>
            Cancel
          </button>
        </form>
      )}
    </div>
  );
}

/** An entry of a list, or settings with a heading of their own, which open in place. */
function Foldout({ settings, section, setting }: Part & { setting: Setting }) {
  const nodes = setting.nodes ?? [];
  const key = keyOf(section.document, setting.id);
  const { open } = settings.draft;
  const shows =
    open[key] ??
    // Something that the user just added, or that must be corrected, is open.
    (nodes.some((node) => settings.problemOf(section, node) !== undefined) ||
      (setting.kind === "entry" && setting.summary === undefined));
  return (
    <div className="setting-fold" data-kind={setting.kind} data-open={shows}>
      <div className="setting-fold-head">
        <button
          type="button"
          className="setting-line"
          aria-expanded={shows}
          onClick={() => settings.arrange({ open: { ...open, [key]: !shows } })}
        >
          <ChevronRight size={14} aria-hidden="true" />
          <span className="setting-label">
            {setting.label}
            {!shows && <Marks settings={settings} section={section} nodes={nodes} />}
          </span>
          {!shows && <Parts className="setting-summary" line={setting.summary} />}
        </button>
        {setting.kind === "entry" && (
          <button
            type="button"
            className="quiet-icon"
            aria-label={`Remove ${setting.label}`}
            title="Remove"
            onClick={() => settings.restructure(section, setting.id, "remove")}
          >
            <Trash2 size={14} aria-hidden="true" />
          </button>
        )}
      </div>
      {shows && (
        <div className="setting-fold-body">
          <Rows settings={settings} section={section} nodes={nodes} at={key} />
        </div>
      )}
    </div>
  );
}

/** One setting: its name at the left, its value at the right, its help while the user is at it. */
function Row({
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
  const [helped, setHelped] = React.useState(false);
  const { kind, label, help, unit } = setting;
  const value = settings.valueOf(section, setting);
  const problem = settings.problemOf(section, setting);
  const changed = settings.isChanged(section, setting);
  const inList = label === "";
  const name = inList ? setting.key.split(".").slice(-2, -1).join("") : label;
  const [helpId, errorId] = [`${id}-help`, `${id}-error`];
  const described =
    [problem === undefined ? "" : errorId, help === undefined ? "" : helpId].filter(Boolean).join(" ") ||
    undefined;
  const choice = setting.choices?.find((one) => one.value === (value || setting.default));
  const wide = kind === "choice" && (setting.choices ?? []).length <= 3 && widthOf(setting) > 24;
  return (
    <div
      className="setting"
      data-invalid={problem !== undefined}
      data-changed={changed}
      data-wide={wide}
      data-helped={helped}
      data-key={setting.key}
    >
      {place !== undefined && <span className="setting-place">{place}</span>}
      {!inList && (
        <div className="setting-label">
          <label htmlFor={id}>{label}</label>
          {help !== undefined && (
            <button
              type="button"
              className="quiet-icon help"
              aria-label={`What ${label} means`}
              aria-expanded={helped}
              onClick={() => setHelped(!helped)}
            >
              <Info size={13} aria-hidden="true" />
            </button>
          )}
        </div>
      )}
      <div className="setting-value" data-kind={kind}>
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
          <>
            {setting.removable && !setting.required && !inList && (
              <button
                type="button"
                className="quiet-icon reset"
                aria-label={`Use the default for ${label}`}
                title={
                  setting.default === undefined
                    ? "Take this setting out"
                    : `Use the default: ${withUnit(shownDefault(setting), unit)}`
                }
                onClick={() => settings.restructure(section, setting.id, "remove")}
              >
                <RotateCcw size={13} aria-hidden="true" />
              </button>
            )}
            <ValueInput
              id={id}
              kind={kind === "number" || kind === "boolean" || kind === "choice" ? kind : "text"}
              value={
                kind === "boolean"
                  ? (value || setting.default) === "true"
                  : kind === "choice"
                    ? value || (setting.default ?? "")
                    : value
              }
              options={setting.choices ?? []}
              placeholder={shownDefault(setting) || (setting.required ? "" : "Not set")}
              name={inList ? name : undefined}
              described={described}
              invalid={problem !== undefined}
              onChange={(next) => settings.set(section, setting, String(next))}
            />
            {unit !== undefined && <span className="unit">{unit}</span>}
            {inList && (
              <button
                type="button"
                className="quiet-icon"
                aria-label={`Remove ${value || name}`}
                title="Remove"
                onClick={() => settings.restructure(section, setting.id, "remove")}
              >
                <Trash2 size={14} aria-hidden="true" />
              </button>
            )}
          </>
        )}
      </div>
      {problem !== undefined && (
        <p id={errorId} className="field-error" role="alert">
          {problem}
        </p>
      )}
      {(help !== undefined || choice?.help !== undefined) && (
        <p id={helpId} className="setting-help">
          {[choice?.help, help].filter(Boolean).join(" ")}
          <code>{setting.key}</code>
        </p>
      )}
    </div>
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

/** What a list is for, on request. */
function Help({ text }: { text?: string }) {
  const [shown, setShown] = React.useState(false);
  if (text === undefined) {
    return null;
  }
  return (
    <>
      <button
        type="button"
        className="quiet-icon help"
        aria-label="What this means"
        aria-expanded={shown}
        onClick={() => setShown(!shown)}
      >
        <Info size={13} aria-hidden="true" />
      </button>
      {shown && <p className="setting-help shown">{text}</p>}
    </>
  );
}

/** How many changes wait, the save, and after it what puts them into use and the way back. */
function SaveBar({
  settings,
  root,
  onAction,
}: {
  settings: Settings;
  root: React.RefObject<HTMLDivElement | null>;
  onAction: (action: Action) => void;
}) {
  const { answer, asking, draft, saving, saved, undone } = settings;
  const changes = new Set(draft.changes.map(({ document, id }) => keyOf(document, id))).size;
  if (changes === 0 && saved === undefined && undone === undefined) {
    return null;
  }
  if (changes === 0) {
    return (
      <footer className="save-bar" role="status" data-tone={undone?.ok === false ? "error" : "ok"}>
        <p>{undone === undefined ? answer?.effect : undone.text}</p>
        <div className="form-buttons">
          {undone === undefined && (
            <>
              <strong>Saved</strong>
              {saved?.undo !== undefined && (
                <button type="button" className="button" onClick={settings.undo}>
                  <Undo2 size={14} aria-hidden="true" />
                  {saved.undo.label}
                </button>
              )}
            </>
          )}
          <span className="spacer" />
          <Actions
            actions={saved?.next ?? []}
            className="row"
            onAction={(action) => {
              settings.settle();
              onAction(action);
            }}
          />
        </div>
      </footer>
    );
  }
  const wrong = answer?.problems.find((problem) => problem.id !== undefined);
  const question = answer?.asks;
  if (asking && question !== undefined && canSave(settings)) {
    return (
      <footer className="save-bar">
        <div className="question" role="group" aria-label="Save">
          <p>{question.text}</p>
          <div className="row">
            <button
              type="button"
              className="button primary"
              autoFocus
              onClick={() => settings.save(true)}
            >
              {question.confirm}
            </button>
            <button type="button" className="button" onClick={settings.keepEditing}>
              {question.cancel}
            </button>
          </div>
        </div>
      </footer>
    );
  }
  return (
    <footer className="save-bar">
      {wrong !== undefined ? (
        <button type="button" className="link problem-link" onClick={() => reveal(settings, wrong, root.current)}>
          <CircleAlert size={14} aria-hidden="true" />
          {whatIsWrong(settings, wrong)}
        </button>
      ) : (
        <p role="status">{undone?.text ?? answer?.effect}</p>
      )}
      <div className="form-buttons">
        <span>{changes === 1 ? "1 change" : `${changes} changes`}</span>
        <span className="spacer" />
        <button type="button" className="button" disabled={saving} onClick={settings.discard}>
          Discard
        </button>
        <button
          type="button"
          className="button primary"
          disabled={!canSave(settings)}
          aria-busy={saving}
          onClick={() => settings.save()}
        >
          {saving && <LoaderCircle size={15} aria-hidden="true" />}
          Save
        </button>
      </div>
    </footer>
  );
}

function canSave({ answer, draft, saving }: Settings): boolean {
  return !saving && draft.changes.length > 0 && !(answer?.problems.some(({ id }) => id !== undefined) ?? true);
}

/** What a refused setting needs, after its name: the setting itself may be out of sight. */
function whatIsWrong({ answer }: Settings, { document, id, text }: SettingsProblem): string {
  const sections = answer?.sections.filter((section) => section.document === document) ?? [];
  const label = sections.flatMap(({ nodes }) => flat(nodes)).find((node) => node.id === id)?.label;
  return label === undefined ? text : `${label}: ${text}`;
}

/** Opens the section of the setting that a reader refused, and brings the setting into view. */
function reveal(
  settings: Settings,
  problem: { document: string; id?: string },
  root: HTMLElement | null,
): void {
  const holds = (section: SettingsSection) =>
    section.document === problem.document && flat(section.nodes).some(({ id }) => id === problem.id);
  const section = settings.answer?.sections.find(holds);
  if (section === undefined) {
    return;
  }
  const open = { ...settings.draft.open };
  const path = (nodes: Setting[], at: string): boolean =>
    nodes.some((node) => {
      const key = keyOf(section.document, node.id);
      if (node.id !== problem.id && !path(node.nodes ?? [], key)) {
        return false;
      }
      open[key] = true;
      if (node.advanced) {
        open[`more:${at}`] = true;
      }
      return true;
    });
  path(section.nodes, section.id);
  settings.arrange({ section: section.id, query: "", open });
  window.setTimeout(() => {
    const row = root?.querySelector<HTMLElement>('.setting[data-invalid="true"]');
    row?.scrollIntoView({ block: "center" });
    row?.querySelector<HTMLElement>("input, select, button.choice, textarea")?.focus();
  }, 0);
}

/** Whether a setting means anything now: another one beside it can make it meaningless. */
function means(settings: Settings, section: SettingsSection, node: Setting, beside: Setting[]): boolean {
  const rule = node.visible_when;
  if (rule === undefined || settings.problemOf(section, node) !== undefined) {
    return true;
  }
  const other = beside.find(({ id }) => id === rule.id);
  return (
    other === undefined ||
    rule.equals.includes(settings.valueOf(section, other) || (other.default ?? ""))
  );
}

function flat(nodes: Setting[]): Setting[] {
  return nodes.flatMap((node) => [node, ...flat(node.nodes ?? [])]);
}

function count(nodes: Setting[]): number {
  return flat(nodes).filter(({ kind }) => kind !== "group" && kind !== "entry").length;
}

function widthOf({ choices }: Setting): number {
  return (choices ?? []).reduce((width, { label }) => width + label.length + 2, 0);
}

function shownDefault(setting: Setting): string {
  const { default: value = "" } = setting;
  return setting.choices?.find((one) => one.value === value)?.label ?? value;
}

function withUnit(text: string, unit: string | undefined): string {
  return unit === undefined ? text : `${text} ${unit}`;
}
