import * as assert from "assert";

import type { Branch, DevicesView, Runtime } from "../../devicesPanel/webview/types";
import { DevicesDrawn, goldenNames, goldenView, wordsOf } from "./devices-render";

// Specification 25 §5.7, "Lines": a line says that a runtime talks to what is at its other end, in the language that the
// word on it names, and nothing else. So each can be followed from one end to the other, shares no piece with another
// one, looks like all others and has its word. The places are read from the drawn page.

interface Point {
  x: number;
  y: number;
}

interface Box extends Point {
  w: number;
  h: number;
}

/** What rounding may move. */
const NEAR = 1.5;
/** Two lines that are nearer to each other than this look like one. */
const APART = 3;
/** A line goes at least this far to the side, or not at all: its two rounded corners take that much. */
const STEP = 20;
/** Half the height of the words on a line, and how far above a card they stand at most. */
const WORDS = { half: 8, above: 30 };

const bottomOf = (box: Box) => box.y + box.h;
const within = (value: number, from: number, to: number) => value >= from - NEAR && value <= to + NEAR;
const overlap = (a: Box, b: Box) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < bottomOf(b) && b.y < bottomOf(a);
const smaller = (box: Box, by: number): Box => ({ x: box.x + by, y: box.y + by, w: box.w - 2 * by, h: box.h - 2 * by });

/** The corners of a line, whose curves are drawn as `Q corner end`. */
function cornersOf(path: string): Point[] {
  return [...path.matchAll(/[MLQ ]?(-?[\d.]+) (-?[\d.]+)/g)].map(([, x, y]) => ({ x: Number(x), y: Number(y) }));
}

/** The straight pieces of a line, each as the box around it. */
function piecesOf(corners: Point[]): Box[] {
  return corners.slice(1).map((to, index) => {
    const from = corners[index];
    return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), w: Math.abs(to.x - from.x), h: Math.abs(to.y - from.y) };
  });
}

/** How far a line goes to the side, each time that it does. */
function stepsOf(corners: Point[]): number[] {
  const widths: number[] = [];
  let before = 0;
  for (const { w } of piecesOf(corners)) {
    if (w > 0) {
      widths.push((before > 0 ? (widths.pop() ?? 0) : 0) + w);
    }
    before = w;
  }
  return widths;
}

/** Whether a line goes over or behind a box. */
const crosses = (line: Point[], box: Box) =>
  piecesOf(line).some((piece) => overlap({ ...piece, w: piece.w + 0.1, h: piece.h + 0.1 }, box));

/** How far two lines run beside each other so near that they look like one. */
function together(one: Point[], other: Point[]): number {
  const both = (from: number, length: number, start: number, size: number) =>
    Math.min(from + length, start + size) - Math.max(from, start);
  let most = 0;
  for (const a of piecesOf(one)) {
    for (const b of piecesOf(other)) {
      if (a.w < NEAR && b.w < NEAR && Math.abs(a.x - b.x) < APART) {
        most = Math.max(most, both(a.y, a.h, b.y, b.h));
      }
      if (a.h < NEAR && b.h < NEAR && Math.abs(a.y - b.y) < APART) {
        most = Math.max(most, both(a.x, a.w, b.x, b.w));
      }
    }
  }
  return most;
}

/** Whether a point is on the edge of a box. */
const atEdge = (point: Point, box: Box) =>
  within(point.x, box.x, box.x + box.w) &&
  within(point.y, box.y, bottomOf(box)) &&
  !(point.x > box.x + NEAR && point.x < box.x + box.w - NEAR && point.y > box.y + NEAR && point.y < bottomOf(box) - NEAR);
const endOf = (line: Point[]) => line[line.length - 1];
/** Whether a line comes out of the lower edge of a runtime's card. */
const leaves = ([start]: Point[], box: Box) => atEdge(start, box) && within(start.y, bottomOf(box), bottomOf(box));
/** Whether a line arrives at the upper edge of a card or a frame. */
const arrives = (line: Point[], box: Box) => atEdge(endOf(line), box) && within(endOf(line).y, box.y, box.y);

const runtimesOf = (view: DevicesView): Runtime[] => view.computers.flatMap((computer) => computer.runtimes);

/** What Rust says about the lines to one device or one frame. */
interface Expected {
  branch: Branch;
  wires: { runtime: string; label: string; secure: boolean }[];
}

/** Everything that runtimes reach, each with a line of each runtime for each protocol. */
function expectedOf(view: DevicesView): Expected[] {
  const own = runtimesOf(view).flatMap((runtime) =>
    runtime.branches.map((branch) => ({ branch, wires: [{ runtime: runtime.id, label: branch.label, secure: branch.secure }] })),
  );
  return [...own, ...view.shared].filter(({ branch }) => branch.cards.some((card) => !card.hidden));
}

/** A plant with everything that makes lines meet: a runtime with more protocols than fit side by side, frames, one of
 *  them folded, devices of several runtimes over one and over two protocols, and runtimes that talk to a neighbour,
 *  over two protocols to one, and past another. */
function crowdedView(): DevicesView {
  const view = goldenView("runtimes_that_share_and_talk");
  const [first, second, third, last] = runtimesOf(view);
  const [pattern] = runtimesOf(view).flatMap(({ branches }) => branches);
  const isSecure = (label: string) => label === "OPC UA";
  const branchOf = (owner: string, label: string, count: number): Branch => {
    const id = `${owner}#${label}`;
    const cards = Array.from({ length: count }, (_, at) => ({
      ...pattern.cards[0],
      item: `${id}/${at}`,
      connection: `${id}/${at}`,
      name: `${label} ${at + 1}`,
      secure: isSecure(label),
    }));
    return { ...pattern, id, protocol: label, label, cards, connection: undefined, secure: isSecure(label), folded: count > 12 };
  };
  const kinds: [string, number][] = [
    ["Modbus TCP", 3], ["EtherCAT", 5], ["CAN", 1], ["Siemens S7", 2], ["ADS", 1], ["EtherNet/IP", 14], ["OPC UA", 1], ["MQTT", 1],
  ];
  first.branches = kinds.map(([label, count]) => branchOf(first.id, label, count));
  second.branches = kinds.slice(0, 2).map(([label, count]) => branchOf(second.id, label, count));
  third.branches = [];
  last.branches = [branchOf(last.id, "Siemens S7", 1)];
  const wire = (runtime: Runtime, label: string, secure = false) =>
    ({ runtime: runtime.id, connections: [`${runtime.id}/${label}`], protocol: label, label, secure });
  view.shared = [
    { branch: branchOf("the broker", "MQTT", 1), wires: [wire(first, "MQTT", true), wire(second, "MQTT"), wire(third, "MQTT")] },
    { branch: branchOf("the controller", "OPC UA", 1), wires: [wire(second, "OPC UA", true), wire(third, "ADS")] },
    { branch: branchOf("the drives", "Modbus TCP", 2), wires: [wire(first, "Modbus TCP"), wire(last, "Modbus TCP")] },
  ];
  const [peer] = view.peers;
  const talk = (from: Runtime, to: Runtime, label: string) =>
    ({ ...peer, id: `${from.id}>${to.id}>${label}`, from: from.id, to: to.id, protocol: label, label, secure: isSecure(label) });
  view.peers = [
    talk(first, second, "OPC UA"),
    talk(first, second, "truST mesh"),
    talk(first, third, "Modbus TCP"),
    talk(last, second, "OPC UA"),
  ];
  return view;
}

suite("Devices & Connections lines", function () {
  this.timeout(30_000);
  let page: DevicesDrawn;
  teardown(() => page?.close());

  const pixels = (text: string) => Number.parseFloat(text);
  /** The places of what `selector` finds, by the item that a click on it shows, or else by the name of its place. */
  const boxes = (selector: string): Map<string, Box> =>
    new Map(
      page
        .all(".react-flow__node")
        .filter((node) => node.querySelector(selector) !== null)
        .map((node) => {
          const [x, y] = [...node.style.transform.matchAll(/-?[\d.]+/g)].map(Number);
          const item = node.querySelector("[data-item]")?.dataset.item ?? node.dataset.id;
          return [item, { x, y, w: pixels(node.style.width), h: pixels(node.style.height) }];
        }),
    );
  const linesOf = (selector: string) => page.all(selector).map((line) => cornersOf(line.getAttribute("d")));
  const labels = () =>
    page.all(".line-label").map((label) => {
      const words = wordsOf(label);
      const at = { x: pixels(label.style.left), y: pixels(label.style.top) };
      const secure = label.querySelector("svg") !== null;
      const width = words.length * 7 + (secure ? 25 : 10);
      return { words, secure, box: { x: at.x - width / 2, y: at.y - WORDS.half, w: width, h: 2 * WORDS.half } };
    });

  const views: [string, () => DevicesView][] = [
    ...goldenNames("devices_view").map((name): [string, () => DevicesView] => [name, () => goldenView(name)]),
    ["a crowded plant", crowdedView],
  ];
  for (const [name, viewOf] of views) {
    test(`every line of ${name} can be followed and says what it carries`, async () => {
      // Owner, 23 December 2026: "What does it mean when for example mqqt goes together on the dame line as modbus?"
      // Catches two protocols on one line, a line that ends on another one, a device that no line reaches, a line without
      // its word, words over a card or on the line of something else, and a line that runs through a card.
      const view = viewOf();
      page = await DevicesDrawn.open(view);
      const [runtimes, devices] = [boxes(".card.plc"), boxes(".card.device")];
      const frames = [...boxes(".group").values()];
      const cards = [...runtimes.values(), ...devices.values()];
      const [drawn, words] = [linesOf(".wires path.wire"), labels()];

      cards.forEach((card, index) =>
        cards.slice(index + 1).forEach((other) => assert.ok(!overlap(card, other), "two cards lie on each other")),
      );
      drawn.forEach((line, index) => {
        assert.ok(piecesOf(line).every((piece) => piece.w < NEAR || piece.h < NEAR), "a line goes down or across");
        const behind = [...cards, ...frames].filter((card) => crosses(line, smaller(card, 3)));
        assert.deepStrictEqual(behind, [], `no line runs through a card: ${JSON.stringify(line)}`);
        for (const other of drawn.slice(index + 1)) {
          assert.ok(together(line, other) < APART, `two lines run together: ${JSON.stringify([line, other])}`);
        }
      });
      words.forEach((label, index) => {
        assert.ok(!cards.some((card) => overlap(card, label.box)), `${label.words} lies on no card`);
        assert.ok(!words.slice(index + 1).some((other) => overlap(label.box, other.box)), `${label.words} covers no other word`);
      });

      const followed = new Set<Point[]>();
      for (const { branch, wires } of expectedOf(view)) {
        const card = branch.cards.map(({ item }) => devices.get(item)).find((box) => box !== undefined);
        const end = card === undefined ? devices.get(`${branch.id}#folded`) : (frames.find((frame) => overlap(frame, card)) ?? card);
        const what = `${branch.cards.length} of ${branch.label}`;
        assert.ok(end, `${what} have a card or a frame`);
        const arriving = drawn.filter((line) => arrives(line, end));
        assert.strictEqual(arriving.length, wires.length, `the lines to ${what}`);
        const above: Box = { x: end.x, y: end.y - WORDS.above, w: end.w, h: WORDS.above };
        for (const label of new Set(wires.map((wire) => wire.label))) {
          const same = wires.filter((wire) => wire.label === label);
          const said = words.filter((word) => word.words === label && overlap(word.box, above));
          assert.strictEqual(said.length, 1, `${label} stands once above ${what}`);
          assert.strictEqual(said[0].secure, same.every(({ secure }) => secure), `the lock of ${label} above ${what}`);
          const under = drawn.filter((line) => crosses(line, said[0].box));
          assert.ok(under.every((line) => arriving.includes(line)), `${label} stands on no line to something else`);
          assert.strictEqual(under.length, same.length, `${label} stands on each line that it names`);
          for (const { runtime } of same) {
            const from = under.filter((line) => leaves(line, runtimes.get(runtime)!));
            assert.strictEqual(from.length, 1, `one line of ${label} from ${runtime} to ${what}`);
            followed.add(from[0]);
          }
        }
      }
      for (const { from, to, label, secure } of view.peers) {
        const [one, other] = [runtimes.get(from)!, runtimes.get(to)!];
        const between = drawn.filter((line) => atEdge(line[0], one) && atEdge(endOf(line), other));
        const said = words.filter((word) => word.words === label && word.secure === secure);
        const own = between.filter((line) => said.some(({ box }) => crosses(line, box)));
        assert.strictEqual(own.length, 1, `one line of ${label} from one runtime to the other`);
        followed.add(own[0]);
      }
      assert.strictEqual(followed.size, drawn.length, "every line leads from a runtime to what it reaches");
    });
  }

  /** Two runtimes of one computer, each with a device of its own, and what both use between them. */
  function sharedBetweenTwo(uses: number): DevicesView {
    const view = crowdedView();
    const [first, second] = runtimesOf(view);
    const [computer] = view.computers;
    [first.branches, second.branches] = [[first.branches[2]], [second.branches[0]]];
    second.branches[0].cards = second.branches[0].cards.slice(0, 1);
    view.computers = [{ ...computer, runtimes: [first, second] }];
    view.peers = [];
    view.shared = view.shared.slice(0, uses).map(({ branch, wires }) => ({
      branch,
      wires: [first, second].map((runtime) => ({ ...wires[0], runtime: runtime.id, connections: [`${runtime.id}/${branch.label}`] })),
    }));
    return view;
  }

  for (const [name, viewOf] of [
    ...views,
    ["two runtimes with a broker between them", () => sharedBetweenTwo(1)],
    ["two runtimes with two devices between them", () => sharedBetweenTwo(2)],
  ] as typeof views) {
    test(`no line of ${name} goes a small step to the side`, async () => {
      // Catches a line with a kink: its two rounded corners need more room than the step, so it looks like a mistake.
      page = await DevicesDrawn.open(viewOf());
      const bent = linesOf(".wires path.wire").filter((line) => stepsOf(line).some((step) => step < STEP));
      assert.deepStrictEqual(bent, [], `lines with a kink: ${JSON.stringify(bent)}`);
    });
  }

  test("all lines look alike, and only the way to the chosen device stands out", async () => {
    // Owner, 23 December 2026: "Look at the lines so that the colors and line type is consistent." Catches a line that is
    // drawn after the state of its device, or after the protocol.
    for (const name of goldenNames("devices_view")) {
      page = await DevicesDrawn.open(goldenView(name));
      for (const line of page.all(".wires path.wire")) {
        assert.deepStrictEqual([...line.getAttributeNames()].sort(), ["class", "d"], name);
        assert.strictEqual(line.getAttribute("class"), "wire", name);
      }
      assert.strictEqual(page.one(".wire-way"), null, "nothing is chosen yet");
      page.close();
    }
    const view = goldenView("faults_and_warnings");
    page = await DevicesDrawn.open(view);
    const owner = runtimesOf(view).find(({ branches }) => branches.length > 0)!;
    const [card] = owner.branches[0].cards;
    page.click(page.all(".card.device .cover").find((cover) => cover.dataset.item === card.item));
    await page.until("the way to the chosen device", () => page.one(".wire-way"));
    const ways = linesOf(".wire-way");
    assert.strictEqual(ways.length, 1, "no other line stands out");
    assert.ok(leaves(ways[0], boxes(".card.plc").get(owner.id)!), "it begins at the runtime");
    assert.ok(arrives(ways[0], boxes(".card.device").get(card.item)!), "and ends at the device");
  });

  test("a device of several runtimes shows the line of each, and a chosen line only itself", async () => {
    // Catches a shared device of which nobody sees who uses it, and a line that does not say whose it is.
    const view = goldenView("runtimes_that_share_and_talk");
    page = await DevicesDrawn.open(view);
    const { branch, wires } = view.shared.find((shared) => shared.wires.length > 1)!;
    page.click(page.all(".card.device .cover").find((cover) => cover.dataset.item === branch.cards[0].item));
    await page.until("a line of each runtime", () => page.all(".wire-way").length === wires.length);
    const runtime = boxes(".card.plc").get(wires[0].runtime)!;
    const path = page.all(".wire-way").map((way) => way.getAttribute("d")).find((way) => leaves(cornersOf(way), runtime))!;
    page.click(page.all(".wire-hit").find((line) => line.getAttribute("d") === path));
    await page.until("the line of one runtime", () => page.all(".wire-way").length === 1);
    assert.strictEqual(page.one(".wire-way").getAttribute("d"), path);
  });
});
