// A caption on a phone display ends where the layout measured it, also in a browser that hints its text
// (specification 39, §4 item 5 "Texts"; §14.5 item 6). The layout wraps a text and sizes its box with the font's own
// advance widths, so the drawing has to set the text at those advances. A browser that hints its text and sets
// letters only at whole pixels (Chromium with full hinting at a scale of 1: the headless browser of these tests, a
// desktop window at 100 %) rounds every advance to a pixel. A 14 px caption is then drawn up to 6 % wider than it was
// measured, and a line that fills its room reaches past the page's 16 px margin.
//
// That is the bug this test catches: a caption drawn past the margins. It launches the browser with full hinting
// itself, so that it catches the bug whatever the machine's own default is. The caption is the note of room heating's
// settings page, "The heating sequence's own settings, when room heating starts and the pump's overrun, are in its
// panel's Settings on the Overview." (14 px, weight 500). Worked out from the font's units (2,048 to the em, §14.2)
// at 14 px:
// - 360 × 800: the text is 360 − 2 × 16 = 328 px wide. Its lines are "The heating sequence's own settings, when"
//   (295.0 px), "room heating starts and the pump's overrun, are" (47 letters of 47,338 units in all: 47,338 / 2,048
//   × 14 = 323.6 px; the next word, "in", would make it 339.3) and "in its panel's Settings on the Overview."
//   (260.2 px). With rounded advances they are drawn 314, 339 and 274 px wide, and the note ends at 16 + 339 = 355,
//   where the margin is at 344.
// - 844 × 390, a phone held sideways (390 px is below 480): the text is 844 − 32 = 812 px wide. Its lines are "The
//   heating ... Settings on" (789.3 px) and "the Overview." (93.2 px); rounded, they are 835 and 97 px, and the note
//   lies at 15..851 where the margin is at 828.
// With `text-rendering: geometricPrecision` (drawing/tokens.ts) the browser keeps the font's advances: each line is as
// wide as the font says less what kerning takes (about 1 px a line), and the note stays within the margins.
import { chromium, expect, test } from "@playwright/test";
import { HEATING, MARGIN, pageFacts, phone, ready } from "./phone-measure.mjs";

/** A measure is rounded to a pixel, and the letters of a hinted line start up to a pixel before their origin. */
const ABOUT = 1;
/** What kerning takes from the widest line at most, in px: the font's advances are those of the letters alone. */
const KERNING = 5;
/** What the drawing of one line is rounded by when a browser rounds advances, at the least, in px. */
const ROUNDING = 5;
/** The line of the note that is the widest at 360 px, which the width of the page area allows (§4 item 5). */
const LINE = "room heating starts and the pump's overrun, are";

/** Each window and the width of the note's widest line by the font's advances (worked out above). */
const WINDOWS = [
  [360, 800, 323.6],
  [844, 390, 789.3],
];

/** The width of a line of 14 px, weight 500 text as the page's drawing sets it, with `auto` text rendering and with
 * `geometricPrecision`: what the browser rounds. Runs in the page. */
function drawnWidths(line) {
  const svg = document.querySelector(".hmi-surface svg");
  const widths = {};
  for (const mode of ["auto", "geometricPrecision"]) {
    const probe = document.createElementNS("http://www.w3.org/2000/svg", "text");
    probe.setAttribute("font-size", "14");
    probe.setAttribute("font-weight", "500");
    probe.style.textRendering = mode;
    probe.textContent = line;
    svg.append(probe);
    widths[mode] = probe.getBoundingClientRect().width;
    probe.remove();
  }
  return widths;
}

for (const [width, height, widest] of WINDOWS) {
  test(`a caption stays within the margins in a browser with full hinting, ${width} × ${height}`, async () => {
    const browser = await chromium.launch({
      executablePath: process.env.CHROMIUM || undefined,
      args: ["--no-sandbox", "--font-render-hinting=full"],
    });
    try {
      const context = await browser.newContext({ ...phone(width, height), locale: "en-US", timezoneId: "UTC" });
      const page = await context.newPage();
      await page.goto(`${HEATING}/hmi/settings`);
      await ready(page);
      // The font is Inter, loaded: the widths below are its advances, not a fallback font's.
      await page.evaluate(async () => {
        await document.fonts.load("500 14px Inter");
        await document.fonts.ready;
      });
      const probe = await page.evaluate(drawnWidths, LINE);
      test.skip(
        probe.auto - probe.geometricPrecision < ROUNDING,
        `this browser rounds no advances (${probe.auto} px, ${probe.geometricPrecision} px unrounded): nothing to lose`,
      );
      const facts = await page.evaluate(pageFacts, ".hmi-surface");
      expect(facts.size[0], `the page is laid out for the screen's ${width} px`).toBe(width);
      const note = facts.objects["heating-note"];
      expect(note?.box, "the settings page draws its note").toBeTruthy();
      const [left, , across] = note.box;
      expect(left, `the note starts at ${left}, the margin is at ${MARGIN}`).toBeGreaterThanOrEqual(MARGIN - ABOUT);
      expect(
        left + across,
        `the note ends at ${left + across}, the margin is at ${width - MARGIN}`,
      ).toBeLessThanOrEqual(width - MARGIN + ABOUT);
      // As wide as the font's advances make its widest line, less what kerning takes.
      expect(across, `the note is ${across} px wide, the font says ${widest}`).toBeGreaterThan(widest - KERNING);
      expect(across, `the note is ${across} px wide, the font says ${widest}`).toBeLessThan(widest + ABOUT);
      await page.screenshot({ path: test.info().outputPath(`note-${width}x${height}.png`) });
    } finally {
      await browser.close();
    }
  });
}
