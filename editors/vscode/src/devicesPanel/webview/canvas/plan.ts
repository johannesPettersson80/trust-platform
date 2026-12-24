// Where everything on the canvas is drawn (specification 25 §5.7). It reads identities, groupings
// and sizes from the view and never a state or a rule: Rust decides what is shown, under which
// runtime it hangs and what it says; this module only places it.
//
// - The runtimes stand side by side, in the order of the view, and too many for one row go on in the next.
//   Each card is as high as what stands in it.
// - What a runtime reaches hangs under it, each protocol by a line of its own: one device as a card, several in a
//   frame that folds.
// - What several runtimes use stands once, under all of them.
// - Every computer is a frame with its runtimes in it, and so is a network of several computers. A frame goes on
//   in a second one only when the plant would get too small to read.
// - The lines are drawn by `wiring`.
// - What the user moved keeps its distance from the place this module gives it. A moved computer takes everything
//   along that is in it, and no other one makes room for it.

import type {
  Action,
  Branch,
  Card,
  Computer,
  DevicesView,
  Pill,
  Runtime,
  Service,
  SharedWire,
  Vacancy,
} from "../types";
import { linesOf, rowsOfChips, widthOf } from "./ruler";
import { BESIDE, NEAR } from "./routes";
import {
  type LabelPlace,
  LEVELS,
  type Lead,
  type LinePlace,
  roomFor,
  roomForPeers,
  wiringOf,
} from "./wiring";

export interface Point {
  x: number;
  y: number;
}

export interface Box extends Point {
  w: number;
  h: number;
}

/** A runtime's card. */
export interface PlcPlace {
  id: string;
  runtime: Runtime;
  computer: Computer;
  /** Its row, counted from 0. */
  row: number;
  box: Box;
  /** The lower edge of the frames around it. */
  floor: number;
}

/** The free place in the frame of a computer. */
export interface VacancyPlace {
  id: string;
  computer: Computer;
  vacancy: Vacancy;
  box: Box;
}

/** A device's card, or the one card of a folded branch. */
export interface CardPlace {
  id: string;
  card: Card;
  /** The branch that the card stands for while it is folded. */
  folded?: Branch;
  box: Box;
}

/** What several runtimes use: a card, a frame of devices, or the one card of a folded frame. */
export interface SharedPlace {
  id: string;
  branch: Branch;
  wires: SharedWire[];
  box: Box;
}

/** The frame around the devices of a branch that folds. */
export interface GroupPlace {
  id: string;
  branch: Branch;
  box: Box;
}

/** The frame around the computers of one network. */
export interface FramePlace {
  id: string;
  /** The network's name. */
  label: string;
  box: Box;
}

/** The frame around the runtimes of a computer, headed by its name. */
export interface ComputerPlace {
  /** The computer's frames in two rows have an identity each. */
  id: string;
  computer: Computer;
  /** The words under its name that its head has room for. */
  caption: string;
  /** How high its head is. */
  head: number;
  box: Box;
}

export interface Plan {
  frames: FramePlace[];
  computers: ComputerPlace[];
  plcs: PlcPlace[];
  vacancies: VacancyPlace[];
  groups: GroupPlace[];
  cards: CardPlace[];
  shared: SharedPlace[];
  lines: LinePlace[];
  labels: LabelPlace[];
  /** What the picture takes, with a margin around it. */
  area: Box;
}

export interface PlanOptions {
  /** The folded branches that the user opened, and the open ones that the user folded. */
  toggled: ReadonlySet<string>;
  /** How far the user moved a computer, a runtime or a frame of devices. */
  moved: Readonly<Record<string, Point>>;
}

/** A runtime's card. The heights are those of `canvas.css`. */
const PLC = { w: 320, text: 320 - 32 - 38 - 12, room: 320 - 32 };
/** A device's card. */
const DEVICE = { w: 240, text: 240 - 28 - 38 - 12, least: 78 };
const MARGIN = 40;
const CARD_GAP = 12;
const BRANCH_GAP = 30;
/** Between two devices that several runtimes use: many lines arrive there. */
const SHARED_GAP = 64;
const PLC_GAP = 64;
/** Between two cards whose runtimes talk to each other. */
const WORDS_BETWEEN = 132;
const GROUP = { pad: 12, head: 38 };
const FRAME = { pad: 24, head: 44 };
const COMPUTER = { pad: 14, foot: 14 };
/** The head of a computer's frame: its edges, its symbol, the room between its parts, and its button. */
const HEAD = { top: 12, foot: 11, left: 16, right: 14, symbol: 18, gap: 10, button: 28 };
const ROW_GAP = 64;
/** Between two rows of runtimes in the frame of one computer. */
const ROW_GAP_INSIDE = 40;
/** The width to height of the area that the plan tries to fill. */
const RATIO = 1.6;
/** A plant of this width is not drawn larger when it gets narrower. */
const WIDE_ENOUGH = 1250;
/** How much smaller a plant may get before a frame goes on in a second one. */
const TORN = 0.25;
/** The same for a line that goes around a row to what several runtimes use. */
const AROUND = 0.08;

/** What stands side by side under a runtime at most, before it goes on in a second row. */
const SIDE_BY_SIDE = 5;
/** How many cards stand side by side in a frame: the plan tries each of them. */
const COLUMNS = [4, 3, 2, 1];

/** Whether the devices of the branch stand in a frame that folds. */
export function isGroup(branch: Branch): boolean {
  return branch.cards.length > 1;
}

/** Whether the branch is drawn as one card now. */
export function isFolded(branch: Branch, toggled: ReadonlySet<string>): boolean {
  return isGroup(branch) && branch.folded !== toggled.has(branch.id);
}

/** How many devices stand side by side. */
function columnsFor(count: number): number {
  if (count <= 3) {
    return Math.max(1, count);
  }
  if (count === 4) {
    return 2;
  }
  if (count <= 6 || count === 9) {
    return 3;
  }
  return count <= 12 ? 4 : count <= 20 ? 5 : 6;
}

const NAME = { size: 14.5, weight: 600 };
const SMALL = { size: 12 };
const ADDRESS = { size: 11.5, mono: true };
const STATE = { size: 12.5, weight: 600 };
const STEP = { size: 12, weight: 600 };
/** The last row of a runtime's card, `Add device`, with the line above it. */
const ADD = 14 + 38;

/** The height of a text in lines of `line` pixels, at most `most` of them; nothing for no text. */
function textHeight(
  text: string | undefined,
  room: number,
  hand: { size: number; mono?: boolean; weight?: number },
  line: number,
  most: number,
): number {
  return text === undefined || text === "" ? 0 : line * linesOf(text, room, hand, most);
}

/** The room that the chips of a card take, with their caption. */
function chipsHeight(services: readonly Service[]): number {
  const shown = services.filter((service) => !service.hidden);
  if (shown.length === 0) {
    return 0;
  }
  const wide = shown.map(({ label, state }) => {
    const dot = state.tone === "warning" || state.tone === "error" ? 13 : 0;
    return 36 + dot + widthOf(label, SMALL);
  });
  const rows = rowsOfChips(wide, PLC.room, 6);
  return 14 + 20 + rows * 26 + (rows - 1) * 6;
}

/** Whether the next step stands under the state, because one line does not hold the words of both. */
export function isStacked(state: Pill, next?: Action, cycle?: string): boolean {
  const said = cycle === undefined ? state.word : `${state.word} · ${cycle}`;
  return (
    next !== undefined &&
    34 + widthOf(said, STATE) + 8 + 44 + widthOf(next.label, STEP) > PLC.room
  );
}

function stateHeight(state: Pill, next?: Action, cycle?: string): number {
  return isStacked(state, next, cycle) ? 28 + 6 + 28 : 28;
}

function plcHeight(runtime: Runtime): number {
  const { name, sub, run_target, state, next, cycle } = runtime;
  const text =
    textHeight(name, PLC.text - (run_target ? 24 : 0), NAME, 20, 2) +
    textHeight(sub, PLC.text, SMALL, 17, 2);
  const wrong = textHeight(runtime.wrong?.text, PLC.room, SMALL, 16, 3);
  return (
    16 +
    Math.max(38, text) +
    12 +
    stateHeight(state, next, cycle) +
    (wrong === 0 ? 0 : 8 + wrong) +
    chipsHeight(runtime.built_in) +
    chipsHeight(runtime.services) +
    ADD
  );
}

function vacancyHeight({ text, next }: Vacancy): number {
  const said = textHeight(text, PLC.room, SMALL, 16, 4);
  return 22 + 24 + (said === 0 ? 0 : 8 + said) + (next === undefined ? 0 : 10 + 28) + 22;
}

/** The head of a computer in a frame of this width: how high it is, and the words that it has room for. The words
 *  at the end go first, and the name never goes. */
function headOf({ heading, caption, add }: Computer, width: number): { head: number; caption: string } {
  const button = 37 + widthOf(add.label, STEP);
  const room = width - HEAD.left - HEAD.symbol - 2 * HEAD.gap - button - HEAD.right;
  let said = caption;
  while (said.length > 1 && widthOf(said.join(" · "), SMALL) > room) {
    said = said.slice(0, -1);
  }
  const text = textHeight(heading, room, NAME, 20, 3) + (said.length === 0 ? 0 : 17);
  return {
    head: HEAD.top + Math.max(HEAD.button, text) + HEAD.foot,
    caption: said.join(" · "),
  };
}

function deviceHeight(card: Card): number {
  const { name, address, note, position, state } = card;
  const said = card.marks.length > 0 ? "" : (note ?? state.word);
  const room = DEVICE.text - (position === undefined ? 0 : 26);
  return Math.max(
    DEVICE.least,
    14 +
      textHeight(name, room, { size: 13.5, weight: 600 }, 18, 2) +
      textHeight(address, DEVICE.text, ADDRESS, 16, 2) +
      3 +
      Math.max(16, textHeight(said, DEVICE.text - 16, SMALL, 16, 3)) +
      14,
  );
}

/** Something that hangs under a runtime by a line of its own. */
interface Hanging {
  id: string;
  branch: Branch;
  /** The device; absent for a frame and for a folded branch. */
  card?: Card;
  folded: boolean;
  columns: number;
  /** The height of each row of cards in a frame. */
  rows: number[];
  w: number;
  h: number;
  box: Box;
}

/** A runtime with what hangs under it, or a computer without one. */
interface Column {
  /** The network that is drawn around it. */
  network?: string;
  computer: Computer;
  runtime?: Runtime;
  /** What stands there when it is no runtime. */
  vacancy?: Vacancy;
  rows: Hanging[][];
  /** How many lines go on from it to what others use too. */
  shares: number;
  w: number;
  h: number;
}

const NOWHERE: Box = { x: 0, y: 0, w: 0, h: 0 };

/** What hangs under a runtime for one of its branches. */
function hangingOf(branch: Branch, toggled: ReadonlySet<string>, most: number): Hanging[] {
  const cards = branch.cards.filter((card) => !card.hidden);
  const single = { folded: false, columns: 1, rows: [], w: DEVICE.w, box: NOWHERE };
  if (!isGroup(branch)) {
    return cards.map((card) => ({ ...single, id: card.item, branch, card, h: deviceHeight(card) }));
  }
  if (cards.length === 0) {
    return [];
  }
  if (isFolded(branch, toggled)) {
    return [{ ...single, id: branch.id, branch, folded: true, h: 92 }];
  }
  const columns = Math.min(most, columnsFor(cards.length));
  const rows: number[] = [];
  cards.forEach((card, index) => {
    const row = Math.floor(index / columns);
    rows[row] = Math.max(rows[row] ?? 0, deviceHeight(card));
  });
  const height = rows.reduce((sum, row) => sum + row, 0) + CARD_GAP * (rows.length - 1);
  return [
    {
      ...single,
      id: branch.id,
      branch: { ...branch, cards },
      columns,
      rows,
      w: columns * DEVICE.w + (columns - 1) * CARD_GAP + 2 * GROUP.pad,
      h: GROUP.head + height + GROUP.pad,
    },
  ];
}

function widthOfRow(row: { w: number }[], gap: number): number {
  return row.reduce((sum, item) => sum + item.w, 0) + gap * Math.max(0, row.length - 1);
}

/** Spreads what hangs under a runtime over rows of about the same length. */
function spread(hanging: Hanging[]): Hanging[][] {
  const count = Math.ceil(hanging.length / SIDE_BY_SIDE);
  const long = Math.ceil(hanging.length / Math.max(1, count));
  return Array.from({ length: count }, (_, row) => hanging.slice(row * long, (row + 1) * long));
}

/** The runtimes and the computers without one, in the order of the view; the computers of a network together. */
function columnsOf(view: DevicesView, toggled: ReadonlySet<string>, most: number): Column[] {
  const shown = view.computers.filter((computer) => computer.hidden !== true);
  const networkOf = new Map<string, string>();
  for (const network of view.networks) {
    const there = network.computers.filter((id) => shown.some((computer) => computer.id === id));
    if (there.length > 1) {
      there.forEach((id) => networkOf.set(id, network.id));
    }
  }
  const first = new Map<string, number>();
  const place = (computer: Computer, index: number): number => {
    const network = networkOf.get(computer.id);
    if (network === undefined) {
      return index;
    }
    first.set(network, first.get(network) ?? index);
    return first.get(network) ?? index;
  };
  const ordered = shown
    .map((computer, index) => ({ computer, index, at: place(computer, index) }))
    .sort((a, b) => a.at - b.at || a.index - b.index);
  return ordered.flatMap(({ computer }): Column[] => {
    const network = networkOf.get(computer.id);
    const { vacancy } = computer;
    const runtimes = computer.runtimes.filter((runtime) => runtime.hidden !== true);
    const cards = runtimes.map((runtime) => {
      const rows = spread(runtime.branches.flatMap((branch) => hangingOf(branch, toggled, most)));
      const w = Math.max(PLC.w, ...rows.map((row) => widthOfRow(row, BRANCH_GAP)));
      const shares = view.shared.flatMap(({ wires }) => wires).filter((wire) => wire.runtime === runtime.id).length;
      return { network, computer, runtime, rows, shares, w, h: plcHeight(runtime) };
    });
    return vacancy === undefined
      ? cards
      : [...cards, { network, computer, vacancy, rows: [], shares: 0, w: PLC.w, h: vacancyHeight(vacancy) }];
  });
}

/** The room between two columns: more between two frames, and enough for the words between two runtimes that talk. */
function gapBetween(left: Column, right: Column, talk: ReadonlySet<string>): number {
  const sides = [left, right];
  const frames = left.computer === right.computer ? 0 : 2 * COMPUTER.pad;
  const networks =
    left.network === right.network
      ? 0
      : sides.filter(({ network }) => network !== undefined).length * FRAME.pad;
  const beside = sides.reduce((sum, { w }) => sum + (w - PLC.w) / 2, 0);
  const words = talk.has(`${left.runtime?.id}>${right.runtime?.id}`) ? WORDS_BETWEEN - beside : 0;
  // The lines of both to what they share may go down here.
  const lines = sides.reduce((sum, { rows, shares }) => sum + (rows.length > 0 ? shares : 0), 0);
  return Math.max(PLC_GAP + frames + networks, words, 2 * BESIDE + NEAR * (lines + 1));
}

/** Where the columns of a row begin, and how wide the row is. */
function across(row: Column[], talk: ReadonlySet<string>): { lefts: number[]; width: number } {
  const lefts: number[] = [];
  let edge = 0;
  row.forEach((column, index) => {
    const before = row[index - 1];
    const left = before === undefined ? 0 : edge + gapBetween(before, column, talk);
    lefts.push(left);
    edge = left + column.w;
  });
  return { lefts, width: edge };
}

/** The room above each row of what hangs under a runtime, for the lines that arrive there or go on. */
function roomAbove({ rows, shares }: Column, index: number): number {
  return roomFor(shares + rows.slice(index).reduce((sum, row) => sum + row.length, 0));
}

function heightOfRows(column: Column): number {
  return column.rows.reduce(
    (sum, row, index) => sum + roomAbove(column, index) + Math.max(...row.map((item) => item.h)),
    0,
  );
}

function heightOf(row: Column[]): number {
  return Math.max(...row.map((column) => column.h + heightOfRows(column)));
}

/** Whether two columns stand in one frame, and whether they belong to one computer. */
const TOGETHER: ((a: Column, b: Column) => boolean)[] = [
  (a, b) => a.network !== undefined && a.network === b.network,
  (a, b) => a.computer === b.computer,
];

/** The columns that begin at `index` and stand together, when it is the first of them. */
function groupAt(
  columns: Column[],
  index: number,
  same: (a: Column, b: Column) => boolean,
): Column[] {
  if (index > 0 && same(columns[index - 1], columns[index])) {
    return [];
  }
  let end = index + 1;
  while (end < columns.length && same(columns[index], columns[end])) {
    end += 1;
  }
  return columns.slice(index, end);
}

/** The columns in rows of at most `limit`. A frame goes on in the next row only when no row holds it. */
function wrap(columns: Column[], limit: number, talk: ReadonlySet<string>): Column[][] {
  const wide = (group: Column[]) => across(group, talk).width;
  const rows: Column[][] = [];
  columns.forEach((column, index) => {
    const last = rows.at(-1);
    const whole = TOGETHER.map((same) => groupAt(columns, index, same)).find(
      (group) => group.length > 0 && wide(group) <= limit,
    );
    if (last !== undefined && wide([...last, ...(whole ?? [column])]) <= limit) {
      last.push(column);
    } else {
      rows.push([column]);
    }
  });
  return rows;
}

/** What the frames of a row take above each of its cards: the head of its computer, which is as high as its name needs,
 *  and that of a network. */
function aboveOf(row: Column[], talk: ReadonlySet<string>): number[] {
  const { lefts } = across(row, talk);
  const network = row.some((column) => column.network !== undefined) ? FRAME.head : 0;
  let head = 0;
  return row.map((column, first) => {
    const { length } = groupAt(row, first, (a, b) => a.computer === b.computer);
    if (length > 0) {
      // The frame stands around the cards of the runtimes. What they reach can be wider.
      const last = first + length - 1;
      const left = lefts[first] + (column.w - PLC.w) / 2;
      const right = lefts[last] + (row[last].w + PLC.w) / 2;
      head = headOf(column.computer, right - left + 2 * COMPUTER.pad).head;
    }
    return network + head;
  });
}

/** What the frames of a row take below its cards. */
function footOf(row: Column[]): number {
  return (row.some(({ network }) => network !== undefined) ? FRAME.pad : 0) + COMPUTER.foot;
}

/** Rows that stand in one frame, because they hold only the runtimes of one computer, and no line leaves a row
 *  that has another below it. */
type Band = Column[][];

function bandsOf(rows: Column[][], linked: ReadonlySet<string>): Band[] {
  const bands: Band[] = [];
  for (const row of rows) {
    const band = bands.at(-1);
    const above = band?.at(-1) ?? [];
    const { computer } = row[0];
    if (
      band !== undefined &&
      [...above, ...row].every((column) => column.computer === computer) &&
      above.every((column) => column.rows.length === 0 && !linked.has(column.runtime?.id ?? ""))
    ) {
      band.push(row);
    } else {
      bands.push([row]);
    }
  }
  return bands;
}

/** How much room the plant needs in a window of the usual shape, and more for each line that has to go around a row. */
function sizeOf(bands: Band[], talk: ReadonlySet<string>): number {
  const width = Math.max(...bands.flat().map((row) => across(row, talk).width));
  const height = bands.reduce(
    (sum, band) =>
      sum +
      Math.max(...aboveOf(band[0], talk)) +
      band.reduce((rows, row) => rows + heightOf(row) + ROW_GAP_INSIDE, -ROW_GAP_INSIDE) +
      footOf(band[0]) +
      ROW_GAP,
    0,
  );
  const torn = bands.filter((band, index) => {
    const above = bands[index - 1]?.at(-1)?.at(-1);
    return above !== undefined && TOGETHER.some((same) => same(above, band[0][0]));
  });
  const around = bands
    .flat()
    .slice(0, -1)
    .flat()
    .reduce((sum, { shares }) => sum + shares, 0);
  return Math.max(WIDE_ENOUGH, width, height * RATIO) * (1 + TORN * torn.length + AROUND * around);
}

/** Runtimes in rows, and how much room they need. */
interface Arrangement {
  bands: Band[];
  size: number;
}

/** The arrangement that shows the plant largest; the first of several that show it alike. */
function largest(some: (Arrangement | undefined)[]): Arrangement | undefined {
  return some.reduce(
    (best, one) => (one !== undefined && (best === undefined || one.size < best.size - 1) ? one : best),
    undefined,
  );
}

/** The rows of runtimes that show the plant largest. */
function rowsOf(
  columns: Column[],
  talk: ReadonlySet<string>,
  linked: ReadonlySet<string>,
): Arrangement | undefined {
  const wide = (group: Column[]) => across(group, talk).width;
  const limits = columns.flatMap((_, index) => [
    wide(columns.slice(0, index + 1)),
    ...TOGETHER.map((same) => groupAt(columns, index, same))
      .filter((group) => group.length > 0)
      .map(wide),
  ]);
  return largest(
    [...limits]
      .sort((a, b) => b - a)
      .map((limit) => {
        const bands = bandsOf(wrap(columns, limit, talk), linked);
        return { bands, size: sizeOf(bands, talk) };
      }),
  );
}

function shifted(box: Box, by?: Point): Box {
  return by === undefined ? box : { ...box, x: box.x + by.x, y: box.y + by.y };
}

/** Both movements in one. */
function both(one?: Point, other?: Point): Point | undefined {
  return one === undefined || other === undefined
    ? (one ?? other)
    : { x: one.x + other.x, y: one.y + other.y };
}

function around(boxes: Box[], pad: number, head: number, foot = pad): Box {
  const x = Math.min(...boxes.map((box) => box.x)) - pad;
  const y = Math.min(...boxes.map((box) => box.y)) - head;
  return {
    x,
    y,
    w: Math.max(...boxes.map((box) => box.x + box.w)) + pad - x,
    h: Math.max(...boxes.map((box) => box.y + box.h)) + foot - y,
  };
}

export function center(box: Box): number {
  return box.x + box.w / 2;
}

export function bottomOf(box: Box): number {
  return box.y + box.h;
}

/** The runtimes that talk to each other, as `left>right` in either order. */
function talking(view: DevicesView): Set<string> {
  return new Set(view.peers.flatMap(({ from, to }) => [`${from}>${to}`, `${to}>${from}`]));
}

/** The runtimes with a line to another one, or to a device that another one uses too. */
function linkedOf({ peers, shared }: DevicesView): Set<string> {
  return new Set([
    ...peers.flatMap(({ from, to }) => [from, to]),
    ...shared.flatMap(({ wires }) => wires.map(({ runtime }) => runtime)),
  ]);
}

/** Places the whole view. */
export function planCanvas(view: DevicesView, options: PlanOptions): Plan {
  const plan: Plan = {
    frames: [],
    computers: [],
    plcs: [],
    vacancies: [],
    groups: [],
    cards: [],
    shared: [],
    lines: [],
    labels: [],
    area: NOWHERE,
  };
  const talk = talking(view);
  const leads: Lead[] = [];
  const names = new Map(view.networks.map((network) => [network.id, network.label]));
  const linked = linkedOf(view);
  const tried = COLUMNS.map((most) => rowsOf(columnsOf(view, options.toggled, most), talk, linked));
  const bands = largest(tried)?.bands ?? [];
  const widthIn = (band: Band) => Math.max(...band.map((row) => across(row, talk).width));
  const widest = Math.max(0, ...bands.map(widthIn));
  const all: Placed[] = [];
  let top = MARGIN;
  let lowest = 0;
  let index = 0;
  for (const band of bands) {
    // The frames stand in the middle, one under the other, and what stands in one begins at its left edge.
    const left = MARGIN + FRAME.pad + (widest - widthIn(band)) / 2;
    const placed: Placed[] = [];
    let tops = aboveOf(band[0], talk).map((above) => top + above);
    for (const row of band) {
      const lefts = across(row, talk).lefts.map((at) => at + left);
      placed.push(...placeRow(plan, row, lefts, tops, index, options.moved));
      const next = Math.max(...placed.map(({ home }) => bottomOf(home))) + ROW_GAP_INSIDE;
      tops = band.flat().map(() => next);
      index += 1;
    }
    const floor = addFrames(plan, placed, names, top);
    const last = band[band.length - 1].map(({ runtime }) => runtime?.id);
    const under = floor + roomForPeers(view.peers, last);
    const end = placeDevices(plan, placed, under, options, leads);
    all.push(...placed);
    lowest = Math.max(lowest, floor, end);
    top = Math.max(under, end) + ROW_GAP;
  }
  placeShared(plan, view, all, lowest, options);
  Object.assign(plan, wiringOf(view, plan, leads));
  plan.area = areaOf(plan);
  return plan;
}

/** A column with the box of its card, and where it begins. */
interface Placed {
  column: Column;
  plc?: PlcPlace;
  left: number;
  /** Where it would stand if the user had not moved its computer. */
  home: Box;
  box: Box;
  by?: Point;
}

/** Places the cards of a row, each with its upper edge at one of `tops`. */
function placeRow(
  plan: Plan,
  row: Column[],
  lefts: number[],
  tops: number[],
  index: number,
  moved: PlanOptions["moved"],
): Placed[] {
  return row.map((column, at) => {
    const { runtime, computer, vacancy } = column;
    const own = runtime === undefined ? undefined : moved[runtime.id];
    const x = lefts[at] + (column.w - PLC.w) / 2;
    const home = shifted({ x, y: tops[at], w: PLC.w, h: column.h }, own);
    const box = shifted(home, moved[computer.id]);
    const by = both(moved[computer.id], own);
    if (runtime === undefined) {
      if (vacancy !== undefined) {
        plan.vacancies.push({ id: `${computer.id}#free`, computer, vacancy, box });
      }
      return { column, left: lefts[at], home, box, by };
    }
    const plc: PlcPlace = {
      id: runtime.id,
      runtime,
      computer,
      row: index,
      box,
      floor: bottomOf(box),
    };
    plan.plcs.push(plc);
    return { column, plc, left: lefts[at], home, box, by };
  });
}

/** Places what hangs under the cards of a row, from `under` on, and answers its lower edge; 0 for nothing. */
function placeDevices(
  plan: Plan,
  placed: Placed[],
  under: number,
  options: PlanOptions,
  leads: Lead[],
): number {
  let end = 0;
  for (const { column, plc, left, by } of placed) {
    if (plc === undefined) {
      continue;
    }
    let y = under;
    column.rows.forEach((row, index) => {
      y += roomAbove(column, index);
      let x = left + (column.w - widthOfRow(row, BRANCH_GAP)) / 2;
      // Cards side by side are equally high.
      const high = Math.max(...row.filter(({ card }) => card !== undefined).map(({ h }) => h));
      for (const item of row) {
        const h = item.card === undefined ? item.h : high;
        item.box = shifted(shifted({ x, y, w: item.w, h }, by), options.moved[item.id]);
        x += item.w + BRANCH_GAP;
        placeHanging(plan, item);
      }
      y += Math.max(...row.map((item) => item.h));
      end = Math.max(end, y);
    });
    leads.push({
      plc,
      rows: column.rows.map((row) =>
        row.map(({ id, branch, card, box }) => {
          const connections = [...new Set(branch.cards.map(({ connection }) => connection))];
          return {
            id,
            box,
            words: branch.label,
            secure: (card ?? branch).secure,
            item: connections.length === 1 ? connections[0] : undefined,
            items: [...connections, ...branch.cards.map((one) => one.item)],
            dimmed: card === undefined ? branch.cards.every((one) => one.dimmed) : card.dimmed,
          };
        }),
      ),
    });
  }
  return end;
}

function placeHanging(plan: Plan, item: Hanging): void {
  const { branch, box } = item;
  if (item.card !== undefined) {
    plan.cards.push({ id: item.card.item, card: item.card, box });
    return;
  }
  if (item.folded) {
    plan.cards.push({ id: `${item.id}#folded`, card: branch.cards[0], folded: branch, box });
    return;
  }
  plan.groups.push({ id: item.id, branch, box });
  let y = box.y + GROUP.head;
  item.rows.forEach((height, row) => {
    const from = row * item.columns;
    branch.cards.slice(from, from + item.columns).forEach((card, index) => {
      plan.cards.push({
        id: card.item,
        card,
        box: { x: box.x + GROUP.pad + index * (DEVICE.w + CARD_GAP), y, w: DEVICE.w, h: height },
      });
    });
    y += height + CARD_GAP;
  });
}

/** Places what several runtimes use in a row of its own under everything, whose lower edge is `lowest`, each under
 *  its users among `placed`. */
function placeShared(
  plan: Plan,
  view: DevicesView,
  placed: Placed[],
  lowest: number,
  { toggled, moved }: PlanOptions,
): void {
  const shared = view.shared.flatMap(({ branch, wires }) =>
    hangingOf(branch, toggled, COLUMNS[0]).map((item) => ({ item, wires })),
  );
  if (shared.length === 0) {
    return;
  }
  const lines = shared.reduce((sum, { wires }) => sum + wires.length, 0);
  const y = lowest + LEVELS.between + LEVELS.step * Math.max(0, lines - 1) + LEVELS.end;
  const wanted = shared.map(({ item, wires }) => {
    const over = placed.filter(({ plc }) => wires.some((wire) => wire.runtime === plc?.id));
    const x = over.reduce((sum, { home }) => sum + center(home), 0) / Math.max(1, over.length);
    return { item, wires, x };
  });
  wanted.sort((a, b) => a.x - b.x);
  const width = widthOfRow(wanted.map(({ item }) => item), SHARED_GAP);
  // Cards side by side are equally high.
  const high = Math.max(...wanted.map(({ item }) => (item.card === undefined ? 0 : item.h)));
  const middle = wanted.reduce((sum, { x }) => sum + x, 0) / wanted.length;
  let x = middle - width / 2;
  for (const { item, wires } of wanted) {
    const h = item.card === undefined ? item.h : high;
    item.box = shifted({ x, y, w: item.w, h }, moved[item.id]);
    placeHanging(plan, item);
    plan.shared.push({ id: item.id, branch: item.branch, wires, box: item.box });
    x += item.w + SHARED_GAP;
  }
}

/** The neighbours of a row for which `same` holds, together. */
function runsOf(placed: Placed[], same: (a: Column, b: Column) => boolean): Placed[][] {
  const runs: Placed[][] = [];
  for (const item of placed) {
    const last = runs.at(-1);
    if (last !== undefined && same(last[0].column, item.column)) {
      last.push(item);
    } else {
      runs.push([item]);
    }
  }
  return runs;
}

/** Draws the frames around cards, the computers with their heads and their networks, whose upper edge is `top`, and
 *  answers the lower edge of all of it, where no computer was moved. */
function addFrames(plan: Plan, placed: Placed[], names: Map<string, string>, top: number): number {
  const computers = runsOf(placed, (a, b) => a.computer === b.computer).map((run) => {
    const { computer, network } = run[0].column;
    const inner = around(run.map((item) => item.box), COMPUTER.pad, 0, COMPUTER.foot);
    const { head, caption } = headOf(computer, inner.w);
    const box = { ...inner, y: inner.y - head, h: inner.h + head };
    const parts = plan.computers.filter((place) => place.computer === computer).length;
    plan.computers.push({
      id: parts === 0 ? computer.id : `${computer.id}@${parts + 1}`,
      computer,
      caption: parts === 0 ? caption : "continued",
      head,
      box,
    });
    return { network, box, run };
  });
  const floor = (run: Placed[], box: Box) => {
    run.forEach(({ plc }) => {
      if (plc !== undefined) {
        plc.floor = Math.max(plc.floor, bottomOf(box));
      }
    });
  };
  computers.forEach(({ run, box }) => floor(run, box));
  const networks = new Set(computers.flatMap(({ network }) => network ?? []));
  for (const network of networks) {
    const members = computers.filter((computer) => computer.network === network);
    const inner = around(members.map(({ box }) => box), FRAME.pad, FRAME.head);
    const y = Math.min(top, inner.y);
    const box = { ...inner, y, h: bottomOf(inner) - y };
    const label = names.get(network) ?? "";
    const again = plan.frames.some((place) => place.label === label);
    plan.frames.push({
      id: `${network}@${plan.frames.length}`,
      label: again ? `${label}, continued` : label,
      box,
    });
    members.forEach(({ run }) => floor(run, box));
  }
  const below = ({ column, home }: Placed) =>
    bottomOf(home) + COMPUTER.foot + (column.network === undefined ? 0 : FRAME.pad);
  return Math.max(...placed.map(below));
}

/** The area of everything that is drawn, with its margin. */
function areaOf(plan: Plan): Box {
  const places = [plan.frames, plan.computers, plan.plcs, plan.groups, plan.cards];
  const lines = plan.lines.flatMap((line) => line.points);
  const boxes = [
    ...places.flatMap((some: { box: Box }[]) => some.map(({ box }) => box)),
    ...lines.map(({ x, y }) => ({ x, y, w: 0, h: 0 })),
  ];
  return boxes.length === 0
    ? { x: 0, y: 0, w: 2 * MARGIN, h: 2 * MARGIN }
    : around(boxes, MARGIN, MARGIN);
}
