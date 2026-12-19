// The runtime display on a phone display (specification 39, §4 item 11; §3.5 items 2 and 4; §19.2 "Phone
// display"), in a real browser against the equipment, tank-level and room-heating examples, which the screen
// tests serve. A window below 600 px wide or 480 px high (so a phone held sideways too) is a phone display: the
// side bar and the tabs fold into a menu button that opens a drawer, the top bar keeps its title, alarm counter
// and simulation badge in view, and nothing reaches past the screen's edge or scrolls sideways. From 600 px wide
// and 480 px high the display is as it was. The pages' own layout is proved in phone-pages.spec.mjs.
// The display's frame is fixed, so the document never scrolls sideways whatever the frame holds: these tests
// measure the frame's own boxes as well as `document.documentElement.scrollWidth`.
import { expect, test } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";
import {
  EQUIPMENT,
  EXAMPLES,
  HEATING,
  PANEL,
  PHONES,
  TANK,
  measureShell,
  pageFacts,
  pagesOf,
  phone,
  popupBoxes,
  ready,
  shellBoxes,
} from "./phone-measure.mjs";

for (const [width, height] of PHONES) {
  test.describe(`on a phone, ${width} × ${height}`, () => {
    test.use(phone(width, height));

    for (const [example, base] of EXAMPLES) {
      test(`${example}: no page scrolls sideways or reaches past the screen's edge`, async ({ page, request }) => {
        // The proof of §4 item 11 "Nothing past the edge", on every page of the example (a process graphic, a trend,
        // an alarm list, cards, settings), with the menu closed and the controls of the top bar at 44 px.
        const errors = [];
        page.on("pageerror", (error) => errors.push(String(error)));
        // The pages are those the display's own navigation lists, as the runtime answers for its first page.
        const answer = await request.get(`${base}/api/hmi/page`);
        expect(answer.ok()).toBe(true);
        const pages = (await answer.json()).navigation.map((entry) => entry.name);
        expect(pages.length).toBeGreaterThan(1);
        // What differs from what §4 item 11 says, page by page, so that one run names every page that does.
        const deviations = [];
        for (const name of pages) {
          const label = `${example} / ${name}`;
          await page.goto(`${base}/hmi/${name}`);
          await ready(page);
          // Nothing scrolls sideways on a phone display: not the document, not the page area, not a block (§4 item 5).
          const found = await page.evaluate(measureShell);
          if (found.length > 0) deviations.push({ page: label, found });
          for (const button of await page.locator(".hmi-topbar button:visible").all()) {
            const box = await button.boundingBox();
            const font = await button.evaluate((element) => parseFloat(getComputedStyle(element).fontSize));
            if (box.width < 44 || box.height < 44 || font < 14)
              deviations.push({ page: label, button: [box.width, box.height, font] });
          }
        }
        expect(deviations).toEqual([]);
        expect(errors).toEqual([]);
      });
    }

    test("the menu button folds the navigation, and the page has the full width", async ({ page }) => {
      await page.goto(`${EQUIPMENT}/hmi/overview`);
      await ready(page);
      const button = page.getByRole("button", { name: "Menu", exact: true });
      await expect(button).toBeVisible();
      await expect(button).toHaveAttribute("aria-expanded", "false");
      const at = await button.boundingBox();
      expect(at.width).toBeGreaterThanOrEqual(44);
      expect(at.height).toBeGreaterThanOrEqual(44);
      expect(at.x).toBeGreaterThanOrEqual(0);
      expect(at.y + at.height).toBeLessThanOrEqual(56);
      // The side bar is not shown, and the page area has the whole width.
      await expect(page.locator('[data-part="navigation"]')).toBeHidden();
      await expect(page.locator('[data-part="menu"]')).toBeHidden();
      const main = await page.locator(".hmi-main").boundingBox();
      expect([main.x, main.width]).toEqual([0, width]);
      expect(main.y).toBeGreaterThanOrEqual(56);
      // The top bar's row is 56 px; the title and the page title stand in it, and nothing is cut by the screen.
      const bar = await page.locator(".hmi-topbar").boundingBox();
      expect([bar.x, bar.width]).toEqual([0, width]);
      const brand = await page.locator(".hmi-brand").boundingBox();
      expect(brand.x).toBeGreaterThan(at.x + at.width);
      expect(brand.y + brand.height).toBeLessThanOrEqual(56);
    });

    test("the drawer opens over the page and closes by a page, outside, Escape and the keyboard", async ({ page }) => {
      await page.goto(`${EQUIPMENT}/hmi/overview`);
      await ready(page);
      const button = page.getByRole("button", { name: "Menu", exact: true });
      const drawer = page.locator('[data-part="menu"]');
      await button.click();
      await expect(button).toHaveAttribute("aria-expanded", "true");
      await expect(drawer).toBeVisible();
      const box = await drawer.boundingBox();
      expect(box.x).toBe(0);
      expect(box.y).toBe(56);
      expect(box.width).toBeLessThanOrEqual(Math.min(320, width - 48) + 0.5);
      expect(box.y + box.height).toBeCloseTo(height, 0);
      // Each page entry is a touch target; the open page is marked and holds the focus.
      for (const entry of await drawer.locator('[data-part="menu-pages"] a').all()) {
        const entryBox = await entry.boundingBox();
        expect(entryBox.height).toBeGreaterThanOrEqual(44);
        expect(entryBox.x + entryBox.width).toBeLessThanOrEqual(box.x + box.width + 0.5);
      }
      await expect(drawer.locator('a[aria-current="page"]')).toBeFocused();
      // The top bar's tools are in the drawer, each at a finger's size.
      await expect(drawer.locator('[data-part="clock"]')).toHaveText(/^\d\d:\d\d:\d\d$/);
      for (const control of await drawer.locator("button").all()) {
        const controlBox = await control.boundingBox();
        expect(controlBox.height).toBeGreaterThanOrEqual(44);
        expect(controlBox.width).toBeGreaterThanOrEqual(44);
        expect(controlBox.x + controlBox.width).toBeLessThanOrEqual(width);
      }
      // The page behind takes no presses: its content is inert, and the dimmed area is over it.
      await expect(page.locator(".hmi-main")).toHaveAttribute("inert", "");
      expect(await page.evaluate(measureShell)).toEqual([]);
      // Outside the drawer: a tap on the dimmed area closes it.
      await page.mouse.click(width - 8, height / 2);
      await expect(button).toHaveAttribute("aria-expanded", "false");
      await expect(drawer).toBeHidden();
      await expect(page.locator(".hmi-main")).not.toHaveAttribute("inert", "");
      // The keyboard: Enter opens it, Escape closes it and returns the focus, Space opens it again.
      await button.focus();
      await page.keyboard.press("Enter");
      await expect(drawer).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(drawer).toBeHidden();
      await expect(button).toBeFocused();
      await page.keyboard.press("Space");
      await expect(button).toHaveAttribute("aria-expanded", "true");
      // Choosing a page goes there, and the new page's drawer is closed.
      await drawer.getByRole("link", { name: "Alarms" }).click();
      await page.waitForURL(/\/hmi\/alarms$/);
      await ready(page);
      await expect(page.getByRole("button", { name: "Menu", exact: true })).toHaveAttribute("aria-expanded", "false");
      await expect(page.locator('[data-part="menu"]')).toBeHidden();
    });

    test("the day or night button stays in the open drawer; Log in opens a dialog that fits the screen", async ({
      page,
    }) => {
      await page.goto(`${EQUIPMENT}/hmi/overview`);
      await ready(page);
      await page.getByRole("button", { name: "Menu", exact: true }).click();
      const frame = page.locator("#hmi");
      const dark = await frame.evaluate((element) => element.classList.contains("hmi-theme-dark"));
      await page.locator('[data-part="menu"] [data-action="theme"]').click();
      await expect(frame).toHaveClass(new RegExp(dark ? "hmi-theme-light" : "hmi-theme-dark"));
      await expect(page.locator('[data-part="menu"]')).toBeVisible();
      await page.locator('[data-part="menu"] [data-action="login"]').click();
      const dialog = page.locator(".hmi-dialog");
      await expect(dialog).toBeVisible();
      const box = await dialog.boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(16 - 0.5);
      expect(box.x + box.width).toBeLessThanOrEqual(width - 16 + 0.5);
      expect(box.y).toBeGreaterThanOrEqual(16 - 0.5);
      expect(box.y + box.height).toBeLessThanOrEqual(height - 16 + 0.5);
      expect(box.width).toBeGreaterThanOrEqual(Math.min(300, width - 32));
      for (const control of await dialog.locator("button, input").all()) {
        const controlBox = await control.boundingBox();
        expect(controlBox.height).toBeGreaterThanOrEqual(44);
      }
      await page.screenshot({ path: test.info().outputPath(`login-dialog-${width}.png`) });
    });

    test("the top bar keeps the title, the alarm counter, Silence and the simulation badge in view", async ({
      page,
    }) => {
      // The widest top bar the equipment example gives: its tank drains below LT-101's limits, so the counter
      // counts alarms, a High alarm sounds and offers Silence, and the newest alarm has its row.
      await page.goto(`${EQUIPMENT}/hmi/alarms`);
      await ready(page);
      const bar = page.locator('header[data-part="top-bar"]');
      const simulation = bar.locator('[data-part="simulation"]');
      await expect(simulation).toBeVisible({ timeout: 30_000 });
      // The badge keeps its words in full, in a row of its own under the top bar's row.
      await expect(simulation).toContainText("SIMULATION");
      const count = bar.locator('[data-part="alarm-count"]');
      await expect(count).toHaveAttribute("data-count", /^[1-9]\d*$/, { timeout: 60_000 });
      const silence = bar.locator('[data-action="silence"]');
      await expect(silence).toBeVisible({ timeout: 30_000 });
      const newest = bar.locator('[data-part="alarm-newest"]');
      await expect(newest).toBeVisible({ timeout: 30_000 });
      const badge = await simulation.boundingBox();
      expect(badge.x).toBeGreaterThanOrEqual(0);
      expect(badge.x + badge.width).toBeLessThanOrEqual(width - 8 + 0.5);
      expect(badge.y).toBeGreaterThanOrEqual(56 - 0.5);
      // The counter is the mark and the number in the top bar's row; its words are its name, not shown.
      const counted = await count.boundingBox();
      expect(counted.x + counted.width).toBeLessThanOrEqual(width - 8 + 0.5);
      expect(counted.y).toBeGreaterThanOrEqual(0);
      expect(counted.y + counted.height).toBeLessThanOrEqual(56);
      await expect(count.locator(".hmi-alarm-label")).toHaveText(/^\d+ alarms?$/);
      const label = await count.locator(".hmi-alarm-label").boundingBox();
      expect(label.width, "the words are not shown").toBeLessThanOrEqual(1);
      await expect(count.locator(".hmi-alarm-number")).toBeVisible();
      // Silence stands in the row too, a finger's size, right of the counter.
      const silent = await silence.boundingBox();
      expect(silent.width).toBeGreaterThanOrEqual(44);
      expect(silent.height).toBeGreaterThanOrEqual(44);
      expect(silent.x).toBeGreaterThanOrEqual(counted.x + counted.width - 0.5);
      expect(silent.x + silent.width).toBeLessThanOrEqual(width - 8 + 0.5);
      expect(silent.y + silent.height).toBeLessThanOrEqual(56 + 0.5);
      // The newest alarm has its row under the badge's, its message ending in an ellipsis rather than the screen.
      const newer = await newest.boundingBox();
      expect(newer.x).toBeGreaterThanOrEqual(0);
      expect(newer.x + newer.width).toBeLessThanOrEqual(width + 0.5);
      expect(newer.y).toBeGreaterThanOrEqual(badge.y + badge.height - 0.5);
      // The title is in the row, before the counter.
      const title = await bar.locator(".hmi-brand").boundingBox();
      expect(title.x + title.width).toBeLessThanOrEqual(counted.x + 0.5);
      expect(await page.evaluate(measureShell)).toEqual([]);
      await page.screenshot({ path: test.info().outputPath(`top-bar-alarms-${width}.png`) });
    });

    test("an expanded trend uses the screen, keeps its text size and closes with a button of 44 px", async ({
      page,
    }) => {
      // §4 item 11 "Popups, panels and dialogs": the layer a trend expands to is drawn for the screen it is on, not
      // for the design size scaled down to a fifth, where its text is unreadable and its controls are too small.
      await page.goto(`${EQUIPMENT}/hmi/overview`);
      await ready(page);
      // The click scrolls the button into view and tries again when the live redraw has replaced it.
      const expand = page.locator('[data-object="trend"] [data-trend-action="expand"]').first();
      await expand.click();
      const layer = page.locator('[data-part="trend-expanded"]');
      await expect(layer).toBeVisible();
      const box = await layer.boundingBox();
      expect([box.x, box.y, box.width, box.height]).toEqual([0, 0, width, height]);
      const close = await layer.locator('[data-action="close"]').boundingBox();
      expect(close.width).toBeGreaterThanOrEqual(44);
      expect(close.height).toBeGreaterThanOrEqual(44);
      expect(close.x).toBeGreaterThanOrEqual(0);
      expect(close.x + close.width).toBeLessThanOrEqual(width);
      expect(close.y).toBeGreaterThanOrEqual(0);
      await expect(layer.locator("svg [data-object]").first()).toBeAttached();
      // Each live update replaces the SVG. Read one frame from the stable layer so a
      // redraw cannot detach the chart between finding it and measuring its bounds.
      const drawn = await layer.evaluate((element) => {
        const svg = element.querySelector("svg");
        const { x, y, width, height } = svg.getBoundingClientRect();
        return {
          x, y, width, height,
          scale: svg.getScreenCTM().a,
          visible: getComputedStyle(svg).visibility === "visible",
          hasTrend: !!svg.querySelector("[data-object]"),
        };
      });
      expect(drawn.visible).toBe(true);
      expect(drawn.hasTrend).toBe(true);
      expect(drawn.scale, "the trend is drawn at its own size, not scaled down").toBeGreaterThan(0.97);
      expect(drawn.width).toBeCloseTo(width - 16, 0);
      expect(drawn.height).toBeCloseTo(height - 60 - 8, 0);
      expect(drawn.y).toBeCloseTo(60, 0);
      expect(drawn.x).toBeGreaterThanOrEqual(0);
      expect(drawn.x + drawn.width).toBeLessThanOrEqual(width + 0.5);
      expect(await page.evaluate(measureShell)).toEqual([]);
      await page.screenshot({ path: test.info().outputPath(`trend-expanded-${width}.png`) });
      await layer.locator('[data-action="close"]').click();
      await expect(layer).toBeHidden();
    });

    test("a faceplate opens within the screen less its margins, its controls and header buttons at 44 px", async ({
      page,
    }) => {
      const errors = [];
      page.on("pageerror", (error) => errors.push(String(error)));
      await page.goto(PANEL);
      const popup = page.locator('[data-part="popup"]');
      await expect(popup).toBeVisible({ timeout: 30_000 });
      await expect(popup.locator('[data-object="start"]')).toBeVisible();
      const box = await popup.boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(8 - 0.5);
      expect(box.x + box.width).toBeLessThanOrEqual(width - 8 + 0.5);
      expect(box.y).toBeGreaterThanOrEqual(8 - 0.5);
      expect(box.y + box.height).toBeLessThanOrEqual(height - 8 + 0.5);
      for (const button of await popup.locator(".hmi-popup-header button").all()) {
        const buttonBox = await button.boundingBox();
        expect(buttonBox.width).toBeGreaterThanOrEqual(44);
        expect(buttonBox.height).toBeGreaterThanOrEqual(44);
      }
      // A control keeps its size: laid out again at the screen's width instead of scaled down with the drawing.
      for (const id of ["start", "stop", "reset"]) {
        const control = popup.locator(`[data-object="${id}"]`);
        if ((await control.count()) === 0) continue;
        const controlBox = await control.boundingBox();
        expect(controlBox.height, `${id} is a touch target`).toBeGreaterThanOrEqual(44);
        expect(controlBox.width).toBeGreaterThanOrEqual(44);
      }
      // The panel is the Plant library's 608 px design, wider than the popup's surface at 360 and 390 px, and is laid
      // out again for the surface's width like a page (§4 item 5): nothing of it scrolls sideways or reaches past the
      // edge, every control keeps its 44 px, and its texts keep their size.
      expect(await page.evaluate(measureShell)).toEqual([]);
      const facts = await page.evaluate(pageFacts, ".hmi-popup-surface");
      expect(facts.size[0], "the panel is laid out for the width of its surface").toBeLessThanOrEqual(facts.width);
      const outside = Object.entries(facts.objects)
        .filter(([, drawn]) => drawn.box && (drawn.box[0] < -0.5 || drawn.box[0] + drawn.box[2] > facts.width + 0.5))
        .map(([id]) => id);
      expect(outside, "the objects of the panel that lie past its surface's edge").toEqual([]);
      const small = Object.entries(facts.objects)
        .filter(([, drawn]) => drawn.hit?.touch && (drawn.hit.box[2] < 43.99 || drawn.hit.box[3] < 43.99))
        .map(([id]) => id);
      expect(small, "touch areas below 44 px").toEqual([]);
      await page.screenshot({ path: test.info().outputPath(`panel-${width}.png`) });
      await popup.locator('[data-action="close"]').click();
      await expect(popup).toBeHidden();
      expect(errors).toEqual([]);
    });
  });
}

test.describe("a phone turned sideways, 844 × 390, is a phone display too: a faceplate scrolls under its header", () => {
  test.use(phone(844, 390));

  test("a faceplate taller than the screen keeps its header in view and scrolls under it, its controls at 44 px", async ({
    page,
  }) => {
    // §4 item 9: the equipment panel is 608 × 444 px at its design and stands under a header of about 56 px, so the window
    // of 390 px cannot hold it. Drawn as designed and centred, its header and Close button left the screen.
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    await page.goto(PANEL);
    const popup = page.locator('[data-part="popup"]');
    await expect(popup).toBeVisible({ timeout: 30_000 });
    await expect(popup.locator('[data-object="start"]')).toBeVisible();
    const box = await popup.boundingBox();
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(844 + 0.5);
    // Within the screen less 16 px in all: 8 px at the top and at the bottom.
    expect(box.y).toBeGreaterThanOrEqual(8 - 0.5);
    expect(box.y + box.height).toBeLessThanOrEqual(390 - 8 + 0.5);
    const header = popup.locator(".hmi-popup-header");
    const headerBox = await header.boundingBox();
    expect(headerBox.y).toBeGreaterThanOrEqual(8 - 0.5);
    const surface = popup.locator(".hmi-popup-surface");
    await expect(surface).toHaveClass(/hmi-scroll/);
    // The body is the part that scrolls: vertically, and not sideways.
    const room = await surface.evaluate((element) => ({
      height: [element.scrollHeight, element.clientHeight],
      width: [element.scrollWidth, element.clientWidth],
    }));
    expect(room.height[0], "the panel is taller than the room under its header").toBeGreaterThan(room.height[1]);
    expect(room.width[0]).toBeLessThanOrEqual(room.width[1] + 1);
    // The controls keep their sizes: the design's 48 px buttons are laid out again, not scaled with the drawing.
    for (const id of ["start", "stop", "reset"]) {
      const controlBox = await popup.locator(`[data-object="${id}"]`).boundingBox();
      expect(controlBox.height, `${id} is a touch target`).toBeGreaterThanOrEqual(44);
      expect(controlBox.width).toBeGreaterThanOrEqual(44);
    }
    // The last button of the panel is reached by scrolling, and stands in the screen then.
    await surface.evaluate((element) => element.scrollTo(0, element.scrollHeight));
    const last = await popup.locator('[data-object="service-done"]').boundingBox();
    expect(last.y + last.height).toBeLessThanOrEqual(390 - 8 + 0.5);
    expect(last.y).toBeGreaterThanOrEqual(headerBox.y + headerBox.height - 0.5);
    await page.screenshot({ path: test.info().outputPath("panel-844x390-scrolled.png") });
    await popup.locator('[data-action="close"]').click();
    await expect(popup).toBeHidden();
    expect(errors).toEqual([]);
  });
});

test.describe("on a phone, in the language of the project", () => {
  test.use(phone(390, 844));

  test("the language list opens inside the screen and the menu's own word is translated", async ({ page }) => {
    await page.goto(`${HEATING}/hmi/overview`);
    await ready(page);
    await page.getByRole("button", { name: "Menu", exact: true }).click();
    await page.locator('[data-part="menu"] [data-action="language"]').click();
    const list = page.locator('[data-part="language-menu"]');
    await expect(list).toBeVisible();
    const box = await list.boundingBox();
    expect(box.x).toBeGreaterThanOrEqual(8 - 0.5);
    expect(box.x + box.width).toBeLessThanOrEqual(390 - 8 + 0.5);
    expect(box.y + box.height).toBeLessThanOrEqual(844 + 0.5);
    await page.screenshot({ path: test.info().outputPath("language-list-390.png") });
    await list.getByRole("menuitemradio", { name: "Svenska" }).click();
    await expect(page.getByRole("button", { name: "Meny", exact: true })).toBeVisible({ timeout: 15_000 });
  });
});

/** The sizes of a window that is no phone display (600 px wide and 480 px high or more): a small laptop and a
 * desktop, the tablet sizes of the editor's previews, a window of 600 px and one that is only just tall enough. */
/** The equipment example's tank drains below LT-101's limits, and its two alarms sound within a minute of the runtime's
 * start: the top bar has the rows it keeps from then on, which a comparison of two displays measures. */
async function alarmsSound(page) {
  await page.goto(`${EQUIPMENT}/hmi/alarms`);
  await ready(page);
  await expect(page.locator('[data-part="alarm-count"]')).toHaveAttribute("data-count", /^[2-9]\d*$/, { timeout: 120_000 });
}

/** Serves the bundles in `folder` in place of the runtime's own, for the pages loaded from now on. The result counts the
 * bundle files the page has asked for, so that a comparison that never got the old bundles does not pass for nothing. */
async function serveBundles(page, folder) {
  const served = { files: 0 };
  for (const name of ["hmi-display.js", "hmi-drawing.js"]) {
    await page.route(`**/hmi/modules/${name}`, (route) => {
      served.files += 1;
      return route.fulfill({ contentType: "text/javascript", body: fs.readFileSync(path.join(folder, name)) });
    });
  }
  return served;
}

const NO_PHONE = [
  [1280, 800],
  [1024, 768],
  [1180, 820],
  [820, 1180],
  [768, 1024],
  [600, 900],
  [900, 480],
];

test.describe("from 600 px wide and 480 px high the display is as it was", () => {
  for (const [width, height] of NO_PHONE) {
    test(`${width} × ${height}: the side bar and the page area stand where §4 item 7 puts them`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      await page.goto(`${EQUIPMENT}/hmi/overview`);
      await ready(page);
      const boxes = await page.evaluate(shellBoxes);
      // §4 item 7: the top bar is 56 px high, the side bar 232 px wide, the page area is what remains.
      expect(boxes.topBar).toEqual([0, 0, width, 56]);
      expect(boxes.navigation).toEqual([0, 56, 232, height - 56]);
      expect(boxes.main).toEqual([232, 56, width - 232, height - 56]);
      expect(boxes.surface).toEqual(boxes.main);
      // No menu button, and the tools stand in the top bar's row as before.
      await expect(page.locator(".hmi-menu-button")).toBeHidden();
      expect(boxes.language === null || boxes.language[1] + boxes.language[3] <= 56).toBe(true);
      expect(boxes.theme[1] + boxes.theme[3]).toBeLessThanOrEqual(56);
      expect(boxes.session[1] + boxes.session[3]).toBeLessThanOrEqual(56);
      // The session still ends the top bar's row, 18 px inside its right edge (§4.8 item 8), though its slot is in
      // the menu's drawer, which has no box of its own here.
      expect(boxes.session[0] + boxes.session[2]).toBeCloseTo(width - 18, 0);
      expect(await page.evaluate(() => getComputedStyle(document.querySelector('[data-part="menu"]')).display)).toBe(
        "contents",
      );
      await expect(page.locator('[data-part="menu-pages"]')).toBeHidden();
      await expect(page.locator('[data-part="top-bar"] [data-part="clock"]')).toBeVisible();
      // The counter keeps its words, not the phone display's number alone.
      await expect(page.locator('[data-part="alarm-count"] .hmi-alarm-number')).toBeHidden();
    });
  }

  // Every page of the three examples, at the sizes of the brief and the shortest window that is no phone display.
  for (const [width, height] of [
    [1280, 800],
    [1024, 768],
    [820, 1180],
    [900, 480],
  ]) {
    test(`${width} × ${height}: the document does not scroll sideways, and no page is laid out as for a phone`, async ({
      page,
      request,
    }) => {
      await page.setViewportSize({ width, height });
      const deviations = [];
      const sideways = [];
      for (const [example, base] of EXAMPLES) {
        for (const name of await pagesOf(request, base)) {
          await page.goto(`${base}/hmi/${name}`);
          await ready(page);
          const found = await page.evaluate(measureShell);
          // The page area may scroll sideways here, as it did: only a phone display never does (§4 item 5). The
          // document and the shell may not.
          const [own, surface] = [
            found.filter((problem) => !/^div\.hmi-surface scrolls sideways/.test(problem)),
            found.filter((problem) => /^div\.hmi-surface scrolls sideways/.test(problem)),
          ];
          if (own.length > 0) deviations.push({ page: `${example} / ${name}`, own });
          if (surface.length > 0) sideways.push(`${example} / ${name}: ${surface[0]}`);
          const facts = await page.evaluate(pageFacts, ".hmi-surface");
          const touch = Object.entries(facts.objects).filter(([, drawn]) => drawn.hit?.touch);
          if (touch.length > 0) deviations.push({ page: `${example} / ${name}`, touch: touch.map(([id]) => id) });
          const narrow = await page.locator('.hmi-alarm-list[data-narrow="true"]').count();
          if (narrow > 0) deviations.push({ page: `${example} / ${name}`, narrowAlarmLists: narrow });
        }
      }
      for (const description of sideways) test.info().annotations.push({ type: "page area scrolls sideways", description });
      expect(deviations).toEqual([]);
    });
  }

  // The same pages with the bundles of an older commit, served in place of the new ones: the boxes of the shell and the
  // places and sizes of the page's objects must be those of that display. The commit before the phone display is the
  // measure of §4 item 5 ("the boxes they had before the phone rules"), at every size that is no phone display; this
  // branch's base, which has the drawer, is the one the work was asked to leave unchanged, at 1280 × 800 and 1024 × 768.
  // HMI_BASE_MODULES and HMI_BRANCH_BASE_MODULES name a folder with that commit's hmi-display.js and hmi-drawing.js;
  // without one, its comparison does not run, and the numbers above stand alone.
  const BASES = [
    { what: "the display before the phone display", folder: process.env.HMI_BASE_MODULES, sizes: NO_PHONE },
    {
      what: "the display at this branch's base",
      folder: process.env.HMI_BRANCH_BASE_MODULES,
      sizes: [
        [1280, 800],
        [1024, 768],
      ],
    },
  ];
  const PAGES = [
    [EQUIPMENT, "overview"],
    [EQUIPMENT, "alarms"],
    [EQUIPMENT, "cards"],
    [TANK, "overview"],
    [TANK, "alarms"],
    [HEATING, "overview"],
    [HEATING, "settings"],
    [HEATING, "simulation"],
    [HEATING, "trends"],
  ];
  /** What a window shows that does not depend on the live values: the shell's boxes and, of each object, where it is
   * and, of those that draw a frame, how large. */
  const FRAMED = /hmi-(panel|group|table|trend|alarm-list|event-log|value|status|text)\b/;
  async function shown(page) {
    const result = [];
    for (const [origin, name] of PAGES) {
      await page.goto(`${origin}/hmi/${name}`);
      await ready(page);
      await page.waitForTimeout(1000); // the live values come with the first polls
      const facts = await page.evaluate(pageFacts, ".hmi-surface");
      result.push({
        page: `${origin}/${name}`,
        shell: await page.evaluate(shellBoxes),
        scale: facts.scale,
        size: facts.size,
        scrolls: facts.scrolls,
        objects: Object.fromEntries(
          Object.entries(facts.objects).map(([id, drawn]) => [
            id,
            {
              transform: drawn.transform,
              touch: drawn.hit?.touch === true,
              hit: drawn.hit !== null,
              box: FRAMED.test(drawn.kind) ? (drawn.box?.map(Math.round) ?? null) : null,
            },
          ]),
        ),
      });
    }
    return result;
  }
  for (const { what, folder, sizes } of BASES) {
    for (const [width, height] of sizes) {
      test(`${width} × ${height}: the shell's and the pages' boxes equal those of ${what}`, async ({ page }) => {
        test.skip(!folder, `the bundles of ${what} are not named`);
        test.setTimeout(300_000);
        await page.setViewportSize({ width, height });
        await alarmsSound(page);
        const now = await shown(page);
        const served = await serveBundles(page, folder);
        const before = await shown(page);
        expect(served.files, "the old bundles were loaded").toBeGreaterThan(0);
        expect(now).toEqual(before);
      });
    }
  }
});

test.describe("a popup that the window holds is as it was", () => {
  // The same panel with the bundles of the commit before the phone display: a popup that fits the window, as it does
  // at these sizes (608 × 444 px and a header of about 56 px in a window at least 600 px wide and 560 px high), is drawn in
  // the boxes that display drew it in, and not laid out to scroll.
  const base = process.env.HMI_BASE_MODULES;
  for (const [width, height] of [
    [1280, 800],
    [1024, 768],
    [820, 1180],
    [768, 1024],
    [600, 900],
  ]) {
    test(`${width} × ${height}: the faceplate's boxes equal those of the display before the phone display`, async ({
      page,
    }) => {
      test.skip(!base, "HMI_BASE_MODULES names the bundles of the commit before the phone display");
      await page.setViewportSize({ width, height });
      await page.goto(PANEL);
      await expect(page.locator('[data-part="popup"] [data-object="start"]')).toBeVisible({ timeout: 30_000 });
      const now = await page.evaluate(popupBoxes);
      expect(now.scrolls).toBe(false);
      const served = await serveBundles(page, base);
      await page.goto(PANEL);
      await expect(page.locator('[data-part="popup"] [data-object="start"]')).toBeVisible({ timeout: 30_000 });
      expect(served.files, "the old bundles were loaded").toBeGreaterThan(0);
      expect(now).toEqual(await page.evaluate(popupBoxes));
    });
  }
});

test.describe("what the phone display looks like, for the eye", () => {
  // Rendered proof (AGENTS.md): the shots the lane keeps, in both examples with languages and alarms.
  const SCREENS = [
    [360, 800],
    [390, 844],
    [844, 390],
    [820, 1180],
    [1024, 768],
    [1280, 800],
  ];
  for (const [width, height] of SCREENS) {
    test(`${width} × ${height}: closed, with the menu open, and with a panel open`, async ({ browser }) => {
      const context = await browser.newContext({ ...phone(width, height), isMobile: width < 900 });
      const page = await context.newPage();
      await page.goto(`${EQUIPMENT}/hmi/overview`);
      await ready(page);
      await expect(page.locator('[data-part="simulation"]')).toBeVisible({ timeout: 30_000 });
      // Alarms need time to annunciate in the example; the shots show them when they have.
      await page.locator('[data-part="alarm-count"][data-count]').waitFor({ timeout: 60_000 }).catch(() => undefined);
      await page.waitForTimeout(2500); // the live values come with the first polls
      await page.screenshot({ path: test.info().outputPath(`equipment-${width}x${height}-closed.png`) });
      const menu = page.getByRole("button", { name: "Menu", exact: true });
      if (await menu.isVisible()) {
        await menu.click();
        await expect(page.locator('[data-part="menu"]')).toBeVisible();
        await page.screenshot({ path: test.info().outputPath(`equipment-${width}x${height}-menu.png`) });
        await menu.click();
      }
      await page.goto(PANEL);
      await expect(page.locator('[data-part="popup"]')).toBeVisible({ timeout: 30_000 });
      await page.waitForTimeout(2500);
      await page.screenshot({ path: test.info().outputPath(`equipment-${width}x${height}-panel.png`) });
      await context.close();
    });
  }

  for (const [example, base] of [
    ["tank-level", TANK],
    ["room-heating", HEATING],
  ]) {
    test(`${example} at 390 × 844: closed, and with the menu open`, async ({ browser }) => {
      const context = await browser.newContext(phone(390, 844));
      const page = await context.newPage();
      await page.goto(`${base}/hmi/overview`);
      await ready(page);
      await page.waitForTimeout(2500);
      await page.screenshot({ path: test.info().outputPath(`${example}-390x844-closed.png`) });
      await page.getByRole("button", { name: "Menu", exact: true }).click();
      await page.screenshot({ path: test.info().outputPath(`${example}-390x844-menu.png`) });
      await context.close();
    });
  }

  test("the equipment example's alarm list at 360 × 800", async ({ browser }) => {
    const context = await browser.newContext(phone(360, 800));
    const alarms = await context.newPage();
    await alarms.goto(`${EQUIPMENT}/hmi/alarms`);
    await ready(alarms);
    await alarms.locator('[data-part="alarm-count"][data-count]').waitFor({ timeout: 60_000 }).catch(() => undefined);
    await alarms.screenshot({ path: test.info().outputPath("equipment-alarms-360x800.png") });
    await context.close();
  });

  for (const width of [360, 390]) {
    test(`every page of the three examples at ${width} px wide, on a screen tall enough to show all of it`, async ({
      browser,
      request,
    }) => {
      // The page area scrolls inside the display's fixed frame, so a tall screen is how a whole page is seen at once.
      const context = await browser.newContext({ ...phone(width, 2400), deviceScaleFactor: 1 });
      const page = await context.newPage();
      for (const [example, base] of EXAMPLES) {
        for (const name of await pagesOf(request, base)) {
          await page.goto(`${base}/hmi/${name}`);
          await ready(page);
          await page.waitForTimeout(2500);
          await page.screenshot({ path: test.info().outputPath(`page-${example.replace(" ", "-")}-${name}-${width}.png`) });
        }
      }
      await context.close();
    });
  }
});
