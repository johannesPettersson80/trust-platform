import * as assert from "assert";

import { adaptPage, type AdaptedPage } from "../../hmiBuilder/drawing/adaptive";
import { placedContent } from "../../hmiBuilder/drawing/adaptivePhone";
import type { HmiObjectModel, HmiPageModel } from "../../hmiBuilder/drawing/model";
import { pressedObject, touchArea } from "../../hmiBuilder/drawing/touch";

// Specification 39, §4 item 5: a page on a page area smaller than its design size is shown at
// scale 1 and laid out again at the area's width: blocks that do not fit move, a block too wide
// scales or, arranged, rearranges its objects; nothing overlaps and controls stay 44 × 44 px.

const DESIGN: [number, number] = [1688, 1024];

function object(
  id: string,
  type: string,
  at: [number, number],
  size: [number, number],
  extra: Partial<HmiObjectModel> = {},
): HmiObjectModel {
  return { id, type, at, size, rotation: 0, bind: {}, ...extra };
}

/** Four buttons in a row inside a titled panel, 16 px apart. */
function buttons(x: number, y: number): HmiObjectModel[] {
  return [0, 1, 2, 3].map((index) =>
    object(`b${index}`, "button", [x + 16 + index * 216, y + 44], [200, 56], { text: `Step ${index}` }),
  );
}

const PAGE: HmiPageModel = {
  title: "Overview",
  object: [
    // The process graphic: a pump, a tank and a value, the pipe between them with a bend.
    object("p1", "pump", [40, 40], [128, 108]),
    object("t1", "tank", [220, 40], [128, 172]),
    object("v1", "value", [40, 260], [160, 48]),
    // A titled panel of four buttons, arranged in a row.
    object("steps", "panel", [760, 40], [880, 116], { label: "Steps", arrange: "row" }),
    ...buttons(760, 40),
    // A group with a trend, not arranged.
    object("trends", "group", [40, 360], [1580, 400], { label: "Trends" }),
    object("tr", "trend", [56, 400], [1548, 344]),
  ],
  pipe: [{ from: "p1.outlet", to: "t1.inlet", waypoints: [[200, 94]] }],
};

const find = (page: HmiPageModel, id: string): HmiObjectModel => {
  const found = page.object.find((item) => item.id === id);
  assert.ok(found, id);
  return found;
};

const right = (item: HmiObjectModel): number => item.at[0] + item.size[0];
const bottom = (item: HmiObjectModel): number => item.at[1] + item.size[1];

function overlaps(a: HmiObjectModel, b: HmiObjectModel): boolean {
  return a.at[0] < right(b) && b.at[0] < right(a) && a.at[1] < bottom(b) && b.at[1] < bottom(a);
}

/** The blocks of an adapted page, which must not overlap and must lie within its width: the panel,
 * the group, the value on its own and the process graphic of the pump and the tank. */
function assertLaidOut(page: HmiPageModel, width: number): void {
  const blocks = ["steps", "trends", "v1"].map((id) => find(page, id));
  const process = ["p1", "t1"].map((id) => find(page, id));
  const box = object(
    "process",
    "group",
    [Math.min(...process.map((item) => item.at[0])), Math.min(...process.map((item) => item.at[1]))],
    [0, 0],
  );
  box.size = [Math.max(...process.map(right)) - box.at[0], Math.max(...process.map(bottom)) - box.at[1]];
  const all = [box, ...blocks];
  for (const [index, a] of all.entries()) {
    assert.ok(a.at[0] >= 0 && right(a) <= width, `${a.id} lies within ${width}: ${JSON.stringify(a)}`);
    for (const b of all.slice(index + 1)) assert.ok(!overlaps(a, b), `${a.id} and ${b.id} overlap`);
  }
  for (const id of ["b0", "b1", "b2", "b3"]) {
    const button = find(page, id);
    assert.ok(button.size[0] >= 44 && button.size[1] >= 44, `${id} keeps its touch size`);
    const panel = find(page, "steps");
    assert.ok(
      button.at[0] >= panel.at[0] &&
        right(button) <= right(panel) &&
        button.at[1] >= panel.at[1] &&
        bottom(button) <= bottom(panel),
      `${id} stays in its panel`,
    );
  }
}

suite("HMI drawing: adaptive display", () => {
  test("a page area at least the design size shows the page as designed, scaled to fit", () => {
    const adapted = adaptPage(PAGE, DESIGN, [1688, 1024]);
    assert.deepStrictEqual(adapted, { page: PAGE, size: DESIGN, fit: true });
    assert.strictEqual(adaptPage(PAGE, DESIGN, [1864, 1024]).fit, true);
  });

  test("a shorter page area shows the page at scale 1 as designed, to scroll", () => {
    const adapted = adaptPage(PAGE, DESIGN, [1864, 744]);
    assert.strictEqual(adapted.fit, false);
    assert.deepStrictEqual(adapted.size, DESIGN);
    assert.deepStrictEqual(adapted.page, PAGE);
  });

  test("at 1280 px a block that does not fit moves left, and one too wide scales with its objects and pipes", () => {
    const adapted = adaptPage(PAGE, DESIGN, [1280, 744]);
    assert.strictEqual(adapted.fit, false);
    assert.strictEqual(adapted.size[0], 1280);
    const page = adapted.page;
    assert.deepStrictEqual(find(page, "p1").at, [40, 40], "the process graphic fits and stays");
    assert.deepStrictEqual(page.pipe[0].waypoints, [[200, 94]]);
    // The panel moves left until it fits: 1280 less the 40 px margin less its 880 px.
    assert.deepStrictEqual(find(page, "steps").at, [360, 40]);
    assert.deepStrictEqual(find(page, "b0").at, [376, 84], "its buttons move with it");
    // The trend group, 1580 px wide, scales to the 1200 px between the margins.
    const trends = find(page, "trends");
    assert.deepStrictEqual(trends.at, [40, 360]);
    assert.deepStrictEqual(trends.size, [1200, 304]);
    assert.deepStrictEqual(find(page, "tr").at, [52, 390]);
    assert.deepStrictEqual(find(page, "tr").size, [1176, 261]);
    assertLaidOut(page, 1280);
  });

  test("a block that would overlap once moved left starts again at the left margin, below what it overlaps", () => {
    // At 1100 px the panel would fit from 180, over the process graphic, which ends at 348 and
    // 212; the value designed below the pump then makes way for it.
    const page = adaptPage(PAGE, DESIGN, [1100, 744]).page;
    assert.deepStrictEqual(find(page, "steps").at, [40, 228]);
    assert.deepStrictEqual(find(page, "b0").at, [56, 272]);
    assert.deepStrictEqual(find(page, "v1").at, [40, 360]);
    assertLaidOut(page, 1100);
  });

  test("on a tablet in portrait the arranged panel wraps its buttons, and the blocks stack without overlapping", () => {
    const adapted = adaptPage(PAGE, DESIGN, [820, 1124]);
    assert.strictEqual(adapted.size[0], 820);
    const page = adapted.page;
    const steps = find(page, "steps");
    assert.strictEqual(steps.size[0], 740, "the panel takes the width between the margins");
    // Three 200 px buttons fit in the 708 px inside its padding; the fourth starts a new row.
    assert.deepStrictEqual(
      ["b0", "b1", "b2", "b3"].map((id) => find(page, id).size),
      [
        [200, 56],
        [200, 56],
        [200, 56],
        [200, 56],
      ],
      "the buttons keep their size",
    );
    const [b0, b1, b2, b3] = ["b0", "b1", "b2", "b3"].map((id) => find(page, id));
    assert.strictEqual(b1.at[1], b0.at[1]);
    assert.strictEqual(b2.at[1], b0.at[1]);
    assert.strictEqual(b1.at[0] - right(b0), 16, "16 px apart");
    assert.strictEqual(b3.at[0], b0.at[0], "the fourth starts the next row");
    assert.strictEqual(b3.at[1], bottom(b0) + 16);
    assert.strictEqual(bottom(steps), bottom(b3) + 16, "the panel grows to hold them");
    assertLaidOut(page, 820);
    assert.ok(
      adapted.size[1] >= Math.max(...page.object.map(bottom)),
      "the page is tall enough to scroll to everything",
    );
  });

  test("a page without panels or groups: its displays and controls flow on their own, its equipment scales as the graphic", () => {
    const loose: HmiPageModel = {
      title: "Loose",
      object: [
        object("p1", "pump", [40, 40], [128, 108]),
        object("t1", "tank", [600, 40], [128, 172]),
        object("start", "button", [800, 40], [200, 48], { text: "Start" }),
        object("sp", "setpoint", [1040, 40], [240, 96]),
        object("trend", "trend", [40, 300], [1240, 300]),
      ],
      pipe: [{ from: "p1.outlet", to: "t1.inlet" }],
    };
    const page = adaptPage(loose, [1320, 640], [820, 640]).page;
    // The graphic, 688 px wide, fits the 740 px between the margins and stays.
    assert.deepStrictEqual(
      [find(page, "p1").at, find(page, "t1").at],
      [
        [40, 40],
        [600, 40],
      ],
    );
    const [start, sp, trend] = ["start", "sp", "trend"].map((id) => find(page, id));
    assert.deepStrictEqual(
      [start.size, sp.size],
      [
        [200, 48],
        [240, 96],
      ],
      "the controls keep their size",
    );
    assert.ok(
      start.at[1] >= 212 + 16 && sp.at[1] >= 212 + 16,
      `below the graphic: ${JSON.stringify([start.at, sp.at])}`,
    );
    assert.strictEqual(trend.size[0], 740, "the trend scales to the width between the margins");
    for (const control of [start, sp])
      assert.ok(
        control.at[0] >= 40 && control.at[0] + control.size[0] <= 780,
        `within the width: ${JSON.stringify(control)}`,
      );
    assert.ok(
      !(
        start.at[0] < sp.at[0] + sp.size[0] &&
        sp.at[0] < start.at[0] + start.size[0] &&
        start.at[1] < sp.at[1] + sp.size[1] &&
        sp.at[1] < start.at[1] + start.size[1]
      ),
      "they do not overlap",
    );
  });

  test("narrower, a design's columns follow one another: the graphic with its values, then the controls beside it, then what lies below", () => {
    const columns: HmiPageModel = {
      title: "Columns",
      object: [
        object("p1", "pump", [40, 40], [128, 108]),
        object("t1", "tank", [220, 40], [128, 172]),
        object("level", "value", [40, 260], [200, 56]),
        object("panel", "panel", [820, 40], [400, 116], { label: "Pump" }),
        object("go", "button", [836, 84], [160, 48], { text: "Start" }),
        object("group", "group", [820, 180], [400, 196], { label: "Values" }),
        object("g1", "value", [836, 224], [184, 56]),
        object("trend", "trend", [40, 420], [1180, 300]),
      ],
      pipe: [],
    };
    const page = adaptPage(columns, [1260, 760], [588, 1124]).page;
    const [level, panel, group, trend] = ["level", "panel", "group", "trend"].map((id) => find(page, id));
    assert.deepStrictEqual(level.at, [40, 260], "the value stays under its equipment, as designed");
    assert.ok(panel.at[1] >= bottom(level) + 16, `the panel after the graphic's column: ${JSON.stringify(panel.at)}`);
    assert.ok(group.at[1] >= bottom(panel) + 16, "the group under the panel, as designed");
    assert.ok(trend.at[1] >= bottom(group) + 16, "the trend last, as it was below both columns");
  });

  test("a grid keeps its cells and takes as many columns as fit; a column stacks its objects", () => {
    const values = [0, 1, 2, 3, 4, 5].map((index) =>
      object(`g${index}`, "value", [56 + (index % 3) * 176, 100 + Math.floor(index / 3) * 64], [160, 48]),
    );
    const grid: HmiPageModel = {
      title: "Grid",
      object: [object("grid", "group", [40, 40], [560, 200], { label: "Values", arrange: "grid" }), ...values],
      pipe: [],
    };
    const narrow = adaptPage(grid, [640, 400], [480, 400]).page;
    const [g0, g1, g2] = ["g0", "g1", "g2"].map((id) => find(narrow, id));
    assert.strictEqual(g1.at[1], g0.at[1], "two columns fit in the 368 px inside");
    assert.strictEqual(g2.at[0], g0.at[0], "the third starts the next row");
    const column: HmiPageModel = {
      ...grid,
      object: [object("grid", "group", [40, 40], [560, 200], { label: "Values", arrange: "column" }), ...values],
    };
    const stacked = adaptPage(column, [640, 400], [480, 400]).page;
    const ys = ["g0", "g1", "g2", "g3", "g4", "g5"].map((id) => find(stacked, id).at[1]);
    assert.deepStrictEqual(
      ys,
      [...ys].sort((a, b) => a - b),
      "one under the other, in reading order",
    );
    assert.ok(
      new Set(["g0", "g1", "g2", "g3", "g4", "g5"].map((id) => find(stacked, id).at[0])).size === 1,
      "aligned at the left",
    );
  });

  test("a block holding controls scales no further than keeps them 44 px, and the page then scrolls sideways", () => {
    const panel: HmiPageModel = {
      title: "Panel",
      object: [
        object("box", "panel", [20, 20], [1200, 100]),
        object("go", "button", [36, 36], [1100, 48], { text: "Go" }),
      ],
      pipe: [],
    };
    const adapted = adaptPage(panel, [1240, 400], [400, 400]);
    assert.strictEqual(adapted.fit, false);
    // 360 px would need a scale of 0.3; the 48 px button allows 44 / 48 at the least.
    assert.deepStrictEqual(find(adapted.page, "go").size, [1008, 44], "the button stays 44 px high");
    assert.deepStrictEqual(find(adapted.page, "box").size, [1100, 92]);
    assert.strictEqual(adapted.size[0], 1140, "the page is wider than the area, to scroll sideways");
  });
});

// Specification 39, §4 item 5, "Phone display": on a phone display a page area narrower than the
// design width lays the page out again so that nothing scrolls sideways. Every expected value below
// is worked out by hand from the specification: the margin is 16 px, so the inner width of a 390 px
// area is 358 px; a text is measured with the font's widths (§14.2), whose sums are in the comments.

/** The page laid out for a phone display of `area`, in the design the tests use. */
function phone(
  page: HmiPageModel,
  area: [number, number] = [390, 844],
  placed?: Record<string, HmiPageModel | null>,
): AdaptedPage {
  return adaptPage(page, DESIGN, area, { phone: true, placed });
}

const at = (page: HmiPageModel, id: string): [number, number] => find(page, id).at;
const sized = (page: HmiPageModel, id: string): [number, number] => find(page, id).size;

suite("HMI drawing: adaptive display on a phone display", () => {
  test("blocks start at the top margin and move down below what they would overlap; one that fits keeps its x", () => {
    // Three values of 160 × 48 px designed at (40, 40), (40, 300) and (220, 600), far apart.
    const page: HmiPageModel = {
      title: "Compact",
      object: [
        object("a", "value", [40, 40], [160, 48]),
        object("b", "value", [40, 300], [160, 48]),
        object("c", "value", [220, 600], [100, 48]),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // a starts at the top margin, 16, and keeps x = 40 (40 + 160 ≤ 374 = 390 - 16). b would start at
    // (40, 16) over a, so it goes to the left margin and, still over a, below it: 16 + 48 + 16 = 80.
    // c at x = 220 does not overlap a (which ends at 200) and starts at the top: no gap is left.
    assert.deepStrictEqual(at(adapted.page, "a"), [40, 16]);
    assert.deepStrictEqual(at(adapted.page, "b"), [16, 80]);
    assert.deepStrictEqual(at(adapted.page, "c"), [220, 16]);
    assert.deepStrictEqual(sized(adapted.page, "b"), [160, 48], "a display that fits keeps its size");
    assert.deepStrictEqual(adapted.size, [390, 844], "as wide as the area, as high as the area at least");
    assert.strictEqual(adapted.fit, false);
  });

  test("a block at the right edge moves left to the margin, and the page ends 16 px below its last block", () => {
    const page: HmiPageModel = {
      title: "Edge",
      object: [object("v", "value", [900, 40], [160, 48]), object("tall", "trend", [40, 300], [600, 900])],
      pipe: [],
    };
    const adapted = phone(page);
    // 900 + 160 > 374, so the value is placed at 374 - 160 = 214. The trend, 358 wide at the left
    // margin, overlaps it and goes below: 16 + 48 + 16 = 80; it ends at 80 + 900 = 980, the page at 996.
    assert.deepStrictEqual(at(adapted.page, "v"), [214, 16]);
    assert.deepStrictEqual(at(adapted.page, "tall"), [16, 80]);
    assert.deepStrictEqual(adapted.size, [390, 996]);
  });

  test("a table, a trend, an event log and an alarm list take the width between the margins and keep their height", () => {
    const page: HmiPageModel = {
      title: "Lists",
      object: [
        object("table", "table", [40, 40], [600, 200]),
        object("trend", "trend", [40, 300], [700, 300]),
        object("log", "event-log", [800, 700], [500, 120]),
        object("alarms", "alarm-list", [40, 900], [800, 400]),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // Each is 390 - 32 = 358 wide at x = 16, whatever its design width, with its design height, one
    // under the other 16 px apart: 16, 16 + 200 + 16 = 232, 232 + 300 + 16 = 548, 548 + 120 + 16 = 684.
    for (const [id, y, height] of [
      ["table", 16, 200],
      ["trend", 232, 300],
      ["log", 548, 120],
      ["alarms", 684, 400],
    ] as const) {
      assert.deepStrictEqual(at(adapted.page, id), [16, y], id);
      assert.deepStrictEqual(sized(adapted.page, id), [358, height], id);
    }
    assert.deepStrictEqual(adapted.size, [390, 1100], "684 + 400 + 16");
  });

  test("a text takes the width, keeps its text size and grows by the lines its words need; a bound text keeps one line", () => {
    const words = "Pump room temperature is outside of the permitted range";
    const page: HmiPageModel = {
      title: "Texts",
      object: [
        object("note", "text", [40, 40], [600, 30], { text: words }),
        object("head", "text", [40, 200], [600, 40], {
          variant: "heading",
          text: "Heater circuit B is out of service until the pump is repaired",
        }),
        object("live", "text", [40, 400], [600, 30], {
          text: words,
          bind: { text: { path: "Main.name", direction: "read" } },
        }),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // The body text (18 px, weight 500) is 358 px wide: "Pump room temperature is outside of the" is
    // 352.2 px, adding " permitted" makes 440.2, so two lines of 24 px: 48 px, more than the 30 designed.
    // The heading (26 px, weight 650) breaks into three lines, "Heater circuit B is out of" (303.0 px),
    // "service until the pump is" (308.5 px) and "repaired", each 34 px: 102 px. The bound text keeps 30.
    assert.deepStrictEqual(sized(adapted.page, "note"), [358, 48]);
    assert.deepStrictEqual(sized(adapted.page, "head"), [358, 102]);
    assert.deepStrictEqual(sized(adapted.page, "live"), [358, 30]);
    assert.deepStrictEqual(
      ["note", "head", "live"].map((id) => at(adapted.page, id)),
      [
        [16, 16],
        [16, 80],
        [16, 198],
      ],
      "16 below one another: 16 + 48 + 16 and 80 + 102 + 16",
    );
  });

  test("a panel without arrange is laid out as a row: its objects keep their sizes and flow inside its padding", () => {
    const panel: HmiPageModel = {
      title: "Flow",
      object: [
        object("unit", "panel", [40, 40], [700, 300], { label: "Pump" }),
        object("start", "button", [60, 100], [150, 48], { text: "Start" }),
        object("stop", "button", [240, 100], [150, 48], { text: "Stop" }),
        object("reset", "button", [420, 100], [150, 48], { text: "Reset" }),
      ],
      pipe: [],
    };
    const adapted = phone(panel);
    // The panel is 358 wide at x = 16; inside its 16 px padding the room is 326. Start is at (0, 0),
    // Stop at (166, 0), since 166 + 150 = 316 ≤ 326, and Reset starts the next row, 48 + 16 = 64 down:
    // 112 px of rows under the 44 px title, with the padding 16 under them: 172 px.
    assert.deepStrictEqual(
      [at(adapted.page, "unit"), sized(adapted.page, "unit")],
      [
        [16, 16],
        [358, 172],
      ],
    );
    assert.deepStrictEqual(at(adapted.page, "start"), [32, 60], "16 + 16 across, 16 + 44 down");
    assert.deepStrictEqual(at(adapted.page, "stop"), [198, 60]);
    assert.deepStrictEqual(at(adapted.page, "reset"), [32, 124]);
    assert.deepStrictEqual(sized(adapted.page, "reset"), [150, 48]);
    // The same page with `arrange: "row"` written out puts every object in the same place; the adapted objects
    // keep their own keys, so the comparison is of places and sizes, not of whole objects.
    const row = phone({ ...panel, object: panel.object.map((o) => (o.id === "unit" ? { ...o, arrange: "row" } : o)) });
    const boxes = (page: HmiPageModel): unknown[] => page.object.map((o) => [o.id, o.at, o.size]);
    assert.deepStrictEqual(boxes(row.page), boxes(adapted.page), "as arrange: row lays it out");
    assert.deepStrictEqual(row.size, adapted.size);
  });

  test("an object wider than a container's room: a control gets narrower, a text takes the room, anything else scales", () => {
    const page: HmiPageModel = {
      title: "Wide",
      object: [
        object("box", "panel", [0, 0], [700, 400]),
        object("go", "button", [20, 20], [500, 48], { text: "Go" }),
        object("note", "text", [20, 80], [500, 30], { text: "Note" }),
        object("dial", "gauge", [20, 120], [400, 200]),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // The panel is 358 wide, the room inside its padding 326. The button, the text and the gauge are
    // wider: the button and the text are 326 wide at their heights, 48 and 30; the gauge scales by
    // 326 / 400 to 326 × 163. Rows: 0, 48 + 16 = 64, 64 + 30 + 16 = 110; the panel is 16 + (110 + 163) + 16
    // = 305 high, the padding at the top being 16 as the panel has no title.
    assert.deepStrictEqual(sized(adapted.page, "box"), [358, 305]);
    assert.deepStrictEqual(
      [at(adapted.page, "go"), sized(adapted.page, "go")],
      [
        [32, 32],
        [326, 48],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "note"), sized(adapted.page, "note")],
      [
        [32, 96],
        [326, 30],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "dial"), sized(adapted.page, "dial")],
      [
        [32, 142],
        [326, 163],
      ],
    );
  });

  test("a panel inside a panel keeps its width when it fits the room, and is laid out at the room's width when it does not", () => {
    const page: HmiPageModel = {
      title: "Nested",
      object: [
        object("outer", "panel", [0, 0], [700, 500]),
        object("a", "panel", [20, 20], [200, 100]),
        object("goA", "button", [30, 40], [120, 44], { text: "Go" }),
        object("b", "panel", [20, 140], [600, 100]),
        object("goB", "button", [30, 160], [120, 44], { text: "Go" }),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // The outer panel's room is 326. A (200 wide) keeps its width and is 16 + 44 + 16 = 76 high; B
    // (600 wide) is laid out at 326 and is 76 high. A starts the row; B does not fit beside it
    // (216 + 326 > 326) and starts the next, 76 + 16 = 92 down: the outer panel is 16 + 168 + 16 = 200.
    assert.deepStrictEqual(sized(adapted.page, "outer"), [358, 200]);
    assert.deepStrictEqual(
      [at(adapted.page, "a"), sized(adapted.page, "a")],
      [
        [32, 32],
        [200, 76],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "goA"), sized(adapted.page, "goA")],
      [
        [48, 48],
        [120, 44],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "b"), sized(adapted.page, "b")],
      [
        [32, 124],
        [326, 76],
      ],
    );
    assert.deepStrictEqual(at(adapted.page, "goB"), [48, 140]);
  });

  test("the process graphic keeps its scale when it fits and moves with its pipes' bends", () => {
    const page: HmiPageModel = {
      title: "Graphic",
      object: [
        object("p1", "pump", [40, 40], [128, 108]),
        object("t1", "tank", [220, 40], [128, 172]),
        object("v1", "value", [40, 260], [160, 48]),
      ],
      pipe: [{ from: "p1.outlet", to: "t1.inlet", waypoints: [[200, 94]] }],
    };
    const adapted = phone(page);
    // The pump, the tank and the bend of their pipe lie between x = 40 and 348, y = 40 and 212: 308
    // wide, which fits 358. It starts at the top margin, so everything moves 24 up: the pump to
    // (40, 16), the tank (220, 16), the bend (200, 94) to (200, 70). The value, designed below it,
    // would overlap it at x = 40, goes to the left margin and below it: 16 + 172 + 16 = 204.
    assert.deepStrictEqual(
      [at(adapted.page, "p1"), sized(adapted.page, "p1")],
      [
        [40, 16],
        [128, 108],
      ],
    );
    assert.deepStrictEqual(at(adapted.page, "t1"), [220, 16]);
    assert.deepStrictEqual(adapted.page.pipe[0].waypoints, [[200, 70]]);
    assert.deepStrictEqual(at(adapted.page, "v1"), [16, 204]);
  });

  test("a whole page at 360 × 800: every block between the margins, one under the other, nothing wider than the area", () => {
    const adapted = phone(PAGE, [360, 800]);
    const page = adapted.page;
    // The inner width is 328. The graphic (308 wide) goes to x = 344 - 308 = 36: the pump (36, 16), the
    // tank (216, 16), the bend (196, 70). The panel of four 200 px buttons is 328 wide, its room 296: one
    // button a row, 56 + 16 = 72 apart; it is 44 + 272 + 16 = 332 high and starts below the graphic, at
    // 16 + 172 + 16 = 204. The value follows the panel, 204 + 332 + 16 = 552, and the group of the trend
    // (room 296, height 344, 44 + 344 + 16 = 404) the value, 552 + 48 + 16 = 616.
    assert.deepStrictEqual(
      [at(page, "p1"), at(page, "t1")],
      [
        [36, 16],
        [216, 16],
      ],
    );
    assert.deepStrictEqual(page.pipe[0].waypoints, [[196, 70]]);
    assert.deepStrictEqual(
      [at(page, "steps"), sized(page, "steps")],
      [
        [16, 204],
        [328, 332],
      ],
    );
    assert.deepStrictEqual(
      ["b0", "b1", "b2", "b3"].map((id) => at(page, id)),
      [
        [32, 248],
        [32, 320],
        [32, 392],
        [32, 464],
      ],
    );
    assert.deepStrictEqual(at(page, "v1"), [16, 552]);
    assert.deepStrictEqual(
      [at(page, "trends"), sized(page, "trends")],
      [
        [16, 616],
        [328, 404],
      ],
    );
    assert.deepStrictEqual(
      [at(page, "tr"), sized(page, "tr")],
      [
        [32, 660],
        [296, 344],
      ],
    );
    assert.deepStrictEqual(adapted.size, [360, 1036], "616 + 404 + 16: as wide as the area, it scrolls down only");
    for (const object of page.object)
      assert.ok(object.at[0] >= 0 && right(object) <= 360, `${object.id} lies within the width`);
  });

  test("nothing is wider than the area on any phone display", () => {
    for (const area of [
      [360, 800],
      [390, 788],
      [844, 334],
    ] as Array<[number, number]>) {
      const adapted = phone(PAGE, area);
      assert.strictEqual(adapted.size[0], area[0], `${area}: the page is as wide as the area`);
      for (const object of adapted.page.object)
        assert.ok(object.at[0] >= 0 && right(object) <= area[0], `${area}: ${object.id} lies within it`);
    }
  });
  test("a process graphic wider than the width scales uniformly to it and its pipes' bends scale with it", () => {
    const page: HmiPageModel = {
      title: "Long",
      object: [object("t1", "tank", [40, 40], [128, 172]), object("p1", "pump", [1000, 40], [128, 108])],
      pipe: [{ from: "p1.outlet", to: "t1.inlet", waypoints: [[600, 300]] }],
    };
    const adapted = phone(page);
    // The box is x 40 to 1128, y 40 to 300: 1088 × 260; k = 358 / 1088 = 0.329. Relative to its corner the
    // tank is (0, 0) and 128 × 172 becomes 42 × 57 (42.1, 56.6); the pump is at 960 k = 315.9, so 316, and
    // 128 × 108 becomes 42 × 36; the bend (560, 260) becomes (184.3, 85.6) = (184, 86). The box is
    // 358 wide, so it goes to x = 16, the top margin 16: add 16 to each.
    assert.deepStrictEqual(
      [at(adapted.page, "t1"), sized(adapted.page, "t1")],
      [
        [16, 16],
        [42, 57],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "p1"), sized(adapted.page, "p1")],
      [
        [332, 16],
        [42, 36],
      ],
    );
    assert.deepStrictEqual(adapted.page.pipe[0].waypoints, [[200, 102]]);
    assert.strictEqual(adapted.size[0], 390);
  });

  test("a panel that holds an object a pipe ends at is part of the process graphic: scaled with it, its objects not moved against each other", () => {
    const page: HmiPageModel = {
      title: "Joined",
      object: [
        object("p1", "pump", [40, 40], [128, 108]),
        object("unit", "panel", [500, 40], [400, 260], { label: "Tank" }),
        object("t1", "tank", [520, 100], [128, 172]),
        object("go", "button", [700, 100], [100, 48], { text: "Go" }),
      ],
      pipe: [{ from: "p1.outlet", to: "t1.inlet", waypoints: [[300, 94]] }],
    };
    const adapted = phone(page);
    // One block of x 40 to 900, y 40 to 300 (860 × 260), scaled by k = 358 / 860 = 0.4163. From its
    // corner: the pump (0, 0) is 53 × 45; the panel (460 k = 191.5) is at 191 and 400 × 260 becomes
    // 167 × 108; the tank (480 k, 60 k) = (200, 25) and 53 × 72; the button (660 k, 60 k) = (275, 25),
    // 100 × 48 becomes 42 × 20, not kept at 44 px high as a control outside the graphic is. The block
    // is 358 wide at x = 16, y = 16.
    assert.deepStrictEqual(
      [at(adapted.page, "p1"), sized(adapted.page, "p1")],
      [
        [16, 16],
        [53, 45],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "unit"), sized(adapted.page, "unit")],
      [
        [207, 16],
        [167, 108],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "t1"), sized(adapted.page, "t1")],
      [
        [216, 41],
        [53, 72],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "go"), sized(adapted.page, "go")],
      [
        [291, 41],
        [42, 20],
      ],
    );
    assert.deepStrictEqual(adapted.page.pipe[0].waypoints, [[124, 38]], "(260 k, 54 k) = (108, 22) from the corner");
    // The button's touch area is 44 × 44 px about the centre of its drawing, (312, 51).
    assert.deepStrictEqual(find(adapted.page, "go").touch, [290, 29, 44, 44]);
  });

  test("a control that scales with the process graphic keeps a touch area of 44 × 44 px, and a press goes to the nearer drawing", () => {
    const page: HmiPageModel = {
      title: "Valves",
      object: [
        object("t1", "tank", [40, 40], [128, 172]),
        object("a", "valve", [940, 100], [60, 60], { click: { popup: "a" } }),
        object("b", "valve", [1054, 100], [60, 60], { click: { popup: "b" } }),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // The graphic is 1074 wide (x 40 to 1114): k = 358 / 1074 = 1/3. The valves are 20 × 20 at
    // (900 / 3, 20) = (300, 20) and (1014 / 3, 20) = (338, 20) from the corner, which is (16, 16): at
    // (316, 36) and (354, 36). Their centres are (326, 46) and (364, 46): 44 × 44 px about each.
    assert.deepStrictEqual(
      [at(adapted.page, "a"), sized(adapted.page, "a")],
      [
        [316, 36],
        [20, 20],
      ],
    );
    assert.deepStrictEqual(find(adapted.page, "a").touch, [304, 24, 44, 44]);
    assert.deepStrictEqual(find(adapted.page, "b").touch, [342, 24, 44, 44]);
    assert.strictEqual(find(adapted.page, "t1").touch, undefined, "equipment without a click is no touch target");
    // The areas overlap from 342 to 348. At x = 343 the valve a's drawing (to 336) is 7 px away and b's
    // (from 354) 11 px: a. At 347 it is 11 and 7: b. At 345 both are 9 px away: the later, b.
    const pressed = (x: number): string | undefined => pressedObject(adapted.page.object, x, 46);
    assert.deepStrictEqual([343, 347, 345, 310, 380, 400].map(pressed), ["a", "b", "b", "a", "b", undefined]);
  });

  test("a quarter turn swaps the sides of a touch area about the centre of the drawing", () => {
    // 20 × 60 at (100, 100) turned 90°: drawn as 60 × 20 at (80, 120), centre (110, 130). The area is
    // 44 × 60 before the turn, 60 × 44 after it: from (80, 108).
    const turned = object("r", "switch", [100, 100], [20, 60], { rotation: 90 });
    assert.deepStrictEqual(touchArea(turned), [80, 108, 60, 44]);
    assert.deepStrictEqual(touchArea(object("s", "button", [10, 10], [100, 48])), [10, 10, 100, 48], "large enough");
  });

  test("a control gets narrower and as high as its label needs, never smaller than 44 px", () => {
    const page: HmiPageModel = {
      title: "Buttons",
      object: [
        // "Reset all" is 65.8 px at 16 px, weight 650, "Reset all alarms" 122.2, over the 108 px (160 less 52).
        object("wrap", "button", [40, 40], [160, 48], { text: "Reset all alarms now" }),
        object("wide", "button", [40, 200], [500, 48], { text: "Go" }),
        object("low", "button", [40, 400], [160, 30], { text: "Go" }),
        object("thin", "button", [40, 600], [20, 48], { text: "Go" }),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // Two lines of 20 px and 24 px of padding: 64, more than the 48 designed. A button wider than the
    // 358 px is 358 wide, one lower than 44 px is 44 high, one narrower than 44 px is 44 wide, where
    // 1 px is left for its text (44 less 52 is below 1): "Go" wraps to "G" and "o", 24 + 2 × 20 = 64.
    assert.deepStrictEqual(
      [at(adapted.page, "wrap"), sized(adapted.page, "wrap")],
      [
        [40, 16],
        [160, 64],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "wide"), sized(adapted.page, "wide")],
      [
        [16, 96],
        [358, 48],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "low"), sized(adapted.page, "low")],
      [
        [16, 160],
        [160, 44],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "thin"), sized(adapted.page, "thin")],
      [
        [16, 220],
        [44, 64],
      ],
    );
    assert.deepStrictEqual(find(adapted.page, "wrap").touch, [40, 16, 160, 64], "its area is its own box");
  });

  test("a label that does not fit its place goes above the control over lines of its own, and the control grows by them", () => {
    const label = "Supply air temperature setpoint";
    const page: HmiPageModel = {
      title: "Labels",
      object: [
        // 211.3 px at 14 px, weight 500; 56 px of room (200 less 144) in a setpoint under 80 px high.
        object("long", "setpoint", [40, 40], [200, 64], { label }),
        // "Supply air setpoint" is 125.1 px: it fits 168 px (200 less 32) of a setpoint of 80 px or more.
        object("tall", "setpoint", [40, 300], [200, 96], { label: "Supply air setpoint" }),
        object("low", "setpoint", [40, 500], [200, 64], { label: "Supply air setpoint" }),
        object("short", "setpoint", [40, 700], [200, 64], { label: "Temp" }),
      ],
      pipe: [],
    };
    const adapted = phone(page);
    // 64 px of control, 8 above the lines and 18 for each: two lines (the label breaks within 168 px
    // into "Supply air temperature", 153.2 px, and "setpoint") make 64 + 8 + 36 = 108, one 90. A label
    // that fits its place changes nothing.
    assert.deepStrictEqual(sized(adapted.page, "long"), [200, 108]);
    assert.deepStrictEqual(find(adapted.page, "long").caption, ["Supply air temperature", "setpoint"]);
    assert.deepStrictEqual(sized(adapted.page, "tall"), [200, 96]);
    assert.strictEqual(find(adapted.page, "tall").caption, undefined);
    assert.deepStrictEqual(sized(adapted.page, "low"), [200, 90]);
    assert.deepStrictEqual(find(adapted.page, "low").caption, ["Supply air setpoint"]);
    assert.deepStrictEqual(sized(adapted.page, "short"), [200, 64]);
    assert.strictEqual(find(adapted.page, "short").caption, undefined, '"Temp" is 38.5 px, in 56');
  });

  test("a display that is no wider than the width keeps its size; a wider one scales uniformly to it", () => {
    const page: HmiPageModel = {
      title: "Small",
      object: [object("bar", "bar", [40, 40], [400, 40]), object("dial", "gauge", [300, 500], [120, 120])],
      pipe: [],
    };
    const adapted = phone(page);
    // The bar scales by 358 / 400 to 358 × 36 (35.8); the gauge keeps 120 × 120 and, where it would
    // overlap the bar, goes to the left margin below it: 16 + 36 + 16 = 68.
    assert.deepStrictEqual(
      [at(adapted.page, "bar"), sized(adapted.page, "bar")],
      [
        [16, 16],
        [358, 36],
      ],
    );
    assert.deepStrictEqual(
      [at(adapted.page, "dial"), sized(adapted.page, "dial")],
      [
        [16, 68],
        [120, 120],
      ],
    );
  });

  test("a placed panel is its 44 px header and its objects laid out at the placement's width at scale 1", () => {
    const placed: HmiPageModel = {
      title: "Pump",
      size: [300, 200],
      object: [object("go", "button", [20, 60], [100, 48], { text: "Go" })],
      pipe: [],
    };
    const wide: HmiPageModel = {
      title: "Wide",
      size: [600, 200],
      object: [object("tr", "trend", [0, 0], [600, 200])],
      pipe: [],
    };
    const page: HmiPageModel = {
      title: "Placed",
      object: [
        object("fits", "faceplate", [40, 40], [600, 400], { faceplate: "Pump" }),
        object("long", "faceplate", [40, 600], [600, 300], { faceplate: "Wide" }),
        object("lacking", "faceplate", [40, 900], [600, 100], { faceplate: "Gone" }),
      ],
      pipe: [],
    };
    const adapted = phone(page, [390, 844], { fits: placed, long: wide, lacking: null });
    // 358 wide each. The first faceplate is 300 wide, which fits: 44 + 200 = 244. The second is 600 wide
    // and is laid out at 358: its trend takes 326 between the margins, 16 + 200 + 16 = 232 high, 44 + 232
    // = 276. A faceplate the project lacks keeps its design height.
    assert.deepStrictEqual(sized(adapted.page, "fits"), [358, 244]);
    assert.deepStrictEqual(sized(adapted.page, "long"), [358, 276]);
    assert.deepStrictEqual(sized(adapted.page, "lacking"), [358, 100]);
    assert.deepStrictEqual(placedContent(wide, 358).page.object[0].size, [326, 200]);
    assert.deepStrictEqual(placedContent(placed, 358).page, placed, "a faceplate that fits is left as it is");
  });

  test("shared regions, and a design no wider than the area, keep the authored layout", () => {
    const regions: HmiPageModel = {
      title: "Regions",
      regions: [{ at: [0, 0], size: [640, 400], objects: ["a"], pipes: [] }],
      object: [object("a", "text", [100, 100], [200, 64])],
      pipe: [],
    };
    assert.deepStrictEqual(phone(regions, [390, 600]), { page: regions, size: DESIGN, fit: false });
    const small: HmiPageModel = { title: "Small", object: [object("a", "text", [10, 10], [200, 64])], pipe: [] };
    // A design 360 wide fits a 390 px area: shown as designed, scaled to fit, as on any display.
    assert.deepStrictEqual(adaptPage(small, [360, 600], [390, 844], { phone: true }), {
      page: small,
      size: [360, 600],
      fit: true,
    });
  });
});
