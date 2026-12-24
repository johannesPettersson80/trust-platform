// How lines get past each other (specification 25 §5.7): each has a way of its own, they cross as seldom as they
// can, and only at a right angle. Pure geometry; it knows no device and no runtime.

/** A line in the space between two rows of cards: it comes in at the top at `from` and leaves at the bottom at `to`. */
export interface Span {
  from: number;
  to: number;
}

/** Two lines side by side are at least this far apart. */
export const NEAR = 9;
/** Between the ends of two lines that go across at one height. */
const CLEAR = 16;

const isStraight = ({ from, to }: Span): boolean => Math.abs(from - to) < 1;
const within = (x: number, { from, to }: Span, margin = 0): boolean =>
  x > Math.min(from, to) - margin && x < Math.max(from, to) + margin;

/** How often two lines cross when `upper` goes across above `lower`. A piece that both would share counts most. */
function crossings(upper: Span, lower: Span): number {
  return (
    (within(lower.from, upper) ? 1 : 0) +
    (within(upper.to, lower) ? 1 : 0) +
    (Math.abs(upper.to - lower.from) < NEAR ? 100 : 0)
  );
}

function meet(a: Span, b: Span): boolean {
  const [left, right] = [Math.min(a.from, a.to), Math.max(a.from, a.to)];
  return (
    within(left, b, CLEAR) ||
    within(right, b, CLEAR) ||
    within(b.from, a, CLEAR) ||
    within(b.to, a, CLEAR)
  );
}

/** The height at which each line goes across, counted from the top; -1 for one that goes straight down. */
export function heightsOf(spans: Span[]): { heights: number[]; count: number } {
  const order: number[] = [];
  const insert = (index: number) => {
    const span = spans[index];
    let best = { at: 0, cost: Infinity };
    for (let at = 0; at <= order.length; at += 1) {
      const cost = order.reduce(
        (sum, other, place) =>
          sum + (place < at ? crossings(spans[other], span) : crossings(span, spans[other])),
        0,
      );
      if (cost < best.cost) {
        best = { at, cost };
      }
    }
    order.splice(best.at, 0, index);
  };
  const bent = spans.flatMap((span, index) => (isStraight(span) ? [] : [index]));
  bent.forEach(insert);
  // Once more, now that all are there: the first ones did not know the later ones.
  for (const index of bent) {
    order.splice(order.indexOf(index), 1);
    insert(index);
  }
  const heights = spans.map(() => -1);
  order.forEach((index, place) => {
    const above = order.slice(0, place).filter((other) => meet(spans[index], spans[other]));
    heights[index] = Math.max(-1, ...above.map((other) => heights[other])) + 1;
  });
  return { heights, count: Math.max(-1, ...heights) + 1 };
}

/** A step to the side that is smaller than this looks like a mistake: a line rather goes on straight down. */
export const SMALL = 26;
/** How finely room is searched for lines, and what a corner costs, measured as a way. */
const SEARCH = { step: 5, bend: 40 };

/** The cheapest places for lines among `places`, in their order and at least `apart` from each other. `cost` says what
 *  the line `index` costs at `x`. */
function cheapest(
  places: number[],
  lines: number,
  apart: number,
  cost: (index: number, x: number) => number,
): number[] {
  const sorted = [...places].sort((a, b) => a - b);
  let before: { cost: number; chosen: number[] }[] = sorted.map(() => ({ cost: 0, chosen: [] }));
  for (let index = 0; index < lines; index += 1) {
    const now: typeof before = [];
    let behind = -1;
    sorted.forEach((x, at) => {
      while (behind + 1 < at && sorted[behind + 1] <= x - apart) {
        behind += 1;
      }
      const left = index === 0 ? before[0] : before[behind];
      const here =
        left === undefined
          ? { cost: Infinity, chosen: Array.from({ length: index + 1 }, () => x) }
          : { cost: left.cost + cost(index, x), chosen: [...left.chosen, x] };
      const last = now[at - 1];
      now.push(last !== undefined && last.cost <= here.cost ? last : here);
    });
    before = now;
  }
  return before[before.length - 1]?.chosen ?? [];
}

const steps = (from: number, to: number): number[] =>
  Array.from({ length: Math.max(0, Math.floor((to - from) / SEARCH.step) + 1) }, (_, at) => from + at * SEARCH.step);

/** The places at a card's lower edge where the lines to `targets` begin, in their order: spread evenly about its
 *  middle, and right above its target where a line can go straight down. */
export function exitsOf(middle: number, targets: number[], step: number, reach: number): number[] {
  const places = spreadExits(middle, targets, step, reach);
  // One that is hardly beside its target goes there, so that its line makes no small step.
  targets.forEach((target, index) => {
    const [before = -Infinity, after = Infinity] = [places[index - 1], places[index + 1]];
    if (Math.abs(target - places[index]) < SMALL && target - before >= NEAR && after - target >= NEAR) {
      places[index] = target;
    }
  });
  return places;
}

function spreadExits(middle: number, targets: number[], step: number, reach: number): number[] {
  const count = targets.length;
  const even = count < 2 ? 0 : Math.min(step, (2 * reach) / (count - 1));
  const near = targets.filter((x) => Math.abs(x - middle) <= reach);
  const places = cheapest(
    [...near, ...steps(middle - reach, middle + reach)],
    count,
    Math.min(24, even),
    (index, x) => {
      const wanted = middle + (index - (count - 1) / 2) * even;
      return (x === targets[index] ? 0 : SEARCH.bend) + 0.4 * Math.abs(x - wanted);
    },
  );
  // The straight ones stay; the others stand evenly beside and between them.
  const straight = places.flatMap((x, index) => (x === targets[index] ? [index] : []));
  if (straight.length === 0) {
    return places.map((_, index) => middle + (index - (count - 1) / 2) * even);
  }
  return places.map((x, index) => {
    const before = straight.filter((at) => at <= index).at(-1);
    const after = straight.find((at) => at >= index);
    if (before === undefined && after !== undefined) {
      const apart = Math.min(step, (places[after] - (middle - reach)) / after);
      return places[after] - (after - index) * apart;
    }
    if (after === undefined && before !== undefined) {
      const apart = Math.min(step, (middle + reach - places[before]) / (count - 1 - before));
      return places[before] + (index - before) * apart;
    }
    return before === undefined || after === undefined || before === after
      ? x
      : places[before] + ((index - before) * (places[after] - places[before])) / (after - before);
  });
}

/** Where lines arrive side by side at one device, at least `apart`: each at its place `x`, or right under the gap `stop`
 *  that it comes from when that is hardly beside it. */
export function arrivals(lines: { x: number; stop?: number }[], apart: number): number[] {
  const near = lines.flatMap(({ x, stop }) => [x, ...(stop === undefined ? [] : [stop])]);
  const beside = near.flatMap((x) => lines.map((_, index) => index * apart).flatMap((by) => [x - by, x + by]));
  return cheapest(beside, lines.length, apart, (index, x) => {
    const { x: own, stop } = lines[index];
    const isKink = stop !== undefined && x !== stop && Math.abs(x - stop) < SMALL;
    return (isKink ? 10 * SMALL : 0) + Math.abs(x - own);
  });
}

/** A line keeps this far from a card that it passes. */
export const BESIDE = 14;
/** What a pixel outside of the room of a runtime costs: its neighbour's lines may be there. */
const OUTSIDE = 3;
/** The place that a box takes across. */
type Across = { x: number; w: number };

/** A line that has to get past a row of boxes. */
interface Pass {
  /** Where it goes in the end. */
  goal: number;
  /** Where it comes from, when it has passed a row before. */
  from?: number;
  /** The boxes of the row after this one, when it has to get past them too. */
  next: Across[];
}

/** Where lines get past a row of boxes: straight down where nothing stands in the way, else through the nearest gap,
 *  each at a distance from the next one and in their order, which is that of their goals from left to right. `room` is
 *  what belongs to the runtime of the lines. */
export function gapsFor(boxes: Across[], lines: Pass[], room: { from: number; to: number }): number[] {
  if (lines.length === 0) {
    return [];
  }
  const more = lines.length * (NEAR + 1);
  const free: { from: number; to: number }[] = [];
  let edge = Math.min(room.from, ...boxes.map((box) => box.x - BESIDE - more));
  for (const box of [...boxes].sort((a, b) => a.x - b.x)) {
    free.push({ from: edge, to: box.x - BESIDE });
    edge = Math.max(edge, box.x + box.w + BESIDE);
  }
  free.push({ from: edge, to: Math.max(room.to, edge + more) });
  const isFree = (x: number) => free.some(({ from, to }) => x >= from && x <= to);
  const straight = lines.flatMap(({ goal, from }) => (from === undefined ? [goal] : [goal, from]));
  return cheapest(
    [...straight.filter(isFree), ...free.flatMap(({ from, to }) => steps(from, to))],
    lines.length,
    NEAR,
    (index, x) =>
      (x === lines[index].goal ? 0 : SEARCH.bend + Math.abs(x - lines[index].goal)) +
      (x === lines[index].from ? 0 : SMALL) +
      (lines[index].next.some((box) => x > box.x - BESIDE && x < box.x + box.w + BESIDE) ? SMALL : 0) +
      OUTSIDE * Math.max(0, room.from - x, x - room.to),
  );
}
