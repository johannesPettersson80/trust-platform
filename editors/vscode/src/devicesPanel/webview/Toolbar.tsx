// The toolbar (specification 25 §5.11): the project, the search, the two views, and the two ways
// to get something new onto the canvas.

import React from "react";
import {
  Check,
  ChevronDown,
  ListFilter,
  Plus,
  Radar,
  Search,
  SlidersHorizontal,
  X,
} from "lucide-react";

import type { AddEntry } from "./addTypes";
import { Badge, entryLook, protocolLook, symbolLook } from "./look";
import type { Action, DevicesView, Filter, Hit } from "./types";

export function Toolbar({
  view,
  query,
  list,
  onQuery,
  onHidden,
  onList,
  onProject,
  onProjectSettings,
  onShow,
  onAction,
}: {
  view: DevicesView;
  query: string;
  list: boolean;
  onQuery: (query: string) => void;
  /** Hides the protocols that are named, and shows all others. */
  onHidden: (protocols: string[]) => void;
  onList: (list: boolean) => void;
  onProject: (root: string) => void;
  onProjectSettings: () => void;
  onShow: (item: string) => void;
  onAction: (action: Action) => void;
}) {
  const { toolbar } = view;
  return (
    <header className="toolbar">
      <div className="toolbar-part finds">
        <ProjectMenu project={view.project} onProject={onProject} onSettings={onProjectSettings} />
        <FindBox
          search={view.search}
          query={query}
          onQuery={onQuery}
          onShow={onShow}
          onAction={onAction}
        />
        {view.filter.protocols.length > 1 && <FilterMenu filter={view.filter} onHidden={onHidden} />}
      </div>
      <div className="toolbar-part">
        <div className="segments" role="group" aria-label="View">
          <button type="button" aria-pressed={!list} onClick={() => onList(false)}>
            {toolbar.view_switch.topology}
          </button>
          <button type="button" aria-pressed={list} onClick={() => onList(true)}>
            {toolbar.view_switch.list}
          </button>
        </div>
        <button
          type="button"
          className="button"
          disabled={!toolbar.discover.enabled}
          title={toolbar.discover.reason ?? "Looks at the network and at the USB of this computer"}
          onClick={() => onAction(toolbar.discover)}
        >
          <Radar size={16} aria-hidden="true" />
          {toolbar.discover.label}
        </button>
        <button
          type="button"
          className="button primary"
          disabled={!toolbar.add.enabled}
          title={toolbar.add.reason}
          onClick={() => onAction(toolbar.add)}
        >
          <Plus size={16} aria-hidden="true" />
          {toolbar.add.label.replace(/^\+\s*/, "")}
        </button>
      </div>
    </header>
  );
}

/** The project: the others of the window, and the settings that belong to no runtime. */
function ProjectMenu({
  project,
  onProject,
  onSettings,
}: {
  project: DevicesView["project"];
  onProject: (root: string) => void;
  onSettings: () => void;
}) {
  const [open, setOpen] = React.useState(false);
  if (project.root === "") {
    return <strong className="project">{project.name}</strong>;
  }
  return (
    <div
      className="project-menu"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Element | null)) {
          setOpen(false);
        }
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape" && open) {
          event.stopPropagation();
          setOpen(false);
        }
      }}
    >
      <button
        type="button"
        className="project"
        aria-expanded={open}
        title={project.root}
        onClick={() => setOpen(!open)}
      >
        <strong>{project.name}</strong>
        <ChevronDown size={15} aria-hidden="true" />
      </button>
      {open && (
        <div className="hits" role="menu" aria-label="Project">
          {project.choices.length > 1 &&
            project.choices.map((choice) => (
              <button
                key={choice.root}
                type="button"
                role="menuitemradio"
                aria-checked={choice.root === project.root}
                className="hit"
                title={choice.root}
                onClick={() => {
                  setOpen(false);
                  if (choice.root !== project.root) {
                    onProject(choice.root);
                  }
                }}
              >
                <Check
                  size={15}
                  aria-hidden="true"
                  visibility={choice.root === project.root ? "visible" : "hidden"}
                />
                {choice.name}
              </button>
            ))}
          {project.choices.length > 1 && <hr />}
          <button
            type="button"
            role="menuitem"
            className="hit"
            onClick={() => {
              setOpen(false);
              onSettings();
            }}
          >
            <SlidersHorizontal size={15} aria-hidden="true" />
            Project settings
          </button>
        </div>
      )}
    </div>
  );
}

/** The protocols of the plant, each to show or to hide. */
function FilterMenu({
  filter,
  onHidden,
}: {
  filter: Filter;
  onHidden: (protocols: string[]) => void;
}) {
  const [open, setOpen] = React.useState(false);
  const hidden = filter.protocols.filter((protocol) => protocol.hidden).map(({ id }) => id);
  const flip = (id: string) =>
    onHidden(hidden.includes(id) ? hidden.filter((other) => other !== id) : [...hidden, id]);
  return (
    <div
      className="filter"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Element | null)) {
          setOpen(false);
        }
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape" && open) {
          event.stopPropagation();
          setOpen(false);
        }
      }}
    >
      <button
        type="button"
        className={`button icon-only ${hidden.length > 0 ? "accent" : ""}`}
        aria-expanded={open}
        aria-label={hidden.length > 0 ? `Filter, ${hidden.length} hidden` : "Filter"}
        title="Show or hide protocols"
        onClick={() => setOpen(!open)}
      >
        <ListFilter size={16} aria-hidden="true" />
        {hidden.length > 0 && <span className="count">{hidden.length}</span>}
      </button>
      {open && (
        <div className="hits filter-list" role="group" aria-label="Protocols">
          {filter.protocols.map((protocol) => (
            <label key={protocol.id} className="hit">
              <input
                type="checkbox"
                checked={!protocol.hidden}
                onChange={() => flip(protocol.id)}
              />
              <Badge size="s" look={protocolLook(protocol.id)} />
              <strong className="card-name">{protocol.label}</strong>
              <span className="count">{protocol.count}</span>
            </label>
          ))}
          {filter.lines.map((line) => (
            <p key={line.text} className="none" data-tone={line.tone}>
              {line.text}
            </p>
          ))}
          {hidden.length > 0 && (
            <button type="button" className="link" onClick={() => onHidden([])}>
              Show all
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** An answer of the search: something of the plant, or something that can be added to it. */
type Answer = { hit: Hit } | { entry: AddEntry };

/** The search field with its answers. Rust finds and orders them; a choice shows the item, or adds one. */
function FindBox({
  search,
  query,
  onQuery,
  onShow,
  onAction,
}: {
  search: DevicesView["search"];
  query: string;
  onQuery: (query: string) => void;
  onShow: (item: string) => void;
  onAction: (action: Action) => void;
}) {
  const [open, setOpen] = React.useState(false);
  const [at, setAt] = React.useState(0);
  const input = React.useRef<HTMLInputElement>(null);
  // The answers belong to the text that Rust answered, which is the typed one shortly after.
  const current = search.query.trim() === query.trim();
  const answers: Answer[] = current
    ? [...search.hits.map((hit) => ({ hit })), ...search.add.map((entry) => ({ entry }))]
    : [];
  React.useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const typing = (event.target as HTMLElement | null)?.closest?.("input, textarea, select");
      const asked = event.key === "/" && !typing;
      if (asked || (event.key === "f" && (event.ctrlKey || event.metaKey))) {
        event.preventDefault();
        input.current?.focus();
        input.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const choose = (answer: Answer | undefined) => {
    if (answer === undefined) {
      return;
    }
    setOpen(false);
    if ("hit" in answer) {
      onShow(answer.hit.item);
    } else {
      onQuery("");
      onAction(answer.entry.action);
    }
  };
  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      const { length } = answers;
      setAt((index) => (length === 0 ? 0 : (index + step + length) % length));
    } else if (event.key === "Enter") {
      choose(answers[at]);
    } else if (event.key === "Escape") {
      event.stopPropagation();
      if (query === "") {
        input.current?.blur();
      }
      onQuery("");
      setOpen(false);
    }
  };
  const listed = open && query.trim() !== "" && current;
  return (
    <div
      className="find"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Element | null)) {
          setOpen(false);
        }
      }}
    >
      <div className="find-box">
        <Search size={15} aria-hidden="true" />
        <input
          ref={input}
          type="text"
          role="combobox"
          aria-expanded={listed}
          aria-controls="find-hits"
          aria-label={search.placeholder}
          placeholder={search.placeholder}
          value={query}
          onFocus={() => setOpen(true)}
          onKeyDown={onKeyDown}
          onChange={(event) => {
            setAt(0);
            setOpen(true);
            onQuery(event.target.value);
          }}
        />
        {query === "" ? (
          <kbd aria-hidden="true">/</kbd>
        ) : (
          <button
            type="button"
            className="quiet-icon"
            aria-label="Clear the search"
            onClick={() => {
              onQuery("");
              input.current?.focus();
            }}
          >
            <X size={14} aria-hidden="true" />
          </button>
        )}
      </div>
      {listed && (
        <div className="hits" id="find-hits" role="listbox" aria-label="Found">
          {answers.length === 0 && <p className="none">Nothing here is called “{query.trim()}”.</p>}
          {answers.map((answer, index) => {
            const [key, look, name, about] =
              "hit" in answer
                ? [
                    answer.hit.item,
                    symbolLook(answer.hit.symbol),
                    answer.hit.name,
                    answer.hit.because ?? answer.hit.place,
                  ]
                : [
                    `add ${answer.entry.protocol}`,
                    entryLook(answer.entry.protocol),
                    answer.entry.title,
                    answer.entry.purpose,
                  ];
            return (
              <React.Fragment key={key}>
                {index === search.hits.length && (
                  <h4 className="hits-heading">{search.add_heading}</h4>
                )}
                <button
                  type="button"
                  role="option"
                  className="hit"
                  aria-selected={index === at}
                  tabIndex={-1}
                  onMouseEnter={() => setAt(index)}
                  onClick={() => choose(answer)}
                >
                  <Badge size="s" look={look} />
                  <div className="card-text">
                    <strong className="card-name">{name}</strong>
                    <span className="card-sub">{about}</span>
                  </div>
                </button>
              </React.Fragment>
            );
          })}
        </div>
      )}
    </div>
  );
}
