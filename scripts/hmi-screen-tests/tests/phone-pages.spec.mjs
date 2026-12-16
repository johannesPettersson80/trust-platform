// A page on a phone display (specification 39, §4 item 5 "Phone display"; §19.2 "Phone display"), in a real
// browser against the equipment, tank-level and room-heating examples, which the screen tests serve. A window
// below 600 px wide or 480 px high lays every page out again for its page area: nothing reaches past the
// screen's edge or scrolls sideways, the page scrolls vertically only, every control and everything that opens
// something has a touch area of 44 × 44 px, texts keep the size they have in the design (the lettering of a symbol
// and the number in a scaled gauge's dial scale with their drawing), and the blocks that take the width are as
// wide as the page area less its 16 px margins. The numbers are the specification's. The
// layout's own boxes are proved by the TypeScript and Rust tests on hand-worked pages (hmi-phone-layout/
// cases.json); these tests prove that the display draws what the layout gives, in the window it is in.
import { chromium, expect, test } from "@playwright/test";
import {
  ACKNOWLEDGING,
  EQUIPMENT,
  EXAMPLES,
  HEATING,
  MARGIN,
  PHONES,
  TANK,
  TOUCH,
  alarmRows,
  designSizes,
  holderOf,
  isTouchTarget,
  measureShell,
  modelOf,
  pageFacts,
  pagesOf,
  phone,
  ready,
} from "./phone-measure.mjs";

/** The kinds of block that take the width and draw a frame as wide as the block (§4 item 5). */
const FRAMED = ["table", "trend", "event-log", "alarm-list"];
/** A frame is drawn inside its box by half a stroke; a measure is rounded to a pixel. */
const ABOUT = 1;

const designs = new Map();
/** The sizes of a page's texts as designed, drawn once for all the windows. */
async function designOf(browser, base, name, size) {
  const key = `${base}/${name}`;
  if (!designs.has(key)) designs.set(key, await designSizes(browser, base, name, size));
  return designs.get(key);
}

/** What differs from §4 item 5 on one page of a phone display, worked out from the page file's objects, the
 * measures of the drawing and the sizes of its texts as designed. */
function deviationsOf({ label, width, model, facts, design, found }) {
  const problems = found.map((problem) => `${label}: ${problem}`);
  if (!facts) return [...problems, `${label}: no page is drawn`];
  const say = (text) => problems.push(`${label}: ${text}`);
  // The display draws the layout as it is: no scale of its own, and as wide as the screen.
  if (facts.scale !== 1) say(`drawn at scale ${facts.scale}, not 1`);
  if (facts.size[0] !== width) say(`laid out ${facts.size[0]} px wide, the screen is ${width} px`);
  // A page with pipes or instruments holds a process graphic; its panels and groups are scaled with it, not
  // laid out as blocks of their own.
  const process = model.pipes.length > 0 || model.objects.some((o) => o.attach || o.measures || o.acts_on);
  for (const object of model.objects) {
    const drawn = facts.objects[object.id];
    if (!drawn) continue; // hidden by its visibility binding
    const where = `${object.id} (${object.type})`;
    if (drawn.box && (drawn.box[0] < -0.5 || drawn.box[0] + drawn.box[2] > width + 0.5))
      say(`${where} lies at ${drawn.box[0]}..${drawn.box[0] + drawn.box[2]} of ${width}`);
    if (isTouchTarget(object) && !(drawn.hit?.touch === true))
      say(`${where} is a touch target and has no touch area`);
    const known = design[object.id];
    // A gauge or a value that is wider than the room is scaled as a whole (§4 item 5, "Small blocks"), a value inside
    // a placed panel too ("Containers"), and its number with it, as the drawing sets the number by its box: no larger
    // than designed, and not below 14 px. Every other text of a block keeps its size.
    const scalesWithItsDrawing = (size) =>
      ["gauge", "value", "faceplate"].includes(object.type) && size >= 14 && size <= Math.max(...(known ?? [0])) + 0.01;
    const alien = known ? drawn.sizes.filter((size) => !known.includes(size) && !scalesWithItsDrawing(size)) : [];
    if (alien.length > 0)
      say(`${where} draws texts of ${alien.map((size) => `${size} px ("${drawn.samples[size]}")`)}, its design has ${known}`);
    // The width-taking blocks, not inside a container: the page area's width less the margins at the margin.
    const takes =
      !holderOf(model.objects, object) &&
      (FRAMED.includes(object.type) || (!process && ["panel", "group"].includes(object.type)));
    if (takes && drawn.box) {
      const [left, , across] = drawn.box;
      if (Math.abs(left - MARGIN) > ABOUT || Math.abs(across - (width - 2 * MARGIN)) > ABOUT)
        say(`${where} is ${across} px wide at ${left}, not ${width - 2 * MARGIN} at ${MARGIN}`);
    }
    if (object.type === "text" && !holderOf(model.objects, object) && drawn.box) {
      if (drawn.box[0] < MARGIN - ABOUT || drawn.box[0] + drawn.box[2] > width - MARGIN + ABOUT)
        say(`${where} reaches past the margins: ${drawn.box[0]}..${drawn.box[0] + drawn.box[2]}`);
    }
  }
  // Every touch area the display draws, also of an object inside a placed panel, is at least a finger.
  for (const [id, drawn] of Object.entries(facts.objects)) {
    if (drawn.hit?.touch && (drawn.hit.box[2] < TOUCH - 0.01 || drawn.hit.box[3] < TOUCH - 0.01))
      say(`${id} has a touch area of ${drawn.hit.box[2]} × ${drawn.hit.box[3]} px`);
  }
  return problems;
}

for (const [width, height] of PHONES) {
  test.describe(`a page on a phone display, ${width} × ${height}`, () => {
    test.use(phone(width, height));

    for (const [example, base] of EXAMPLES) {
      test(`${example}: every page is laid out for the screen's width`, async ({ page, request, browser }) => {
        const errors = [];
        page.on("pageerror", (error) => errors.push(String(error)));
        const deviations = [];
        for (const name of await pagesOf(request, base)) {
          const model = await modelOf(request, base, name);
          const design = await designOf(browser, base, name, model.design);
          await page.goto(`${base}/hmi/${name}`);
          await ready(page);
          await page.waitForTimeout(1500); // the live values come with the first polls
          deviations.push(
            ...deviationsOf({
              label: `${example} / ${name}`,
              width,
              model,
              facts: await page.evaluate(pageFacts, ".hmi-surface"),
              design,
              found: await page.evaluate(measureShell),
            }),
          );
          await page.screenshot({ path: test.info().outputPath(`${example.replace(" ", "-")}-${name}-${width}x${height}.png`) });
        }
        expect(deviations).toEqual([]);
        expect(errors).toEqual([]);
      });
    }

    test("the equipment example's alarm list: each alarm is a row of two lines, Acknowledge a target of 44 px", async ({
      page,
    }) => {
      await logIn(page, EQUIPMENT);
      await page.goto(`${EQUIPMENT}/hmi/alarms`);
      await ready(page);
      // The example's draining tank raises LT-101's low-level alarms; the operator may acknowledge them.
      const acknowledge = page.locator('[data-part="alarm-row"] [data-part="acknowledge-target"]').first();
      await expect(acknowledge).toBeAttached({ timeout: 90_000 });
      await page.waitForTimeout(500);
      const list = await page.evaluate(alarmRows);
      expect(list.narrow, "the list has the narrow layout").toBe(true);
      // The block is the screen's width less the margins, at the margin; its card is drawn half a pixel inside.
      const [left, right] = [MARGIN, width - MARGIN];
      expect(Math.abs(list.box[0] - left) <= ABOUT && Math.abs(list.box[2] - (right - left)) <= ABOUT, `the list is at ${list.box}`).toBe(true);
      // The tabs, the filters and the page buttons: inside the list, each with a touch area 44 px high about its pill,
      // and no two touch areas overlap.
      const pills = [...list.tabs, ...list.filters, ...list.pages];
      expect(pills.length, "the list has its tabs and filters").toBeGreaterThan(0);
      for (const { pill, tap } of pills) {
        expect(pill[0] >= left && pill[0] + pill[2] <= right, `a tab or filter at ${pill} is inside the list`).toBe(true);
        expect(tap, `the pill at ${pill} has a touch area`).not.toBeNull();
        expect(tap[3], `the touch area ${tap} is 44 px high`).toBeCloseTo(TOUCH, 0);
        expect(tap[2], `the touch area ${tap} is 44 px wide at least`).toBeGreaterThanOrEqual(TOUCH - 0.01);
        expect(Math.abs(tap[0] + tap[2] / 2 - (pill[0] + pill[2] / 2)) + Math.abs(tap[1] + tap[3] / 2 - (pill[1] + pill[3] / 2)), `the touch area ${tap} is about its pill ${pill}`).toBeLessThan(0.51);
      }
      for (const [index, first] of pills.entries()) {
        for (const second of pills.slice(index + 1)) {
          const across = Math.min(first.tap[0] + first.tap[2], second.tap[0] + second.tap[2]) - Math.max(first.tap[0], second.tap[0]);
          const down = Math.min(first.tap[1] + first.tap[3], second.tap[1] + second.tap[3]) - Math.max(first.tap[1], second.tap[1]);
          expect(across > 0.5 && down > 0.5, `the touch areas ${first.tap} and ${second.tap} do not overlap`).toBe(false);
        }
      }
      expect(list.rows.length).toBeGreaterThan(0);
      let previous;
      for (const row of list.rows) {
        const where = `the row of ${row.alarm}`;
        expect(row.box[3], `${where} is 84 px high`).toBe(84);
        expect(Math.abs(row.box[2] - (right - left - 2)), `${where} is the list's width less its edges`).toBeLessThan(0.51);
        if (previous) expect(row.box[1] - previous, `${where} follows the row above`).toBeCloseTo(84, 0);
        previous = row.box[1];
        // Two lines: the state mark, priority and time on the first; the message, over one or two lines, on the second.
        expect(row.lines.map((line) => line.line), where).toEqual(["1", "2"]);
        const [first, second] = row.lines;
        expect(first.columns, `${where}: the first line holds the priority and the time`).toEqual(["priority", "time"]);
        expect(second.columns.every((column) => column === "message") && second.columns.length <= 2, `${where}: the second line is the message`).toBe(true);
        expect(first.box[1] + first.box[3], `${where}: the first line is above the second`).toBeLessThanOrEqual(second.box[1] + 0.5);
        for (const line of row.lines)
          expect(line.box[1] >= row.box[1] - 0.5 && line.box[1] + line.box[3] <= row.box[1] + row.box[3] + 0.5, `${where}: line ${line.line} is in the row`).toBe(true);
        expect(row.mark, `${where} has its state mark`).not.toBeNull();
        expect(Math.abs(row.mark[1] + row.mark[3] / 2 - (first.box[1] + first.box[3] / 2)), `${where}: the mark stands in the first line`).toBeLessThan(6);
        // The message ends before the target, 8 px short of it, or at the list's margin.
        const room = (row.target ? row.target[0] - 8 : right - MARGIN) + 0.5;
        expect(second.box[0] + second.box[2], `${where}: the message fits its room`).toBeLessThanOrEqual(room);
        if (row.target) {
          // Acknowledge: 44 × 44 px at the row's end, level with the row's middle.
          expect(row.target.slice(2), `${where}: Acknowledge is a touch target`).toEqual([TOUCH, TOUCH]);
          expect(row.target[0] + row.target[2], `${where}: it ends at the margin`).toBeCloseTo(right - MARGIN, 0);
          expect(row.target[1] + row.target[3] / 2, `${where}: it is level with the row`).toBeCloseTo(row.box[1] + row.box[3] / 2, 0);
        }
      }
      expect(list.rows.some((row) => row.target), "an operator can acknowledge an alarm").toBe(true);
      expect(await page.evaluate(measureShell)).toEqual([]);
      await page.screenshot({ path: test.info().outputPath(`alarm-rows-${width}x${height}.png`) });
    });
  });
}

test.describe("on a phone display, the other examples' alarm lists have the narrow layout too", () => {
  test.use(phone(390, 844));
  for (const [example, base] of [
    ["tank level", TANK],
    ["room heating", HEATING],
  ]) {
    test(`${example}`, async ({ page }) => {
      await page.goto(`${base}/hmi/alarms`);
      await ready(page);
      const list = await page.evaluate(alarmRows);
      expect(list.narrow).toBe(true);
      expect(Math.abs(list.box[0] - MARGIN) <= ABOUT && Math.abs(list.box[2] - (390 - 2 * MARGIN)) <= ABOUT, `the list is at ${list.box}`).toBe(true);
      expect(await page.evaluate(measureShell)).toEqual([]);
      await page.screenshot({ path: test.info().outputPath(`alarm-list-${example.replace(" ", "-")}-390x844.png`) });
    });
  }
});

test.describe("a tap on a phone display", () => {
  test.use(phone(390, 844));

  test("Acknowledge on a row acknowledges that alarm, once, and no other", async ({ page }) => {
    // The equipment example on a runtime of its own (alarm-action-pending.spec.mjs), so that the alarm list's
    // test keeps its alarms unacknowledged.
    const posted = [];
    await page.route("**/api/hmi/alarm", async (route) => {
      posted.push(route.request().postDataJSON());
      await route.continue();
    });
    await logIn(page, ACKNOWLEDGING);
    await page.goto(`${ACKNOWLEDGING}/hmi/alarms`);
    await ready(page);
    const target = page.locator('[data-part="alarm-row"] [data-alarm-action="acknowledge"]').first();
    await expect(target).toBeAttached({ timeout: 90_000 });
    const alarm = await target.getAttribute("data-alarm");
    await target.scrollIntoViewIfNeeded();
    // The box of the target's geometry, without its 1 px outline, which Playwright's boundingBox() includes.
    const box = await target
      .locator('[data-part="acknowledge-target"]')
      .evaluate((element) => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return { x, y, width, height };
      });
    expect([box.width, box.height]).toEqual([TOUCH, TOUCH]);
    // A finger's tap near an edge of the 44 px target, not at its centre.
    await page.touchscreen.tap(box.x + 4, box.y + box.height - 4);
    await expect(page.locator(`[data-alarm-action="acknowledge"][data-alarm="${alarm}"]`)).toHaveCount(0, {
      timeout: 15_000,
    });
    expect(posted.filter((body) => body.action === "acknowledge")).toEqual([
      expect.objectContaining({ alarm, action: "acknowledge" }),
    ]);
  });

  test("a tap in the touch area of a tab, above its pill, selects that tab", async ({ page }) => {
    // §4 item 5, "The alarm list": each tab has a touch area 44 px high about its 32 px pill, so a tap 2 px inside the
    // area's upper edge, 4 px above the pill, is on the tab.
    await page.goto(`${TANK}/hmi/alarms`);
    await ready(page);
    const shelved = page.locator('[data-part="alarm-tab"][data-alarm-tab="shelved"]');
    await expect(shelved).toBeAttached();
    await expect(shelved).not.toHaveAttribute("data-selected", "true");
    const area = await shelved.locator('[data-part="tap-target"]').boundingBox();
    const pill = await shelved.locator("rect").first().boundingBox();
    expect(pill.y - area.y, "the pill starts 6 px below the area's upper edge").toBeCloseTo(6, 0);
    await page.touchscreen.tap(area.x + area.width / 2, area.y + 2);
    await expect(shelved).toHaveAttribute("data-selected", "true");
  });

  test("a press where two touch areas overlap goes to the object whose drawing is nearer", async ({ page }) => {
    // §4 item 5, "Touch areas": on the narrow screen the process graphic is so small that the 44 px areas of
    // neighbouring symbols overlap; the press goes to the symbol nearer to it, not to the one drawn later.
    await page.setViewportSize({ width: 360, height: 800 });
    let tried = 0;
    for (const [example, base] of [
      ["equipment", EQUIPMENT],
      ["room heating", HEATING],
    ]) {
      await page.goto(`${base}/hmi/overview`);
      await ready(page);
      await page.waitForTimeout(1000);
      const facts = await page.evaluate(pageFacts, ".hmi-surface");
      for (const [first, second] of overlapping(facts)) {
        const titles = [];
        for (const id of [first.id, second.id]) titles.push(await titleAfterTap(page, centreOf(facts.objects[id].box)));
        if (!titles[0] || !titles[1] || titles[0] === titles[1]) continue;
        // A point in both areas that is nearer to the first drawing, and one nearer to the second.
        const [nearFirst, nearSecond] = nearerPoints(first, second);
        if (!nearFirst || !nearSecond) continue;
        tried += 1;
        expect(await titleAfterTap(page, nearFirst), `${example}: a press nearer to ${first.id} than ${second.id}`).toBe(titles[0]);
        expect(await titleAfterTap(page, nearSecond), `${example}: a press nearer to ${second.id} than ${first.id}`).toBe(titles[1]);
        break;
      }
    }
    expect(tried, "some pair of symbols has overlapping touch areas on the two pages").toBeGreaterThan(0);
  });
});

test.describe("a narrow window of a desktop browser, with classic scrollbars", () => {
  test("the page has the screen's width less the scrollbar, and nothing scrolls sideways", async () => {
    // A window of 500 px is a phone display whatever the device; a desktop browser draws a scrollbar of 15 px
    // inside the page area when the page is taller than it, which takes from the width the layout has used.
    const browser = await chromium.launch({
      executablePath: process.env.CHROMIUM || undefined,
      args: ["--no-sandbox"],
      ignoreDefaultArgs: ["--hide-scrollbars"],
    });
    try {
      const page = await browser.newPage({ viewport: { width: 500, height: 700 }, locale: "en-US", timezoneId: "UTC" });
      for (const name of ["overview", "alarms", "cards"]) {
        await page.goto(`${EQUIPMENT}/hmi/${name}`);
        await ready(page);
        await page.waitForTimeout(1500);
        const gutter = await page.evaluate(() => {
          const surface = document.querySelector(".hmi-surface");
          return surface.offsetWidth - surface.clientWidth;
        });
        test.skip(gutter === 0, "this browser draws overlay scrollbars: there is no gutter to lose");
        expect(await page.evaluate(measureShell), name).toEqual([]);
        // The width the page is laid out for stays what the scrollbar leaves, second after second: a scrollbar that
        // comes and goes with the page's height would lay the page out again and again.
        const widths = [];
        for (let sample = 0; sample < 3; sample += 1) {
          widths.push((await page.evaluate(pageFacts, ".hmi-surface")).size[0]);
          await page.waitForTimeout(1200);
        }
        expect(widths, `${name}: laid out for the width the scrollbar leaves`).toEqual([500 - gutter, 500 - gutter, 500 - gutter]);
      }
    } finally {
      await browser.close();
    }
  });
});

/** Signs in as the operator through the menu drawer of the phone display, and closes the drawer. */
async function logIn(page, base) {
  await page.goto(`${base}/hmi/overview`);
  await ready(page);
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.locator('[data-part="menu"] [data-action="login"]').click();
  await page.fill('[data-part="login"] input[name="user"]', "operator");
  await page.fill('[data-part="login"] input[name="password"]', "operator");
  await page.click('[data-part="login"] button[type="submit"]');
  await expect(page.locator('[data-part="session"]')).toContainText("operator", { timeout: 15_000 });
  if (await page.locator('[data-part="menu"]').isVisible()) await page.keyboard.press("Escape");
  await expect(page.locator('[data-part="menu"]')).toBeHidden();
}

/** The pairs of touch targets whose touch areas overlap, with each one's drawn box and touch area. */
function overlapping(facts) {
  const targets = Object.entries(facts.objects)
    .filter(([, object]) => object.hit?.touch && object.box)
    .map(([id, object]) => ({ id, drawn: object.box, area: object.hit.box }));
  const pairs = [];
  for (const [index, first] of targets.entries()) {
    for (const second of targets.slice(index + 1)) {
      const across = Math.min(first.area[0] + first.area[2], second.area[0] + second.area[2]) - Math.max(first.area[0], second.area[0]);
      const down = Math.min(first.area[1] + first.area[3], second.area[1] + second.area[3]) - Math.max(first.area[1], second.area[1]);
      if (across > 6 && down > 6) pairs.push([first, second]);
    }
  }
  return pairs;
}

const centreOf = (box) => [box[0] + box[2] / 2, box[1] + box[3] / 2];

/** The distance from a point to a box, 0 inside it. */
const distance = (box, [x, y]) => Math.hypot(Math.max(box[0] - x, 0, x - (box[0] + box[2])), Math.max(box[1] - y, 0, y - (box[1] + box[3])));

/** Two points in the overlap of the touch areas, one at least 3 px nearer to the first drawing than to the
 * second, the other the other way round, or undefined where there is none. */
function nearerPoints(first, second) {
  const left = Math.max(first.area[0], second.area[0]);
  const top = Math.max(first.area[1], second.area[1]);
  const right = Math.min(first.area[0] + first.area[2], second.area[0] + second.area[2]);
  const bottom = Math.min(first.area[1] + first.area[3], second.area[1] + second.area[3]);
  let best = [undefined, undefined];
  let gaps = [3, 3];
  for (let x = Math.ceil(left); x <= right; x += 1) {
    for (let y = Math.ceil(top); y <= bottom; y += 1) {
      const gap = distance(second.drawn, [x, y]) - distance(first.drawn, [x, y]);
      if (gap >= gaps[0]) [best[0], gaps[0]] = [[x, y], gap];
      if (-gap >= gaps[1]) [best[1], gaps[1]] = [[x, y], -gap];
    }
  }
  return best;
}

/** Taps a point of the page, in layout pixels, scrolled into the middle of the screen, and says which panel opened
 * (its title), closing it again. Empty when none opened. */
async function titleAfterTap(page, [x, y]) {
  const at = await page.evaluate(
    ([px, py]) => {
      const surface = document.querySelector(".hmi-surface");
      surface.scrollTop = Math.max(0, py - surface.clientHeight / 2);
      const origin = surface.querySelector("svg").getBoundingClientRect();
      return [origin.left + px, origin.top + py];
    },
    [x, y],
  );
  await page.touchscreen.tap(at[0], at[1]);
  const popup = page.locator('[data-part="popup"]');
  const title = await popup
    .locator('[data-part="popup-title"]')
    .innerText({ timeout: 3000 })
    .catch(() => "");
  if (title) {
    await popup.locator('[data-action="close"]').click();
    await expect(popup).toBeHidden();
  }
  return title;
}
