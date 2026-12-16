import * as assert from "assert";

import { startDisplay, type PageData } from "../../hmiBuilder/display/runtimeDisplay";
import { isPhoneSize, PHONE_QUERY } from "../../hmiBuilder/display/shell";
import { click, drawing, Host, openedWith, settle } from "./hmiDisplayHost";

const { JSDOM } = require("jsdom") as { JSDOM: new (html: string) => any };

// Specification 39, §4 item 11: below 600 px wide the side bar and the tabs are not shown. A menu
// button at the start of the top bar opens a drawer over the page, which lists the pages and holds
// the top bar's tools; the alarm counter, Silence and the simulation badge stay in view. jsdom
// lays nothing out, so these tests prove the parts, their names and what opens and closes the
// drawer; the browser tests (scripts/hmi-screen-tests, phone-layout.spec.mjs) prove the layout.

const NAVIGATION = [
  { name: "overview", title: "Overview", icon: "overview" },
  { name: "alarms", title: "Alarms", icon: "alarm" },
  { name: "utilities", title: "Utilities", group: "Plant" },
  { name: "zeta", title: "Zeta" },
];

const BAR = { title: "Feed station", clock: true, alarms: true, user: true, page_title: true };

function data(screen: Partial<NonNullable<PageData["screen"]>> = {}, navigation = NAVIGATION): PageData {
  return {
    screen: {
      size: [1280, 720],
      theme: "dark",
      top_bar: BAR,
      navigation: { style: "side", position: "left" },
      ...screen,
    },
    language: "en",
    languages: [
      { tag: "en", name: "English" },
      { tag: "sv", name: "Svenska" },
    ],
    pages: navigation.map((page) => page.name),
    navigation,
    bundle: "v1",
    page: {
      name: "alarms",
      model: {
        title: "Alarms",
        object: [
          {
            id: "pump",
            type: "value",
            at: [40, 120],
            size: [200, 96],
            rotation: 0,
            label: "Pump",
            bind: { value: { path: "Main.P101.Speed", direction: "read" } },
            click: { popup: "pump" },
          },
        ],
        pipe: [],
      },
    },
    errors: [],
  };
}

/** A media query of the window: it matches or not, and tells its listener when that changes. */
class FakeQuery {
  private listeners: Array<() => void> = [];
  constructor(public matches: boolean) {}
  addEventListener(_type: string, listener: () => void): void {
    this.listeners.push(listener);
  }
  removeEventListener(_type: string, listener: () => void): void {
    this.listeners = this.listeners.filter((known) => known !== listener);
  }
  become(matches: boolean): void {
    this.matches = matches;
    this.listeners.forEach((listener) => listener());
  }
}

/** The display opened in a window of the given kind: a phone display or not. The window is as high as jsdom
 * says (768 px) unless `height` says otherwise, and a popup is as wide as `popupWidth`. */
async function opened(
  host: Host,
  phone: boolean,
  { popupWidth = 331, height }: { popupWidth?: number; height?: number } = {},
): Promise<{ root: HTMLElement; window: any; document: Document; query: FakeQuery }> {
  const dom = new JSDOM('<!doctype html><div id="hmi"></div>');
  const query = new FakeQuery(phone);
  dom.window.matchMedia = (media: string) => (media === PHONE_QUERY ? query : new FakeQuery(false));
  if (height !== undefined) Object.defineProperty(dom.window, "innerHeight", { configurable: true, value: height });
  // On a 360 × 800 screen the popup's drawing area is 331 px wide: the screen less its margins; the
  // expanded trend's is 344 × 732 px: the layer's padding of 8 px at the sides, 60 px above and 8 px
  // below (§4 item 11).
  Object.defineProperty(dom.window.HTMLElement.prototype, "clientWidth", {
    configurable: true,
    get(this: HTMLElement) {
      return this.classList.contains("hmi-popup-surface") || this.classList.contains("hmi-popup")
        ? popupWidth
        : this.classList.contains("hmi-trend-surface")
          ? 344
          : 0;
    },
  });
  Object.defineProperty(dom.window.HTMLElement.prototype, "clientHeight", {
    configurable: true,
    get(this: HTMLElement) {
      return this.classList.contains("hmi-trend-surface") ? 732 : 0;
    },
  });
  const root = dom.window.document.getElementById("hmi") as HTMLElement;
  await startDisplay(root, host, drawing);
  await settle(host);
  return { root, window: dom.window, document: dom.window.document, query };
}

function press(window: any, key: string): void {
  window.document.dispatchEvent(new window.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
}

const part = (root: Element, name: string): HTMLElement => {
  const found = root.querySelector(`[data-part="${name}"]`);
  assert.ok(found, `the display has ${name}`);
  return found as HTMLElement;
};

suite("HMI display: phone display (§4 item 11)", () => {
  test("a top bar has a menu button naming a drawer that holds the pages and the top bar's tools", async () => {
    const { root } = await openedWith(new Host(data()));
    const bar = part(root, "top-bar");
    const button = bar.querySelector('[data-action="menu"]') as HTMLElement;
    assert.ok(button, "the menu button is in the top bar");
    assert.strictEqual(button.getAttribute("aria-label"), "Menu");
    assert.strictEqual(button.getAttribute("aria-expanded"), "false");
    const drawer = part(root, "menu");
    assert.ok(drawer.id, "the drawer is named, for aria-controls");
    assert.strictEqual(button.getAttribute("aria-controls"), drawer.id);
    // The drawer lists the pages as the side bar does: the pages without a group, then each group.
    const listed = (from: Element): string[][] =>
      [...from.querySelectorAll("a")].map((link) => [
        link.getAttribute("href") ?? "",
        link.textContent ?? "",
        link.getAttribute("aria-current") ?? "",
      ]);
    assert.deepStrictEqual(listed(part(drawer, "menu-pages")), listed(part(root, "navigation")));
    assert.deepStrictEqual(listed(part(drawer, "menu-pages")), [
      ["/hmi/overview", "Overview", ""],
      ["/hmi/alarms", "Alarms", "page"],
      ["/hmi/zeta", "Zeta", ""],
      ["/hmi/utilities", "Utilities", ""],
    ]);
    assert.deepStrictEqual(
      [...drawer.querySelectorAll('[data-part="menu-group"]')].map((group) => group.textContent),
      ["Plant"],
    );
    // The tools are in the drawer; what the operator must always see stays in the top bar's row.
    for (const tool of ["clock", "language", "session"]) assert.ok(drawer.querySelector(`[data-part="${tool}"]`), tool);
    assert.ok(drawer.querySelector('[data-action="theme"]'), "the day or night button");
    for (const stays of ["alarm-count", "simulation", "page-title"]) {
      assert.ok(bar.querySelector(`[data-part="${stays}"]`), `${stays} is in the top bar`);
      assert.strictEqual(drawer.querySelector(`[data-part="${stays}"]`), null, `${stays} is not in the drawer`);
    }
    assert.ok(bar.querySelector('[data-action="silence"]'), "Silence is in the top bar");
    assert.strictEqual(drawer.querySelector('[data-action="silence"]'), null);
  });

  test("the button opens the drawer, takes focus into it, shuts the page behind, and closes it again", async () => {
    const { root, document, window } = await opened(new Host(data()), true);
    const button = root.querySelector('[data-action="menu"]') as HTMLButtonElement;
    const frame = root.querySelector(".hmi-frame") as HTMLElement;
    const main = root.querySelector("main") as HTMLElement;
    click(window, button);
    assert.strictEqual(button.getAttribute("aria-expanded"), "true");
    assert.strictEqual(frame.getAttribute("data-menu"), "open");
    assert.ok(main.hasAttribute("inert"), "the page behind takes no presses and no focus");
    assert.strictEqual(
      document.activeElement?.getAttribute("aria-current"),
      "page",
      "the focus is on the open page's entry",
    );
    assert.strictEqual(button.querySelector("svg")?.getAttribute("data-icon"), "close");
    click(window, button);
    assert.strictEqual(button.getAttribute("aria-expanded"), "false");
    assert.strictEqual(frame.getAttribute("data-menu"), null);
    assert.ok(!main.hasAttribute("inert"));
    assert.strictEqual(document.activeElement, button, "the focus returns to the button");
    assert.strictEqual(button.querySelector("svg")?.getAttribute("data-icon"), "menu");
  });

  test("a press that lands on the button's icon opens the drawer and does not close it again", async () => {
    // A finger lands on the icon, not on the button around it, and opening replaces the icon: the press
    // then reaches the document from a node that is no longer in the button, which must not count as a press
    // outside the drawer. Caught in a browser: the drawer opened and shut in the same press.
    const { root, window } = await opened(new Host(data()), true);
    const button = root.querySelector('[data-action="menu"]') as HTMLButtonElement;
    const icon = button.querySelector("svg") as Element;
    assert.ok(icon, "the button draws an icon");
    click(window, icon);
    assert.strictEqual(button.getAttribute("aria-expanded"), "true");
    assert.strictEqual(root.querySelector(".hmi-frame")?.getAttribute("data-menu"), "open");
    assert.notStrictEqual(button.querySelector("svg"), icon, "the press did replace the icon it landed on");
    click(window, button.querySelector("svg") as Element);
    assert.strictEqual(button.getAttribute("aria-expanded"), "false", "a press on the new icon closes it again");
  });

  test("Escape, a page, the dimmed area and any press outside close the drawer; a press inside does not", async () => {
    const { root, document, window } = await opened(new Host(data()), true);
    const button = root.querySelector('[data-action="menu"]') as HTMLButtonElement;
    const state = (): string | null => button.getAttribute("aria-expanded");
    const open = (): void => {
      if (state() !== "true") click(window, button);
      assert.strictEqual(state(), "true");
    };
    open();
    press(window, "Escape");
    assert.strictEqual(state(), "false", "Escape");
    assert.strictEqual(document.activeElement, button, "Escape returns the focus to the button");
    open();
    const drawer = part(root, "menu");
    click(window, part(drawer, "clock"));
    assert.strictEqual(state(), "true", "a press inside the drawer leaves it open");
    const link = drawer.querySelector('a[href="/hmi/zeta"]') as HTMLAnchorElement;
    link.addEventListener("click", (event) => event.preventDefault());
    click(window, link);
    assert.strictEqual(state(), "false", "choosing a page");
    open();
    click(window, part(root, "menu-scrim"));
    assert.strictEqual(state(), "false", "the dimmed area");
    open();
    click(window, root.querySelector(".hmi-brand") as Element);
    assert.strictEqual(state(), "false", "a press on the top bar outside the drawer");
  });

  test("Escape closes the language list first and the drawer after it", async () => {
    const { root, window } = await opened(new Host(data()), true);
    const button = root.querySelector('[data-action="menu"]') as HTMLButtonElement;
    click(window, button);
    const language = root.querySelector('[data-action="language"]') as HTMLButtonElement;
    click(window, language);
    const list = part(root, "language-menu");
    assert.strictEqual(list.hidden, false, "the language list is open");
    press(window, "Escape");
    assert.strictEqual(list.hidden, true, "the first Escape closes the list");
    assert.strictEqual(button.getAttribute("aria-expanded"), "true", "and leaves the drawer");
    press(window, "Escape");
    assert.strictEqual(button.getAttribute("aria-expanded"), "false", "the second closes the drawer");
  });

  test("a drawer that is open when the window grows beyond a phone display closes, and the page takes presses again", async () => {
    const { root, window, query } = await opened(new Host(data()), true);
    const button = root.querySelector('[data-action="menu"]') as HTMLButtonElement;
    click(window, button);
    assert.ok((root.querySelector("main") as HTMLElement).hasAttribute("inert"));
    query.become(false);
    assert.strictEqual(button.getAttribute("aria-expanded"), "false");
    assert.ok(!(root.querySelector("main") as HTMLElement).hasAttribute("inert"), "no stuck, inert page");
    assert.strictEqual((root.querySelector(".hmi-frame") as HTMLElement).getAttribute("data-menu"), null);
  });

  test("navigation without a top bar has a strip with the menu button; a screen without navigation has no menu", async () => {
    const strip = await openedWith(new Host(data({ top_bar: undefined })));
    assert.strictEqual(strip.root.querySelector("header"), null, "no top bar");
    const bar = strip.root.querySelector(".hmi-menubar") as HTMLElement;
    assert.ok(bar?.querySelector('[data-action="menu"]'), "the strip holds the menu button");
    assert.strictEqual(
      bar.querySelectorAll('[data-part="menu"] a').length,
      NAVIGATION.length,
      "its drawer lists the pages",
    );
    const none = await openedWith(
      new Host(data({ top_bar: undefined, navigation: { style: "none", position: "left" } })),
    );
    assert.strictEqual(none.root.querySelector('[data-action="menu"]'), null, "nothing to fold");
  });

  test("a top bar without navigation still has the menu, for its tools", async () => {
    const { root } = await openedWith(new Host(data({ navigation: { style: "none", position: "left" } })));
    const drawer = part(root, "menu");
    assert.strictEqual(drawer.querySelector('[data-part="menu-pages"]'), null, "no pages to list");
    assert.ok(drawer.querySelector('[data-part="session"]'), "the session is in the drawer");
    assert.ok(root.querySelector('[data-part="top-bar"] [data-action="menu"]'), "the button is in the top bar");
  });

  test("tabs and a right side bar both fold into the same drawer, with the menu button first in the top bar", async () => {
    for (const navigation of [
      { style: "tabs" as const, position: "left" as const },
      { style: "side" as const, position: "right" as const },
    ]) {
      const { root } = await openedWith(new Host(data({ navigation })));
      const first = part(root, "top-bar").firstElementChild;
      assert.strictEqual(first?.getAttribute("data-action"), "menu", navigation.style);
      assert.strictEqual(part(root, "menu").querySelectorAll('[data-part="menu-pages"] a').length, 4);
    }
  });

  test("the alarm counter shows its number for a phone display and keeps its words as its name", async () => {
    const host = new Host(data());
    const { root } = await openedWith(host);
    host.sockets[0].send({ period_ms: 250, stale_ms: 750 });
    const alarm = (path: string, priority: string) => ({
      path,
      message: path,
      priority,
      state: "ActiveUnacknowledged",
      active: true,
      unacknowledged: true,
      shelved: false,
      out_of_service: false,
      suppressed: false,
      first_out: false,
      annunciating: true,
      raise_count: 1,
      since_ms: 1_000,
      sound: "none",
      actions: ["acknowledge"],
    });
    const active = [alarm("Tank.Overflow", "high"), alarm("Tank.High", "medium")];
    host.sockets[0].send({
      alarms: {
        active,
        shelved: [],
        suppressed: [],
        out_of_service: [],
        unacknowledged: 2,
        annunciating: 2,
        newest: active[0],
        shelve_for: [900],
        comment_max_chars: 120,
      },
    });
    await settle(host);
    const count = part(root, "alarm-count");
    assert.strictEqual(count.querySelector(".hmi-alarm-label")?.textContent, "2 alarms");
    const number = count.querySelector(".hmi-alarm-number");
    assert.strictEqual(number?.textContent, "2");
    assert.strictEqual(number?.getAttribute("aria-hidden"), "true", "read once, in words");
    assert.strictEqual(count.getAttribute("data-count"), "2");
    host.sockets[0].send({
      alarms: {
        active: [],
        shelved: [],
        suppressed: [],
        out_of_service: [],
        unacknowledged: 0,
        annunciating: 0,
        newest: null,
        shelve_for: [900],
        comment_max_chars: 120,
      },
    });
    await settle(host);
    assert.strictEqual(count.textContent, "No alarms", "with no alarm it keeps its words");
    assert.strictEqual(count.getAttribute("data-count"), null);
    assert.strictEqual(count.querySelector(".hmi-alarm-number"), null);
  });

  const POPUP = {
    popup: {
      name: "pump",
      model: {
        title: "Pump P101",
        size: [600, 300],
        object: [
          { id: "speed", type: "value", at: [24, 24], size: [200, 96], rotation: 0, bind: {} },
          {
            id: "start",
            type: "button",
            at: [24, 140],
            size: [120, 44],
            rotation: 0,
            text: "Start",
            bind: { target: { path: "Main.Start", direction: "write" } },
          },
          {
            id: "stop",
            type: "button",
            at: [160, 140],
            size: [120, 44],
            rotation: 0,
            text: "Stop",
            bind: { target: { path: "Main.Stop", direction: "write" } },
          },
          {
            id: "reset",
            type: "button",
            at: [296, 140],
            size: [120, 44],
            rotation: 0,
            text: "Reset",
            bind: { target: { path: "Main.Reset", direction: "write" } },
          },
        ],
        pipe: [],
      },
    },
    errors: [],
    bundle: "v1",
  };

  async function withPopup(phone: boolean): Promise<{ root: HTMLElement }> {
    const host = new Host(data());
    host.popups.pump = POPUP;
    const { root, window } = await opened(host, phone);
    click(window, root.querySelector('[data-object="pump"]') as Element);
    await settle(host);
    return { root };
  }

  test("a popup wider than the screen allows is laid out at the screen's width on a phone display", async () => {
    const { root } = await withPopup(true);
    const popup = part(root, "popup");
    const surface = popup.querySelector(".hmi-popup-surface") as HTMLElement;
    // Scaled down from 600 px to 331 px, the 44 px buttons would be 24 px: they are laid out again at
    // scale 1 in the 331 px instead, and the popup scrolls.
    assert.strictEqual(surface.querySelector("svg")?.getAttribute("viewBox")?.split(" ")[2], "331");
    assert.ok(surface.classList.contains("hmi-scroll"));
    assert.strictEqual(popup.style.getPropertyValue("--hmi-popup-width"), "600px", "the design width only caps it");
  });

  test("on a wider display a popup is drawn as designed, whatever the window's width", async () => {
    const { root } = await withPopup(false);
    const surface = part(root, "popup").querySelector(".hmi-popup-surface") as HTMLElement;
    assert.strictEqual(surface.querySelector("svg")?.getAttribute("viewBox"), "0 0 600 300");
    assert.ok(!surface.classList.contains("hmi-scroll"));
    assert.strictEqual(surface.style.getPropertyValue("--hmi-popup-ratio"), "600 / 300");
  });

  test("on a wider display a popup is laid out as on a phone display when the window is too short for it", async () => {
    // A phone turned sideways, 844 px wide, is no phone display, but a window 390 px high cannot hold a panel 444 px
    // high: its header would leave the screen (§4 item 9). The popup here is 600 × 300 px. Drawn as wide as its
    // design (the surface is 600 px) it is 300 px high, and the header has no height in jsdom, so a window holds it
    // from 300 + 16 px high; 315 px is a pixel short. Narrower the popup is lower: 300 px wide it is 150 px high.
    for (const [height, popupWidth, scrolls, drawnWidth] of [
      // Holds, by exactly the margin: drawn as designed, and scaled by the browser.
      [316, 600, false, "600"],
      // A pixel short: at scale 1, as wide as its design, scrolling under its header.
      [315, 600, true, "600"],
      // Narrower and lower, it holds in a window 200 px high, though its design is 300 px high.
      [200, 300, false, "600"],
      // Too short even so (150 px in 84): laid out again at the surface's width, as a page in a smaller area is.
      [100, 300, true, "300"],
    ] as const) {
      const host = new Host(data());
      host.popups.pump = POPUP;
      const { root, window } = await opened(host, false, { popupWidth, height });
      click(window, root.querySelector('[data-object="pump"]') as Element);
      await settle(host);
      const surface = part(root, "popup").querySelector(".hmi-popup-surface") as HTMLElement;
      const label = `a window ${height} px high, a popup ${popupWidth} px wide`;
      assert.strictEqual(surface.classList.contains("hmi-scroll"), scrolls, label);
      assert.strictEqual(surface.querySelector("svg")?.getAttribute("viewBox")?.split(" ")[2], drawnWidth, label);
    }
  });

  const TRENDS: PageData = {
    ...data(),
    page: {
      name: "overview",
      model: {
        title: "Trends",
        object: [
          {
            id: "loop",
            type: "trend",
            at: [0, 0],
            size: [480, 240],
            rotation: 0,
            span: 60,
            bind: { pv: { path: "Main.T", direction: "read" } },
          },
        ],
        pipe: [],
      },
    },
  };

  test("an expanded trend is drawn at the size of the room its layer has on a phone display, and at the screen's size otherwise", async () => {
    // Drawn at the screen's 1280 × 720 and scaled down to a 344 px wide layer, its text and controls would
    // be at a quarter of their sizes: the phone display draws it at 344 × 732 px, at scale 1, 8 px inside the
    // room's edges (§4 item 11) where the design size leaves 24 px (the alarm badge on the trend's corner
    // needs the room).
    for (const [phone, viewBox, inset] of [
      [true, "0 0 344 732", "translate(8 8)"],
      [false, "0 0 1280 720", "translate(24 24)"],
    ] as const) {
      const host = new Host(TRENDS);
      host.historyBody = { enabled: true, samples: { "Main.T": [] } };
      const { root, window } = await opened(host, phone);
      click(window, root.querySelector('[data-object="loop"] [data-trend-action="expand"]') as Element);
      await settle(host);
      const layer = part(root, "trend-expanded");
      assert.strictEqual(layer.querySelector("svg")?.getAttribute("viewBox"), viewBox, `phone display: ${phone}`);
      const trend = layer.querySelector('[data-object="loop"]');
      assert.ok(trend, "the trend itself");
      assert.strictEqual(trend.getAttribute("transform"), inset, `phone display: ${phone}, the trend's inset`);
    }
  });

  test("a window below 600 px wide or below 480 px high is a phone display, and both limits are in the media query", () => {
    // §4 item 11, decided on 16 December 2026: a phone held sideways (844 × 390) has the drawer too.
    // Without the height, 844 × 390 would be a tablet display with its side bar eating a quarter of the width.
    assert.deepStrictEqual(
      [
        [599, 800],
        [390, 844],
        [844, 390],
        [1280, 479],
        [600, 480],
        [844, 480],
        [1024, 768],
        [1280, 800],
      ].map(([width, height]) => isPhoneSize(width, height)),
      [true, true, true, true, false, false, false, false],
    );
    assert.strictEqual(PHONE_QUERY, "(max-width: 599.98px), (max-height: 479.98px)");
  });
});
