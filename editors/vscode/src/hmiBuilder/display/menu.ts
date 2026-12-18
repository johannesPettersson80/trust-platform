// The menu of a phone display (specification 39, §4 item 11): below 600 px wide the side bar and
// the tabs are not shown. A menu button at the start of the top bar opens a drawer over the page,
// which lists the pages and holds the top bar's tools. This module builds the button, the drawer
// and the dimmed area behind it, and opens and closes the drawer; what stands in the drawer is the
// frame's. Layout, styling and the open or closed state are all it keeps: no rule of the runtime.

import { say } from "../drawing/speech";
import { icon } from "./icons";
import { PHONE_QUERY, TOP_BAR_HEIGHT } from "./shell";

/** The styles of the menu. On a wider display the button, the strip and the dimmed area are not
 * shown, and the drawer is no box at all: its tools stand in the top bar as before. */
export const MENU_CSS = `
.hmi-menu-button, .hmi-menubar, .hmi-scrim, .hmi-menu-pages { display: none; }
.hmi-menu { display: contents; }
@media ${PHONE_QUERY} {
  .hmi-menubar { display: flex; align-items: center; flex: none; box-sizing: border-box; height: ${TOP_BAR_HEIGHT}px; padding: 0 8px; background: var(--hmi-surface); border-bottom: 1px solid var(--hmi-border); }
  .hmi-menu-button { font: 600 14px var(--hmi-font); display: inline-flex; align-items: center; justify-content: center; grid-column: 1; grid-row: 1; justify-self: start; box-sizing: border-box; width: 44px; height: 44px; padding: 0; border-radius: 22px; border: 1px solid var(--hmi-border); background: transparent; color: var(--hmi-text); cursor: pointer; }
  .hmi-menu-button[aria-expanded="true"] { background: var(--hmi-raised); }
  .hmi-menu { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-content: start; gap: 8px; position: absolute; z-index: 6; top: ${TOP_BAR_HEIGHT}px; bottom: 0; left: 0; box-sizing: border-box; width: min(320px, calc(100% - 48px)); overflow-y: auto; overscroll-behavior: contain; padding: 12px 10px 16px; background: var(--hmi-surface); border-right: 1px solid var(--hmi-border); box-shadow: 12px 0 40px rgba(0, 0, 0, 0.4); }
  .hmi-frame:not([data-menu="open"]) .hmi-menu { visibility: hidden; }
  .hmi-menu > * { grid-column: 1 / -1; min-width: 0; }
  .hmi-menu-pages { display: flex; flex-direction: column; gap: 2px; padding-bottom: 10px; margin-bottom: 2px; border-bottom: 1px solid var(--hmi-border); }
  .hmi-menu .hmi-clock { padding: 4px 12px; }
  .hmi-menu > .hmi-language { grid-column: 1; }
  .hmi-menu .hmi-language-button { box-sizing: border-box; width: 100%; justify-content: flex-start; }
  .hmi-menu > .hmi-theme-switch { justify-self: start; box-sizing: border-box; width: auto; display: inline-flex; align-items: center; gap: 8px; padding: 0 16px; }
  .hmi-menu > .hmi-theme-switch::after { content: attr(aria-label); font: 600 14px var(--hmi-font); }
  .hmi-menu > .hmi-language + .hmi-theme-switch { grid-column: 2; }
  .hmi-menu .hmi-session { max-width: 100%; box-sizing: border-box; }
  .hmi-menu .hmi-user { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hmi-scrim { display: none; position: absolute; z-index: 5; inset: ${TOP_BAR_HEIGHT}px 0 0 0; background: rgba(0, 0, 0, 0.5); }
  .hmi-frame[data-menu="open"] .hmi-scrim { display: block; }
  .hmi-frame[data-menu="open"] .hmi-main { isolation: isolate; }
}
`;

/** The menu's two visible parts: the button, and the drawer that opens from it. */
export interface Menu {
  /** The button, at the start of the top bar or of the strip that stands without a top bar. */
  button: HTMLButtonElement;
  /** The drawer: the pages, then the tools the top bar puts in. */
  drawer: HTMLElement;
}

let built = 0;

/** The button and the drawer, the drawer holding `pages` when the screen has navigation. */
export function buildMenu(document: Document, pages: HTMLElement | undefined): Menu {
  const drawer = document.createElement("div");
  drawer.className = "hmi-menu";
  drawer.id = `hmi-menu-${(built += 1)}`;
  drawer.setAttribute("data-part", "menu");
  if (pages) drawer.append(pages);
  const button = document.createElement("button");
  button.type = "button";
  button.className = "hmi-menu-button";
  button.setAttribute("data-action", "menu");
  button.setAttribute("aria-label", say("Menu"));
  button.setAttribute("aria-expanded", "false");
  button.setAttribute("aria-controls", drawer.id);
  showIcon(button, false);
  return { button, drawer };
}

function showIcon(button: HTMLButtonElement, open: boolean): void {
  const drawn = icon(button.ownerDocument, open ? "close" : "menu");
  if (drawn) button.replaceChildren(drawn);
}

/**
 * Opens and closes the drawer (§4 item 11). The button toggles it; choosing a page, a click
 * outside the drawer and the button, and Escape close it, as does a window that grows to a width
 * that is no phone display. While it is open the page behind takes no presses and no focus.
 * Opening moves the focus into the drawer; closing with the button or Escape returns it.
 */
export function wireMenu(menu: Menu, parts: { frame: HTMLElement; main: HTMLElement }, signal?: AbortSignal): void {
  const { button, drawer } = menu;
  const { frame, main } = parts;
  const document = frame.ownerDocument;
  const scrim = document.createElement("div");
  scrim.className = "hmi-scrim";
  scrim.setAttribute("data-part", "menu-scrim");
  frame.append(scrim);
  const isOpen = (): boolean => frame.getAttribute("data-menu") === "open";
  const show = (open: boolean): void => {
    if (open) frame.setAttribute("data-menu", "open");
    else frame.removeAttribute("data-menu");
    button.setAttribute("aria-expanded", String(open));
    main.toggleAttribute("inert", open);
    showIcon(button, open);
  };
  const open = (): void => {
    show(true);
    const first =
      drawer.querySelector<HTMLElement>('a[aria-current="page"]') ??
      drawer.querySelector<HTMLElement>("a[href], button");
    first?.focus({ preventScroll: true });
  };
  const close = (refocus: boolean): void => {
    if (!isOpen()) return;
    show(false);
    if (refocus) button.focus({ preventScroll: true });
  };
  button.addEventListener("click", () => (isOpen() ? close(true) : open()));
  drawer.addEventListener("click", (event) => {
    if ((event.target as Element | null)?.closest?.("a[href]")) close(false);
  });
  // A press on the button replaces the icon it landed on, so by the time it reaches the document that
  // node is no longer inside the button: the event's own path says where it began.
  const outside = (event: MouseEvent): void => {
    const path = event.composedPath();
    if (isOpen() && !path.includes(drawer) && !path.includes(button)) close(false);
  };
  // The language list closes on Escape too, and says so by preventing the default: that Escape is its.
  const escape = (event: KeyboardEvent): void => {
    if (event.key === "Escape" && !event.defaultPrevented && isOpen()) close(true);
  };
  const phone = document.defaultView?.matchMedia?.(PHONE_QUERY);
  const widened = (): void => {
    if (!phone?.matches) close(false);
  };
  document.addEventListener("click", outside);
  document.addEventListener("keydown", escape);
  phone?.addEventListener?.("change", widened);
  signal?.addEventListener(
    "abort",
    () => {
      document.removeEventListener("click", outside);
      document.removeEventListener("keydown", escape);
      phone?.removeEventListener?.("change", widened);
    },
    { once: true },
  );
}
