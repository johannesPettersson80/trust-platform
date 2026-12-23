// What stands around this computer and is not on the canvas yet (specification 25 §5.2): a row of
// cards under the canvas, each with the one button that puts it there. Rust says what a thing is,
// what its button does, and when the shelf opens.

import React from "react";
import { Check, Download, Ellipsis, Plus, Radar, X } from "lucide-react";

import { Actions } from "./ActionButton";
import { Badge, Name, symbolLook } from "./look";
import type { MenuAt } from "./Menu";
import type { FoundCard, Shelf as ShelfView } from "./shelfTypes";
import type { Action } from "./types";

interface Does {
  onAction: (action: Action) => void;
  /** Opens a menu at a button, for a card that offers several things. */
  onMenu: (menu: MenuAt) => void;
}

export function Shelf({
  shelf,
  onAction,
  onMenu,
  onPutAside,
}: Does & {
  shelf: ShelfView;
  /** Takes the cards off the shelf until the next search. */
  onPutAside: (cards: string[]) => void;
}) {
  const { close, progress } = shelf;
  const isKnown = (card: FoundCard) => card.known !== undefined && card.add === undefined;
  const cards = shelf.cards.filter((card) => !isKnown(card));
  const known = shelf.cards.filter(isKnown);
  return (
    <section className="shelf" aria-label={shelf.title}>
      {progress !== undefined && (
        <div
          className="shelf-progress"
          role="progressbar"
          aria-label={shelf.summary}
          aria-valuenow={progress}
          aria-valuemin={0}
          aria-valuemax={100}
          style={{ width: `${progress}%` }}
        />
      )}
      <header>
        <Radar
          className={progress === undefined ? undefined : "spin"}
          size={17}
          strokeWidth={1.8}
          aria-hidden="true"
        />
        <h2>{shelf.title}</h2>
        {shelf.summary !== undefined && (
          <span className="card-sub" role="status">
            {shelf.summary}
          </span>
        )}
        <span className="spacer" />
        <Actions actions={shelf.actions} className="shelf-actions" onAction={onAction} />
        {close !== undefined && (
          <button
            type="button"
            className="quiet-icon"
            aria-label={close.label}
            title={close.label}
            onClick={() => {
              onPutAside(shelf.cards.map((card) => card.id));
              onAction(close);
            }}
          >
            <X size={16} aria-hidden="true" />
          </button>
        )}
      </header>
      {shelf.error_text !== undefined && (
        <p className="shelf-text" data-tone="error" role="alert">
          {shelf.error_text}
        </p>
      )}
      {shelf.empty_text !== undefined && <p className="shelf-text">{shelf.empty_text}</p>}
      {shelf.cards.length > 0 && (
        <div className="shelf-body">
          {cards.length > 0 && (
            <ul className="shelf-cards">
              {cards.map((card) => (
                <Found
                  key={card.id}
                  card={card}
                  putAside={shelf.put_aside}
                  onAction={onAction}
                  onMenu={onMenu}
                  onPutAside={() => onPutAside([card.id])}
                />
              ))}
            </ul>
          )}
          {known.length > 0 && (
            <div className="shelf-known">
              <span id="shelf-known-heading">{shelf.known_heading}</span>
              <ul aria-labelledby="shelf-known-heading">
                {known.map((card) => (
                  <Known key={card.id} card={card} onAction={onAction} onMenu={onMenu} />
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </section>
  );
}

/** How a thing was found and what it said, for its tooltip. */
function detailsOf(card: FoundCard): string {
  return card.details.map((row) => `${row.label}: ${row.value}`).join("\n");
}

/** One found thing that the canvas shows already: its name, which leads there. */
function Known({ card, onAction, onMenu }: Does & { card: FoundCard }) {
  const { known, more } = card;
  return known === undefined ? null : (
    <li>
      <button
        type="button"
        className="known-thing"
        aria-label={`${card.title}, ${known.text}. ${known.show.label}`}
        title={[known.text, detailsOf(card)].filter((text) => text !== "").join("\n")}
        onClick={() => onAction(known.show)}
        onContextMenu={(event) => {
          event.preventDefault();
          if (more.length > 0) {
            const { left, bottom } = event.currentTarget.getBoundingClientRect();
            onMenu({ x: left, y: bottom + 4, title: card.title, actions: more });
          }
        }}
      >
        <Check size={13} strokeWidth={2.4} aria-hidden="true" />
        {card.title}
      </button>
    </li>
  );
}

/** One found thing, which is not on the canvas yet. */
export function Found({
  card,
  putAside,
  onAction,
  onMenu,
  onPutAside,
}: Does & {
  card: FoundCard;
  putAside?: string;
  onPutAside?: () => void;
}) {
  const { add, known, more } = card;
  const Icon = add?.actions[0]?.id === "install" ? Download : Plus;
  const menuAt = (event: React.MouseEvent, title: string, actions: Action[]) => {
    const { left, bottom } = event.currentTarget.getBoundingClientRect();
    onMenu({ x: left, y: bottom + 4, title, actions });
  };
  return (
    <li
      className="found-card"
      data-known={known !== undefined}
      title={detailsOf(card) || undefined}
    >
      <Badge look={symbolLook(card.symbol)} size="m" />
      <div className="card-text">
        <strong className="found-name" title={card.title}>
          <Name text={card.title} />
        </strong>
        {card.what !== undefined && <span className="found-what">{card.what}</span>}
        <div className="found-line">
          <span className="found-place">
            {card.via}
            {card.place !== undefined && <span className="card-address">{card.place}</span>}
          </span>
          {add !== undefined && (
            <button
              type="button"
              className="button small found-add"
              aria-haspopup={add.actions.length > 1 ? "menu" : undefined}
              aria-label={add.label}
              title={add.label}
              onClick={(event) => {
                const [only, ...others] = add.actions;
                if (others.length > 0) {
                  menuAt(event, add.label, add.actions);
                } else if (only !== undefined) {
                  onAction(only);
                }
              }}
            >
              <Icon size={15} strokeWidth={2.4} aria-hidden="true" />
              {add.word}
            </button>
          )}
        </div>
        {[card.note, card.reason].map(
          (text) =>
            text !== undefined && (
              <span key={text} className="found-note">
                {text}
              </span>
            ),
        )}
        {known !== undefined && (
          <span className="found-known">
            <Check size={14} strokeWidth={2.4} aria-hidden="true" />
            {known.text}
            <button type="button" className="link" onClick={() => onAction(known.show)}>
              {known.show.label}
            </button>
          </span>
        )}
      </div>
      <div className="found-corner">
        {more.length > 0 && (
          <button
            type="button"
            className="quiet-icon"
            aria-haspopup="menu"
            aria-label={`More for ${card.title}`}
            title="More"
            onClick={(event) => menuAt(event, card.title, more)}
          >
            <Ellipsis size={15} aria-hidden="true" />
          </button>
        )}
        {onPutAside !== undefined && (
          <button
            type="button"
            className="quiet-icon"
            aria-label={`${putAside}: ${card.title}`}
            title={putAside}
            onClick={onPutAside}
          >
            <X size={14} aria-hidden="true" />
          </button>
        )}
      </div>
    </li>
  );
}
