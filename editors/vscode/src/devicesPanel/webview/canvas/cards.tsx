// The cards of the canvas (specification 25 §5.7 and §5.12). Every state and name comes from the view; a card adds
// nothing. A card is one button that shows its item, and the few buttons on it lie above that button, so
// each of them has a name and a place in the tab order. How high a card is, `plan` works out from the same
// sizes as `canvas.css`.

import React from "react";
import { ChevronsDownUp, ChevronsUpDown, LoaderCircle, Plus, Target } from "lucide-react";

import { ActionIcon, emphasisClass } from "../ActionButton";
import { Badge, computerLook, Dot, Name, protocolLook, runtimeLook, symbolLook } from "../look";
import type { Action, Branch, Card, Mark, Pill, Runtime, Service, Slot } from "../types";
import { type ComputerPlace, isStacked, type Point, type VacancyPlace } from "./plan";

const MARKS: Record<Mark, string> = { draft: "Not set up", disabled: "Turned off" };

/** What a button of a card does; `at` is the place for its question, or for the reason of a grey one. */
export type RunOnCard = (action: Action, at: Point) => void;

/** The place for what a button opens: under it. */
function under(element: Element): Point {
  const box = element.getBoundingClientRect();
  return { x: box.left, y: box.bottom + 6 };
}

/** A state's word with its dot, on a tinted ground. */
export function StatePill({ pill, extra }: { pill: Pill; extra?: string }) {
  return (
    <span className="pill" data-tone={pill.tone}>
      <Dot tone={pill.tone} live={pill.live} />
      <span className="pill-word">
        {pill.word}
        {extra !== undefined && <span className="pill-extra"> · {extra}</span>}
      </span>
    </span>
  );
}

/** The button that covers a card and shows its item. */
function Cover({
  id,
  label,
  selected,
  onSelect,
}: {
  id: string;
  label: string;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  return (
    <button
      type="button"
      className="cover"
      data-item={id}
      aria-label={label}
      aria-pressed={selected}
      onClick={() => onSelect(id)}
    />
  );
}

/** The step that comes next, at the same place on every card. */
function NextStep({
  action,
  name,
  busy,
  onAction,
}: {
  action: Action;
  /** What it is for, which only a screen reader says. */
  name: string;
  /** The action that runs there now; nothing else can be chosen until it ends. */
  busy?: string;
  onAction: RunOnCard;
}) {
  const runs = busy === action.id;
  return (
    <button
      type="button"
      className="next-step"
      data-action={action.id}
      aria-label={`${action.label} ${name}`}
      aria-busy={runs}
      aria-disabled={busy !== undefined || !action.enabled}
      title={action.reason}
      onClick={(event) => {
        if (busy === undefined) {
          onAction(action, under(event.currentTarget));
        }
      }}
    >
      <ActionIcon id={action.id} runs={runs} size={13} />
      {action.label}
    </button>
  );
}

/** What belongs to the runtime itself: each a small button that shows it. A dot says that something is
 *  wrong with it. */
function Chips({
  caption,
  services,
  selected,
  onSelect,
}: {
  caption: string;
  services: Service[];
  selected?: string;
  onSelect: (id: string) => void;
}) {
  const shown = services.filter((service) => !service.hidden);
  return shown.length === 0 ? null : (
    <section className="chips" aria-label={caption}>
      <h4>{caption}</h4>
      <ul>
        {shown.map(({ item, protocol, label, name, state, marks }) => {
          const { icon: Icon, hue } = protocolLook(protocol);
          const wrong = state.tone === "warning" || state.tone === "error";
          return (
            <li key={item}>
              <button
                type="button"
                className={`chip hue-${hue}`}
                data-item={item}
                data-selected={item === selected}
                data-mark={marks[0]}
                aria-label={`${name}, ${state.word}`}
                title={`${name}: ${state.word}`}
                onClick={() => onSelect(item)}
              >
                <Icon size={13} strokeWidth={2} aria-hidden="true" />
                <span>{label}</span>
                {wrong && <Dot tone={state.tone} />}
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** The last row of a runtime's card: it adds something that the runtime reaches. */
function AddHere({ slot, onAdd }: { slot: Slot; onAdd: (slot: Slot, at: Point) => void }) {
  const grey = slot.actions.every((action) => !action.enabled);
  return (
    <button
      type="button"
      className="add-here"
      aria-label={slot.label}
      aria-haspopup={slot.actions.length > 1 ? "menu" : undefined}
      aria-disabled={grey}
      title={grey ? slot.actions[0]?.reason : undefined}
      onClick={(event) => onAdd(slot, under(event.currentTarget))}
    >
      <Plus size={15} strokeWidth={2.2} aria-hidden="true" />
      {slot.word}
    </button>
  );
}

/** A runtime: its name, its state and cycle time, and what belongs to it. */
export function PlcCard({
  runtime,
  selected,
  selectedItem,
  busy,
  onSelect,
  onAction,
  onAdd,
}: {
  runtime: Runtime;
  selected: boolean;
  selectedItem?: string;
  /** The action that runs on it now. */
  busy?: string;
  onSelect: (id: string) => void;
  onAction: RunOnCard;
  onAdd: (slot: Slot, at: Point) => void;
}) {
  const { next, sub, wrong } = runtime;
  return (
    <article
      className="card plc"
      data-selected={selected}
      data-dimmed={runtime.dimmed === true}
      data-tone={wrong?.tone ?? runtime.state.tone}
    >
      <Cover
        id={runtime.id}
        label={[runtime.name, runtime.state.word, wrong?.text].filter(Boolean).join(", ")}
        selected={selected}
        onSelect={onSelect}
      />
      <header className="card-head">
        <Badge look={runtimeLook(runtime.icon)} />
        <div className="card-text">
          <span className="card-title">
            <strong className="card-name" title={runtime.name}>
              <Name text={runtime.name} />
            </strong>
            {runtime.run_target && (
              <span className="run-target" role="img" aria-label="Run target" title="Run target">
                <Target size={15} strokeWidth={2.2} aria-hidden="true" />
              </span>
            )}
          </span>
          {sub !== undefined && <span className="card-sub">{sub}</span>}
        </div>
      </header>
      <div className="card-line" data-stacked={isStacked(runtime.state, next, runtime.cycle)}>
        <StatePill pill={runtime.state} extra={runtime.cycle} />
        {next !== undefined && (
          <NextStep action={next} name={runtime.name} busy={busy} onAction={onAction} />
        )}
      </div>
      {wrong !== undefined && (
        <p className="card-wrong" data-tone={wrong.tone} title={wrong.text}>
          {wrong.text}
        </p>
      )}
      <Chips
        caption="Built-in I/O"
        services={runtime.built_in}
        selected={selectedItem}
        onSelect={onSelect}
      />
      <Chips
        caption="Lets others read it"
        services={runtime.services}
        selected={selectedItem}
        onSelect={onSelect}
      />
      <AddHere slot={runtime.slot} onAdd={onAdd} />
    </article>
  );
}

/** The free place in a computer's frame: no runtime is there yet, one is being installed, or that failed. It
 *  leads to the computer as the head of the frame does, so only the pointer finds a button on it. */
export function VacantPlace({
  place,
  busy,
  onSelect,
  onAction,
}: {
  place: VacancyPlace;
  /** The action that runs on the computer now. */
  busy?: string;
  onSelect: (id: string) => void;
  onAction: RunOnCard;
}) {
  const { computer, vacancy } = place;
  const { state, text, next } = vacancy;
  return (
    <article className="vacant" data-dimmed={computer.dimmed === true} data-tone={state.tone}>
      <div className="cover" aria-hidden="true" onClick={() => onSelect(computer.id)} />
      <StatePill pill={state} />
      {text !== undefined && (
        <p className="vacant-text" title={text}>
          {text}
        </p>
      )}
      {next !== undefined && (
        <NextStep action={next} name={computer.heading} busy={busy} onAction={onAction} />
      )}
    </article>
  );
}

/** A device: its name, its address and its state, or the reason why it needs attention. */
export function DeviceCard({
  card,
  selected,
  onSelect,
}: {
  card: Card;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  const [mark] = card.marks;
  const said = mark === undefined ? (card.note ?? card.state.word) : MARKS[mark];
  return (
    <article
      className="card device"
      data-selected={selected}
      data-dimmed={card.dimmed}
      data-tone={card.state.tone}
      data-mark={mark}
    >
      <Cover
        id={card.item}
        label={[card.name, mark === undefined ? card.state.word : MARKS[mark], card.note]
          .filter(Boolean)
          .join(", ")}
        selected={selected}
        onSelect={onSelect}
      />
      <Badge look={symbolLook(card.symbol)} />
      <div className="card-text">
        <strong className="card-name" title={card.name}>
          {card.position !== undefined && <span className="position">{card.position}</span>}
          <Name text={card.name} />
        </strong>
        {card.address !== undefined && (
          <span className={card.protocol === "plant" ? "card-sub" : "card-address"}>
            {card.address}
          </span>
        )}
        <span className="card-state" data-tone={card.state.tone} title={said}>
          <Dot tone={card.state.tone} live={card.state.live} />
          <span>{said}</span>
        </span>
      </div>
    </article>
  );
}

/** Many devices of one protocol as one card: how many are connected, how many have a problem. */
export function FoldedCard({ branch, onToggle }: { branch: Branch; onToggle: () => void }) {
  return (
    <article
      className="card device folded"
      data-tone={branch.summary.tone}
      data-dimmed={branch.cards.every(({ dimmed }) => dimmed)}
    >
      <button
        type="button"
        className="cover"
        aria-expanded={false}
        aria-label={`${branch.label}: ${branch.summary.word}. Show all ${branch.cards.length}`}
        onClick={onToggle}
      />
      <Badge look={protocolLook(branch.protocol)} />
      <div className="card-text">
        <strong className="card-name">{branch.cards.length} devices</strong>
        <span className="card-state" data-tone={branch.summary.tone}>
          <Dot tone={branch.summary.tone} live={branch.summary.live} />
          <span>{branch.summary.word}</span>
        </span>
        <span className="card-more">
          <ChevronsUpDown size={13} aria-hidden="true" />
          Show all
        </span>
      </div>
    </article>
  );
}

/** The frame around several devices of one protocol, with what they say together. */
export function GroupFrame({
  branch,
  selected,
  onToggle,
}: {
  branch: Branch;
  /** Whether the bus that it stands for is chosen. */
  selected: boolean;
  onToggle: () => void;
}) {
  return (
    <section
      className="group"
      data-selected={selected}
      data-dimmed={branch.cards.every(({ dimmed }) => dimmed)}
      aria-label={`${branch.label}, ${branch.summary.word}`}
    >
      <header>
        <span className="card-state" data-tone={branch.summary.tone}>
          <Dot tone={branch.summary.tone} live={branch.summary.live} />
          <span>{branch.summary.word}</span>
        </span>
        <button
          type="button"
          className="quiet-icon"
          aria-label={`Fold the ${branch.cards.length} ${branch.label} devices`}
          title="Fold"
          onClick={onToggle}
        >
          <ChevronsDownUp size={14} aria-hidden="true" />
        </button>
      </header>
    </section>
  );
}

/** The frame around the runtimes of a computer. Its head says which computer it is, and adds a runtime to it. */
export function ComputerBox({
  place,
  selected,
  busy,
  onSelect,
  onAction,
}: {
  place: ComputerPlace;
  selected: boolean;
  /** The action that runs on the computer now. */
  busy?: string;
  onSelect: (id: string) => void;
  onAction: RunOnCard;
}) {
  const { computer, caption, head } = place;
  const { add, heading, vacancy } = computer;
  const { icon: Icon } = computerLook(computer.kind === "chip");
  const runs = busy === add.id;
  return (
    <section className="computer" data-selected={selected} data-dimmed={computer.dimmed === true}>
      <header className="computer-head" style={{ height: head }}>
        <Cover
          id={computer.id}
          label={[heading, vacancy?.state.word].filter(Boolean).join(", ")}
          selected={selected}
          onSelect={onSelect}
        />
        <div className="computer-line">
          <Icon size={18} strokeWidth={1.9} aria-hidden="true" />
          <div className="card-text">
            <strong className="computer-name" title={heading}>
              <Name text={heading} />
            </strong>
            {caption !== "" && (
              <span className="computer-caption" title={computer.caption.join(" · ")}>
                {caption}
              </span>
            )}
          </div>
          <button
            type="button"
            className={`add-runtime ${emphasisClass(add)}`}
            aria-label={`${add.label}, ${heading}`}
            aria-busy={runs}
            aria-disabled={runs || !add.enabled}
            title={add.reason}
            onClick={(event) => {
              if (!runs) {
                onAction(add, under(event.currentTarget));
              }
            }}
          >
            {runs ? (
              <LoaderCircle className="spin" size={14} strokeWidth={2.2} aria-hidden="true" />
            ) : (
              <Plus size={14} strokeWidth={2.4} aria-hidden="true" />
            )}
            {add.label}
          </button>
        </div>
      </header>
    </section>
  );
}
