// What the phone display's specs measure (specification 39, §4 items 5 and 11; §19.2 "Phone display"): the
// examples and the sizes they run on, the functions that run inside the page (page.evaluate sends each one's
// source, so each stands alone and uses only the page's globals), and what is read of the runtime's answers.
import { expect } from "@playwright/test";

const port = (name, fallback) => Number(process.env[name] || fallback);
export const EQUIPMENT = `http://127.0.0.1:${port("HMI_SCREEN_EQUIPMENT_PORT", 18481)}`;
export const TANK = `http://127.0.0.1:${port("HMI_SCREEN_WEB_PORT", 18480)}`;
export const HEATING = `http://127.0.0.1:${port("HMI_SCREEN_ROOM_HEATING_PORT", 18486)}`;
/** The equipment example on a runtime of its own, whose alarms the specs acknowledge. */
export const ACKNOWLEDGING = `http://127.0.0.1:${port("HMI_SCREEN_ALARM_ACTIONS_PORT", 18487)}`;
/** The examples the specs run on: the equipment example has a trend and the alarm list, the tank-level example a
 * trend, an alarm list and every kind of control, room heating a page of trends, settings and many symbols. */
export const EXAMPLES = [
  ["equipment", EQUIPMENT],
  ["tank level", TANK],
  ["room heating", HEATING],
];
/** The faceplate of the equipment example's first pump, opened by a link (§11.2). */
export const PANEL = `${EQUIPMENT}/hmi?instance=Main.P101`;
/** The shell's sizes (§4 item 7): the top bar's height and the side bar's width. */
export const TOP_BAR = 56;
export const SIDE_BAR = 232;
/** The page's margin on a phone display (§4 item 5) and the least size of a touch area. */
export const MARGIN = 16;
export const TOUCH = 44;
/** The phone displays the specs run on: a small and a usual phone held upright, and one held sideways. */
export const PHONES = [
  [360, 800],
  [390, 844],
  [844, 390],
];

/** A phone's screen: its size, a pixel density of 2, touch input and a mobile window. */
export const phone = (width, height) => ({
  viewport: { width, height },
  deviceScaleFactor: 2,
  isMobile: true,
  hasTouch: true,
});

/** The components an operator touches (§4 item 5, "Touch areas"). */
export const CONTROLS = [
  "button",
  "pulse-button",
  "switch",
  "selector",
  "mode-selector",
  "slider",
  "numeric-input",
  "setpoint",
  "page-button",
];

/** Whether the display counts an object as a touch target (§4 item 5): a control, or an object with a click or a
 * panel to open. A placed panel opens nothing. */
export function isTouchTarget(object) {
  const click = Object.keys(object.click ?? {}).some((key) => key !== "instance");
  const opensPanel = object.type !== "faceplate" && typeof object.faceplate === "string" && object.faceplate !== "";
  return CONTROLS.includes(object.type) || click || opensPanel;
}

/** Waits until the page's first object is drawn. */
export async function ready(page) {
  await expect(page.locator(".hmi-surface [data-object]").first()).toBeAttached({ timeout: 30_000 });
}

/** The box of an element, once it has one: the display draws a panel again when its first live values come, and an
 * element of the drawing before has none then. */
export async function boxOf(locator) {
  let box = null;
  await expect
    .poll(async () => (box = await locator.boundingBox()), { message: "the element has a box" })
    .not.toBeNull();
  return box;
}

/** The pages of an example, as its own navigation lists them. */
export async function pagesOf(request, base) {
  const answer = await request.get(`${base}/api/hmi/page`);
  expect(answer.ok()).toBe(true);
  return (await answer.json()).navigation.map((entry) => entry.name);
}

/** A page's model and the screen's design size, as the runtime answers for the link `/hmi/<name>`. */
export async function modelOf(request, base, name) {
  const answer = await request.get(`${base}/api/hmi/page?link=${encodeURIComponent(`/hmi/${name}`)}`);
  expect(answer.ok(), `the runtime answers for ${name}`).toBe(true);
  const data = await answer.json();
  return { objects: data.page.model.object, pipes: data.page.model.pipe ?? [], design: data.screen.size };
}

/** The panel or group of the page that holds an object wholly, the smallest of them: the layout lays out a
 * container's objects inside it (§4 item 5, "Blocks"). */
export function holderOf(objects, object) {
  const area = (item) => item.size[0] * item.size[1];
  const inside = (outer, inner) =>
    inner.at[0] >= outer.at[0] &&
    inner.at[1] >= outer.at[1] &&
    inner.at[0] + inner.size[0] <= outer.at[0] + outer.size[0] &&
    inner.at[1] + inner.size[1] <= outer.at[1] + outer.size[1];
  return objects
    .filter((other) => (other.type === "panel" || other.type === "group") && other.id !== object.id)
    .filter((other) => inside(other, object) && area(object) < area(other))
    .sort((first, second) => area(first) - area(second))[0];
}

/** Everything of the shell that reaches past the screen's edge, and every surface or scroll container that
 * scrolls sideways. Runs in the page. Drawn content is measured by the surface that holds it. */
export function measureShell() {
  const problems = [];
  const width = window.innerWidth;
  const root = document.documentElement;
  if (root.scrollWidth > width) problems.push(`the document scrolls sideways (${root.scrollWidth} > ${width})`);
  const name = (element) =>
    `${element.tagName.toLowerCase()}.${String(element.className).split(" ")[0]}` +
    (element.getAttribute("data-part") ? `[${element.getAttribute("data-part")}]` : "");
  const surfaces = ".hmi-surface, .hmi-popup-surface";
  for (const element of document.querySelectorAll("#hmi *")) {
    const style = getComputedStyle(element);
    if (style.display === "none" || style.display === "contents" || style.visibility === "hidden") continue;
    // A block that scrolls sideways: a scroll container whose content is wider than it is.
    if (
      !element.matches(surfaces) &&
      (style.overflowX === "auto" || style.overflowX === "scroll") &&
      element.scrollWidth > element.clientWidth + 1
    )
      problems.push(`${name(element)} scrolls sideways (${element.scrollWidth} > ${element.clientWidth})`);
    if (element.closest(`${surfaces}, svg`)) continue;
    const box = element.getBoundingClientRect();
    if (box.width === 0 && box.height === 0) continue;
    if (box.left < -0.5 || box.right > width + 0.5)
      problems.push(`${name(element)} lies at ${Math.round(box.left)}..${Math.round(box.right)} of ${width}`);
  }
  for (const surface of document.querySelectorAll(surfaces)) {
    if (surface.scrollWidth > surface.clientWidth + 1)
      problems.push(`${name(surface)} scrolls sideways (${surface.scrollWidth} > ${surface.clientWidth})`);
  }
  const bar = document.querySelector(".hmi-topbar");
  if (bar && bar.scrollWidth > bar.clientWidth + 1)
    problems.push(`the top bar's content is wider than it is (${bar.scrollWidth} > ${bar.clientWidth})`);
  return problems;
}

/** The boxes of an open popup's parts, as numbers, in the page, and whether its surface is laid out to scroll. */
export function popupBoxes() {
  const rect = (selector) => {
    const element = document.querySelector(selector);
    if (!element) return null;
    const box = element.getBoundingClientRect();
    return [box.x, box.y, box.width, box.height].map((value) => Math.round(value * 100) / 100);
  };
  return {
    popup: rect('[data-part="popup"]'),
    header: rect(".hmi-popup-header"),
    surface: rect(".hmi-popup-surface"),
    close: rect('[data-action="close"]'),
    scrolls: document.querySelector(".hmi-popup-surface")?.classList.contains("hmi-scroll") ?? null,
  };
}

/** The boxes of the shell's parts, as numbers, in the page. */
export function shellBoxes() {
  const rect = (selector) => {
    const element = document.querySelector(selector);
    if (!element) return null;
    const style = getComputedStyle(element);
    if (style.display === "none" || style.visibility === "hidden") return null;
    const box = element.getBoundingClientRect();
    return [box.x, box.y, box.width, box.height].map((value) => Math.round(value * 100) / 100);
  };
  // What does not depend on the live values: the bars and the page area, and what stands at the ends of the top
  // bar. The alarm counter and the clock change their words as the plant runs.
  return {
    topBar: rect(".hmi-topbar"),
    navigation: rect('[data-part="navigation"]'),
    main: rect(".hmi-main"),
    surface: rect(".hmi-surface"),
    brand: rect(".hmi-brand"),
    simulation: rect('[data-part="simulation"]'),
    language: rect(".hmi-language-button"),
    theme: rect('[data-action="theme"]'),
    session: rect('[data-part="session"]'),
  };
}

/**
 * What a page's drawing holds, in the pixels of its layout (the drawing's scale divided out): for each object the
 * box of its drawing, the touch area where it has one, the sizes of its texts, its class and its place. None of
 * them depends on the live values. `root` is the selector of the surface or popup surface. Runs in the page.
 */
export function pageFacts(root) {
  const holder = document.querySelector(root);
  const svg = holder?.querySelector("svg");
  if (!holder || !svg) return null;
  const scale = svg.getScreenCTM().a;
  const origin = svg.getBoundingClientRect();
  const round = (value) => Math.round(value * 100) / 100;
  const layout = (rect) =>
    [rect.left - origin.left, rect.top - origin.top, rect.width, rect.height].map((value) => round(value / scale));
  const objects = {};
  for (const element of svg.querySelectorAll("g[data-object]")) {
    const id = element.getAttribute("data-object");
    if (element.getAttribute("data-hidden") === "true" || id in objects) continue;
    const hit = element.querySelector(':scope > [data-part="hit"]');
    // The drawing's box: what the object's parts cover, without the touch area.
    const parts = [...element.children]
      .filter((child) => child !== hit)
      .map((child) => child.getBoundingClientRect())
      .filter((rect) => rect.width > 0 || rect.height > 0);
    const left = Math.min(...parts.map((rect) => rect.left));
    const top = Math.min(...parts.map((rect) => rect.top));
    const drawn =
      parts.length > 0
        ? layout({
            left,
            top,
            width: Math.max(...parts.map((rect) => rect.right)) - left,
            height: Math.max(...parts.map((rect) => rect.bottom)) - top,
          })
        : null;
    const sizes = new Set();
    const samples = {};
    for (const text of element.querySelectorAll("text")) {
      const matrix = text.getScreenCTM();
      // Not the page's words: the lettering of a symbol is part of its drawing and scales with it, and the glyph
      // of Acknowledge or of a page button is an icon. A quarter turn swaps the matrix's axes, so a text's scale
      // is the length of a column.
      if (!matrix || text.closest('[data-part="symbol"], [data-alarm-action], [data-part$="-page"]')) continue;
      // A placed panel is drawn at the scale of its card (§8.9 item 4) on a page as designed, and at scale 1 on a
      // phone display: its texts are measured at the panel's own scale.
      const placed = text.closest("svg[data-placed]");
      const [, , across, down] = placed ? placed.getAttribute("viewBox").split(" ").map(Number) : [0, 0, 1, 1];
      const own = placed ? Math.min(placed.getAttribute("width") / across, placed.getAttribute("height") / down) : 1;
      const size = round((parseFloat(getComputedStyle(text).fontSize) * Math.hypot(matrix.a, matrix.b)) / scale / own);
      sizes.add(size);
      samples[size] ??= (text.textContent ?? "").slice(0, 24); // a text of that size, for the message of a deviation
    }
    objects[id] = {
      kind: element.getAttribute("class") ?? "",
      transform: element.getAttribute("transform"),
      box: drawn,
      hit: hit ? { touch: hit.getAttribute("data-touch") === "true", box: layout(hit.getBoundingClientRect()) } : null,
      sizes: [...sizes].sort((first, second) => first - second),
      samples,
    };
  }
  return {
    scale: round(scale),
    width: holder.clientWidth,
    size: [Number(svg.getAttribute("width")), Number(svg.getAttribute("height"))],
    scrolls: holder.classList.contains("hmi-scroll"),
    objects,
  };
}

/** The alarm list's rows as numbers, in the pixels of the page. Runs in the page. */
export function alarmRows() {
  const svg = document.querySelector(".hmi-surface svg");
  const origin = svg.getBoundingClientRect();
  const box = (element) => {
    const rect = element.getBoundingClientRect();
    return [rect.left - origin.left, rect.top - origin.top, rect.width, rect.height].map(
      (value) => Math.round(value * 100) / 100,
    );
  };
  const list = svg.querySelector(".hmi-alarm-list");
  const part = (row, selector) => (row.querySelector(selector) ? box(row.querySelector(selector)) : null);
  // A tab, a filter or a page button: its pill, which is its first part, and its invisible touch area.
  const pill = (group) => ({ pill: box(group.firstElementChild), tap: part(group, '[data-part="tap-target"]') });
  return {
    narrow: list?.getAttribute("data-narrow") === "true",
    box: list ? box(list.querySelector("rect")) : null,
    tabs: [...svg.querySelectorAll('[data-part="alarm-tab"]')].map(pill),
    filters: [...svg.querySelectorAll('[data-part="alarm-filter"]')].map(pill),
    pages: [...svg.querySelectorAll('[data-part="alarm-page"]')].map(pill),
    rows: [...svg.querySelectorAll('[data-part="alarm-row"]')].map((row) => ({
      alarm: row.getAttribute("data-alarm"),
      box: box(row.querySelector("rect")),
      lines: [...row.querySelectorAll('[data-part="alarm-line"]')].map((line) => ({
        line: line.getAttribute("data-line"),
        columns: [...line.querySelectorAll("text")].map((text) => text.getAttribute("data-column")),
        box: box(line),
      })),
      mark: part(row, '[data-part="priority-mark"]'),
      target: part(row, '[data-part="acknowledge-target"]'),
    })),
  };
}

/** The sizes of each object's texts on a page drawn as designed: on a window whose page area holds the screen's
 * design size, so that the page is not laid out again. The reference for "its texts keep their size". */
export async function designSizes(browser, base, name, design) {
  const context = await browser.newContext({
    viewport: { width: design[0] + SIDE_BAR + 40, height: design[1] + TOP_BAR + 40 },
    locale: "en-US",
    timezoneId: "UTC",
  });
  try {
    const page = await context.newPage();
    await page.goto(`${base}/hmi/${name}`);
    await ready(page);
    await page.waitForTimeout(2500); // the live values come with the first polls
    const facts = await page.evaluate(pageFacts, ".hmi-surface");
    expect(facts.scrolls, `${name} is drawn as designed, not laid out again`).toBe(false);
    return Object.fromEntries(Object.entries(facts.objects).map(([id, object]) => [id, object.sizes]));
  } finally {
    await context.close();
  }
}
