import * as assert from "assert";
import * as crypto from "crypto";
import * as fs from "fs";
import * as path from "path";

import { fitWidth, textWidth } from "../../hmiBuilder/drawing/format";
import { FONT_SHA256 } from "../../hmiBuilder/drawing/fontMetrics";
import { tokensCss } from "../../hmiBuilder/drawing/tokens";

// Specification 39, §14.1 item 4 and §14.2: the drawing measures every text with the widths of the
// font it ships, so a text of any words and any length is laid out where it really ends.

const ROOT = path.resolve(__dirname, "../../../../..");

suite("HMI drawing: text measurement", () => {
  test("a text is as wide as its letters in the shipped font, not as its letter count", () => {
    assert.ok(
      textWidth("WWWW", 14) > 2 * textWidth("iiii", 14),
      `W ${textWidth("WWWW", 14)}, i ${textWidth("iiii", 14)}`,
    );
    // Inter's "%" is nearly a full em wide.
    assert.ok(textWidth("62 %", 14) > 30, String(textWidth("62 %", 14)));
  });

  test("a heavier weight is wider, as the font is", () => {
    assert.ok(
      textWidth("Running", 14, 700) > textWidth("Running", 14, 400),
      `${textWidth("Running", 14, 700)} > ${textWidth("Running", 14, 400)}`,
    );
  });

  test("letters outside the table are measured wide rather than narrow, so they never overflow unseen", () => {
    assert.ok(textWidth("運転中", 14) >= 3 * 14 * 0.95, String(textWidth("運転中", 14)));
  });

  test("a text cut to fit ends with … and fits", () => {
    const cut = fitWidth("Fuera de servicio", 80, 14);
    assert.ok(cut.endsWith("…"), cut);
    assert.ok(textWidth(cut, 14) <= 80, `${cut}: ${textWidth(cut, 14)}`);
    assert.strictEqual(fitWidth("Open", 80, 14), "Open");
  });

  test("the widths belong to the font the HMI ships, and the text keeps them at every size", () => {
    const font = fs.readFileSync(path.join(ROOT, "editors/vscode/media/fonts/InterVariable.woff2"));
    assert.strictEqual(
      crypto.createHash("sha256").update(font).digest("hex"),
      FONT_SHA256,
      "the font changed; run scripts/build-font-metrics.py",
    );
    // Optical sizing would change the widths with the size; the HMI keeps the text's shapes.
    assert.match(tokensCss({}), /\.hmi-page \{[^}]*font-optical-sizing: none/);
  });

  test("the drawing keeps the font's own advances, whatever hinting the browser applies", () => {
    // A browser that hints its text and sets letters only at whole pixels (Chromium with full hinting at a scale
    // of 1: a headless browser, a desktop window at 100 %) rounds every advance to a pixel. The room-heating
    // settings note's line "room heating starts and the pump's overrun, are" has 47 letters of 47,338 font units
    // in all, 47,338 / 2,048 em = 323.6 px at 14 px: it fits the 328 px of a 360 px phone, and the next word, "in",
    // does not (339.3 px). Drawn with rounded advances the line is 339 px and reaches past the page's margin
    // (16..355 of 344). `geometricPrecision` keeps the unrounded advances, as measured.
    assert.match(tokensCss({}), /\.hmi-page \{[^}]*text-rendering: geometricPrecision/);
  });
});
