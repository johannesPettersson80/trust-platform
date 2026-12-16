import * as assert from "assert";

import { drawPage } from "../../hmiBuilder/drawing";
import type {
  AlarmFrame,
  AlarmRowModel,
  AlarmSummaryModel,
  DrawFrame,
  HmiObjectModel,
  HmiPageModel,
} from "../../hmiBuilder/drawing/model";
import { findAll, SvgNode, textsOf } from "../../hmiBuilder/drawing/svg";

// Specification 39, §4 item 5, "Phone display": what the drawers draw for the layout of a phone
// display: a text wraps and has grown by its lines, a button's text wraps inside the button, the
// label of a control that does not fit its place stands above it, a touch target has a 44 × 44 px
// area to press, and the alarm list has two-line rows. Every value is worked out by hand from the
// specification and the font's widths (§14.2), whose sums are in the comments.

function object(
  id: string,
  type: string,
  at: [number, number],
  size: [number, number],
  extra: Partial<HmiObjectModel> = {},
): HmiObjectModel {
  return { id, type, at, size, rotation: 0, bind: {}, ...extra };
}

/** The group an object is drawn in, on a page of the one object, as a phone display or not. */
function draw(shown: HmiObjectModel, phone: boolean, extra: Partial<DrawFrame> = {}): SvgNode {
  const page: HmiPageModel = { title: "Phone", object: [shown], pipe: [] };
  const svg = drawPage(page, { size: [390, 844], values: {}, phone, ...extra });
  const found = findAll(svg, (node) => node.attrs["data-object"] === shown.id);
  assert.strictEqual(found.length, 1);
  return found[0];
}

const texts = (node: SvgNode): SvgNode[] => findAll(node, (child) => child.tag === "text");
const parts = (node: SvgNode, name: string): SvgNode[] => findAll(node, (child) => child.attrs["data-part"] === name);
const near = (actual: string | undefined, expected: number): boolean => Math.abs(Number(actual) - expected) < 1e-9;

suite("HMI drawing: the drawers on a phone display", () => {
  test("a text wraps at spaces into the lines its box has grown to hold", () => {
    // 358 px, body (18 px, weight 500, line 24 px): "Pump room temperature is outside of the" is 352.2 px and
    // " permitted" would make 440.2: two lines, in a box of 48 px. The baselines are the centre less half
    // the lines' distance plus 0.35 of the size: 24 - 12 + 6.3 = 18.3, and 24 px lower, 42.3.
    const words = "Pump room temperature is outside of the permitted range";
    const wrapped = texts(draw(object("note", "text", [0, 0], [358, 48], { text: words }), true));
    assert.deepStrictEqual(
      wrapped.map((line) => line.text),
      ["Pump room temperature is outside of the", "permitted range"],
    );
    assert.ok(
      near(wrapped[0].attrs.y, 18.3) && near(wrapped[1].attrs.y, 42.3),
      JSON.stringify(wrapped.map((n) => n.attrs.y)),
    );
    // As on any other display, one line cut with an ellipsis where it does not fit.
    const cut = texts(draw(object("note", "text", [0, 0], [358, 30], { text: words }), false));
    assert.strictEqual(cut.length, 1);
    assert.ok(cut[0].text?.endsWith("…"), cut[0].text);
  });

  test("a button's text wraps within the button, and a page button's within its pill", () => {
    // 160 px wide: the text has 160 - 52 = 108 px. "Reset all" is 65.8 px at 16 px, weight 650, and
    // "Reset all alarms" 122.2: two lines, in a button of 24 + 2 × 20 = 64 px. The lines are 20 px
    // apart about the middle, 32 + 5 = 37: at 27 and 47, centred at 26 + (160 - 52) / 2 = 80.
    const button = texts(draw(object("go", "button", [0, 0], [160, 64], { text: "Reset all alarms now" }), true));
    assert.deepStrictEqual(
      button.map((line) => [line.text, line.attrs.x, line.attrs.y]),
      [
        ["Reset all", "80", "27"],
        ["alarms now", "80", "47"],
      ],
    );
    // A page button's text is 15 px, weight 600, within the width less 24 px: 160 - 24 = 136 px;
    // "Alarm history" is 97.3 px, with " overview" 168.0; "overview and" is 97.9 px, with " settings" 160.1:
    // three lines in 24 + 3 × 20 = 84 px, centred about 42 + 5 = 47: at 27, 47 and 67.
    const pill = texts(
      draw(
        object("alarms", "page-button", [0, 0], [160, 84], {
          text: "Alarm history overview and settings",
          click: { page: "alarms" },
        }),
        true,
      ),
    );
    assert.deepStrictEqual(
      pill.map((line) => [line.text, line.attrs.y]),
      [
        ["Alarm history", "27"],
        ["overview and", "47"],
        ["settings", "67"],
      ],
    );
  });

  test("the label of a control that does not fit its place stands over lines of its own above the control", () => {
    // 200 × 108: the control is 64 px high under 8 + 2 × 18 = 44 px of label, two lines level with the
    // control's left edge, x = 0, whose baselines are 8 + 18 - 4 = 22 and 40; the control itself is drawn
    // under them, moved down by 44 px.
    const long = object("sp", "setpoint", [0, 0], [200, 108], {
      label: "Supply air temperature setpoint",
      caption: ["Supply air temperature", "setpoint"],
    });
    const node = draw(long, true);
    const caption = parts(node, "caption");
    assert.deepStrictEqual(
      caption.map((line) => [line.text, line.attrs.x, line.attrs.y]),
      [
        ["Supply air temperature", "0", "22"],
        ["setpoint", "0", "40"],
      ],
    );
    const body = findAll(node, (child) => child.tag === "g" && child.attrs.transform === "translate(0 44)");
    assert.strictEqual(body.length, 1, "the control, under the label");
    assert.ok(!textsOf(body[0]).includes("Supply air temperature setpoint"), "its own label is not drawn twice");
  });

  test("a touch target has an invisible area of at least 44 × 44 px about its drawing, and a click alone has the drawing's box", () => {
    // A valve of 20 × 20 px with a click: its area is 44 × 44, from (-12, -12) in the object's own corner.
    const small = object("v", "valve", [100, 100], [20, 20], {
      click: { popup: "valve" },
      touch: [88, 88, 44, 44],
    });
    const hit = parts(draw(small, true), "hit");
    assert.deepStrictEqual(
      hit.map((area) => [area.attrs.x, area.attrs.y, area.attrs.width, area.attrs.height, area.attrs["data-touch"]]),
      [["-12", "-12", "44", "44", "true"]],
    );
    // A click on a display that is no phone display: the drawing's own box, as before.
    const plain = parts(draw(object("v", "valve", [100, 100], [20, 20], { click: { popup: "valve" } }), false), "hit");
    assert.deepStrictEqual(
      plain.map((area) => [area.attrs.width, area.attrs.height, area.attrs["data-touch"]]),
      [["20", "20", undefined]],
    );
  });
});

const T0 = Date.UTC(2026, 9, 2, 12, 0, 0);

function alarm(
  path: string,
  message: string,
  priority: string,
  unacknowledged: boolean,
  minute: number,
): AlarmRowModel {
  return {
    path,
    message,
    priority,
    state: unacknowledged ? "ActiveUnacknowledged" : "ActiveAcknowledged",
    active: true,
    unacknowledged,
    shelved: false,
    out_of_service: false,
    suppressed: false,
    first_out: false,
    annunciating: true,
    raise_count: 1,
    since_ms: T0 + minute * 60_000,
    actions: unacknowledged ? ["acknowledge", "shelve", "comment"] : ["shelve", "comment"],
  };
}

const LONG =
  "Tank overflow: the level passed the high-high limit while the outlet valve was still closed and the pump was running";
const OVERFLOW = alarm("Tank.Overflow", LONG, "high", true, 30);
const LEVEL = alarm("Tank.High", "Tank level high", "medium", false, 10);

function summary(active: AlarmRowModel[]): AlarmSummaryModel {
  return {
    active,
    shelved: [alarm("Pump.Dry", "Pump running dry", "low", false, 5)],
    suppressed: [],
    out_of_service: [alarm("Mixer.Jam", "Mixer jammed", "high", false, 1)],
    unacknowledged: active.filter((row) => row.unacknowledged).length,
    annunciating: active.length,
    newest: active[0] ?? null,
  };
}

function alarmList(alarms: AlarmFrame, size: [number, number] = [358, 500]): SvgNode {
  return draw(object("alarms", "alarm-list", [16, 16], size), true, { alarms, nowMs: T0 + 3_600_000 });
}

suite("HMI drawing: the alarm list on a phone display", () => {
  test("the tabs and the filters flow into rows, and the alarm rows follow them 84 px apart", () => {
    const node = alarmList({ summary: summary([OVERFLOW, LEVEL]) });
    // The tabs' words and widths (14 px, weight 700, plus 20 px): "Active 2" 76 px, "Shelved 1" 85, "Suppressed 0"
    // 115, "Out of service 1" 125. In the 358 - 32 = 326 px between the paddings, with 6 px between them:
    // 76 + 6 + 85 + 6 + 115 = 288 fit one row and the fourth, 288 + 6 + 125 = 419, starts the next:
    // x = 16, 98, 189 and, 44 px lower (a row is as high as a touch area), 16.
    const tabs = parts(node, "alarm-tab").map((tab) => tab.children[0]);
    assert.deepStrictEqual(
      tabs.map((tab) => [tab.attrs.x, tab.attrs.y, tab.attrs.width]),
      [
        ["16", "8", "76"],
        ["98", "8", "85"],
        ["189", "8", "115"],
        ["16", "52", "125"],
      ],
    );
    // The chips (14 px, weight 600, plus 24 px) are 72, 55, 79, 52, 142 and 97 px wide: the first four fit
    // one row, 72 + 6 + 55 + 6 + 79 + 6 + 52 = 276, the fifth, 276 + 6 + 142 = 424, starts the next. They start
    // at 8 + 2 × 44 + 4 = 100 and take 2 × 44 = 88 px, so the rows start at 100 + 88 + 4 = 192.
    const chips = parts(node, "alarm-filter").map((chip) => chip.children[0]);
    assert.deepStrictEqual(
      chips.map((chip) => [chip.attrs.x, chip.attrs.y]),
      [
        ["16", "100"],
        ["94", "100"],
        ["155", "100"],
        ["240", "100"],
        ["16", "144"],
        ["164", "144"],
      ],
    );
    const rows = parts(node, "alarm-row");
    assert.deepStrictEqual(
      rows.map((row) => row.children[0].attrs.y),
      ["192", "276"],
    );
    assert.deepStrictEqual(
      rows.map((row) => row.attrs["data-alarm"]),
      ["Tank.Overflow", "Tank.High"],
    );
  });

  test("a row has two lines: its mark, priority and time, then its message, two lines at most, cut with an ellipsis", () => {
    const node = alarmList({ summary: summary([OVERFLOW, LEVEL]) });
    const [overflow, level] = parts(node, "alarm-row");
    const lines = (row: SvgNode, line: string): string[] =>
      textsOf(
        findAll(row, (child) => child.attrs["data-part"] === "alarm-line" && child.attrs["data-line"] === line)[0],
      );
    assert.deepStrictEqual(lines(overflow, "1")[0], "High");
    assert.deepStrictEqual(lines(level, "1")[0], "Medium");
    // The row can be acknowledged, so its message has 358 - 32 - 52 = 274 px at 15 px, weight 700 (unacknowledged):
    // "Tank overflow: the level passed the" is 260.6 px, "high-high limit while the outlet valve" 265.7, "was still
    // closed and the pump was" 249.2 and "running": four lines. The second line holds the rest of them, cut where
    // "high-high limit while the outlet valv…" (271.8 px) is the longest that fits.
    assert.deepStrictEqual(lines(overflow, "2"), [
      "Tank overflow: the level passed the",
      "high-high limit while the outlet valv…",
    ]);
    assert.deepStrictEqual(lines(level, "2"), ["Tank level high"]);
  });

  test("Acknowledge is a 44 × 44 px target at the end of the row, on a row that can be acknowledged", () => {
    const node = alarmList({ summary: summary([OVERFLOW, LEVEL]) });
    const [overflow, level] = parts(node, "alarm-row");
    // x = 358 - 16 - 44 = 298, y = 192 + (84 - 44) / 2 = 212.
    const target = parts(overflow, "acknowledge-target");
    assert.deepStrictEqual(
      target.map((box) => [box.attrs.x, box.attrs.y, box.attrs.width, box.attrs.height]),
      [["298", "212", "44", "44"]],
    );
    const action = findAll(overflow, (child) => child.attrs["data-alarm-action"] === "acknowledge");
    assert.deepStrictEqual(
      action.map((child) => child.attrs["data-alarm"]),
      ["Tank.Overflow"],
    );
    assert.strictEqual(parts(level, "acknowledge-target").length, 0, "an acknowledged alarm has no button");
    // While the acknowledgement is on its way it says so and takes no press (§13.5 item 4).
    const pending = alarmList({ summary: summary([OVERFLOW]), pending: { "Tank.Overflow": ["acknowledge"] } });
    const sending = findAll(pending, (child) => child.attrs["data-alarm-action"] === "acknowledge");
    assert.deepStrictEqual([sending[0].attrs["data-outcome"], sending[0].attrs["data-disabled"]], ["pending", "true"]);
  });

  test("rows that do not fit the list's height are paged, and the pager is at its foot", () => {
    const many = [OVERFLOW, LEVEL, alarm("A.One", "One", "low", false, 2), alarm("A.Two", "Two", "low", false, 3)];
    // 500 px high: with a pager 48 px at the foot (500 - 192 - 48) / 84 = 3.1, so three rows to a page of four.
    const node = alarmList({ summary: summary(many) });
    assert.strictEqual(parts(node, "alarm-row").length, 3);
    const pager = parts(node, "alarm-page");
    assert.strictEqual(pager.length, 2, "the previous and the next button");
    // At the foot: 500 - 48 + 4 = 456 px from the top.
    assert.deepStrictEqual(
      pager.map((button) => button.children[0].attrs.y),
      ["456", "456"],
    );
    // 500 px hold three rows of the two (500 - 192 - 8) / 84 = 3.6: no pager.
    assert.strictEqual(parts(alarmList({ summary: summary([OVERFLOW, LEVEL]) }), "alarm-page").length, 0);
  });

  test("a tab, a filter and a page button have an invisible touch area 44 px high about their pill, at least 44 px wide", () => {
    const many = [OVERFLOW, LEVEL, alarm("A.One", "One", "low", false, 2), alarm("A.Two", "Two", "low", false, 3)];
    const node = alarmList({ summary: summary(many) });
    // Four tabs, six filters and the two page buttons (the previous one drawn disabled on the first page).
    const groups = [
      ...parts(node, "alarm-tab").map((group) => ["tab", group] as const),
      ...parts(node, "alarm-filter").map((group) => ["filter", group] as const),
      ...parts(node, "alarm-page").map((group) => ["page button", group] as const),
    ];
    assert.deepStrictEqual(
      ["tab", "filter", "page button"].map((kind) => groups.filter(([name]) => name === kind).length),
      [4, 6, 2],
    );
    const number = (node: SvgNode, key: string): number => Number(node.attrs[key]);
    for (const [kind, group] of groups) {
      const pill = group.children[0];
      const area = findAll(group, (child) => child.attrs["data-part"] === "tap-target");
      assert.strictEqual(area.length, 1, `a ${kind} has one touch area`);
      const [x, y, width, height] = ["x", "y", "width", "height"].map((key) => number(area[0], key));
      assert.strictEqual(height, 44, `a ${kind}'s touch area is 44 px high`);
      assert.ok(width >= 44, `a ${kind}'s touch area is at least 44 px wide`);
      // About the pill: the same centre, as 44 - 32 = 12 px more in all, 6 above and 6 below, for a tab.
      assert.strictEqual(x + width / 2, number(pill, "x") + number(pill, "width") / 2, `a ${kind}: the centres' x`);
      assert.strictEqual(y + height / 2, number(pill, "y") + number(pill, "height") / 2, `a ${kind}: the centres' y`);
    }
    // The first tab, "Active 4": 14 px, weight 700, is 57.13 px of the font's widths and 20 px more, so its pill is
    // 77 × 32 px at (16, 8) and its area is 77 × 44 px at (16, 8 - 6) = (16, 2).
    const first = findAll(parts(node, "alarm-tab")[0], (child) => child.attrs["data-part"] === "tap-target")[0];
    assert.deepStrictEqual(
      ["x", "y", "width", "height"].map((key) => first.attrs[key]),
      ["16", "2", "77", "44"],
    );
  });
});
