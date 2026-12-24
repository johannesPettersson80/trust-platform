// The panel of the item that the user chose (specification 25 §5.12 and §5.13): what it is, how it
// is, what is wrong and what helps, what can be done, and its settings. Rust gives all of it.

import React from "react";
import { Copy, Check, TriangleAlert, X } from "lucide-react";

import { ActionButton, Actions } from "./ActionButton";
import { StatePill } from "./canvas/cards";
import { withClock } from "./clock";
import { Badge, computerLook, Dot, Name, protocolLook, runtimeLook, symbolLook } from "./look";
import type { Working } from "./engine";
import type { Notice } from "./formTypes";
import type { Action, DevicesView, Inspector, Problem, Row, Section } from "./types";

/** An item of the view with its symbol. */
export interface Chosen {
  id: string;
  look: ReturnType<typeof protocolLook>;
  inspector: Inspector;
  /** The actions of its menu. */
  menu: Action[];
}

/** Finds the item `id` in the view. */
export function chosenItem(view: DevicesView, id: string | undefined): Chosen | undefined {
  if (id === undefined) {
    return undefined;
  }
  const chosen = (look: Chosen["look"], inspector: Inspector, menu?: Action[]): Chosen => ({
    id,
    look,
    inspector,
    menu: menu ?? [...inspector.primary, ...inspector.secondary],
  });
  for (const computer of view.computers) {
    if (computer.id === id) {
      return chosen(computerLook(computer.kind === "chip"), computer.inspector);
    }
    for (const runtime of computer.runtimes) {
      if (runtime.id === id) {
        return chosen(runtimeLook(runtime.icon), runtime.inspector, runtime.context_menu);
      }
      const connection = runtime.connections?.find((item) => item.id === id);
      if (connection !== undefined) {
        return chosen(protocolLook(connection.protocol), connection.inspector);
      }
    }
  }
  const device = view.devices.find((item) => item.id === id);
  if (device === undefined) {
    return undefined;
  }
  const card = [
    ...view.computers
      .flatMap((computer) => computer.runtimes)
      .flatMap((runtime) => runtime.branches)
      .flatMap((branch) => branch.cards),
    ...view.shared.flatMap(({ branch }) => branch.cards),
  ].find((item) => item.item === id);
  return chosen(card === undefined ? protocolLook("") : symbolLook(card.symbol), device.inspector);
}

/** A value with the button that copies it. */
function CopyButton({ text }: { text: string }) {
  const [copied, setCopied] = React.useState(false);
  React.useEffect(() => {
    if (!copied) {
      return undefined;
    }
    const timer = window.setTimeout(() => setCopied(false), 1_400);
    return () => window.clearTimeout(timer);
  }, [copied]);
  return (
    <button
      type="button"
      className="quiet-icon"
      aria-label={copied ? "Copied" : `Copy ${text}`}
      title="Copy"
      onClick={() => {
        void window.navigator.clipboard.writeText(text).then(() => setCopied(true));
      }}
    >
      {copied ? <Check size={14} aria-hidden="true" /> : <Copy size={14} aria-hidden="true" />}
    </button>
  );
}

/** Shows another item of the canvas. */
type Show = (item: string) => void;

function FactRow({ row, onShow }: { row: Row; onShow?: Show }) {
  const { link, tone } = row;
  const leading = (words: string) =>
    link === undefined || onShow === undefined ? undefined : (
      <button type="button" className="link" onClick={() => onShow(link)}>
        {words}
      </button>
    );
  // A state is no link: the name beside it leads there. A text that needs lines of its own is no state.
  const state = tone !== undefined && !row.wide;
  return (
    <div className="fact" data-wide={row.wide}>
      <dt>{(state && leading(row.label)) || row.label}</dt>
      <dd data-tone={tone} className={tone === undefined ? undefined : "toned"}>
        {state && <Dot tone={tone} />}
        {(!state && leading(row.value)) || withClock(row.value)}
        {row.copy !== undefined && <CopyButton text={row.copy} />}
      </dd>
    </div>
  );
}

/** Facts, one in a line. */
export function Facts({ rows, onShow }: { rows: Row[]; onShow?: Show }) {
  return (
    <dl>
      {rows.map((row, index) => (
        <FactRow key={`${row.label}-${index}`} row={row} onShow={onShow} />
      ))}
    </dl>
  );
}

function FactSection({ section, onShow }: { section: Section; onShow: Show }) {
  if (section.rows.length === 0) {
    return null;
  }
  return (
    <section className="facts">
      {section.heading !== undefined && <h3>{section.heading}</h3>}
      <Facts rows={section.rows} onShow={onShow} />
    </section>
  );
}

/** An action that is needed now and then, with what it does, or why it cannot be done now. */
function MoreEntry({
  action,
  explanation,
  busy,
  onAction,
}: {
  action: Action;
  explanation?: string;
  busy?: string;
  onAction: (action: Action) => void;
}) {
  const said = action.enabled ? explanation : (action.reason ?? explanation);
  return (
    <div className="more-entry">
      <ActionButton action={action} className="flat" busy={busy} onAction={onAction} />
      {said !== undefined && <p>{said}</p>}
    </div>
  );
}

/** Why the grey ones of the main buttons cannot be pressed, each reason once. */
function Refusals({ actions }: { actions: Action[] }) {
  const reasons = new Set(actions.flatMap(({ enabled, reason }) => (enabled ? [] : (reason ?? []))));
  return (
    <>
      {[...reasons].map((reason) => (
        <p key={reason} className="reason">
          {reason}
        </p>
      ))}
    </>
  );
}

/** What is wrong with the item, why, and what helps. */
export function ProblemBox({
  problem,
  busy,
  onAction,
}: {
  problem: Problem;
  busy?: string;
  onAction: (action: Action) => void;
}) {
  return (
    <section className="problem" data-tone={problem.tone} role="status">
      <TriangleAlert size={17} aria-hidden="true" />
      <div>
        <strong>{problem.title}</strong>
        {problem.text !== undefined && <p>{problem.text}</p>}
        <Actions actions={problem.fix} className="row" busy={busy} onAction={onAction} />
      </div>
    </section>
  );
}

/** The result of an action, in the pane that it was started from. */
export function NoticeBox({
  notice,
  onAction,
  onDismiss,
}: {
  notice: Notice;
  onAction: (action: Action) => void;
  onDismiss: () => void;
}) {
  return (
    <section className="notice" data-tone={notice.tone} role="status">
      <div>
        <strong>{notice.text}</strong>
        {notice.detail !== undefined && <p>{notice.detail}</p>}
        {(notice.steps ?? []).length > 0 && (
          <ul className="tried">
            {(notice.steps ?? []).map((step, index) => {
              const Mark = step.tone === "error" ? X : Check;
              return (
                <li key={`${step.label}-${index}`} data-tone={step.tone}>
                  <Mark size={14} strokeWidth={2.4} role="img" aria-label={step.tone === "error" ? "Failed" : "Passed"} />
                  <span>{step.label}</span>
                  {step.value !== "" && <span className="tried-fact">{step.value}</span>}
                </li>
              );
            })}
          </ul>
        )}
        <Actions actions={notice.actions} className="row" onAction={onAction} />
      </div>
      <button type="button" className="quiet-icon" aria-label="Close this message" onClick={onDismiss}>
        <X size={14} aria-hidden="true" />
      </button>
    </section>
  );
}

/** The result without the next step that the problem below it offers and explains itself. */
function beside(notice: Notice, problem: Problem | undefined): Notice {
  const offered = new Set(problem?.fix.map((fix) => fix.label));
  const actions = notice.actions.filter((action) => !offered.has(action.label));
  return actions.length === notice.actions.length ? notice : { ...notice, detail: undefined, actions };
}

export type Tab = "overview" | "settings" | "activity";

const TABS: { id: Tab; label: string }[] = [
  { id: "overview", label: "Overview" },
  { id: "settings", label: "Settings" },
  { id: "activity", label: "Activity" },
];

export function ItemPanel({
  item,
  tab,
  notice,
  pending,
  settings,
  activity,
  explanations,
  onTab,
  onShow,
  onAction,
  onDismiss,
  onClose,
}: {
  item: Chosen;
  tab: Tab;
  notice?: Notice;
  pending?: Working;
  /** The item's settings, when it has any. */
  settings?: React.ReactNode;
  /** The item's messages or traffic, when it has any. */
  activity?: React.ReactNode;
  /** What an action does, by its id. */
  explanations: DevicesView["explanations"];
  onTab: (tab: Tab) => void;
  onShow: Show;
  onAction: (action: Action) => void;
  onDismiss: (notice: Notice) => void;
  onClose: () => void;
}) {
  const { inspector } = item;
  const tabs = TABS.filter(
    ({ id }) =>
      id === "overview" ||
      (id === "settings" && settings !== undefined) ||
      (id === "activity" && activity !== undefined),
  );
  const shown = tabs.some(({ id }) => id === tab) ? tab : "overview";
  const busy = pending === undefined ? undefined : (pending.action ?? "");
  // The tab beside the overview is this button.
  const isTab = ({ op }: Action) =>
    settings !== undefined && op.kind === "ui" && op.ui.kind === "settings" && op.ui.find === undefined;
  const primary = inspector.primary.filter((action) => !isTab(action));
  const overview = shown === "overview";
  return (
    <>
      <header className="side-head">
        <Badge look={item.look} size={overview ? "l" : "m"} />
        <div className="card-text">
          <h2 title={inspector.title}>
            <Name text={inspector.title} />
          </h2>
          <span className="card-sub">{inspector.kind}</span>
        </div>
        <button type="button" className="quiet-icon" aria-label="Close" title="Close" onClick={onClose}>
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      {overview && inspector.health !== undefined && (
        <div className="side-state">
          <StatePill pill={inspector.health} />
          {inspector.about !== undefined && <span>{inspector.about}</span>}
        </div>
      )}
      {tabs.length > 1 && (
        <div className="tabs" role="tablist" aria-label={inspector.title}>
          {tabs.map(({ id, label }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={id === shown}
              onClick={() => onTab(id)}
            >
              {label}
            </button>
          ))}
        </div>
      )}
      <div className="side-body" key={shown}>
        {notice !== undefined && (
          <NoticeBox
            notice={overview ? beside(notice, inspector.problem) : notice}
            onAction={onAction}
            onDismiss={() => onDismiss(notice)}
          />
        )}
        {pending !== undefined && pending.text !== "" && (
          <p className="working" role="status">
            {pending.text}
          </p>
        )}
        {shown === "settings" && settings}
        {shown === "activity" && activity}
        {overview && (
          <>
            {inspector.problem !== undefined && (
              <ProblemBox
                problem={inspector.problem}
                busy={busy}
                onAction={onAction}
              />
            )}
            {primary.length > 0 && (
              <div className="actions grid">
                {primary.map((action) => (
                  <ActionButton key={action.id} action={action} busy={busy} onAction={onAction} />
                ))}
                <Refusals actions={primary} />
              </div>
            )}
            {(inspector.tiles ?? []).length > 0 && (
              <dl className="tiles">
                {(inspector.tiles ?? []).map((tile) => (
                  <div key={tile.label} className="tile">
                    <dt>{tile.label}</dt>
                    <dd className="tile-value">{tile.value}</dd>
                    {tile.note !== undefined && (
                      <dd className="tile-note" data-tone={tile.tone}>
                        {tile.note}
                      </dd>
                    )}
                  </div>
                ))}
              </dl>
            )}
            {inspector.sections.map((section, index) => (
              <FactSection key={section.heading ?? index} section={section} onShow={onShow} />
            ))}
            {inspector.secondary.length > 0 && (
              <section className="more">
                <h3>More</h3>
                <div className="more-list">
                  {inspector.secondary.map((action) => (
                    <MoreEntry
                      key={action.id}
                      action={action}
                      explanation={explanations[action.label] ?? explanations[action.id]}
                      busy={busy}
                      onAction={onAction}
                    />
                  ))}
                </div>
              </section>
            )}
          </>
        )}
      </div>
    </>
  );
}
