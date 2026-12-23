// The panel of the item that the user chose (specification 25 §5.4 and §5.12): what it is, how it
// is, what is wrong and what helps, what can be done, and its settings. Rust gives all of it.

import React from "react";
import { Copy, Check, TriangleAlert, X } from "lucide-react";

import { ActionButton, Actions } from "./ActionButton";
import { StatePill } from "./canvas/cards";
import { withClock } from "./clock";
import { Badge, computerLook, protocolLook, runtimeLook } from "./look";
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
      return chosen(computerLook(computer.kind === "chip"), computer.inspector, [
        ...(computer.slot?.actions ?? []),
        ...computer.inspector.primary,
        ...computer.inspector.secondary,
      ]);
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
    ...view.shared.map((shared) => shared.card),
  ].find((item) => item.item === id);
  return chosen(protocolLook(card?.protocol ?? ""), device.inspector);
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

function FactRow({ row }: { row: Row }) {
  return (
    <div className="fact" data-wide={row.wide}>
      <dt>{row.label}</dt>
      <dd data-tone={row.tone} className={row.tone === undefined ? undefined : "toned"}>
        {withClock(row.value)}
        {row.copy !== undefined && <CopyButton text={row.copy} />}
      </dd>
    </div>
  );
}

function FactSection({ section }: { section: Section }) {
  if (section.rows.length === 0) {
    return null;
  }
  return (
    <section className="facts">
      {section.heading !== undefined && <h3>{section.heading}</h3>}
      <dl>
        {section.rows.map((row, index) => (
          <FactRow key={`${row.label}-${index}`} row={row} />
        ))}
      </dl>
    </section>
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
          <dl className="tried">
            {(notice.steps ?? []).map((step, index) => (
              <FactRow key={`${step.label}-${index}`} row={step} />
            ))}
          </dl>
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
  onTab,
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
  onTab: (tab: Tab) => void;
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
  return (
    <>
      <header className="side-head">
        <Badge look={item.look} size="l" />
        <div className="card-text">
          <h2 title={inspector.title}>{inspector.title}</h2>
          <span className="card-sub">{inspector.kind}</span>
        </div>
        <button type="button" className="quiet-icon" aria-label="Close" title="Close" onClick={onClose}>
          <X size={16} aria-hidden="true" />
        </button>
      </header>
      {inspector.health !== undefined && (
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
            notice={shown === "overview" ? beside(notice, inspector.problem) : notice}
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
        {shown === "overview" && (
          <>
            {inspector.problem !== undefined && (
              <ProblemBox
                problem={inspector.problem}
                busy={busy}
                onAction={onAction}
              />
            )}
            <Actions
              actions={inspector.primary.filter((action) => !isTab(action))}
              className="actions grid"
              busy={busy}
              onAction={onAction}
            />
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
              <FactSection key={section.heading ?? index} section={section} />
            ))}
            {inspector.secondary.length > 0 && (
              <section className="more">
                <h3>More</h3>
                <div className="more-list">
                  {inspector.secondary.map((action) => (
                    <ActionButton
                      key={action.id}
                      action={action}
                      className="flat"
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
