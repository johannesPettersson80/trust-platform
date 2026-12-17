// The labels of controls on a phone display (specification 39, §4 item 5, "Phone display"): a
// label is never cut. A button's text wraps inside its pill; another control's label stays where
// the control draws it when it fits there on one line, and otherwise wraps above the control.
// The layout grows the control by the lines, and the drawers draw the same lines.

import type { HmiObjectModel } from "./model";
import { textWidth } from "./measure";
import { translate } from "./speech";
import { wrapLines } from "./wrap";

/** The least height of a touch target (§3.5 item 2). */
export const TOUCH = 44;
/** The caption of a control: its lines' size, weight and height, and the room above them. */
export const CAPTION = { size: 14, weight: 500, line: 18, top: 8 };
/** A button's text: its size, weight and line, the height it keeps above and below its lines, and
 * the width it leaves for the outcome's sign. */
const BUTTON = { size: 16, weight: 650, line: 20, padding: 24, away: 52 };
/** A page button's text. */
const PAGE_BUTTON = { size: 15, weight: 600, line: 20, padding: 24, away: 24 };
/** The setpoint's height from which its label has a line of its own (§5.8). */
const TALL = 80;

/** Whether a control's text is its content, drawn inside it: the buttons. */
export function isButton(type: string): boolean {
  return type === "button" || type === "pulse-button" || type === "page-button";
}

/** The lines a button's text takes in a width: its text, else its label (a page button's, else
 * the page it goes to), put in the display's language by `speak`: the layout translates a page's
 * words, a drawer already has them translated. */
export function buttonLines(
  object: HmiObjectModel,
  width: number,
  speak: (words: string) => string = translate,
): string[] {
  const style = object.type === "page-button" ? PAGE_BUTTON : BUTTON;
  const own = object.text ?? object.label ?? (object.type === "page-button" ? (object.click?.page ?? "") : "");
  return wrapLines(speak(own), Math.max(1, width - style.away), style.size, style.weight);
}

/** The room a control draws its label in on one line, at 14 px, or undefined where it draws none;
 * `body` is the height of the control's body. */
function labelRoom(object: HmiObjectModel, width: number, body: number): number | undefined {
  switch (object.type) {
    case "setpoint":
    case "numeric-input":
      return body >= TALL ? width - 32 : width - 144;
    case "switch":
      return width - 82;
    case "selector":
      return width / 2 - 20;
    case "slider":
      return width - 8;
    default:
      return undefined;
  }
}

/** The lines of a control's caption, when its label does not fit its place on one line: the label
 * wrapped within the width less 32 px. Buttons have none, their text is inside them. */
function captionLines(object: HmiObjectModel, width: number, body: number): string[] | undefined {
  if (!object.label || isButton(object.type)) return undefined;
  const room = labelRoom(object, width, body);
  if (room === undefined) return undefined;
  const label = translate(object.label);
  if (textWidth(label, CAPTION.size, CAPTION.weight) <= room) return undefined;
  return wrapLines(label, width - 32, CAPTION.size, CAPTION.weight);
}

/** The height of a caption of `lines` lines. */
export function captionHeight(lines: string[]): number {
  return CAPTION.top + lines.length * CAPTION.line;
}

/** A control laid out in a width on a phone display: its height, at least 44 px and its design
 * height, and for a button its text's lines, else its caption above it, whose lines it keeps. */
export function controlSize(object: HmiObjectModel, width: number): { height: number; caption?: string[] } {
  const base = Math.max(TOUCH, object.size[1]);
  if (isButton(object.type)) {
    const style = object.type === "page-button" ? PAGE_BUTTON : BUTTON;
    return { height: Math.max(base, style.padding + style.line * buttonLines(object, width).length) };
  }
  const caption = captionLines(object, width, base);
  return caption ? { height: base + captionHeight(caption), caption } : { height: base };
}
