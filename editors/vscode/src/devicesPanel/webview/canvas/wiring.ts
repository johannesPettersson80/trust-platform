// The lines from the runtimes to what they reach, and to each other, with the words on them (specification 25 §5.7):
//
// - One line for each protocol of a runtime, from its card to the one card or frame at the other end.
// - No two lines share a piece. Each begins at a place of its own at the lower edge of the runtime's card, goes
//   across at a height of its own and gets past a row of cards through a gap (`routes`).
// - What several runtimes use has a line from each of them. Those of one protocol arrive side by side under one word.
// - Two runtimes that talk to each other have a line of their own between their cards.

import type { DevicesView, PeerWire } from "../types";
import type { Box, Plan, PlcPlace, Point, SharedPlace } from "./plan";
import { arrivals, exitsOf, gapsFor, heightsOf, NEAR, SMALL } from "./routes";
import { widthOf } from "./ruler";

/** The heights of a line's parts: from the card above to where the first line goes across, between two heights, from the
 *  last one to the card below with the word on it, and between the lines of runtimes that talk. */
export const LEVELS = { between: 30, step: 12, end: 52, peer: 24 };
/** The corner of a line. */
export const CORNER = 10;
/** The middle of the words above a card. */
const ABOVE = 18;
/** Where lines begin at the lower edge of a runtime's card: how far apart at most, and how far from its middle. */
const EXITS = { step: 70, reach: 140 };
/** How far beside everything a line goes on to another row, and how far under its own row. */
const LANE = { beside: 24, under: 14, apart: 12 };
/** The lines of one protocol side by side, how far their word reaches beyond them, and the room between the words of two. */
const BUNDLE = { apart: 12, beyond: 14, between: 20 };
const WORDS = { size: 11.5, weight: 600 };

/** A line's end at something that hangs under a runtime. */
export interface LeadEnd {
  id: string;
  box: Box;
  /** What the line carries. */
  words: string;
  secure: boolean;
  /** What a click on the line shows. None for a frame of several connections: each of its devices shows its own. */
  item?: string;
  /** Everything whose choice makes the line stand out. */
  items: string[];
  dimmed: boolean;
}

/** What hangs under a runtime, row by row. */
export interface Lead {
  plc: PlcPlace;
  rows: LeadEnd[][];
}

/** A line, from a runtime to its other end. */
export interface LinePlace {
  id: string;
  item?: string;
  items: string[];
  points: Point[];
  dimmed: boolean;
}

/** What a line carries, by the middle of its words. */
export interface LabelPlace {
  id: string;
  item?: string;
  items: string[];
  words: string;
  secure: boolean;
  at: Point;
  /** How wide it is at least, so that it covers all the lines that arrive under it. */
  width?: number;
  dimmed: boolean;
}

/** All lines of a plan. */
export interface Wiring {
  lines: LinePlace[];
  labels: LabelPlace[];
}

const middleOf = (box: Box): number => box.x + box.w / 2;
const under = (box: Box): number => box.y + box.h;

/** Removes the corners of a line that do not bend. */
export function straighten(points: Point[]): Point[] {
  const moving = points.filter(
    (point, index) => index === 0 || point.x !== points[index - 1].x || point.y !== points[index - 1].y,
  );
  return moving.filter((point, index) => {
    const before = moving[index - 1];
    const after = moving[index + 1];
    if (before === undefined || after === undefined) {
      return true;
    }
    const vertical = before.x === point.x && point.x === after.x;
    const horizontal = before.y === point.y && point.y === after.y;
    return !vertical && !horizontal;
  });
}

/** The room above a row for the lines that arrive at it or go past it. */
export function roomFor(lines: number): number {
  return LEVELS.between + LEVELS.step * Math.max(0, Math.ceil(lines / 2) - 1) + LEVELS.end;
}

/** Whether nothing stands between two runtimes of a row, whose identities are given in their order. */
function neighbours(row: readonly (string | undefined)[], one: string, other: string): boolean {
  const [a, b] = [row.indexOf(one), row.indexOf(other)];
  return a >= 0 && b >= 0 && Math.abs(a - b) === 1;
}

/** The room that the lines between runtimes need under a row, whose identities are given in their order. */
export function roomForPeers(peers: PeerWire[], row: readonly (string | undefined)[]): number {
  const here = peers.filter(({ from, to }) => row.includes(from) || row.includes(to));
  const below = here.filter(({ from, to }) => !neighbours(row, from, to));
  return below.length === 0 ? 0 : LANE.under + below.length * LEVELS.peer;
}

/** A line on its way down. */
interface Thread {
  id: string;
  /** Where it goes in the end, from left to right. */
  goal: number;
  /** The row of the runtime's devices that it ends in; none for something that others use too. */
  row?: number;
  /** What it leads to, when others use that too. */
  end?: SharedPlace;
  points: Point[];
  item?: string;
  items: string[];
  dimmed: boolean;
}

const here = ({ points }: Thread): Point => points[points.length - 1];

/** Takes lines across to `to`, each at a height of its own above `floor`, and not above `ceiling`. */
function across(threads: Thread[], to: number[], ceiling: number, floor: number): void {
  const { heights, count } = heightsOf(threads.map((thread, index) => ({ from: here(thread).x, to: to[index] })));
  const lowest = floor - LEVELS.end;
  const apart = Math.min(LEVELS.step, Math.max(3, (lowest - ceiling - CORNER) / Math.max(1, count - 1)));
  threads.forEach((thread, index) => {
    const { x } = here(thread);
    const y = lowest - (count - 1 - Math.max(0, heights[index])) * apart;
    thread.points.push({ x, y }, { x: to[index], y });
  });
}

/** The line of one runtime to something that others use too. */
interface SharedEntry {
  id: string;
  runtime: string;
  connections: string[];
  end: SharedPlace;
  /** The word that it arrives under. */
  label: LabelPlace;
  /** Where it arrives. */
  x: number;
}

/** How much room the words above a card take. */
const roomOfWords = (words: string, secure: boolean): number => widthOf(words, WORDS) + 10 + (secure ? 15 : 0);

/** Lines that arrive at `places` under one word: its middle, and how wide it is when it covers all of them. */
function wordOver(places: number[]): { middle: number; width?: number } {
  const [first, last] = [places[0], places[places.length - 1]];
  return { middle: (first + last) / 2, width: places.length > 1 ? last - first + BUNDLE.beyond : undefined };
}

/** The words at the end of `lines`, each with the places where its lines arrive. */
function wordsOf(lines: SharedEntry[], places: number[]): { label: LabelPlace; places: number[] }[] {
  return [...new Set(lines.map(({ label }) => label))].map((label) => ({
    label,
    places: places.filter((_, index) => lines[index].label === label),
  }));
}

/** Whether lines that arrive at `places` stay apart, each under its own word, at the straight part of the edge. */
function isRoom({ box }: SharedPlace, lines: SharedEntry[], places: number[]): boolean {
  const words = wordsOf(lines, places).map(({ label, places: under }) => {
    const { middle, width = 0 } = wordOver(under);
    const half = Math.max(roomOfWords(label.words, label.secure), width) / 2;
    return { from: middle - half, to: middle + half };
  });
  return (
    places.every((x, index) => index === 0 || x - places[index - 1] >= NEAR) &&
    words.every(({ from }, index) => index === 0 || from >= words[index - 1].to) &&
    places[0] >= box.x + CORNER &&
    places[places.length - 1] <= box.x + box.w - CORNER
  );
}

/** Moves the ends of the lines at a shared device a little, so that they come straight down from the gaps that they
 *  take, instead of in a small step. Those of one word stay apart, and all stay where they are when the words would
 *  lie on each other. */
function alignEntries(entries: SharedEntry[], leads: Lead[]): void {
  // A line that passes nothing on its way has no gap: it comes down wherever it ends.
  const stops = new Map<string, number>();
  for (const lead of leads) {
    const last = stopsOf(lead, threadsOf(lead, entries)).at(-1);
    last?.forEach((x, id) => stops.set(id, x));
  }
  for (const end of new Set(entries.map((entry) => entry.end))) {
    const lines = entries.filter((entry) => entry.end === end);
    const even = lines.map(({ x }) => x);
    const wanted = wordsOf(lines, even).flatMap(({ label }) => {
      const same = lines.filter((entry) => entry.label === label);
      return arrivals(same.map(({ id, x }) => ({ x, stop: stops.get(id) })), BUNDLE.apart - 2);
    });
    const places = isRoom(end, lines, wanted) ? wanted : even;
    lines.forEach((entry, index) => {
      entry.x = places[index];
    });
    for (const { label, places: under } of wordsOf(lines, places)) {
      const { middle, width } = wordOver(under);
      label.at.x = middle;
      label.width = width;
    }
  }
}

/** Where the lines of shared devices arrive, with their words: those of one protocol side by side under one. */
function sharedEntries({ plcs, shared }: Plan): { entries: SharedEntry[]; labels: LabelPlace[] } {
  const entries: SharedEntry[] = [];
  const labels: LabelPlace[] = [];
  const order = (runtime: string) => plcs.findIndex((plc) => plc.id === runtime);
  for (const end of shared) {
    const { branch, wires } = end;
    const devices = branch.cards.map(({ item }) => item);
    const only = devices.length === 1 ? devices[0] : undefined;
    const drawn = wires.filter((wire) => order(wire.runtime) >= 0);
    const bundles = [...new Set(drawn.map((wire) => wire.label))].map((words) => {
      const lines = drawn
        .filter((wire) => wire.label === words)
        .sort((a, b) => middleOf(plcs[order(a.runtime)].box) - middleOf(plcs[order(b.runtime)].box));
      const secure = lines.every((wire) => wire.secure);
      const said = roomOfWords(words, secure);
      return { words, lines, secure, w: Math.max(said, (lines.length - 1) * BUNDLE.apart + BUNDLE.beyond) };
    });
    const whole = bundles.reduce((sum, { w }) => sum + w, 0) + BUNDLE.between * (bundles.length - 1);
    let left = middleOf(end.box) - whole / 2;
    for (const { words, lines, secure, w } of bundles) {
      const middle = left + w / 2;
      const label: LabelPlace = {
        id: `${end.id}#${words}`,
        item: lines.length === 1 ? (lines[0].connections[0] ?? only) : only,
        items: [...devices, ...lines.flatMap(({ connections }) => connections)],
        words,
        secure,
        at: { x: middle, y: end.box.y - ABOVE },
        dimmed: branch.cards.every(({ dimmed }) => dimmed),
      };
      labels.push(label);
      lines.forEach(({ runtime, connections, protocol }, index) => {
        const x = middle + (index - (lines.length - 1) / 2) * BUNDLE.apart;
        entries.push({ id: `${end.id}#${runtime}#${protocol}`, runtime, connections, end, label, x });
      });
      left += w + BUNDLE.between;
    }
  }
  return { entries, labels };
}

/** How a line between two runtimes that are no neighbours leaves a card. */
interface PeerExit {
  peer: string;
  side: -1 | 1;
}

/** Draws the lines of everything that is placed. */
export function wiringOf(view: DevicesView, plan: Plan, leads: Lead[]): Wiring {
  const { plcs } = plan;
  const wiring: Wiring = { lines: [], labels: [] };
  const inRow = (row: number) => plcs.filter((plc) => plc.row === row).sort((a, b) => a.box.x - b.box.x);
  const { entries, labels } = sharedEntries(plan);
  alignEntries(entries, leads);
  wiring.labels.push(...labels);
  const talk = peersOf(view, plcs, inRow);
  const exits = new Map<string, number>();
  const passing = new Map<number, number[]>();
  const onward: { plc: PlcPlace; thread: Thread }[] = [];
  for (const lead of leads) {
    const { plc } = lead;
    const threads = threadsOf(lead, entries);
    const stops = stopsOf(lead, threads);
    const sorted = threads
      .map((thread) => ({ thread, x: stops[0]?.get(thread.id) ?? thread.goal }))
      .sort((a, b) => a.x - b.x);
    const beside = (side: -1 | 1) => (talk.exits.get(plc.id) ?? []).filter((exit) => exit.side === side);
    const [left, right] = [beside(-1), beside(1)];
    const places = exitsOf(
      middleOf(plc.box),
      [...left.map(() => NaN), ...sorted.map(({ x }) => x), ...right.map(() => NaN)],
      EXITS.step,
      EXITS.reach,
    );
    left.forEach(({ peer }, index) => exits.set(`${plc.id}>${peer}`, places[index]));
    right.forEach(({ peer }, index) =>
      exits.set(`${plc.id}>${peer}`, places[left.length + sorted.length + index]),
    );
    sorted.forEach(({ thread }, index) => {
      const x = places[left.length + index];
      thread.points.push({ x, y: under(plc.box) });
      passing.set(plc.row, [...(passing.get(plc.row) ?? []), x]);
    });
    drawDown(wiring, lead, sorted.map(({ thread }) => thread), stops);
    onward.push(...sorted.filter(({ thread }) => thread.row === undefined).map(({ thread }) => ({ plc, thread })));
  }
  const beside = toShared(wiring, plan, leads, onward);
  betweenRuntimes(wiring, talk.peers, inRow, exits, passing, beside);
  return wiring;
}

/** The lines of a runtime to what hangs under it and to what others use too. */
function threadsOf({ plc, rows }: Lead, entries: SharedEntry[]): Thread[] {
  return [
    ...rows.flatMap((row, index) =>
      row.map(
        ({ id, box, item, items, dimmed }): Thread => ({
          id,
          goal: middleOf(box),
          row: index,
          points: [],
          item,
          items,
          dimmed,
        }),
      ),
    ),
    ...entries
      .filter((entry) => entry.runtime === plc.id)
      .map(
        ({ id, connections, end, x }): Thread => ({
          id,
          goal: x,
          end,
          points: [],
          item: connections.length === 1 ? connections[0] : undefined,
          items: [...connections, ...end.branch.cards.map(({ item }) => item)],
          dimmed: end.branch.cards.every(({ dimmed }) => dimmed),
        }),
      ),
  ];
}

/** Where the lines of a runtime stand at each row of its devices: in a gap on the way to a later one, or at their
 *  device: at its middle, or right under the gap before when that is hardly beside it. */
function stopsOf({ plc, rows }: Lead, threads: Thread[]): ReadonlyMap<string, number>[] {
  const own = [plc.box, ...rows.flat().map(({ box }) => box)];
  const room = {
    from: Math.min(...own.map((box) => box.x)) - LANE.beside,
    to: Math.max(...own.map((box) => box.x + box.w)) + LANE.beside,
  };
  let before = new Map<string, number>();
  return rows.map((row, index) => {
    const on = threads
      .filter((thread) => thread.row === undefined || thread.row > index)
      .sort((a, b) => a.goal - b.goal);
    const passes = on.map(({ id, goal, row: last = rows.length }) => ({
      goal,
      from: before.get(id),
      next: last > index + 1 ? (rows[index + 1] ?? []).map(({ box }) => box) : [],
    }));
    const gaps = gapsFor(row.map(({ box }) => box), passes, room);
    const ends = threads.filter((thread) => thread.row === index).map(({ id, goal }): [string, number] => {
      const gap = before.get(id) ?? goal;
      return [id, Math.abs(gap - goal) < SMALL ? gap : goal];
    });
    before = new Map([...ends, ...on.map(({ id }, at): [string, number] => [id, gaps[at]])]);
    return before;
  });
}

/** Draws the lines of a runtime down through the rows of its devices, past which they stand at `stops`. */
function drawDown(wiring: Wiring, lead: Lead, threads: Thread[], stops: ReadonlyMap<string, number>[]): void {
  let ceiling = lead.plc.floor;
  lead.rows.forEach((row, index) => {
    const present = threads.filter((thread) => thread.row === undefined || thread.row >= index);
    const top = Math.min(...row.map(({ box }) => box.y));
    across(present, present.map(({ id, goal }) => stops[index].get(id) ?? goal), ceiling, top);
    ceiling = Math.max(...row.map(({ box }) => under(box)));
    for (const end of row) {
      const thread = present.find(({ id, row: ends }) => ends === index && id === end.id);
      if (thread === undefined) {
        continue;
      }
      const at = { x: here(thread).x, y: end.box.y };
      thread.points.push(at);
      wiring.lines.push({ ...thread, points: straighten(thread.points) });
      wiring.labels.push({
        id: end.id,
        item: end.item,
        items: end.items,
        words: end.words,
        secure: end.secure,
        at: { x: at.x, y: at.y - ABOVE },
        dimmed: end.dimmed,
      });
    }
  });
}

/** Draws the lines on to what several runtimes use, and answers where there is free room beside everything. */
function toShared(
  wiring: Wiring,
  { plcs, cards, shared }: Plan,
  leads: Lead[],
  onward: { plc: PlcPlace; thread: Thread }[],
): number {
  const lastRow = Math.max(0, ...plcs.map((plc) => plc.row));
  const everything = [...plcs, ...cards, ...leads.flatMap(({ rows }) => rows.flat())].map(({ box }) => box);
  const right = Math.max(0, ...everything.map((box) => box.x + box.w)) + LANE.beside;
  if (onward.length === 0) {
    return right;
  }
  const depth = (row: number): number =>
    Math.max(
      0,
      ...leads
        .filter(({ plc }) => plc.row === row)
        .flatMap(({ plc, rows }) => [plc.floor, ...rows.flat().map(({ box }) => under(box))]),
    );
  // The lines of the upper rows go down beside everything, the ones of the first row outermost, so that none crosses another.
  const above = onward
    .filter(({ plc }) => plc.row < lastRow)
    .sort((a, b) => a.plc.row - b.plc.row || here(b.thread).x - here(a.thread).x);
  above.forEach(({ plc, thread }, index) => {
    const before = above.slice(0, index).filter((other) => other.plc.row === plc.row).length;
    const y = depth(plc.row) + LANE.under + before * LANE.apart;
    thread.points.push({ x: here(thread).x, y }, { x: right + (above.length - 1 - index) * LANE.apart, y });
  });
  const threads = onward.map(({ thread }) => thread).sort((a, b) => here(a).x - here(b).x);
  const top = Math.min(...shared.map(({ box }) => box.y));
  across(threads, threads.map(({ goal }) => goal), depth(lastRow), top);
  for (const thread of threads) {
    thread.points.push({ x: thread.goal, y: thread.end?.box.y ?? top });
    wiring.lines.push({ ...thread, points: straighten(thread.points) });
  }
  return right + above.length * LANE.apart;
}

/** A line between two runtimes of the canvas. */
interface Pair {
  peer: PeerWire;
  a: PlcPlace;
  b: PlcPlace;
  /** Whether nothing stands between them. */
  direct: boolean;
}

/** The runtimes that talk to each other, and on which side of a card the line of those that are no neighbours leaves. */
function peersOf(
  { peers }: DevicesView,
  plcs: PlcPlace[],
  inRow: (row: number) => PlcPlace[],
): { peers: Pair[]; exits: Map<string, PeerExit[]> } {
  const exits = new Map<string, PeerExit[]>();
  const pairs = peers.flatMap((peer): Pair[] => {
    const [a, b] = [peer.from, peer.to].map((id) => plcs.find((plc) => plc.id === id));
    if (a === undefined || b === undefined) {
      return [];
    }
    const row = inRow(a.row).map(({ id }) => id);
    return [{ peer, a, b, direct: a.row === b.row && neighbours(row, a.id, b.id) }];
  });
  for (const { peer, a, b, direct } of pairs) {
    if (direct) {
      continue;
    }
    const leave = (one: PlcPlace, other: PlcPlace) => {
      const side = other.row !== one.row || other.box.x > one.box.x ? 1 : -1;
      exits.set(one.id, [...(exits.get(one.id) ?? []), { peer: peer.id, side }]);
    };
    leave(a, b);
    leave(b, a);
  }
  return { peers: pairs, exits };
}

/** The middle of the widest piece between `a` and `b` that none of `crossing` cuts. */
function widest(a: number, b: number, crossing: number[]): number {
  const [left, right] = [Math.min(a, b), Math.max(a, b)];
  const stops = [left, ...crossing.filter((x) => x > left && x < right).sort((one, other) => one - other), right];
  let best = { from: left, to: left };
  stops.slice(1).forEach((to, index) => {
    if (to - stops[index] > best.to - best.from) {
      best = { from: stops[index], to };
    }
  });
  return (best.from + best.to) / 2;
}

/** Draws the lines between the runtimes that talk to each other. */
function betweenRuntimes(
  wiring: Wiring,
  pairs: Pair[],
  inRow: (row: number) => PlcPlace[],
  exits: ReadonlyMap<string, number>,
  passing: ReadonlyMap<number, number[]>,
  beside: number,
): void {
  const taken = new Map<string, number>();
  const count = (key: string): number => {
    const before = taken.get(key) ?? 0;
    taken.set(key, before + 1);
    return before;
  };
  const floor = (row: number) => Math.max(...inRow(row).map((plc) => plc.floor));
  let lanes = 0;
  for (const { peer, a, b, direct } of pairs) {
    let points: Point[];
    let at: Point;
    if (direct) {
      const y = Math.max(a.box.y, b.box.y) + 34 + LEVELS.peer * count([a.id, b.id].sort().join());
      const forwards = a.box.x < b.box.x;
      const [from, to] = forwards ? [a.box.x + a.box.w, b.box.x] : [a.box.x, b.box.x + b.box.w];
      points = [{ x: from, y }, { x: to, y }];
      at = { x: (from + to) / 2, y };
    } else {
      const exit = (plc: PlcPlace) => exits.get(`${plc.id}>${peer.id}`) ?? middleOf(plc.box);
      const level = (plc: PlcPlace) =>
        floor(plc.row) + LANE.under + LEVELS.peer * (count(`row ${plc.row}`) + 0.5);
      const [from, to] = [exit(a), exit(b)];
      const leaves = level(a);
      const arrives = a.row === b.row ? leaves : level(b);
      const lane = beside + LANE.apart * lanes;
      const aside = a.row === b.row ? [] : [{ x: lane, y: leaves }, { x: lane, y: arrives }];
      lanes += aside.length > 0 ? 1 : 0;
      points = straighten([
        { x: from, y: under(a.box) },
        { x: from, y: leaves },
        ...aside,
        { x: to, y: arrives },
        { x: to, y: under(b.box) },
      ]);
      at = { x: widest(from, aside[0]?.x ?? to, passing.get(a.row) ?? []), y: leaves };
    }
    const shown = { item: peer.connection, items: [peer.connection], dimmed: false };
    wiring.lines.push({ id: peer.id, points, ...shown });
    wiring.labels.push({ id: peer.id, words: peer.label, secure: peer.secure, at, ...shown });
  }
}
