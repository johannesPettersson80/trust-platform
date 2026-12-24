// The settings of an item (specification 25 §5.9): one section at a time, each setting with its name, its
// value and a sentence that says what it does. Rust gives the settings, their words and their problems, and
// writes them; this side shows them.

import React from "react";
import {
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  Info,
  LoaderCircle,
  Plus,
  Search,
  Trash2,
  Undo2,
} from "lucide-react";

import { Actions } from "./ActionButton";
import type { Bridge } from "./bridge";
import { About, type Part, Row, Sought, useMark } from "./SettingRow";
import { findSettings, keyOf, type Settings, type SettingsDrafts, useSettings } from "./settings";
import type { Setting, SettingsProblem, SettingsSection } from "./settingsTypes";
import type { Action } from "./types";

/** From this many settings on, a search helps more than it takes room. */
const MANY = 9;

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
  /** The key of the setting that the user is led to. */
  find?: string;
  onWritten: (item?: string) => void;
  onAction: (action: Action) => void;
}) {
  const settings = useSettings(bridge, item, drafts, onWritten);
  const { answer, draft, arrange } = settings;
  const root = React.useRef<HTMLDivElement>(null);
  const [sought, setSought] = React.useState<string | undefined>(undefined);
  /** What was looked for and shown, so that only a new request changes what the user looks at. */
  const led = React.useRef<string | undefined>(undefined);
  React.useEffect(() => {
    if (find === undefined || answer === undefined || led.current === find) {
      return;
    }
    led.current = find;
    const place = placeOf(answer.sections, find);
    if (place === undefined) {
      arrange({ query: find });
    } else {
      setSought(keyOf(place.document, place.id));
      reveal(settings, place, root.current);
    }
  }, [find, answer]);
  if (answer === undefined) {
    return settings.trouble === undefined ? (
      <p className="working" role="status">
        Reading the settings…
      </p>
    ) : (
      <p className="info" role="alert">
        <Info size={15} aria-hidden="true" />
        <span>{settings.trouble}</span>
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
      <Sought.Provider value={sought}>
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
      </Sought.Provider>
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
                <Summary text={section.summary} />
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

/** What something closed holds now, in one line. */
function Summary({ text }: { text?: string }) {
  return (
    <span className="setting-summary" title={text}>
      {text}
    </span>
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
  const applies = nodes.filter((node) => means(settings, section, node));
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
    <div className="setting-entries" {...useMark(section, setting)}>
      <About setting={setting}>
        <strong>{setting.label}</strong>
      </About>
      {setting.help !== undefined && <p className="setting-help">{setting.help}</p>}
      {entries.length === 0 && setting.summary !== undefined && (
        <p className="setting-note">{setting.summary}</p>
      )}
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
    <div
      className="setting-fold"
      data-kind={setting.kind}
      data-open={shows}
      {...useMark(section, setting)}
    >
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
          {!shows && <Summary text={setting.summary} />}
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
          {setting.help !== undefined && <p className="setting-help">{setting.help}</p>}
          <Rows settings={settings} section={section} nodes={nodes} at={key} />
        </div>
      )}
    </div>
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
  const wrong = refused(settings);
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

function canSave(settings: Settings): boolean {
  const { answer, draft, saving } = settings;
  return answer !== undefined && !saving && draft.changes.length > 0 && refused(settings) === undefined;
}

/** The setting that holds the changes up. A mistake in another file of the project does not. */
function refused({ answer, draft }: Settings): SettingsProblem | undefined {
  return answer?.problems.find(
    ({ document, id }) => id !== undefined && draft.changes.some((change) => change.document === document),
  );
}

/** What a refused setting needs, after its name: the setting itself may be out of sight. */
function whatIsWrong({ answer }: Settings, { document, id, text }: SettingsProblem): string {
  const sections = answer?.sections.filter((section) => section.document === document) ?? [];
  const label = sections.flatMap(({ nodes }) => flat(nodes)).find((node) => node.id === id)?.label;
  return label === undefined || text.startsWith(label) ? text : `${label}: ${text}`;
}

/** Where the setting with this key is: its own key, or the end of one that says more, such as `address` for
 *  `params.address`. */
function placeOf(sections: SettingsSection[], key: string): { document: string; id: string } | undefined {
  const all = sections.flatMap(({ document, nodes }) =>
    flat(nodes).map((node) => ({ document, id: node.id, key: node.key })),
  );
  return all.find((node) => node.key === key) ?? all.find((node) => node.key.endsWith(`.${key}`));
}

/** Opens everything around a setting, and brings it into view. */
function reveal(
  settings: Settings,
  sought: { document: string; id?: string },
  root: HTMLElement | null,
): void {
  const holds = (section: SettingsSection) =>
    section.document === sought.document && flat(section.nodes).some(({ id }) => id === sought.id);
  const section = settings.answer?.sections.find(holds);
  if (section === undefined) {
    return;
  }
  const open = { ...settings.draft.open };
  const path = (nodes: Setting[], at: string): boolean =>
    nodes.some((node) => {
      const key = keyOf(section.document, node.id);
      if (node.id !== sought.id && !path(node.nodes ?? [], key)) {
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
  const name = CSS.escape(keyOf(section.document, sought.id ?? ""));
  window.setTimeout(() => {
    const row = root?.querySelector<HTMLElement>(`[data-setting="${name}"]`);
    row?.scrollIntoView({ block: "center" });
    row?.querySelector<HTMLElement>("input, select, textarea, .setting-value button")?.focus();
  }, 0);
}

/** Whether a setting means anything now: the value of another one in its section can take its meaning. */
function means(settings: Settings, section: SettingsSection, node: Setting): boolean {
  const rule = node.visible_when;
  if (rule === undefined || settings.problemOf(section, node) !== undefined) {
    return true;
  }
  const other = flat(section.nodes).find(({ id }) => id === rule.id);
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
