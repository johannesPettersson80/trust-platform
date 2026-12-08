// The Web IDE's light and dark theme (specification 11, "Unified Web IDE editor save contract"): every
// entry of the completion list, the selected one too, reads. On a tank-level runtime of its own
// (serve-example.mjs, fixture web-ide); the test makes a file of its own at the project's top and
// deletes it.
import { expect, test } from "@playwright/test";

const IDE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}/ide`;
// WCAG 2.2, success criterion 1.4.3: text of normal size stands at a contrast of 4.5:1 or more.
const MINIMUM_CONTRAST = 4.5;

/** Opens the IDE and waits until it has started. */
async function start(page) {
  await page.goto(IDE, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Creates a file in the project's folder with the New File action; the IDE opens it. */
async function createFile(page, name) {
  await page.locator("#newFileBtn").click();
  await page.locator("#inputModalField").fill(name);
  await page.locator("#inputModalOk").click();
  await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${name}`);
}

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) => apiJson(path, { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

/** A colour that the browser computed, `rgb(...)` or `rgba(...)`, as [red, green, blue, alpha]. */
function parseColour(text) {
  const parts = text.match(/[\d.]+/g).map(Number);
  return [parts[0], parts[1], parts[2], parts.length > 3 ? parts[3] : 1];
}

/** The opaque colour that `top` gives over the opaque colour `under`. */
function over(top, under) {
  return [0, 1, 2].map((i) => top[i] * top[3] + under[i] * (1 - top[3])).concat(1);
}

/** The relative luminance of an opaque sRGB colour (WCAG 2.2). */
function luminance([red, green, blue]) {
  const linear = (channel) => {
    const value = channel / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
}

/** The contrast ratio of two opaque colours (WCAG 2.2). */
function contrast(first, second) {
  const [lighter, darker] = [luminance(first), luminance(second)].sort((a, b) => b - a);
  return (lighter + 0.05) / (darker + 0.05);
}

/** The computed colours of the completion list, of its selected entry and of another entry. */
function entryColours(page) {
  return page.evaluate(() => {
    const widget = document.querySelector(".suggest-widget.visible");
    const colours = (row) => ({
      background: getComputedStyle(row).backgroundColor,
      label: getComputedStyle(row.querySelector(".label-name")).color,
      match: getComputedStyle(row.querySelector(".label-name .highlight")).color,
    });
    return {
      list: getComputedStyle(widget).backgroundColor,
      selected: colours(widget.querySelector(".monaco-list-row.focused")),
      other: colours(widget.querySelector(".monaco-list-row:not(.focused)")),
    };
  });
}

test("every completion entry, the selected one too, reads at 4.5:1 or more in the light and the dark theme", async ({ page }) => {
  const path = "theme-probe.st";
  await start(page);
  await createFile(page, path);
  try {
    await page.evaluate(() => {
      state.editorView.setValue("PROGRAM ThemeProbe\nVAR\n  counter : INT;\n  count_max : INT;\nEND_VAR\n\nEND_PROGRAM");
    });
    for (const theme of ["light", "dark"]) {
      if (theme === "dark") {
        await page.locator("#themeToggle").click();
      }
      await expect(page.locator("body")).toHaveAttribute("data-theme", theme);
      await page.evaluate(() => {
        state.editorView.setPosition({ lineNumber: 6, column: 1 });
        state.editorView.focus();
      });
      await page.keyboard.type("cou");
      // The list's first entry is selected, whichever it is; the typed letters are the matches of each.
      const rows = page.locator(".suggest-widget.visible .monaco-list-row");
      await expect(rows.nth(1).locator(".label-name .highlight").first()).toBeVisible({ timeout: 15_000 });
      await expect(rows.and(page.locator(".focused"))).toHaveCount(1);

      const colours = await entryColours(page);
      const list = parseColour(colours.list);
      // Until 7 December 2026 (checklist G493) the light theme's selected entry showed white text and
      // light-blue matches on its light teal background, and the dark theme's matches stood at 4.1:1
      // on the list and 2.8:1 on the selection.
      for (const entry of ["selected", "other"]) {
        const background = over(parseColour(colours[entry].background), list);
        for (const part of ["label", "match"]) {
          const ratio = contrast(parseColour(colours[entry][part]), background);
          console.log(`${theme} ${entry} ${part}: ${ratio.toFixed(2)}:1`);
          expect(ratio, `${theme} ${entry} ${part} ${JSON.stringify(colours)}`).toBeGreaterThanOrEqual(MINIMUM_CONTRAST);
        }
      }
      await page.locator(".suggest-widget.visible").screenshot({ path: test.info().outputPath(`selected-entry-${theme}.png`) });

      await page.keyboard.press("Escape");
      await page.keyboard.press("Backspace");
      await page.keyboard.press("Backspace");
      await page.keyboard.press("Backspace");
    }
  } finally {
    await api(page, "/api/ide/fs/delete", { path });
  }
});
