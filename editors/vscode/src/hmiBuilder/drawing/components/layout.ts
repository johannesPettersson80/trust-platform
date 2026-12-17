// Layout components: panel, group, line and page button (§5.2).

import { buttonLines } from "../controlLabels";
import { fitWidth } from "../format";
import type { DrawFrame, HmiObjectModel } from "../model";
import { card, token } from "../parts";
import { el, SvgNode, text } from "../svg";

/** A panel: a surface card that groups the objects drawn on it, with its title. */
export function drawPanel(object: HmiObjectModel): SvgNode {
  const [width, height] = object.size;
  const children: SvgNode[] = [card(width, height, undefined, 16)];
  if (object.label) {
    children.push(
      text(fitWidth(object.label, width - 36, 15, 600), {
        x: 18,
        y: 30,
        fill: token("text"),
        "font-size": 15,
        "font-weight": 600,
      }),
    );
  }
  return el("g", { class: "hmi-object hmi-panel" }, children);
}

/** A group: a titled outline around related objects, without a fill. */
export function drawGroup(object: HmiObjectModel): SvgNode {
  const [width, height] = object.size;
  const children: SvgNode[] = [
    el("rect", {
      x: 0.5,
      y: 0.5,
      width: width - 1,
      height: height - 1,
      rx: 14,
      fill: "none",
      stroke: token("border"),
      "stroke-width": 1.5,
    }),
  ];
  if (object.label) {
    // The letter spacing widens each letter by 0.3 px beyond the font's width.
    const room = width - 32 - 0.3 * Array.from(object.label).length;
    children.push(
      text(fitWidth(object.label, room, 14, 600), {
        x: 16,
        y: 26,
        fill: token("muted"),
        "font-size": 14,
        "font-weight": 600,
        "letter-spacing": 0.3,
      }),
    );
  }
  return el("g", { class: "hmi-object hmi-group" }, children);
}

/** A line across the middle of its box; rotate the object for other directions. */
export function drawLine(object: HmiObjectModel): SvgNode {
  const [width, height] = object.size;
  return el("g", { class: "hmi-object hmi-line" }, [
    el("line", {
      x1: 0,
      y1: height / 2,
      x2: width,
      y2: height / 2,
      stroke: token("border"),
      "stroke-width": Math.max(1, Math.min(height, 4)),
      "stroke-linecap": "round",
    }),
  ]);
}

/** A page button: a pill with its label; its click names the page (§5.4). On a phone display the
 * label wraps and the button has grown to hold its lines (§4 item 5). */
export function drawPageButton(object: HmiObjectModel, frame?: DrawFrame): SvgNode {
  const [width, height] = object.size;
  const label = object.text ?? object.label ?? object.click?.page ?? "";
  const lines = frame?.phone ? buttonLines(object, width, (words) => words) : [fitWidth(label, width - 24, 15, 600)];
  const first = height / 2 + 5 - ((lines.length - 1) * 20) / 2;
  return el("g", { class: "hmi-object hmi-page-button" }, [
    el("rect", {
      x: 0.5,
      y: 0.5,
      width: width - 1,
      height: height - 1,
      rx: frame?.phone ? Math.min((height - 1) / 2, 22) : (height - 1) / 2,
      fill: token("raised"),
      stroke: token("border"),
    }),
    ...lines.map((line, index) =>
      text(line, {
        x: width / 2,
        y: first + index * 20,
        fill: token("text"),
        "font-size": 15,
        "font-weight": 600,
        "text-anchor": "middle",
      }),
    ),
  ]);
}
