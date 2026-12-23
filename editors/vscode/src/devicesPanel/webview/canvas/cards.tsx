// The cards of the canvas (specification 25 §5.4). Every word and tone comes from the view; a
// card adds nothing. A card is one button that shows its item, and the few buttons on it lie
// above that button, so each of them has a name and a place in the tab order.

import React from "react";
import {
  ChevronsDownUp,
  ChevronsUpDown,
  Crosshair,
  LoaderCircle,
  Lock,
  Plus,
} from "lucide-react";

import { actionIcon } from "../ActionButton";
import { Badge, Dot, Parts, protocolLook, runtimeLook } from "../look";
import type { Action, Branch, Card, Computer, Mark, Pill, Route, Runtime } from "../types";
import type { ComputerPlace, Point, SlotPlace } from "./plan";

const MARKS: Record<Mark, string> = { draft: "Not finished", disabled: "Turned off" };

/** A state's word with its dot, on a tinted ground. */
export function StatePill({ pill, extra }: { pill: Pill; extra?: string }) {
  return (
    <span className="pill" data-tone={pill.tone}>
      <Dot tone={pill.tone} live={pill.live} />
      <span className="pill-word">{extra === undefined ? pill.word : `${pill.word} · ${extra}`}</span>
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

/** The step that comes next, at the same place on every runtime's card. */
function NextStep({
  action,
  runtime,
  onAction,
}: {
  action: Action;
  runtime: string;
  onAction: (action: Action) => void;
}) {
  const Icon = actionIcon(action.id);
  return (
    <button
      type="button"
      className="start"
      data-action={action.id}
      aria-label={`${action.label} ${runtime}`}
      onClick={() => onAction(action)}
    >
      {Icon !== undefined && <Icon size={13} strokeWidth={2.2} aria-hidden="true" />}
      {action.label}
    </button>
  );
}

/** A runtime: its name, where it runs, its state and cycle time, its address and what it offers. */
export function PlcCard({
  runtime,
  computer,
  selected,
  selectedItem,
  onSelect,
  onAction,
}: {
  runtime: Runtime;
  /** Where it runs, unless a frame around it says so. */
  computer?: Computer;
  selected: boolean;
  selectedItem?: string;
  onSelect: (id: string) => void;
  onAction: (action: Action) => void;
}) {
  const services = (runtime.services ?? []).filter((service) => !service.hidden);
  const place = runtime.sub ?? computer?.short;
  const { mistake } = runtime;
  // The step beside them takes the room of one or two.
  const most = runtime.next === undefined ? 3 : 1;
  return (
    <article
      className="card plc"
      data-selected={selected}
      data-dimmed={runtime.dimmed === true}
      data-tone={mistake === undefined ? runtime.state.tone : "error"}
    >
      <Cover
        id={runtime.id}
        label={[runtime.name, runtime.state.word, mistake].filter(Boolean).join(", ")}
        selected={selected}
        onSelect={onSelect}
      />
      <Badge look={runtimeLook(runtime.icon)} />
      <div className="card-text">
        <strong className="card-name" title={runtime.name}>
          {runtime.name}
        </strong>
        {place !== undefined && (
          <span className="card-sub" title={place}>
            {place}
          </span>
        )}
        <StatePill pill={runtime.state} extra={runtime.cycle} />
        {mistake === undefined ? (
          (runtime.address ?? runtime.container_chip) !== undefined && (
            <span className="card-address">{runtime.address ?? runtime.container_chip}</span>
          )
        ) : (
          <span className="card-mistake" title={mistake}>
            {mistake}
          </span>
        )}
      </div>
      {runtime.run_target && (
        <span className="target" title="Run and Debug use this runtime">
          <Crosshair size={13} aria-hidden="true" />
          Run target
        </span>
      )}
      <div className="card-foot">
        {services.length > 0 && (
          <ul className="services" aria-label={`${runtime.name} offers`}>
            {services.slice(0, most).map((service) => (
              <li key={service.item}>
                <button
                  type="button"
                  className="service"
                  data-selected={service.item === selectedItem}
                  data-off={service.marks.length > 0}
                  aria-label={`${service.name}, ${service.state.word}`}
                  title={`${service.name}: ${service.state.word}`}
                  onClick={() => onSelect(service.item)}
                >
                  <Dot tone={service.state.tone} live={service.state.live} />
                  <span>{service.label}</span>
                </button>
              </li>
            ))}
            {services.length > most && (
              <li>
                <button
                  type="button"
                  className="service"
                  aria-label={`${services.length - most} more of ${runtime.name}`}
                  onClick={() => onSelect(runtime.id)}
                >
                  +{services.length - most}
                </button>
              </li>
            )}
          </ul>
        )}
        {runtime.next !== undefined && (
          <NextStep action={runtime.next} runtime={runtime.name} onAction={onAction} />
        )}
      </div>
    </article>
  );
}

/** A device: its name, its address and its state, or the reason why it needs attention. */
export function DeviceCard({
  card,
  position,
  selected,
  onSelect,
}: {
  card: Card;
  position?: number;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  const [mark] = card.marks;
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
      <Badge look={protocolLook(card.protocol)} />
      <div className="card-text">
        <strong className="card-name" title={card.name}>
          {position !== undefined && <span className="position">{position}</span>}
          {card.name}
        </strong>
        {card.address !== undefined && <span className="card-address">{card.address}</span>}
        <span className="card-state" data-tone={card.state.tone} title={card.note}>
          <Dot tone={card.state.tone} live={card.state.live} />
          <span>{mark === undefined ? (card.note ?? card.state.word) : MARKS[mark]}</span>
        </span>
      </div>
    </article>
  );
}

/** Many devices of one protocol as one card: how many are connected, how many have a problem. */
export function FoldedCard({ branch, onToggle }: { branch: Branch; onToggle: () => void }) {
  return (
    <article className="card device folded" data-tone={branch.summary.tone}>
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
export function GroupFrame({ branch, onToggle }: { branch: Branch; onToggle: () => void }) {
  return (
    <section
      className={`group hue-${protocolLook(branch.protocol).hue}`}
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

/** What carries the control connection to a computer, and whether it answers there. */
export function RouteWords({ route }: { route: Route }) {
  return (
    <span className="route-words" data-tone={route.wire.tone}>
      {route.wire.secure ? (
        <Lock size={11} aria-label="Encrypted" />
      ) : (
        <Dot tone={route.wire.tone} live={route.wire.live} />
      )}
      {route.label} · {route.word}
    </span>
  );
}

/** The frame around the runtimes of a computer. Its heading shows the computer. */
export function ComputerBox({
  place,
  selected,
  onSelect,
}: {
  place: ComputerPlace;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  const { computer, continued, alone } = place;
  const { reachability } = computer;
  // The line to it says how it is reached, and its free place that nothing runs there.
  const trouble =
    computer.route === undefined && ["warning", "error"].includes(reachability.tone);
  return (
    <section
      className="computer"
      data-alone={alone}
      data-selected={selected}
      data-dimmed={computer.dimmed === true}
    >
      <button
        type="button"
        className="computer-name"
        data-item={computer.id}
        aria-pressed={selected}
        aria-label={`${computer.heading}, ${reachability.word}`}
        onClick={() => onSelect(computer.id)}
      >
        <Dot tone={reachability.tone} live={reachability.live} />
        <strong>{continued ? `${computer.heading}, continued` : computer.heading}</strong>
        {computer.caption !== "" && <Parts className="computer-caption" line={computer.caption} />}
        {trouble && (
          <span className="route-words" data-tone={reachability.tone}>
            {reachability.word}
          </span>
        )}
      </button>
    </section>
  );
}

/** A free place: what goes there, at a click. While truST is being installed, how far it is. */
export function SlotCell({
  place,
  onAdd,
}: {
  place: SlotPlace;
  /** Adds something here; the place of its menu is under the plus. */
  onAdd: (place: SlotPlace, at: Point) => void;
}) {
  const { slot, computer, hint } = place;
  if (slot === undefined) {
    return (
      <div className="slot installing" role="status">
        <LoaderCircle className="spin" size={18} aria-hidden="true" />
        <span className="slot-text">
          <strong>{computer?.reachability.word}</strong>
          <span>{computer?.inspector.about}</span>
        </span>
      </div>
    );
  }
  const [only, ...others] = slot.actions;
  return (
    <button
      type="button"
      className="slot"
      data-item={place.id}
      aria-label={slot.label}
      aria-haspopup={others.length > 0 ? "menu" : undefined}
      title={only?.reason ?? slot.label}
      disabled={others.length === 0 && only?.enabled !== true}
      onClick={(event) => {
        const box = event.currentTarget.getBoundingClientRect();
        onAdd(place, { x: box.left + 12, y: box.bottom + 4 });
      }}
    >
      <span className="plus">
        <Plus size={17} aria-hidden="true" />
      </span>
      <span className="slot-text">
        <strong>{slot.word}</strong>
        {hint !== undefined && <span>{hint}</span>}
      </span>
    </button>
  );
}
