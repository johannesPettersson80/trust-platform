// Draws the page of Devices & Connections, as its bundle ships, in a document without a browser window, and answers what
// it asks from the golden answers that the Rust tests of `trust-devices` write. A test so proves what the page does with
// an answer of the engine, and never which answer is right: that is Rust's.
import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";

import type { DevicesView } from "../../devicesPanel/webview/types";

const { JSDOM } = require("jsdom") as { JSDOM: new (html: string, options: Record<string, unknown>) => any };

const ROOT = path.resolve(__dirname, "..", "..", "..");
const GOLDEN = path.join(ROOT, "..", "..", "crates", "trust-devices", "tests", "fixtures");
const WAIT_MS = 4_000;
/** The size of everything, because nothing is laid out here. */
const WINDOW = { Width: 1_400, Height: 900 };

export type Body = Record<string, any>;

export interface Asked {
  readonly command: string;
  readonly body: Body;
}

/** The names of the golden answers of a kind, such as `devices_view`. */
export function goldenNames(kind: string): string[] {
  return fs
    .readdirSync(path.join(GOLDEN, kind))
    .filter((file) => file.endsWith(".json"))
    .map((file) => file.slice(0, -".json".length));
}

export function golden<T = Body>(kind: string, name: string): T {
  return JSON.parse(fs.readFileSync(path.join(GOLDEN, kind, `${name}.json`), "utf8")) as T;
}

/** What the engine draws for one of its golden plants. */
export function goldenView(name: string): DevicesView {
  const saved = golden<Body>("devices_view", name);
  return (saved.view ?? saved) as DevicesView;
}

export class DevicesDrawn {
  /** Everything that the page asked, but for its looks at the view. */
  readonly asked: Asked[] = [];
  /** What the page told without waiting for an answer. */
  readonly told: Body[] = [];
  /** The results of slow actions that the next look at the view brings. */
  readonly done: Body[] = [];
  /** Whether a look at the view brings the state after everything that was asked and done before. */
  settled = true;
  /** The number of the state that the last look asked for. */
  private wanted = 0;
  /** What the page brought into view, the last one last. */
  readonly shown: any[] = [];
  /** What a browser would have written to its console as an error. */
  readonly errors: string[] = [];
  private readonly window: any;

  private constructor(
    private view: DevicesView,
    private readonly answer: (asked: Asked) => unknown,
    size: typeof WINDOW,
    private readonly memory?: Body,
  ) {
    const dom = new JSDOM('<!doctype html><html lang="en"><body class="vscode-dark"><div id="root"></div></body></html>', {
      runScripts: "outside-only",
      pretendToBeVisual: true,
      url: "https://devices.test/",
    });
    this.window = dom.window;
    const { window } = this;
    // What a drawing asks of a browser and jsdom does not have.
    window.ResizeObserver = class {
      constructor(private readonly seen: (entries: object[], observer: unknown) => void) {}
      observe(target: unknown): void {
        setTimeout(() => this.seen([{ target, contentRect: { width: size.Width, height: size.Height } }], this), 0);
      }
      unobserve(): void {}
      disconnect(): void {}
    };
    for (const [name, length] of Object.entries(size)) {
      for (const side of [`client${name}`, `offset${name}`]) {
        Object.defineProperty(window.HTMLElement.prototype, side, { configurable: true, get: () => length });
      }
    }
    window.structuredClone = (value: unknown) => JSON.parse(JSON.stringify(value));
    window.CSS = { escape: (text: string) => text.replace(/[^\w-]/g, "\\$&") };
    window.DOMMatrixReadOnly = class {
      readonly m22 = 1;
    };
    window.matchMedia = () => ({ matches: true, addEventListener() {}, removeEventListener() {} });
    window.Element.prototype.scrollTo = () => undefined;
    const { shown } = this;
    window.Element.prototype.scrollIntoView = function (this: unknown) {
      shown.push(this);
    };
    window.console.error = (...words: unknown[]) => this.errors.push(words.map((word: any) => word?.stack ?? String(word)).join(" "));
    window.addEventListener("error", (event: { message: string; error?: Error }) =>
      this.errors.push(event.error?.stack ?? event.message),
    );
    // A message crosses to the extension as its text.
    window.acquireVsCodeApi = () => ({
      postMessage: (message: Body) => this.hear(JSON.parse(JSON.stringify(message)) as Body),
    });
  }

  /** Opens the page over `view`. `answer` gives the answers to everything but a look at the view, at once or later;
   *  `memory` is what the project kept of an earlier session. */
  static async open(
    view: DevicesView,
    answer: (asked: Asked) => unknown = () => ({ ok: true, effects: [], refresh: "none" }),
    size = WINDOW,
    memory?: Body,
  ): Promise<DevicesDrawn> {
    const page = new DevicesDrawn(view, answer, size, memory);
    page.window.eval(fs.readFileSync(path.join(ROOT, "media", "devicesPanelWebview.js"), "utf8"));
    await page.until("the canvas", () =>
      page.one("header.toolbar") && page.all(".card.plc").length > 0);
    return page;
  }

  private hear(message: Body): void {
    if (message.type !== "ask") {
      this.told.push(message);
      if (message.type === "ready" && this.memory !== undefined) {
        this.send({ type: "memory", memory: this.memory });
      }
      return;
    }
    const asked = { command: message.command as string, body: message.body as Body };
    if (asked.command !== "view") {
      this.asked.push(asked);
    }
    const { view, settled } = this;
    const look = () => {
      this.wanted += 1;
      const state = { wanted: this.wanted, shown: settled ? this.wanted : 0 };
      return { view, ...state, operations_done: this.done.splice(0), next_refresh_ms: settled ? 3_600_000 : 5 };
    };
    const answer = asked.command === "view" ? look() : this.answer(asked);
    void Promise.resolve(answer).then((result) => this.send({ type: "answer", id: message.id, result }));
  }

  /** Every look at the view from now on brings `view`, the state after everything that was asked. */
  settle(view: DevicesView): void {
    this.view = view;
    this.settled = true;
  }

  /** A message of the extension to the page. */
  send(message: Body): void {
    setTimeout(() => this.window.dispatchEvent(new this.window.MessageEvent("message", { data: message })), 0);
  }

  one(selector: string): any {
    return this.window.document.querySelector(selector);
  }

  all(selector: string): any[] {
    return [...this.window.document.querySelectorAll(selector)];
  }

  /** The element that has the focus. */
  focused(): any {
    return this.window.document.activeElement;
  }

  /** The words of an element, with one space between them. */
  words(selector: string): string {
    return wordsOf(this.one(selector));
  }

  /** The button with this name: its words, or what it says to a screen reader. */
  button(name: string, within = "body"): any {
    const found = this.all(`${within} button`).find((button) => nameOf(button) === name);
    assert.ok(found, `${within} has the button ${name}: ${this.all(`${within} button`).map(nameOf).join(" | ")}`);
    return found;
  }

  click(element: any): void {
    assert.ok(element, "there is something to click");
    element.dispatchEvent(new this.window.MouseEvent("click", { bubbles: true, cancelable: true }));
  }

  /** Moves what `at` belongs to as a hand does: it presses there, moves by `[x, y]` pixels and lets go. */
  drag(at: any, [x, y]: readonly [number, number]): void {
    const tell = (to: any, type: string, part: number) =>
      to.dispatchEvent(
        new this.window.MouseEvent(type, {
          bubbles: true, cancelable: true, view: this.window, clientX: x * part, clientY: y * part,
        }),
      );
    tell(at, "mousedown", 0);
    tell(this.window, "mousemove", 0.5);
    tell(this.window, "mousemove", 1);
    tell(this.window, "mouseup", 1);
  }

  type(input: any, value: string): void {
    const kind = input.tagName === "SELECT" ? "HTMLSelectElement" : "HTMLInputElement";
    Object.getOwnPropertyDescriptor(this.window[kind].prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new this.window.Event(input.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
  }

  key(key: string, at: any = this.window, held: { ctrlKey?: boolean } = {}): void {
    at.dispatchEvent(new this.window.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...held }));
  }

  /** What `read` gives, as soon as it gives something. */
  async until<T>(what: string, read: () => T | undefined | null | false): Promise<T> {
    const deadline = Date.now() + WAIT_MS;
    for (;;) {
      const value = read();
      if (value !== undefined && value !== null && value !== false) {
        return value;
      }
      if (Date.now() > deadline) {
        throw new Error(`Timed out waiting for ${what}. ${this.errors.join(" ")} The page says: ${this.words("body").slice(0, 600)}`);
      }
      await new Promise((resolve) => setTimeout(resolve, 5));
    }
  }

  /** Selects an item as a click on its card does, and waits for its panel. */
  async select(item: string, title: string): Promise<void> {
    const covers = this.all("[data-item]").filter((candidate) => candidate.getAttribute("data-item") === item);
    this.click(covers[0]);
    await this.until(`the panel of ${title}`, () => this.words(".side .side-head").includes(title));
  }

  close(): void {
    this.window.close();
  }
}

export function wordsOf(element: any): string {
  return (element?.textContent ?? "").replace(/\s+/g, " ").trim();
}

export function nameOf(button: any): string {
  return button.getAttribute("aria-label") ?? wordsOf(button);
}
