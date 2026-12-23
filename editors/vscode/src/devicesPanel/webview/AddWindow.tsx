// The window that adds something to the plant (specification 25 §5.12 and §5.14): the runtime, the devices
// and systems that a runtime uses, and what was found around this computer; the short form of the chosen one
// stands at the right.

import React from "react";
import { ArrowLeft, LoaderCircle, MousePointerClick, Radar, Search, X } from "lucide-react";

import type { AddEntry } from "./addTypes";
import { type Drafts, FormBody, type FormValues } from "./FormView";
import type { Form, Notice, PendingAction } from "./formTypes";
import { NoticeBox } from "./ItemPanel";
import { Badge, entryLook } from "./look";
import type { MenuAt } from "./Menu";
import { Found } from "./Shelf";
import type { FoundCard } from "./shelfTypes";
import type { Action, DevicesView } from "./types";

export function AddWindow({
  view,
  runtime,
  form,
  notice,
  pending,
  drafts,
  onForm,
  onAction,
  onMenu,
  onDismiss,
  onClose,
}: {
  view: DevicesView;
  /** The runtime from which the window was opened. */
  runtime?: string;
  form?: Form;
  notice?: Notice;
  pending?: PendingAction;
  drafts?: Drafts;
  onForm: (form: Form | undefined) => void;
  onAction: (action: Action, values?: FormValues) => void;
  onMenu: (menu: MenuAt) => void;
  onDismiss: (notice: Notice) => void;
  onClose: () => void;
}) {
  const { add } = view;
  // Opened at a runtime, it offers what goes there.
  const place = view.computers
    .flatMap((computer) => computer.runtimes)
    .find((candidate) => candidate.id === runtime)?.slot;
  const [query, setQuery] = React.useState("");
  const [chosen, setChosen] = React.useState<string | undefined>(undefined);
  const dialog = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    dialog.current?.querySelector<HTMLElement>("input")?.focus();
    return () => before?.focus?.();
  }, []);
  const needle = query.trim().toLowerCase();
  const groups = (place === undefined ? [add.runtimes, ...add.groups] : add.groups)
    .map((group) => ({
      ...group,
      entries: group.entries.filter(
        (entry) =>
          needle === "" ||
          `${entry.title} ${entry.purpose} ${entry.badge}`.toLowerCase().includes(needle),
      ),
    }))
    .filter((group) => group.entries.length > 0);
  // What cannot be added says why, and what helps.
  const finds = view.shelf.cards.filter(
    (card) =>
      card.known === undefined &&
      (card.add !== undefined || card.reason !== undefined) &&
      (place === undefined || card.symbol.kind === "protocol") &&
      `${card.title} ${card.what ?? ""} ${card.place ?? ""}`.toLowerCase().includes(needle),
  );
  // What was found stands first. While nothing is, the kinds do, and nothing changes its place under the
  // user's hand when a search ends.
  const [foundFirst] = React.useState(finds.length > 0);
  const choose = (entry: AddEntry) => {
    if (entry.action.op.kind === "host") {
      // VS Code goes on with it, so there is nothing to wait for here.
      onAction(entry.action);
      onClose();
      return;
    }
    setChosen(entry.protocol);
    onForm(undefined);
    onAction(forRuntime(entry.action, runtime));
  };
  const entry = groups
    .flatMap((group) => group.entries)
    .find((candidate) => candidate.protocol === chosen);
  // In a narrow window one of the two shows: the list, and then what was chosen from it.
  const answers = [entry, form, notice, pending].some((part) => part !== undefined);
  const back = () => {
    setChosen(undefined);
    onForm(undefined);
    if (notice !== undefined) {
      onDismiss(notice);
    }
  };
  const around = (
    <Around
      view={view}
      heading={add.found_heading}
      summary={place === undefined ? view.shelf.summary : undefined}
      finds={finds}
      onAction={onAction}
      onMenu={onMenu}
    />
  );
  return (
    <div className="shade" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div
        ref={dialog}
        className="window"
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-title"
        onKeyDown={keepFocus}
      >
        <header className="window-head">
          <h2 id="add-title">{place?.label ?? add.title}</h2>
          <div className="find-box">
            <Search size={15} aria-hidden="true" />
            <input
              type="text"
              aria-label="Find what to add"
              placeholder="Find, such as Modbus or Siemens"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
          </div>
          <button
            type="button"
            className="quiet-icon"
            aria-label={add.close_label}
            title={add.close_label}
            onClick={onClose}
          >
            <X size={17} aria-hidden="true" />
          </button>
        </header>
        <div className="window-body" data-step={answers ? "form" : "list"}>
          <div className="catalog">
            {foundFirst && around}
            {groups.map((group) => (
              <section key={group.label} className="kinds">
                <h3>{group.label}</h3>
                <div className="kind-grid">
                  {group.entries.map((kind) => (
                    <button
                      key={kind.protocol}
                      type="button"
                      className="kind"
                      aria-pressed={kind.protocol === chosen}
                      disabled={!kind.action.enabled}
                      title={kind.action.reason}
                      onClick={() => choose(kind)}
                    >
                      <Badge look={entryLook(kind.protocol)} size="s" />
                      <span className="card-text">
                        <strong>{kind.title}</strong>
                        <span>{kind.action.enabled ? kind.purpose : kind.action.reason}</span>
                      </span>
                    </button>
                  ))}
                </div>
              </section>
            ))}
            {groups.length === 0 && needle !== "" && (
              <p className="empty">Nothing in the list is called “{query.trim()}”.</p>
            )}
            {add.catalog_state !== undefined && <p className="empty">{add.catalog_state}</p>}
            {!foundFirst && around}
          </div>
          <div className="short-form">
            <button type="button" className="button back" onClick={back}>
              <ArrowLeft size={15} aria-hidden="true" />
              Back
            </button>
            {notice !== undefined && form === undefined && (
              <NoticeBox notice={notice} onAction={onAction} onDismiss={() => onDismiss(notice)} />
            )}
            {form === undefined ? (
              <div className="choose">
                {pending === undefined && (entry === undefined || notice !== undefined) ? (
                  <>
                    <MousePointerClick size={26} strokeWidth={1.5} aria-hidden="true" />
                    <p>Choose what you want to add. Its few settings appear here.</p>
                  </>
                ) : (
                  <>
                    <LoaderCircle className="spin" size={22} aria-hidden="true" />
                    <p role="status">{pending?.text ?? entry?.title}</p>
                  </>
                )}
              </div>
            ) : (
              <>
                <header className="side-head">
                  <Badge look={entryLook(form.protocol)} size="l" />
                  <div className="card-text">
                    <h2>{form.title}</h2>
                  </div>
                </header>
                {form.purpose !== undefined && <p className="purpose">{form.purpose}</p>}
                <FormBody
                  key={form.id}
                  form={form}
                  notice={notice}
                  pending={pending}
                  drafts={drafts}
                  onAction={onAction}
                  onDismiss={onDismiss}
                />
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

/** The entry's action, for the runtime from which the window was opened. */
function forRuntime(action: Action, runtime: string | undefined): Action {
  const { op } = action;
  if (runtime === undefined || op.kind !== "rust") {
    return action;
  }
  const payload = op.payload as Record<string, unknown> | undefined;
  return payload !== undefined && "runtime" in payload
    ? { ...action, op: { ...op, payload: { ...payload, runtime } } }
    : action;
}

/** Keeps the Tab key inside the window. */
function keepFocus(event: React.KeyboardEvent<HTMLDivElement>): void {
  if (event.key !== "Tab") {
    return;
  }
  const inside = [
    ...event.currentTarget.querySelectorAll<HTMLElement>(
      "button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), summary",
    ),
  ].filter((element) => element.tabIndex >= 0);
  const [first, last] = [inside[0], inside[inside.length - 1]];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last?.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first?.focus();
  }
}

/** So many finds show at once, so that the kinds stay in sight. */
const FIRST_FINDS = 4;

/** What stands around this computer, the button that looks again, and a field for an address that the user
 *  knows: the same finds as on the shelf under the canvas. */
function Around({
  view,
  heading,
  summary,
  finds,
  onAction,
  onMenu,
}: {
  view: DevicesView;
  heading: string;
  /** How much was found, and how much of it the canvas shows already. */
  summary?: string;
  finds: FoundCard[];
  onAction: (action: Action, values?: FormValues) => void;
  onMenu: (menu: MenuAt) => void;
}) {
  const [hosts, setHosts] = React.useState("");
  const [all, setAll] = React.useState(false);
  const { shelf } = view;
  const { discover } = view.toolbar;
  const running = shelf.progress !== undefined;
  const look = shelf.actions.find(({ id }) => id === "again" || id === "cancel") ?? discover;
  return (
    <section className="found">
      <header>
        <h3>{heading}</h3>
        {summary !== undefined && (
          <span className="card-sub" role="status">
            {summary}
          </span>
        )}
        <span className="spacer" />
        <button
          type="button"
          className="link"
          disabled={!look.enabled}
          title={look.reason}
          onClick={() => onAction(look)}
        >
          {running ? (
            <LoaderCircle className="spin" size={14} aria-hidden="true" />
          ) : (
            <Radar size={14} aria-hidden="true" />
          )}
          {look.label}
        </button>
      </header>
      {finds.length > 0 && (
        <ul className="shelf-cards">
          {(all ? finds : finds.slice(0, FIRST_FINDS)).map((card) => (
            <Found
              key={card.id}
              card={{ ...card, more: [] }}
              onAction={onAction}
              onMenu={onMenu}
            />
          ))}
        </ul>
      )}
      {!all && finds.length > FIRST_FINDS && (
        <button type="button" className="link" onClick={() => setAll(true)}>
          Show all {finds.length}
        </button>
      )}
      {shelf.error_text !== undefined && <p className="field-error">{shelf.error_text}</p>}
      {shelf.empty_text !== undefined && <p className="field-help">{shelf.empty_text}</p>}
      <form
        className="known"
        onSubmit={(event) => {
          event.preventDefault();
          onAction(discover, { targets: { hosts, cidr: "" } });
        }}
      >
        <input
          className="input"
          type="text"
          aria-label="Address of a device"
          placeholder="Or type an address, such as 192.168.10.60"
          value={hosts}
          onChange={(event) => setHosts(event.target.value)}
        />
        <button type="submit" className="button" disabled={hosts.trim() === ""}>
          Search
        </button>
      </form>
    </section>
  );
}
