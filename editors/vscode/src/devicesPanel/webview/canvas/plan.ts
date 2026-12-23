// Where everything on the canvas is drawn (specification 25 §5.4). It reads identities, groupings
// and sizes from the view and never a state or a rule: Rust decides what is shown, under which
// PLC it hangs and what it says; this module only places it.
//
// - The PLCs stand side by side on the line of their network. Under each PLC hang its branches,
//   one for each protocol. Too many PLCs for one row continue in the next one.
// - A line leaves its PLC at a terminal of its own and runs on a level of its own, so two lines
//   never lie on top of each other.
// - How this computer reaches the others runs above the rows, clear of every device's line.
// - A free place stands beside its siblings: a runtime's under its devices, a computer's beside its
//   runtimes, and one after the last computer.
// - What the user moved keeps its distance from the place this module gives it.

import type {
  Branch,
  Card,
  Computer,
  DevicesView,
  Route,
  Runtime,
  SharedCard,
  Slot,
  Wire,
} from "../types";

export interface Point {
  x: number;
  y: number;
}

export interface Box extends Point {
  w: number;
  h: number;
}

/** A PLC's card. */
export interface PlcPlace {
  id: string;
  runtime: Runtime;
  computer: Computer;
  /** Whether its computer has a frame of its own, because it runs several PLCs. */
  framed: boolean;
  box: Box;
}

/** A device's card, or the one card of a folded branch. */
export interface CardPlace {
  id: string;
  card: Card;
  /** The branch that the card stands for while it is folded. */
  folded?: Branch;
  /** The device's place on its fieldbus, counted from 1. */
  position?: number;
  box: Box;
}

/** The frame around the devices of a branch that has several. */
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
  /** The network's line, and its drop to every computer. */
  bus: Point[];
  drops: { id: string; points: Point[]; reachable: boolean }[];
}

/** The frame around the PLCs of a computer, headed by its name. */
export interface ComputerPlace {
  /** The computer's frames in two rows have an identity each. */
  id: string;
  computer: Computer;
  /** Whether it goes on from the row above. */
  continued: boolean;
  /** Whether it is in no network, so that its frame stands on the canvas itself. */
  alone: boolean;
  box: Box;
}

/** A free place, or the place of a runtime that is being installed. */
export interface SlotPlace {
  id: string;
  slot?: Slot;
  /** What gets the new item: a runtime or a computer; the one after the last computer has none. */
  owner?: string;
  computer?: Computer;
  /** What stands under its word. */
  hint?: string;
  box: Box;
}

/** The line from this computer to another one, or to the network that it is in. */
export interface RoutePlace {
  id: string;
  points: Point[];
  wire: Wire;
}

/** How this computer reaches another one, on the line that ends there. */
export interface RouteChipPlace {
  computer: Computer;
  route: Route;
  at: Point;
}

/** A line, with the place of its chip. */
export interface WirePlace {
  id: string;
  /** What a click on it shows. */
  item?: string;
  protocol: string;
  label: string;
  wire?: Wire;
  points: Point[];
  chip?: Point;
  dimmed: boolean;
}

export interface Plan {
  frames: FramePlace[];
  computers: ComputerPlace[];
  plcs: PlcPlace[];
  groups: GroupPlace[];
  cards: CardPlace[];
  slots: SlotPlace[];
  wires: WirePlace[];
  routes: RoutePlace[];
  routeChips: RouteChipPlace[];
  width: number;
  height: number;
}

export interface PlanOptions {
  /** The folded branches that the user opened, and the open ones that the user folded. */
  toggled: ReadonlySet<string>;
  /** How far the user moved a PLC, a group or a card. */
  moved: Readonly<Record<string, Point>>;
  /** Whether every free place is shown; those of a computer or a runtime without anything always are. */
  editing: boolean;
}

/**
 * `address` is the line that a card has only when it has something for it. `foot` is the line of
 * what comes next, which is always there, so that a start or a stop moves nothing.
 */
export const PLC = { w: 264, h: 113, address: 21, foot: 32 };
export const CARD = { w: 224, h: 92 };
const MARGIN = 40;
const CARD_GAP = 10;
const BRANCH_GAP = 30;
const PLC_GAP = 36;
const GROUP = { pad: 12, head: 36 };
const FRAME = { pad: 24, label: 52, bus: 26, drop: 42, gap: 36 };
/**
 * The control lines: how far above a row they run, how far from the corner of a frame they end, how
 * far from the left edge they pass a row, and the room that their words need above a frame.
 */
const RAIL = { above: 18, inset: 34, left: 18, words: 24 };
const COMPUTER = { pad: 12, head: 34 };
const LEVEL = 10;
const CHIP_ROOM = 62;
const ROW_GAP = 56;
/** The width to height of the area that the plan tries to fill. */
const RATIO = 1.55;

/** Whether the branch is drawn as one card now. */
export function isFolded(branch: Branch, toggled: ReadonlySet<string>): boolean {
  return branch.cards.length > 1 && branch.folded !== toggled.has(branch.id);
}

function columnsFor(count: number): number {
  if (count <= 3) {
    return 1;
  }
  if (count <= 8) {
    return 2;
  }
  return count <= 12 ? 3 : count <= 24 ? 4 : 6;
}

interface Hanging {
  id: string;
  kind: "branch" | "shared" | "slot";
  branch?: Branch;
  shared?: SharedCard;
  folded: boolean;
  columns: number;
  w: number;
  h: number;
  /** Which row under its PLC, from 0. */
  row: number;
  box: Box;
}

interface Column {
  frame: string;
  /** Absent for the free place after the last computer. */
  computer?: Computer;
  runtime?: Runtime;
  /** The free place that the column is, when it is no PLC. */
  slot?: Slot;
  framed: boolean;
  hanging: Hanging[];
  rowHeights: number[];
  w: number;
}

function visible(branch: Branch): Branch {
  return branch.cards.some((card) => card.hidden)
    ? { ...branch, cards: branch.cards.filter((card) => !card.hidden) }
    : branch;
}

function hangingBranch(branch: Branch, toggled: ReadonlySet<string>): Hanging {
  const folded = isFolded(branch, toggled);
  const count = folded ? 1 : branch.cards.length;
  const columns = columnsFor(count);
  const rows = Math.ceil(count / columns);
  const single = count === 1;
  return {
    id: branch.id,
    kind: "branch",
    branch,
    folded,
    columns,
    w: single ? CARD.w : columns * CARD.w + (columns - 1) * CARD_GAP + 2 * GROUP.pad,
    h: single ? CARD.h : GROUP.head + rows * CARD.h + (rows - 1) * CARD_GAP + GROUP.pad,
    row: 0,
    box: { x: 0, y: 0, w: 0, h: 0 },
  };
}

function plain(kind: "shared" | "slot", id: string, shared?: SharedCard): Hanging {
  return {
    id,
    kind,
    shared,
    folded: false,
    columns: 1,
    w: CARD.w,
    h: kind === "slot" ? 64 : CARD.h,
    row: 0,
    box: { x: 0, y: 0, w: 0, h: 0 },
  };
}

/** Spreads what hangs under a PLC over rows that are not much wider than three cards. */
function fold(hanging: Hanging[]): { rowHeights: number[]; w: number } {
  const limit = Math.max(3 * CARD.w + 2 * BRANCH_GAP, ...hanging.map((item) => item.w));
  const widths: number[] = [];
  const rowHeights: number[] = [];
  for (const item of hanging) {
    const last = widths.length - 1;
    if (last >= 0 && widths[last] + BRANCH_GAP + item.w <= limit) {
      item.row = last;
      widths[last] += BRANCH_GAP + item.w;
      rowHeights[last] = Math.max(rowHeights[last], item.h);
    } else {
      item.row = widths.length;
      widths.push(item.w);
      rowHeights.push(item.h);
    }
  }
  return { rowHeights, w: Math.max(PLC.w, ...widths) };
}

/** The frame of every computer: its network, or this computer when no network names it. */
function frameOf(view: DevicesView): (computer: Computer) => string {
  const networks = new Map<string, string>();
  for (const network of view.networks ?? []) {
    for (const computer of network.computers) {
      networks.set(computer, network.id);
    }
  }
  return (computer) => networks.get(computer.id) ?? `at:${computer.id}`;
}

function columnsOf(view: DevicesView, toggled: ReadonlySet<string>, editing: boolean): Column[] {
  const frame = frameOf(view);
  const placed = new Set<string>();
  const columns: Column[] = [];
  const free = { hanging: [], rowHeights: [], w: PLC.w };
  for (const computer of view.computers) {
    if (computer.hidden === true) {
      continue;
    }
    const runtimes = computer.runtimes.filter((runtime) => runtime.hidden !== true);
    const open = runtimes.length === 0 || (editing && computer.slot !== undefined);
    const framed = open || runtimes.length > 1;
    for (const runtime of runtimes) {
      const hanging = (runtime.branches ?? [])
        .map(visible)
        .filter((branch) => branch.cards.length > 0)
        .map((branch) => hangingBranch(branch, toggled));
      // A shared system stands under the first PLC that uses it.
      for (const shared of view.shared ?? []) {
        const id = shared.card.item;
        if (
          !shared.card.hidden &&
          !placed.has(id) &&
          shared.wires.some((wire) => wire.runtime === runtime.id)
        ) {
          placed.add(id);
          hanging.push(plain("shared", id, shared));
        }
      }
      if (editing || (hanging.length === 0 && runtime.empty_hint !== undefined)) {
        hanging.push(plain("slot", `${runtime.id}#slot`));
      }
      columns.push({
        frame: frame(computer),
        computer,
        runtime,
        framed,
        hanging,
        ...fold(hanging),
      });
    }
    if (open) {
      columns.push({ frame: frame(computer), computer, slot: computer.slot, framed, ...free });
    }
  }
  // Networks first, then the computers in none, and this computer last; one frame stands together.
  const order = ({ frame: name, computer }: Column) =>
    computer?.here === true ? 2 : name.startsWith("at:") ? 1 : 0;
  const first = new Map<string, number>();
  columns.forEach((column, index) => first.set(column.frame, first.get(column.frame) ?? index));
  const place = (column: Column) => first.get(column.frame) ?? 0;
  const sorted = columns
    .map((column, index) => ({ column, index }))
    .sort(
      (a, b) =>
        order(a.column) - order(b.column) || place(a.column) - place(b.column) || a.index - b.index,
    )
    .map(({ column }) => column);
  return editing
    ? [...sorted, { frame: "", slot: view.toolbar.slot, framed: false, ...free }]
    : sorted;
}

/**
 * Where the columns of a row begin, and how wide the row is. Nothing hangs under the free place of a
 * computer, so it stands beside the last card itself, not beside what hangs under that card.
 */
function across(row: Column[]): { lefts: number[]; width: number } {
  const lefts: number[] = [];
  let edge = 0;
  row.forEach((column, index) => {
    const before = row[index - 1];
    const beside =
      column.runtime === undefined &&
      column.computer !== undefined &&
      before?.runtime !== undefined &&
      before.computer === column.computer;
    const left = beside
      ? lefts[index - 1] + (before.w + PLC.w) / 2 + PLC_GAP
      : before === undefined
        ? 0
        : edge + (before.frame === column.frame ? PLC_GAP : FRAME.gap + 2 * FRAME.pad);
    lefts.push(left);
    edge = Math.max(edge, left + column.w);
  });
  return { lefts, width: edge + 2 * FRAME.pad };
}

function widthOf(row: Column[]): number {
  return across(row).width;
}

function heightOf(row: Column[]): number {
  const hanging = Math.max(
    0,
    ...row.map(
      (column) =>
        column.rowHeights.reduce((sum, height) => sum + height, 0) +
        Math.max(0, column.rowHeights.length - 1) * ROW_GAP,
    ),
  );
  return PLC.h + PLC.address + PLC.foot + FRAME.label + FRAME.bus + FRAME.drop + CHIP_ROOM + hanging;
}

/** Whether two columns stand in one frame, and whether they belong to one computer. */
const TOGETHER: ((a: Column, b: Column) => boolean)[] = [
  (a, b) => a.frame === b.frame,
  (a, b) => a.computer !== undefined && a.computer === b.computer,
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
function wrap(columns: Column[], limit: number): Column[][] {
  const rows: Column[][] = [];
  columns.forEach((column, index) => {
    const last = rows[rows.length - 1];
    const whole = TOGETHER.map((same) => groupAt(columns, index, same)).find(
      (group) => group.length > 0 && widthOf(group) <= limit,
    );
    if (last !== undefined && widthOf([...last, ...(whole ?? [column])]) <= limit) {
      last.push(column);
    } else {
      rows.push([column]);
    }
  });
  return rows;
}

/** The rows of PLCs that show the plant largest in a window of the usual shape. */
function rowsOf(columns: Column[]): Column[][] {
  let best: { rows: Column[][]; size: number } | undefined;
  const limits = columns.flatMap((_, index) => [
    widthOf(columns.slice(0, index + 1)),
    ...TOGETHER.map((same) => groupAt(columns, index, same))
      .filter((group) => group.length > 0)
      .map(widthOf),
  ]);
  for (const limit of [...limits].sort((a, b) => b - a)) {
    const rows = wrap(columns, limit);
    const width = Math.max(...rows.map(widthOf));
    const height = rows.reduce((sum, row) => sum + heightOf(row) + ROW_GAP, 0);
    const size = Math.max(width, height * RATIO);
    if (best === undefined || size < best.size - 1) {
      best = { rows, size };
    }
  }
  return best?.rows ?? [];
}

function center(box: Box): number {
  return box.x + box.w / 2;
}

function shifted(box: Box, by?: Point): Box {
  return by === undefined ? box : { ...box, x: box.x + by.x, y: box.y + by.y };
}

function around(boxes: Box[], pad: number, head: number): Box {
  const x = Math.min(...boxes.map((box) => box.x)) - pad;
  const y = Math.min(...boxes.map((box) => box.y)) - head;
  return {
    x,
    y,
    w: Math.max(...boxes.map((box) => box.x + box.w)) + pad - x,
    h: Math.max(...boxes.map((box) => box.y + box.h)) + pad - y,
  };
}

/** Removes the corners of a line that do not bend. */
function straighten(points: Point[]): Point[] {
  return points.filter((point, index) => {
    const before = points[index - 1];
    const after = points[index + 1];
    if (before === undefined || after === undefined) {
      return true;
    }
    const vertical = before.x === point.x && point.x === after.x;
    const horizontal = before.y === point.y && point.y === after.y;
    return !vertical && !horizontal;
  });
}

interface Lead {
  id: string;
  plc: PlcPlace;
  target: Box;
  /** Whether the line ends at the lower edge of another PLC. */
  peer: boolean;
  /** Where the line passes the first row on its way to a later one. */
  lane?: number;
  far: boolean;
  item?: string;
  protocol: string;
  label: string;
  wire?: Wire;
  chip: boolean;
  dimmed: boolean;
}

/** Gives every line its terminal, its level and its corners. */
function route(leads: Lead[], frames: Map<PlcPlace, Box>): WirePlace[] {
  const placed: WirePlace[] = [];
  const byPlc = new Map<PlcPlace, Lead[]>();
  for (const lead of leads) {
    byPlc.set(lead.plc, [...(byPlc.get(lead.plc) ?? []), lead]);
  }
  const arrivals = new Map<Box, number>();
  for (const [plc, own] of byPlc) {
    const sorted = [...own].sort((a, b) => center(a.target) - center(b.target));
    const step = Math.min(34, (PLC.w - 72) / Math.max(1, sorted.length - 1));
    const first = center(plc.box) - (step * (sorted.length - 1)) / 2;
    const floor = (frames.get(plc) ?? plc.box).y + (frames.get(plc) ?? plc.box).h;
    // The outermost line of each side turns first, so that no line crosses its neighbour.
    let right = sorted.length;
    sorted.forEach((lead, index) => {
      const from = first + index * step;
      const arrived = arrivals.get(lead.target) ?? 0;
      const uses = leads.filter((other) => other.target === lead.target).length;
      arrivals.set(lead.target, arrived + 1);
      const to = center(lead.target) + (arrived - (uses - 1) / 2) * 26;
      const level = to < from ? index : --right;
      const turn = floor + 14 + (lead.far ? sorted.length + 1 + arrived : level) * LEVEL;
      const start = { x: from, y: plc.box.y + plc.box.h };
      const points = lead.peer
        ? [start, { x: from, y: turn }, { x: to, y: turn }, { x: to, y: lead.target.y + lead.target.h }]
        : lead.lane === undefined
          ? [start, { x: from, y: turn }, { x: to, y: turn }, { x: to, y: lead.target.y }]
          : [
              start,
              { x: from, y: turn },
              { x: lead.lane, y: turn },
              { x: lead.lane, y: lead.target.y - CHIP_ROOM + 18 },
              { x: to, y: lead.target.y - CHIP_ROOM + 18 },
              { x: to, y: lead.target.y },
            ];
      placed.push({
        id: lead.id,
        item: lead.item,
        protocol: lead.protocol,
        label: lead.label,
        wire: lead.wire,
        points: straighten(points),
        chip: !lead.chip
          ? undefined
          : lead.peer
            ? { x: (from + to) / 2, y: turn }
            : { x: to, y: lead.target.y - 26 },
        dimmed: lead.dimmed,
      });
    });
  }
  return placed;
}

/** Places the whole view. */
export function planCanvas(view: DevicesView, options: PlanOptions): Plan {
  const { toggled, moved, editing } = options;
  const plan: Plan = {
    frames: [],
    computers: [],
    plcs: [],
    groups: [],
    cards: [],
    slots: [],
    wires: [],
    routes: [],
    routeChips: [],
    width: 0,
    height: 0,
  };
  const networks = new Map((view.networks ?? []).map((network) => [network.id, network.label]));
  const leads: Lead[] = [];
  const sharedBoxes = new Map<string, Box>();
  const frameOfPlc = new Map<PlcPlace, Box>();
  const ends: RouteEnd[] = [];
  let top = MARGIN;
  for (const row of rowsOf(columnsOf(view, toggled, editing))) {
    const framed = row.some((column) => column.framed);
    const bus = row.some((column) => networks.has(column.frame));
    const words = row.some((column) => column.computer?.route !== undefined) ? RAIL.words : 0;
    const address = row.some(
      ({ runtime }) =>
        (runtime?.mistake ?? runtime?.address ?? runtime?.container_chip) !== undefined,
    );
    const plcHeight = PLC.h + (address ? PLC.address : 0) + PLC.foot;
    const plcTop =
      top + FRAME.label + (bus ? FRAME.bus + FRAME.drop : words) + (framed ? COMPUTER.head : 0);
    const hangingTop =
      plcTop +
      plcHeight +
      FRAME.pad +
      CHIP_ROOM +
      LEVEL * Math.max(1, ...row.map((column) => column.hanging.length));
    const { lefts } = across(row);
    let bottom = plcTop + plcHeight + FRAME.pad;
    const own: Placed[] = [];
    row.forEach((column, index) => {
      const before = row[index - 1];
      const left = MARGIN + FRAME.pad + lefts[index];
      const { runtime, computer } = column;
      // A free place goes along with the PLC beside it.
      const mover =
        runtime ?? (before?.computer === computer && computer ? before?.runtime : undefined);
      const by = mover === undefined ? undefined : moved[mover.id];
      const box = shifted(
        { x: left + (column.w - PLC.w) / 2, y: plcTop, w: PLC.w, h: plcHeight },
        by,
      );
      if (runtime === undefined || computer === undefined) {
        plan.slots.push({
          id: `${computer?.id ?? "canvas"}#slot`,
          slot: column.slot,
          owner: computer?.id,
          computer,
          box,
        });
        own.push({ column, box });
        return;
      }
      const plc: PlcPlace = {
        id: runtime.id,
        runtime,
        computer,
        framed: column.framed || !networks.has(column.frame),
        box,
      };
      plan.plcs.push(plc);
      own.push({ column, plc, box });
      let y = hangingTop;
      column.rowHeights.forEach((height, rowIndex) => {
        const items = column.hanging.filter((item) => item.row === rowIndex);
        const width =
          items.reduce((sum, item) => sum + item.w, 0) + BRANCH_GAP * (items.length - 1);
        let x = left + (column.w - width) / 2;
        for (const item of items) {
          item.box = shifted(shifted({ x, y, w: item.w, h: item.h }, by), moved[item.id]);
          x += item.w + BRANCH_GAP;
          bottom = Math.max(bottom, y + item.h);
        }
        y += height + ROW_GAP;
      });
      place(plan, plc, column, sharedBoxes, leads);
    });
    ends.push(...addFrames(plan, own, networks, frameOfPlc, top));
    top = bottom + ROW_GAP;
  }
  addBetween(view, plan, sharedBoxes, leads);
  plan.wires = route(leads, frameOfPlc);
  plan.routes = routesOf(ends);
  measure(plan);
  return plan;
}

/** Places what hangs under one PLC, and asks for its lines. */
function place(
  plan: Plan,
  plc: PlcPlace,
  column: Column,
  sharedBoxes: Map<string, Box>,
  leads: Lead[],
): void {
  const firstRow = column.hanging.filter((item) => item.row === 0);
  for (const item of column.hanging) {
    if (item.kind === "slot") {
      plan.slots.push({
        id: item.id,
        slot: plc.runtime.slot,
        owner: plc.id,
        hint: column.hanging.length === 1 ? plc.runtime.empty_hint?.title : undefined,
        box: item.box,
      });
    } else if (item.shared !== undefined) {
      sharedBoxes.set(item.id, item.box);
      plan.cards.push({ id: item.id, card: item.shared.card, box: item.box });
      continue;
    } else if (item.branch !== undefined) {
      placeBranch(plan, item, item.branch);
    }
    const lane =
      item.row === 0
        ? undefined
        : [...firstRow.map((first) => first.box.x - BRANCH_GAP / 2)]
            .concat(firstRow.map((first) => first.box.x + first.box.w + BRANCH_GAP / 2))
            .sort(
              (a, b) => Math.abs(a - center(item.box)) - Math.abs(b - center(item.box)),
            )[0];
    leads.push({
      id: item.id,
      plc,
      target: item.box,
      peer: false,
      far: false,
      lane,
      item: item.branch?.connection ?? (item.branch?.cards.length === 1 ? item.branch.cards[0].connection : undefined),
      protocol: item.branch?.protocol ?? "",
      label: item.branch?.label ?? "",
      wire: item.branch?.wire,
      chip: item.branch !== undefined,
      dimmed: item.branch?.cards.every((card) => card.dimmed) === true,
    });
  }
}

function placeBranch(plan: Plan, item: Hanging, branch: Branch): void {
  const [first] = branch.cards;
  if (item.folded) {
    plan.cards.push({ id: `${item.id}#folded`, card: first, folded: branch, box: item.box });
    return;
  }
  if (branch.cards.length === 1) {
    plan.cards.push({ id: first.item, card: first, box: item.box });
    return;
  }
  plan.groups.push({ id: item.id, branch, box: item.box });
  branch.cards.forEach((card, index) => {
    plan.cards.push({
      id: card.item,
      card,
      position: branch.chain ? index + 1 : undefined,
      box: {
        x: item.box.x + GROUP.pad + (index % item.columns) * (CARD.w + CARD_GAP),
        y: item.box.y + GROUP.head + Math.floor(index / item.columns) * (CARD.h + CARD_GAP),
        w: CARD.w,
        h: CARD.h,
      },
    });
  });
}

/** A column with the box of its PLC or of its free place. */
interface Placed {
  column: Column;
  plc?: PlcPlace;
  box: Box;
}

/** A computer of a frame, with the boxes of what it runs. */
interface Machine {
  computer: Computer;
  framed: boolean;
  boxes: Box[];
}

/** Where a control line ends: this computer, a network or a computer in none. */
interface RouteEnd {
  id: string;
  here: boolean;
  /** The way there, from the line's level above the row. */
  points: Point[];
  wire?: Wire;
}

/** The neighbours of a row that one frame holds. */
function runsOf(own: Placed[]): Placed[][] {
  const runs: Placed[][] = [];
  for (const item of own) {
    const last = runs[runs.length - 1];
    if (last !== undefined && last[0].column.frame === item.column.frame) {
      last.push(item);
    } else if (item.column.computer !== undefined) {
      runs.push([item]);
    }
  }
  return runs;
}

function machinesOf(run: Placed[]): Machine[] {
  const machines: Machine[] = [];
  for (const { column, box } of run) {
    const known = machines.find((machine) => machine.computer === column.computer);
    if (known !== undefined) {
      known.boxes.push(box);
    } else if (column.computer !== undefined) {
      machines.push({ computer: column.computer, framed: column.framed, boxes: [box] });
    }
  }
  return machines;
}

/** Draws the frames of one row, whose upper edge is `top`: the computers and their networks. */
function addFrames(
  plan: Plan,
  own: Placed[],
  networks: Map<string, string>,
  frameOfPlc: Map<PlcPlace, Box>,
  top: number,
): RouteEnd[] {
  const addComputer = ({ computer }: Machine, alone: boolean, box: Box): Box => {
    const parts = plan.computers.filter((place) => place.computer === computer).length;
    plan.computers.push({
      id: parts === 0 ? computer.id : `${computer.id}@${parts + 1}`,
      computer,
      continued: parts > 0,
      alone,
      box,
    });
    return box;
  };
  return runsOf(own).map((run) => {
    const { frame } = run[0].column;
    const network = networks.get(frame);
    const machines = machinesOf(run);
    const addChip = ({ computer }: Machine, x: number, y: number): void => {
      if (computer.route !== undefined) {
        plan.routeChips.push({ computer, route: computer.route, at: { x, y } });
      }
    };
    let box: Box;
    let end: Point;
    if (network === undefined) {
      const [machine] = machines;
      box = addComputer(machine, true, around(machine.boxes, FRAME.pad, FRAME.label));
      end = { x: box.x + RAIL.inset, y: box.y };
      addChip(machine, end.x, box.y - RAIL.words / 2 - 4);
    } else {
      const boxes = machines.map((machine) =>
        machine.framed
          ? addComputer(machine, false, around(machine.boxes, COMPUTER.pad, COMPUTER.head))
          : machine.boxes[0],
      );
      const inner = around(boxes, FRAME.pad, FRAME.label + FRAME.bus + FRAME.drop);
      const y = Math.min(top, inner.y);
      box = { ...inner, y, h: inner.y + inner.h - y };
      end = { x: box.x + box.w - RAIL.inset, y: y + FRAME.label + FRAME.bus };
      const routed = machines.some(({ computer }) => computer.route !== undefined);
      // The words beside the line to a lone computer need the width of its box.
      const beside = routed && boxes.length === 1;
      const xs = beside ? [boxes[0].x + RAIL.inset] : boxes.map(center);
      const over = beside || xs.length > 1 ? 0 : 56;
      const again = plan.frames.some((place) => place.label === network);
      plan.frames.push({
        id: `${frame}@${plan.frames.length}`,
        label: again ? `${network}, continued` : network,
        box,
        bus: [
          { x: Math.min(...xs) - over, y: end.y },
          { x: routed ? end.x : Math.max(...xs) + over, y: end.y },
        ],
        drops: machines.map((machine, index) => {
          const [x, foot] = [xs[index], boxes[index].y];
          addChip(machine, x, (end.y + foot) / 2);
          return {
            id: machine.computer.id,
            points: [
              { x, y: end.y },
              { x, y: foot },
            ],
            reachable: machine.computer.route?.wire.proven === true,
          };
        }),
      });
    }
    for (const { plc } of run) {
      if (plc !== undefined) {
        frameOfPlc.set(plc, box);
      }
    }
    return {
      id: `${frame}@${top}`,
      here: machines[0].computer.here,
      points: [{ x: end.x, y: top - RAIL.above }, end],
      wire: together(machines.flatMap(({ computer }) => computer.route?.wire ?? [])),
    };
  });
}

/** The look of the line that several computers share: as good as the best of them. */
function together(wires: Wire[]): Wire | undefined {
  return wires.find((wire) => wire.live) ?? wires.find((wire) => wire.proven) ?? wires[0];
}

/** The lines from this computer, along the left edge where a row lies between. */
function routesOf(ends: RouteEnd[]): RoutePlace[] {
  const start = ends.find((end) => end.here);
  if (start === undefined) {
    return [];
  }
  const [level, foot] = start.points;
  return ends.flatMap(({ id, here, points, wire }) => {
    if (here || wire === undefined) {
      return [];
    }
    const { y } = points[0];
    const aside = y === level.y ? [] : [level.y, y].map((at) => ({ x: RAIL.left, y: at }));
    return [{ id, wire, points: straighten([foot, level, ...aside, ...points]) }];
  });
}

/** Asks for the lines to the shared systems and between the PLCs. */
function addBetween(
  view: DevicesView,
  plan: Plan,
  sharedBoxes: Map<string, Box>,
  leads: Lead[],
): void {
  const plcs = new Map(plan.plcs.map((plc) => [plc.id, plc]));
  for (const shared of view.shared ?? []) {
    const target = sharedBoxes.get(shared.card.item);
    const labelled = new Set<string>();
    for (const wire of shared.wires) {
      const plc = plcs.get(wire.runtime);
      if (target === undefined || plc === undefined) {
        continue;
      }
      leads.push({
        id: `${shared.card.item}#${wire.connection}`,
        plc,
        target,
        peer: false,
        far: labelled.size > 0,
        item: wire.connection,
        protocol: wire.protocol,
        label: wire.label,
        wire: wire.wire,
        chip: !labelled.has(wire.label),
        dimmed: shared.card.dimmed,
      });
      labelled.add(wire.label);
    }
  }
  for (const peer of view.peers ?? []) {
    const plc = plcs.get(peer.from);
    const target = plcs.get(peer.to);
    if (plc !== undefined && target !== undefined) {
      leads.push({
        id: peer.id,
        plc,
        target: target.box,
        peer: true,
        far: true,
        item: peer.connection,
        protocol: peer.protocol,
        label: peer.label,
        wire: peer.wire,
        chip: true,
        dimmed: false,
      });
    }
  }
}

/** Measures the plan. */
function measure(plan: Plan): void {
  const boxes = [
    ...plan.frames.map((frame) => frame.box),
    ...plan.groups.map((group) => group.box),
    ...plan.cards.map((card) => card.box),
    ...plan.slots.map((slot) => slot.box),
    ...plan.computers.map((computer) => computer.box),
  ];
  const right = Math.max(MARGIN + 640, ...boxes.map((box) => box.x + box.w));
  plan.width = right + MARGIN;
  plan.height = Math.max(MARGIN * 2, ...boxes.map((box) => box.y + box.h)) + MARGIN;
}
