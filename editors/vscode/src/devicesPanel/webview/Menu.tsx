// The menu of an item (specification 25 §5.4): the same actions as its panel, at the pointer; and
// the menu of a free place, with what fits there. A refused action stays in the menu with its reason, and one that cannot be undone asks first.

import React from "react";

import { emphasisClass } from "./ActionButton";
import type { Action } from "./types";

export interface MenuAt {
  x: number;
  y: number;
  /** What the actions belong to; the place after the last computer belongs to nothing. */
  item?: string;
  /** What the menu is called. */
  title: string;
  actions: Action[];
}

/** The distance that the menu keeps from the edge of the window. */
const EDGE = 8;

export function ItemMenu({
  menu,
  onAction,
  onClose,
}: {
  menu: MenuAt;
  onAction: (action: Action) => void;
  onClose: () => void;
}) {
  const [asking, setAsking] = React.useState<Action | undefined>(undefined);
  const [at, setAt] = React.useState({ x: menu.x, y: menu.y });
  const box = React.useRef<HTMLDivElement>(null);
  React.useLayoutEffect(() => {
    const { offsetWidth: w = 0, offsetHeight: h = 0 } = box.current ?? {};
    setAt({
      x: Math.max(EDGE, Math.min(menu.x, window.innerWidth - w - EDGE)),
      y: Math.max(EDGE, Math.min(menu.y, window.innerHeight - h - EDGE)),
    });
    box.current?.querySelector<HTMLElement>("button")?.focus();
  }, [menu, asking]);
  React.useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    return () => before?.focus?.({ preventScroll: true });
  }, []);
  const choose = (action: Action) => {
    onClose();
    onAction(action);
  };
  const onKeyDown = (event: React.KeyboardEvent) => {
    const buttons = [...(box.current?.querySelectorAll<HTMLElement>("button") ?? [])];
    const now = buttons.indexOf(document.activeElement as HTMLElement);
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step !== 0) {
      event.preventDefault();
      buttons[(now + step + buttons.length) % buttons.length]?.focus();
    } else if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    }
  };
  return (
    <div className="menu-shade" onPointerDown={onClose} onContextMenu={(event) => event.preventDefault()}>
      <div
        ref={box}
        className="menu"
        role={asking === undefined ? "menu" : "alertdialog"}
        aria-label={menu.title}
        style={{ left: at.x, top: at.y }}
        onPointerDown={(event) => event.stopPropagation()}
        onKeyDown={onKeyDown}
      >
        {asking?.confirm === undefined ? (
          menu.actions.map((action) => (
            <button
              key={action.id}
              type="button"
              role="menuitem"
              className={`menu-item ${action.emphasis === "danger" ? "danger" : ""}`}
              aria-disabled={!action.enabled}
              onClick={() => {
                if (!action.enabled) {
                  return;
                }
                if (action.confirm === undefined) {
                  choose(action);
                } else {
                  setAsking(action);
                }
              }}
            >
              <span>{action.label}</span>
              {!action.enabled && action.reason !== undefined && <small>{action.reason}</small>}
            </button>
          ))
        ) : (
          <div className="menu-question">
            <p>{asking.confirm.text}</p>
            <div className="row">
              <button
                type="button"
                className={`button ${emphasisClass(asking) || "primary"}`}
                onClick={() => choose(asking)}
              >
                {asking.confirm.confirm}
              </button>
              <button type="button" className="button" onClick={onClose}>
                {asking.confirm.cancel}
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
