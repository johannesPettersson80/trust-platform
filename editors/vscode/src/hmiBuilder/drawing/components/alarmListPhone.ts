// The alarm list on a phone display (specification 39, §4 item 5, "Phone display"): the tabs and
// the filters flow into as many rows as the width needs, and each alarm is a row of two lines, its
// state mark, priority and time on the first and its message, wrapping over two lines at most, on
// the second. Acknowledge is a 44 × 44 px touch target at the end of the row. Pages for rows that
// do not fit, as in the wide list. The parts keep the data attributes of the wide list's, which
// the display's alarm actions read.

import { alarmPriority, blinking, priorityMark, priorityName } from "../alarms";
import { fitWidth, textWidth, timeOfDay } from "../format";
import type { AlarmRowModel, AlarmTab, DrawFrame, HmiObjectModel, ListView } from "../model";
import { token } from "../parts";
import { say, translate } from "../speech";
import { el, SvgNode, text } from "../svg";
import { wrapLines } from "../wrap";
import { card, LIST_FOOTER, LIST_PAD, pager } from "./listParts";

/** A row of two lines, and the room its message may take: at most two lines. */
const ROW = 84;
const MESSAGE_LINE = 20;
/** The touch target of Acknowledge. */
const TARGET = 44;
/** The tabs' and the chips' pills, and the pitch of their rows: a row is as high as a touch area, which each pill
 * has about itself, at least 44 px high (§4 item 5). */
const TAB = { height: 32, pitch: TARGET };
const CHIP = { height: 28, pitch: TARGET };
const GAP = 6;

/** The invisible touch area of a pill: its width, or 44 px where that is more, about the pill, 44 px high. */
function tapTarget(x: number, pillTop: number, pillHeight: number, pillWidth: number): SvgNode {
  const width = Math.max(TARGET, pillWidth);
  return el("rect", {
    "data-part": "tap-target",
    x: x - (width - pillWidth) / 2,
    y: pillTop - (TARGET - pillHeight) / 2,
    width,
    height: TARGET,
    fill: "transparent",
  });
}

/** What the wide list worked out, which the narrow one draws. */
interface Narrow {
  tab: AlarmTab;
  view: ListView;
  /** The rows of the open tab after the filter and the sort. */
  rows: AlarmRowModel[];
  stale: boolean;
  tabs: Array<{ tab: AlarmTab; words: string; count: number }>;
  chips: Array<{ kind: string; value?: string; label: string; selected: boolean }>;
  /** How many rows the filter keeps of how many, or nothing while it keeps all. */
  count: string;
  /** What the list says when the open tab has no rows. */
  empty: string;
}

/** Pills of widths flowing left to right into rows of the given room, a new row when the next does
 * not fit: where each goes, and the height the rows take. */
function flow(widths: number[], width: number, pitch: number): { at: Array<[number, number]>; height: number } {
  const room = width - 2 * LIST_PAD;
  const at: Array<[number, number]> = [];
  let [x, row] = [0, 0];
  for (const pill of widths) {
    if (x > 0 && x + pill > room) [x, row] = [0, row + 1];
    at.push([LIST_PAD + x, row * pitch]);
    x += pill + GAP;
  }
  return { at, height: widths.length === 0 ? 0 : (row + 1) * pitch };
}

export function drawNarrowAlarmList(object: HmiObjectModel, frame: DrawFrame, data: Narrow): SvgNode {
  const [width, height] = object.size;
  const alarms = frame.alarms;
  const { tab, view, rows, stale } = data;
  const children: SvgNode[] = [card(width, height, stale)];

  // The tabs, then the filters, each flowing into rows.
  const tabWidths = data.tabs.map(({ words, count }) => Math.round(textWidth(`${words} ${count}`, 14, 700) + 20));
  const tabsFlow = flow(tabWidths, width, TAB.pitch);
  data.tabs.forEach(({ tab: name, words, count }, index) => {
    const [x, y] = tabsFlow.at[index];
    const selected = name === tab;
    children.push(
      el(
        "g",
        {
          "data-part": "alarm-tab",
          "data-alarm-tab": name,
          "data-selected": selected ? "true" : undefined,
          cursor: "pointer",
        },
        [
          el("rect", {
            x,
            y: 8 + y,
            width: tabWidths[index],
            height: TAB.height,
            rx: TAB.height / 2,
            fill: selected ? token("raised") : "transparent",
            stroke: selected ? token("accent") : "none",
          }),
          text(`${words} ${count}`, {
            x: x + tabWidths[index] / 2,
            y: 8 + y + 21,
            fill: selected ? token("accent") : token("muted"),
            "font-size": 14,
            "font-weight": selected ? 700 : 550,
            "text-anchor": "middle",
          }),
          tapTarget(x, 8 + y, TAB.height, tabWidths[index]),
        ],
      ),
    );
  });
  const chipsTop = 8 + tabsFlow.height + 4;
  const chipWidths = data.chips.map((chip) => Math.round(textWidth(chip.label, 14, 600) + 24));
  const countWidth = data.count ? Math.ceil(textWidth(data.count, 14)) : 0;
  const chipsFlow = flow(data.count ? [...chipWidths, countWidth] : chipWidths, width, CHIP.pitch);
  data.chips.forEach((chip, index) => {
    const [x, y] = chipsFlow.at[index];
    children.push(
      el(
        "g",
        {
          "data-part": "alarm-filter",
          "data-alarm-filter": chip.kind,
          "data-value": chip.value,
          "data-selected": chip.selected ? "true" : undefined,
          cursor: "pointer",
        },
        [
          el("rect", {
            x,
            y: chipsTop + y,
            width: chipWidths[index],
            height: CHIP.height,
            rx: CHIP.height / 2,
            fill: chip.selected ? token("raised") : "transparent",
            stroke: chip.selected ? token("accent") : token("border"),
          }),
          text(chip.label, {
            x: x + chipWidths[index] / 2,
            y: chipsTop + y + 19,
            fill: chip.selected ? token("accent") : token("muted"),
            "font-size": 14,
            "font-weight": 600,
            "text-anchor": "middle",
          }),
          tapTarget(x, chipsTop + y, CHIP.height, chipWidths[index]),
        ],
      ),
    );
  });
  if (data.count) {
    const [x, y] = chipsFlow.at[chipsFlow.at.length - 1];
    children.push(
      text(data.count, { x, y: chipsTop + y + 19, fill: token("muted"), "font-size": 14, "data-part": "alarm-count" }),
    );
  }

  // The rows, paged when they do not fit.
  const rowsTop = chipsTop + chipsFlow.height + 4;
  const room = (footer: boolean): number =>
    Math.max(1, Math.floor((height - rowsTop - (footer ? LIST_FOOTER : 8)) / ROW));
  const paged = rows.length > room(false);
  const capacity = paged ? room(true) : room(false);
  const lastPage = Math.max(0, Math.floor((rows.length - 1) / capacity) * capacity);
  const first = Math.min(Math.max(0, view.first ?? 0), lastPage);
  const shown = rows.slice(first, first + capacity);
  if (paged)
    children.push(pager("alarm", first, shown.length, rows.length, width - LIST_PAD, height - LIST_FOOTER + 4, TARGET));
  if (shown.length === 0) {
    children.push(
      text(data.empty, {
        x: width / 2,
        y: rowsTop + (height - rowsTop) / 2,
        fill: token("muted"),
        "font-size": 15,
        "font-weight": 550,
        "text-anchor": "middle",
      }),
    );
  }
  shown.forEach((row, index) => {
    const acknowledging = alarms?.pending?.[row.path]?.includes("acknowledge") === true;
    children.push(drawRow(row, tab, rowsTop + index * ROW, width, stale, acknowledging, frame.nowMs ?? 0));
  });
  return el(
    "g",
    { class: "hmi-object hmi-alarm-list", "data-narrow": "true", "data-stale": stale ? "true" : undefined },
    children,
  );
}

/** An alarm's two lines and, where the runtime lets this session acknowledge it, its button. */
function drawRow(
  row: AlarmRowModel,
  tab: AlarmTab,
  top: number,
  width: number,
  stale: boolean,
  acknowledging: boolean,
  nowMs: number,
): SvgNode {
  const priority = alarmPriority(row.priority);
  const acknowledge = tab === "active" && (row.actions?.includes("acknowledge") ?? false);
  const mark = priorityMark(priority, LIST_PAD + 10, top + 22, 20);
  if (row.unacknowledged && !stale) blinking(mark, nowMs);
  const name = priorityName(priority);
  const bold = row.unacknowledged ? 700 : 550;
  const room = width - 2 * LIST_PAD - (acknowledge ? TARGET + 8 : 0);
  const message = wrapLines(translate(row.message || row.path), room, 15, bold);
  const lines =
    message.length > 2 ? [message[0], fitWidth(message.slice(1).join(" "), room, 15, bold)] : message.slice(0, 2);
  const children: SvgNode[] = [
    // The whole row opens the alarm (§5.7, item 4).
    el("rect", { x: 1, y: top, width: Math.max(0, width - 2), height: ROW, fill: "transparent", cursor: "pointer" }),
    el("line", { x1: LIST_PAD, y1: top, x2: width - LIST_PAD, y2: top, stroke: token("line"), "stroke-width": 1 }),
    mark,
    el("g", { "data-part": "alarm-line", "data-line": "1" }, [
      text(name, {
        x: LIST_PAD + 28,
        y: top + 27,
        fill: token("text"),
        "font-size": 14,
        "font-weight": 600,
        "data-column": "priority",
      }),
      text(timeOfDay(row.since_ms), {
        x: LIST_PAD + 28 + Math.ceil(textWidth(name, 14, 600)) + 12,
        y: top + 27,
        fill: token("muted"),
        "font-size": 14,
        "font-weight": 400,
        "font-variant-numeric": "tabular-nums",
        "data-column": "time",
      }),
    ]),
    el(
      "g",
      { "data-part": "alarm-line", "data-line": "2" },
      lines.map((line, index) =>
        text(line, {
          x: LIST_PAD,
          y: top + 52 + index * MESSAGE_LINE,
          fill: token("text"),
          "font-size": 15,
          "font-weight": bold,
          "data-column": "message",
        }),
      ),
    ),
  ];
  if (acknowledge) {
    const left = width - LIST_PAD - TARGET;
    const buttonTop = top + (ROW - TARGET) / 2;
    // While the acknowledgement is on its way the button says so and takes no press (§13.5 item 4).
    const colour = token(acknowledging ? "pending" : "accent");
    const words = say(acknowledging ? "Sending…" : "Acknowledge");
    children.push(
      el(
        "g",
        {
          "data-alarm-action": "acknowledge",
          "data-alarm": row.path,
          "data-outcome": acknowledging ? "pending" : undefined,
          "data-disabled": acknowledging ? "true" : undefined,
          "aria-label": words,
          cursor: acknowledging ? undefined : "pointer",
        },
        [
          { ...el("title"), text: words },
          el("rect", {
            "data-part": "acknowledge-target",
            x: left,
            y: buttonTop,
            width: TARGET,
            height: TARGET,
            rx: 12,
            fill: token("raised"),
            stroke: colour,
          }),
          text(acknowledging ? "…" : "✓", {
            x: left + TARGET / 2,
            y: buttonTop + 29,
            fill: colour,
            "font-size": 20,
            "font-weight": 700,
            "text-anchor": "middle",
          }),
        ],
      ),
    );
  }
  return el("g", { "data-part": "alarm-row", "data-alarm": row.path }, children);
}
