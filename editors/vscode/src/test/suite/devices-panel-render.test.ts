import * as assert from "assert";

import type { Action, Computer, Connection, DevicesView, Inspector, Runtime } from "../../devicesPanel/webview/types";
import type { SettingsAnswer } from "../../devicesPanel/webview/settingsTypes";
import { type Asked, type Body, DevicesDrawn, golden, goldenNames, goldenView, nameOf, wordsOf } from "./devices-render";

// Specification 25 §5: the page shows what Rust answers, all of it and nothing else, and hands back what the user chooses
// as it came. The answers are the golden files of `trust-devices`; the page is the bundle that ships.

const runtimesOf = (view: DevicesView): Runtime[] => view.computers.flatMap((computer) => computer.runtimes);
const devicesOf = (runtime: Runtime): Connection[] =>
  runtime.branches.flatMap((branch) =>
    branch.cards.flatMap((card) => (runtime.connections ?? []).filter((connection) => connection.id === card.item)),
  );
const actionsOf = (inspector: Inspector): Action[] => [...inspector.primary, ...inspector.secondary];

suite("Devices & Connections page", function () {
  this.timeout(30_000);
  let page: DevicesDrawn;
  const open = async (view: DevicesView, answer?: (asked: Asked) => unknown) => {
    page = await DevicesDrawn.open(view, answer);
    return page;
  };
  teardown(() => page?.close());

  for (const name of goldenNames("devices_view")) {
    test(`draws every runtime, device and control of ${name}`, async () => {
      // Catches a view that empties the page, a runtime or a device that Rust answers and nobody draws, a control that a
      // screen reader cannot name, and a refused control without its reason.
      const view = goldenView(name);
      await open(view);
      const drawn = page.all(".card.plc").map(wordsOf);
      for (const runtime of runtimesOf(view).filter((candidate) => candidate.hidden !== true)) {
        assert.ok(
          drawn.some((words) => words.includes(runtime.name) && words.includes(runtime.state.word)),
          `${runtime.name} stands there as ${runtime.state.word}: ${drawn.join(" | ")}`,
        );
      }
      const said = page.words(".scene");
      const cards = [
        ...runtimesOf(view).flatMap((runtime) => runtime.branches.flatMap((branch) => branch.cards)),
        ...view.shared.flatMap(({ branch }) => branch.cards),
      ];
      for (const card of cards.filter(({ hidden }) => !hidden)) {
        assert.ok(said.includes(card.name) || /\d+ devices/.test(said), `${card.name} stands there`);
      }
      for (const button of page.all("button")) {
        assert.ok(nameOf(button) !== "", `every button has a name: ${button.outerHTML.slice(0, 160)}`);
      }
      assert.deepStrictEqual(page.errors, []);
    });
  }

  test("a click shows an item with its state, its facts and everything that can be done", async () => {
    // Catches a panel that leaves out a fact or an action of Rust, and one that shows another item than the clicked one.
    const view = goldenView("simulator_running_with_connections");
    await open(view);
    const [runtime] = runtimesOf(view);
    const builtIn = runtime.built_in.flatMap(({ item }) => (runtime.connections ?? []).filter(({ id }) => id === item));
    const items = [runtime, ...builtIn, ...devicesOf(runtime)];
    assert.deepStrictEqual(items.map((item) => item.name), ["Simulator", "Simulated I/O", "Modbus meter"]);
    for (const item of items) {
      await page.select(item.id, item.inspector.title);
      const said = page.words(".side");
      assert.ok(said.includes(item.state.word), `${item.name}: ${item.state.word}`);
      for (const row of item.inspector.sections.flatMap((section) => section.rows)) {
        assert.ok(said.includes(row.label), `${item.name} says its ${row.label}`);
      }
      const offered = page.all(".side .button, .side .flat").map(nameOf);
      for (const action of actionsOf(item.inspector)) {
        assert.ok(offered.includes(action.label), `${item.name} offers ${action.label}: ${offered.join(" | ")}`);
      }
    }
    page.key("Escape");
    await page.until("the closed panel", () => page.one(".side") === null);
  });

  test("the name of a runtime leads to its connection, and its state is no link", async () => {
    // Specification 25 §5.5 and §5.13. Catches a blue `Connected`, which reads as a link and hides that it is a state.
    const view = goldenView("runtimes_that_share_and_talk");
    const [broker] = view.devices.filter((device: Body) => device.name === "Plant broker");
    const [{ rows: users }] = broker.inspector.sections.filter((section: Body) => section.heading === "Used by");
    assert.ok(users.length > 1, "several runtimes use it");
    await open(view);
    await page.select(broker.id, "Plant broker");
    const facts = page.all(".side .fact").filter((fact) => fact.querySelector("dt .link"));
    assert.deepStrictEqual(facts.map((fact) => wordsOf(fact.querySelector("dt .link"))), users.map(({ label }) => label));
    for (const fact of facts) {
      assert.strictEqual(fact.querySelector("dd .link"), null, "a state is no link");
      assert.strictEqual(fact.querySelector("dd .dot")?.getAttribute("data-tone"), "ok");
      assert.strictEqual(wordsOf(fact.querySelector("dd")), "Connected");
    }
    page.click(facts[1].querySelector("dt .link"));
    await page.until("the connection of that runtime", () => page.words(".side .fact dd .link").includes(users[1].label));
  });

  test("a plant that is wider than the window opens with its first runtime whole", async () => {
    // Specification 25 §5.11: "When the plant is too large for the window, the canvas shows it from its first runtime
    // down." Catches half a window that opens at the plant's left edge, with the runtime cut off and under the zoom
    // buttons, which are 36 px wide and stand 14 px from the edge.
    const [width, buttons] = [620, 50];
    const view = goldenView("connections_and_connector_status");
    page = await DevicesDrawn.open(view, undefined, { Width: width, Height: 760 });
    const [x, zoom] = await page.until("the first view", () => {
      const moved = /translate\((-?[\d.]+)px, ?-?[\d.]+px\) scale\(([\d.]+)\)/.exec(page.one(".react-flow__viewport").style.transform);
      return moved !== null && Number(moved[2]) !== 1 && [Number(moved[1]), Number(moved[2])];
    });
    const placeOf = (card: any) => {
      const node = card.closest(".react-flow__node");
      const [, left] = /translate\((-?[\d.]+)px/.exec(node.style.transform)!;
      return { left: x + Number(left) * zoom, right: x + (Number(left) + parseFloat(node.style.width)) * zoom };
    };
    const cards = page.all(".card").map(placeOf);
    const reach = Math.max(...cards.map(({ right }) => right)) - Math.min(...cards.map(({ left }) => left));
    assert.ok(reach > width, `the plant is wider than the window: ${reach}`);
    const runtime = placeOf(page.one(".card.plc"));
    assert.ok(runtime.left >= 0 && runtime.right <= width - buttons, JSON.stringify(runtime));
  });

  test("the canvas opens where the user left it, until it shows everything again", async () => {
    // Specification 25 §5.11: "The user's own zoom, places and unfolded groups are kept with the project." Catches a
    // canvas that forgets the zoom with every visit, one that keeps what it did by itself, and a kept place from which
    // nothing of the plant can be seen.
    const view = goldenView("three_runtimes_on_two_computers_with_a_chip");
    const placeOf = () => {
      const moved = /translate\((-?[\d.]+)px, ?(-?[\d.]+)px\) scale\(([\d.]+)\)/.exec(page.one(".react-flow__viewport").style.transform);
      return moved === null ? undefined : { x: Number(moved[1]), y: Number(moved[2]), zoom: Number(moved[3]) };
    };
    const kept = () => page.told.filter(({ type }) => type === "remember").map(({ memory }) => memory.canvas?.at);
    await open(view);
    const first = await page.until("the first view", () => (placeOf()?.zoom === 1 ? undefined : placeOf()));
    page.click(page.button("Zoom in"));
    const [at] = await page.until("the kept place", () => kept().length > 0 && kept());
    assert.ok(at.zoom > first.zoom, `${at.zoom} is nearer than ${first.zoom}`);
    assert.deepStrictEqual(placeOf(), at);

    const again = async (place: Body) => {
      page.close();
      page = await DevicesDrawn.open(view, undefined, undefined, { canvas: { moved: {}, toggled: [], at: place } });
    };
    await again(at);
    await page.until("the kept view", () => placeOf()?.zoom === at.zoom);
    assert.deepStrictEqual(placeOf(), at);
    page.click(page.button("Show everything"));
    await page.until("the whole plant", () => placeOf()!.zoom <= first.zoom);
    assert.deepStrictEqual(kept(), [undefined], "from now on it fits itself again");

    await again({ x: -90000, y: 0, zoom: 1 });
    await page.until("the plant again", () => placeOf()?.zoom === first.zoom);
  });

  test("a runtime says on its card what no other card can say", async () => {
    // Specification 25 §5.7 and §5.12. Catches a lost connection between two runtimes that only their panels tell, and
    // a card without the edge that says that it needs attention.
    const view = goldenView("runtimes_that_share_and_talk");
    const [runtime] = runtimesOf(view);
    runtime.wrong = { text: "Packing values: No connection", tone: "error" };
    await open(view);
    const card = page.one(`.cover[data-item="${runtime.id}"]`).closest(".card.plc");
    assert.strictEqual(wordsOf(card.querySelector(".card-wrong")), "Packing values: No connection");
    assert.strictEqual(card.dataset.tone, "error");
    assert.ok(wordsOf(card.querySelector(".pill-word")).startsWith(runtime.state.word), "its own state stays");
    assert.ok(card.querySelector(".cover").getAttribute("aria-label").includes("Packing values: No connection"));
  });

  test("a chosen action goes back to where Rust sent it, unchanged", async () => {
    // Catches a page that builds a request of its own or presses an action that Rust refused.
    const view = goldenView("three_runtimes_on_two_computers_with_a_chip");
    await open(view);
    const kinds = new Set<string>();
    const buttonOf = (action: Action) => page.one(`.side .button[data-action="${action.id}"]`);
    for (const runtime of runtimesOf(view)) {
      for (const action of actionsOf(runtime.inspector)) {
        if ((action.op.kind !== "host" && action.op.kind !== "rust") || (action.enabled && action.confirm !== undefined)) {
          continue;
        }
        await page.select(runtime.id, runtime.inspector.title);
        await page.until("the end of the last action", () => page.one(".side [aria-busy=true]") === null);
        const before = page.asked.length;
        page.click(buttonOf(action));
        if (!action.enabled) {
          await page.until("the reason", () => page.words(".side").includes(action.reason!));
          assert.strictEqual(page.asked.length, before, `${action.label} is refused and asks nothing`);
          continue;
        }
        const asked = await page.until(`what ${action.label} asks`, () => page.asked[before]);
        kinds.add(action.op.kind);
        assert.deepStrictEqual(
          asked,
          action.op.kind === "host"
            ? { command: "effect", body: action.op.effect }
            : { command: "act", body: { op: { action: action.op.action, payload: action.op.payload }, values: {} } },
        );
      }
    }
    assert.deepStrictEqual([...kinds].sort(), ["host", "rust"]);
  });

  test("a result that overtakes the answer of its action leaves no button busy", async () => {
    // Catches a button that turns for ever: a slow action was done so soon that its result came with a view, before the
    // answer that says it still runs.
    const view = goldenView("three_runtimes_on_two_computers_with_a_chip");
    let answer: (reply: Body) => void = () => undefined;
    await open(view, () => new Promise<Body>((resolve) => (answer = resolve)));
    const slow = (candidate: Action) => candidate.enabled && candidate.op.kind === "rust" && candidate.confirm === undefined;
    const runtime = runtimesOf(view).find(({ inspector }) => actionsOf(inspector).some(slow))!;
    const action = actionsOf(runtime.inspector).find(slow)!;
    const pane = `inspector:${runtime.id}`;
    const notice = (text: string) => ({ pane, tone: "success", text, field_errors: [], actions: [] });
    const busy = () => page.one(".side [aria-busy=true]") !== null;
    const start = async () => {
      const before = page.asked.length;
      page.click(page.one(`.side .button[data-action="${action.id}"]`));
      await page.until("what the button asks", () => page.asked[before]);
    };
    await page.select(runtime.id, runtime.inspector.title);

    await start();
    answer({ ok: true, effects: [], refresh: "none", pending: { operation: "op-1", pane, text: "It still runs." } });
    await page.until("the busy button", busy);
    page.done.push({ operation: "op-1", effects: [], close_pane: false, refresh: "none", notice: notice("The first is done.") });
    page.send({ type: "refresh" });
    await page.until("the first result", () => page.words(".side").includes("The first is done.") && !busy());

    await start();
    page.done.push({ operation: "op-2", effects: [], close_pane: false, refresh: "none", notice: notice("The second is done.") });
    page.send({ type: "refresh" });
    await page.until("the second result", () => page.words(".side").includes("The second is done."));
    answer({ ok: true, effects: [], refresh: "none", pending: { operation: "op-2", pane, text: "It still runs." } });
    // The page takes its messages one after the other, so this one shows that it has the answer.
    await new Promise((resolve) => setTimeout(resolve, 0));
    page.send({ type: "say", notice: notice("The answer is there.") });
    await page.until("the message after the answer", () => page.words(".side").includes("The answer is there."));
    assert.ok(!busy(), "nothing runs any more");
    assert.ok(!page.words(".side").includes("It still runs."), "nothing says that it still runs");
  });

  test("what came of an action is said with the picture after it, and nothing else can be pressed until then", async () => {
    // Catches `Downloaded. Start runs it.` beside the state from before, whose `Start` the runtime then refuses, and a
    // `Start` that stands there again although it was pressed.
    const start: Action = {
      id: "program_start",
      label: "Start",
      emphasis: "primary",
      enabled: true,
      op: { kind: "rust", action: "runtime.program.start", payload: { expected: "the first program" } },
    };
    const drawn = (expected: string, word: string) => {
      const view = goldenView("three_runtimes_on_two_computers_with_a_chip");
      const node = runtimesOf(view).find(({ name }) => name === "Conveyor node")!;
      const next = { ...start, op: { ...start.op, payload: { expected } } } as Action;
      node.state = { ...node.state, word };
      node.next = next;
      node.inspector.primary = [next, ...node.inspector.primary.slice(1)];
      return { view, node };
    };
    const { view, node } = drawn("the first program", "Stopped");
    const answers: ((reply: Body) => void)[] = [];
    await open(view, () => new Promise<Body>((resolve) => answers.push(resolve)));
    await page.select(node.id, node.inspector.title);
    const card = () => page.button("Start Conveyor node");
    const transfer = () => page.one('.side .button[data-action="transfer"]');
    const turns = (button: any) => button.getAttribute("aria-busy") === "true";
    const looks = async () => new Promise((resolve) => setTimeout(resolve, 60));

    page.settled = false;
    page.click(transfer());
    await page.until("the download", () => answers.length === 1);
    answers[0]({ text: "Downloaded. Start runs it." });
    await looks();
    assert.ok(turns(transfer()), "it turns while the canvas still shows the state from before");
    assert.ok(!page.words("body").includes("Downloaded."), page.words(".side"));
    assert.strictEqual(card().getAttribute("aria-disabled"), "true");
    page.click(card());
    await looks();
    assert.strictEqual(answers.length, 1, "a Start of the state from before asks nothing");

    page.settle(drawn("the second program", "Stopped").view);
    const free = () => card().getAttribute("aria-disabled") === "false";
    await page.until("the result", () => page.words(".side").includes("Downloaded. Start runs it.") && free());
    assert.ok(!turns(transfer()));
    page.settled = false;
    page.click(card());
    await page.until("the start", () => answers.length === 2);
    assert.deepStrictEqual(page.asked.at(-1)?.body.op.payload, { expected: "the second program" });
    answers[1]({ ok: true, effects: [], refresh: "now" });
    await looks();
    assert.ok(turns(card()), "Start does not stand there again before the canvas shows what came of it");
    page.settle(drawn("the second program", "Running").view);
    await page.until("the running program", () => free() && wordsOf(card().closest(".card.plc")).includes("Running"));

    // A slow action answers twice: that it runs on, and later, with a view from before, what came of it.
    page.settled = false;
    page.click(card());
    await page.until("the slow start", () => answers.length === 3);
    const pane = `inspector:${node.id}`;
    answers[2]({ ok: true, effects: [], refresh: "none", pending: { operation: "op-1", pane, text: "" } });
    const notice = { pane, tone: "error", text: "The runtime did not stop in time.", field_errors: [], actions: [] };
    page.done.push({ operation: "op-1", effects: [], close_pane: false, refresh: "now", notice });
    page.send({ type: "refresh" });
    await page.until("the look that brings the result", () => page.done.length === 0);
    await looks();
    assert.ok(turns(card()) && !page.words("body").includes(notice.text), page.words(".side"));
    page.settle(drawn("the second program", "Fault").view);
    await page.until("its result", () => page.words(".side").includes(notice.text) && !turns(card()));
  });

  test("Live Values turns only where it connects VS Code first", async () => {
    // Catches Live Values that connected, beside `Not connected` and buttons for a runtime without a connection; and
    // one that opens nothing but its window and turns all the same.
    const connects = goldenView("three_runtimes_on_two_computers_with_a_chip");
    const opens = goldenView("computers_of_the_user");
    for (const [view, turns] of [[connects, true], [opens, false]] as const) {
      const live = (node: any) => node.inspector.primary.find(({ id, enabled }: Action) => id === "live_values" && enabled);
      const node = runtimesOf(view).find((runtime) => live(runtime) !== undefined)!;
      assert.strictEqual(live(node).op.effect.connect !== undefined, turns);
      await open(view, () => ({}));
      await page.select(node.id, node.inspector.title);
      const button = () => page.one('.side .button[data-action="live_values"]');
      page.settled = false;
      page.click(button());
      await page.until("the effect", () => page.asked.some(({ command }) => command === "effect"));
      await new Promise((resolve) => setTimeout(resolve, 60));
      assert.strictEqual(button().getAttribute("aria-busy") === "true", turns);
      page.settle(view);
      await page.until("the canvas after it", () => button().getAttribute("aria-busy") !== "true");
    }
  });

  test("every entry under More has a symbol before its words", async () => {
    // Catches the entry whose words stand further left than all others, because nobody gave its action a symbol.
    const entries = new Map<string, Action>();
    const collect = (value: unknown): void => {
      if (typeof value !== "object" || value === null) return;
      for (const action of (value as Partial<Inspector>).secondary ?? []) entries.set(action.id, action);
      for (const inner of Object.values(value)) collect(inner);
    };
    for (const name of goldenNames("devices_view")) collect(goldenView(name));
    assert.ok(entries.has("open_program") && entries.has("control_studio"), [...entries.keys()].join());
    const view = goldenView("simulator_running_with_connections");
    const [runtime] = runtimesOf(view);
    runtime.inspector.secondary = [...entries.values()];
    await open(view);
    await page.select(runtime.id, runtime.inspector.title);
    const drawn = page.all(".side .more-entry");
    assert.strictEqual(drawn.length, entries.size);
    assert.deepStrictEqual(drawn.filter((entry) => entry.querySelector("svg") === null).map(wordsOf), []);
  });

  test("a button that turns several devices off says what becomes of them", async () => {
    // Catches `Turn off all` with the sentence of a single device beside it.
    const view = goldenView("simulator_running_with_connections");
    const [runtime] = runtimesOf(view);
    const [device] = devicesOf(runtime);
    const pattern = actionsOf(device.inspector)[0];
    const several: Action = { ...pattern, id: "disable", label: "Turn off all", enabled: true, reason: undefined };
    device.inspector.secondary = [...device.inspector.secondary.filter(({ id }) => id !== "disable"), several];
    await open(view);
    await page.select(device.id, device.inspector.title);
    const button = page.all(".side button").find((candidate) => wordsOf(candidate).startsWith("Turn off all"));
    const said = `${button?.title ?? ""} ${wordsOf(button?.closest(".more-entry") ?? button)}`;
    assert.ok(said.includes(view.explanations["Turn off all"]), said);
    assert.ok(!said.includes(view.explanations.disable), said);
  });

  test("an action that cannot be undone asks first", async () => {
    // Catches a Remove that acts on the first click, and a Cancel that acts.
    const view = goldenView("connections_and_connector_status");
    await open(view);
    const meter = runtimesOf(view).flatMap(devicesOf).find((device) => device.name === "Modbus meter")!;
    const remove = actionsOf(meter.inspector).find((action) => action.confirm !== undefined)!;
    await page.select(meter.id, meter.inspector.title);
    page.click(page.button(remove.label, ".side"));
    await page.until("the question", () => page.words(".side").includes(remove.confirm!.text));
    page.click(page.button(remove.confirm!.cancel, ".side"));
    await page.until("the button again", () => !page.words(".side").includes(remove.confirm!.text));
    assert.deepStrictEqual(page.asked, []);
    page.click(page.button(remove.label, ".side"));
    await page.until("the question again", () => page.words(".side").includes(remove.confirm!.text));
    page.click(page.button(remove.confirm!.confirm, ".side"));
    const asked = await page.until("the removal", () => page.asked[0]);
    assert.strictEqual(asked.body.op.action, (remove.op as { action: string }).action);
  });

  test("every runtime has one plus, which adds a device to it", async () => {
    // Owner, 23 December 2026: places to add that are intuitive, and a button that never carries a name. Catches a
    // runtime without a plus, one that stands there several times, and one that opens the window for another runtime.
    const view = goldenView("computers_of_the_user");
    await open(view);
    const runtimes = runtimesOf(view).filter((runtime) => runtime.hidden !== true);
    const plusses = page.all(".add-here");
    assert.deepStrictEqual(plusses.map(nameOf), runtimes.map(({ slot }) => slot.label));
    assert.deepStrictEqual([...new Set(plusses.map(wordsOf))], ["Add device"], "it has the same words everywhere");
    page.click(plusses[plusses.length - 1]);
    await page.until("the window that adds a device", () => page.one(".window"));
  });

  test("a runtime that can get no device yet says why, and opens no window", async () => {
    // Specification 25 §5.2 and rule 8. Catches a grey button that opens the window for another runtime.
    const view = goldenView("computers_of_the_user");
    const [runtime] = runtimesOf(view).filter(({ hidden }) => hidden !== true);
    const reason = "Add this runtime first. Then it can get devices.";
    Object.assign(runtime.slot.actions[0], { enabled: false, reason });
    await open(view);
    const [button] = page.all(".add-here").filter((shown) => nameOf(shown) === runtime.slot.label);
    assert.strictEqual(button.getAttribute("aria-disabled"), "true");
    page.click(button);
    await page.until("the reason", () => page.words(".menu").includes(reason));
    assert.strictEqual(page.one(".window"), null);
  });

  test("every computer and chip has the button that adds a runtime, and a grey one says why it cannot", async () => {
    // Specification 25 §5.2 and rule 8. Catches a runtime that stands in no computer, a computer without its button,
    // words that differ from one computer to the next, and a grey button that says nothing when it is pressed.
    const view = goldenView("three_runtimes_on_two_computers_with_a_chip");
    await open(view);
    const headOf = ({ heading }: Computer) =>
      page.all(".computer-head").find((head) => wordsOf(head.querySelector(".computer-name")) === heading);
    const buttonOf = (computer: Computer) => headOf(computer).querySelector(".add-runtime");
    assert.strictEqual(page.all(".computer-head").length, view.computers.length);
    assert.deepStrictEqual([...new Set(view.computers.map(buttonOf).map(wordsOf))], ["Add runtime"]);
    const [chip] = view.computers.filter(({ add }) => !add.enabled);
    assert.ok(chip?.add.reason, "a chip runs one runtime");
    page.click(buttonOf(chip));
    await page.until("the reason", () => page.words(".menu").includes(chip.add.reason!));
    assert.deepStrictEqual(page.asked, [], "nothing is asked for");
    page.click(page.button("Close", ".menu"));
    await page.until("the closed reason", () => page.one(".menu") === null);
    const [other] = view.computers.filter(({ add }) => add.enabled);
    page.click(buttonOf(other));
    const { body } = await page.until("what the button asks for", () => page.asked[0]);
    assert.ok(other.add.op.kind === "rust" && JSON.stringify(body).includes(JSON.stringify(other.add.op.payload)), JSON.stringify(body));
  });

  test("a long name goes on in the next line between its words, and never inside an address", async () => {
    // Two runtimes of one name are each followed by where they run. Catches `(192.168.60.40:` above `9902)`.
    const view = goldenView("three_runtimes_on_two_computers_with_a_chip");
    const runtime = view.computers.flatMap(({ runtimes }) => runtimes)[0];
    runtime.name = "Wrapping_line (192.168.60.40:9902)";
    page = await DevicesDrawn.open(view);
    const name = page.all(".card.plc .card-name").find((shown) => wordsOf(shown) === runtime.name);
    assert.deepStrictEqual(name?.innerHTML.split("<wbr>"), ["Wrapping_", "line ", "(192.168.60.40:9902)"]);
  });

  test("a computer without a runtime says so in its place, with what comes next", async () => {
    // Specification 25 §5.12. Catches an empty frame, and an installation of which only the panel tells.
    const view = goldenView("computers_of_the_user");
    await open(view);
    const places = view.computers.flatMap(({ vacancy }) => (vacancy === undefined ? [] : [vacancy]));
    assert.ok(places.length > 1, "one is empty, and one is being set up");
    const said = page.all(".vacant").map(wordsOf);
    for (const { state, text, next } of places) {
      const words = [state.word, text, next?.label].filter((word) => word !== undefined);
      assert.ok(said.some((place) => words.every((word) => place.includes(word))), `${words.join(", ")}: ${said.join(" | ")}`);
    }
    assert.strictEqual(said.length, places.length);
  });

  test("a computer is moved by its head, with everything that is in it", async () => {
    // Specification 25 §5.11. Catches a computer that leaves its runtimes behind, and one that takes others along.
    const view = goldenView("three_runtimes_on_two_computers_with_a_chip");
    await open(view);
    const [computer] = view.computers.filter(({ runtimes }) => runtimes.length > 1);
    const placeOf = (id: string): [number, number] => {
      const covers = page.all("[data-item]").filter((cover) => cover.getAttribute("data-item") === id);
      const [, x, y] = /translate\((-?[\d.]+)px, ?(-?[\d.]+)px\)/.exec(covers[0].closest(".react-flow__node").style.transform)!;
      return [Number(x), Number(y)];
    };
    const all = view.computers.flatMap(({ id, runtimes }) => [id, ...runtimes.map((runtime) => runtime.id)]);
    const before = new Map(all.map((id) => [id, placeOf(id)]));
    const zoom = Number(/scale\(([\d.]+)\)/.exec(page.one(".react-flow__viewport").style.transform)![1]);
    const head = page.all(".computer-head").find((own) => wordsOf(own).includes(computer.heading));
    page.drag(head.querySelector(".cover"), [60 * zoom, 120 * zoom]);
    await page.until("the computer in its new place", () => placeOf(computer.id)[1] > before.get(computer.id)![1]);
    const own = [computer.id, ...computer.runtimes.map((runtime) => runtime.id)];
    const moved = (id: string) => placeOf(id).map((at, axis) => Math.round(at - before.get(id)![axis]));
    for (const id of all) {
      assert.deepStrictEqual(moved(id), own.includes(id) ? moved(computer.id) : [0, 0], id);
    }
  });

  test("the arrow keys lead from card to card, also from a button on a card", async () => {
    // Catches a canvas that nobody can use without a mouse.
    const view = goldenView("simulator_running_with_connections");
    await open(view);
    const [runtime] = runtimesOf(view);
    const [meter] = devicesOf(runtime);
    const at = () => page.focused()?.getAttribute("data-item");
    for (const start of [".card.plc .cover", ".card.plc .chip", ".card.plc .add-here"]) {
      page.one(start).focus();
      page.key("ArrowDown", page.one(start));
      assert.strictEqual(at(), meter.id, `down from ${start}`);
    }
    page.key("ArrowUp", page.focused());
    assert.strictEqual(at(), runtime.id, "and up again");
  });

  test("the list has a row for every item and opens the same panel", async () => {
    const view = goldenView("servers_and_ads_client");
    await open(view);
    page.click(page.button(view.toolbar.view_switch?.list ?? "List", ".toolbar"));
    await page.until("the list", () => page.one(".table"));
    assert.deepStrictEqual(page.all(".row-name").map(wordsOf), view.list.rows.map((row) => row.cells.name));
    page.click(page.all(".row-name").at(-1));
    await page.until("its panel", () => page.words(".side .side-head").includes(view.list.rows.at(-1)!.cells.name));
    // Specification 25 §5.14, "What is chosen is always seen".
    assert.strictEqual(page.shown.at(-1), page.all(".table tbody tr").at(-1), "its row is brought into view");
  });

  test("found things stand on a shelf of their own until the user keeps or hides one", async () => {
    // Owner, 19 December 2026: "Show discoveries on the canvas automatically and let me choose which to keep". Catches a
    // find among the saved equipment, a find that cannot be put aside, and an Add that asks for something else.
    const view = goldenView("shelf_after_a_search");
    await open(view);
    const isKnown = (card: DevicesView["shelf"]["cards"][number]) => card.known !== undefined && card.add === undefined;
    const cards = view.shelf.cards.filter((card) => !isKnown(card));
    assert.deepStrictEqual(page.all(".found-name").map(wordsOf), cards.map((card) => card.title));
    // What the canvas has already is one line, which leads to it.
    const known = view.shelf.cards.filter(isKnown);
    assert.ok(known.length > 0 && known.every((card) => page.words(".shelf-known").includes(card.title)));
    // Each has one button, whose words say what it does, or the reason why it has none.
    page.all(".found-card").forEach((drawn, index) => {
      const { add, note } = cards[index];
      assert.deepStrictEqual([...drawn.querySelectorAll(".button")].map(wordsOf), add === undefined ? [] : [add.word]);
      assert.ok(add !== undefined || (note !== undefined && wordsOf(drawn).includes(note)), cards[index].title);
    });
    page.click(page.button(cards[0].add!.label, ".shelf"));
    const asked = await page.until("the form", () => page.asked[0]);
    assert.deepStrictEqual(asked.body.op.payload, (cards[0].add!.actions[0].op as { payload: unknown }).payload);
    // A chip can be used in two ways: its button installs truST, and its menu holds the other one.
    const chip = cards.find((card) => card.title === "ESP32-C6")!;
    page.click(page.button(`More for ${chip.title}`, ".shelf"));
    await page.until("the menu", () => page.one(".menu"));
    assert.deepStrictEqual(page.all(".menu button").map(wordsOf), ["Add", "Ignore in this project"]);
  });

  const kindOf = (view: DevicesView) => view.add.groups
    .flatMap((group) => group.entries)
    .find(({ action }) => action.enabled && action.op.kind === "rust" && action.op.action === "form.open")!;
  /** The window that adds something, with the form that the engine answers to a chosen kind. */
  const openForm = async (form: Body, answer: (asked: Asked) => unknown = () => ({ ok: true, effects: [], refresh: "none" })) => {
    const view = goldenView("servers_and_ads_client");
    await open(view, (asked) =>
      asked.body.op?.action === "form.open" ? { ok: true, form, effects: [], refresh: "none" } : answer(asked),
    );
    page.click(page.one(".toolbar .button.primary"));
    await page.until("the window", () => page.one(".window"));
    page.click(page.all(".kind").find((kind) => wordsOf(kind).includes(kindOf(view).title)));
    await page.until("the form", () => page.one(".short-form form") && page.words(".short-form").includes(form.title));
  };

  test("the plus of a runtime adds the chosen device to that runtime", async () => {
    // Catches a window that adds the device to the first runtime, wherever it was opened.
    const view = goldenView("servers_and_ads_client");
    await open(view);
    const runtime = runtimesOf(view)[runtimesOf(view).length - 1];
    page.click(page.all(".add-here").at(-1));
    await page.until("the window", () => page.one(".window"));
    page.click(page.all(".kind").find((kind) => wordsOf(kind).includes(kindOf(view).title)));
    const asked = await page.until("the form", () => page.asked.find(({ body }) => body.op?.action === "form.open"));
    assert.strictEqual(asked.body.op.payload.runtime, runtime.id);
  });

  for (const name of goldenNames("devices_forms")) {
    test(`draws every setting of the form ${name}`, async () => {
      // Catches a field that nobody draws, one without a name for a screen reader, a credential that is shown, and a
      // refused value whose reason is missing.
      const form = golden<Body>("devices_forms", name);
      await openForm(form);
      page.all(".short-form .fold > summary, .short-form [aria-expanded=false]").forEach((fold) => page.click(fold));
      for (const section of form.sections as Body[]) {
        for (const field of section.fields as Body[]) {
          if (field.visible_when !== undefined) {
            continue;
          }
          await page.until(`the question for ${field.label}`, () => page.words(".short-form").includes(field.label));
          if (field.error !== undefined) {
            assert.ok(page.words(".short-form").includes(field.error), `${field.label} says why: ${field.error}`);
          }
        }
      }
      for (const input of page.all(".short-form input, .short-form select")) {
        const labels = [...(input.labels ?? [])].map(wordsOf).join("");
        assert.ok(labels !== "" || input.getAttribute("aria-label") || input.getAttribute("aria-labelledby"), input.outerHTML);
      }
      const secrets = (form.sections as Body[]).flatMap((section) => section.fields).filter((field: Body) => field.kind === "secret");
      assert.ok(page.all(".short-form input[type=password]").length >= secrets.filter((field: Body) => !field.visible_when).length);
      assert.deepStrictEqual(page.errors, []);
    });
  }

  /** The field of a form whose name starts with `label`. */
  const fieldOf = (label: string) =>
    page.all(".short-form input").find((input) => [...(input.labels ?? [])].some((own) => wordsOf(own).startsWith(label)));
  /** A question of the engine to the pane `pane`: its button leads on, and nothing is done yet. */
  const asks = (pane: string, text: string) => ({
    ok: false,
    effects: [],
    refresh: "none",
    notice: {
      pane,
      tone: "warning",
      text,
      field_errors: [],
      actions: [
        { id: "yes", label: "Continue", enabled: true, emphasis: "primary", op: { kind: "rust", action: "connection.save", payload: {} } },
      ],
    },
  });

  test("a form marks what has to be filled in, and says at its buttons when the device is used", async () => {
    // Specification 25 §5.9 and §5.14. Catches a question that nobody sees until it is refused, a star at a setting that
    // has its value, and the sentence on when the device is used out of sight under a long form.
    const form = golden<Body>("devices_forms", "modbus_tcp_prefilled");
    await openForm(form);
    const nameOfField = (label: string) => wordsOf(fieldOf(label).closest(".field").querySelector(".field-name"));
    assert.strictEqual(nameOfField("Address"), "Address *");
    assert.strictEqual(nameOfField("Unit ID"), "Unit ID");
    assert.ok(form.note.length > 0);
    assert.strictEqual(page.words(".form-foot .info"), form.note);
    assert.strictEqual(page.all(".short-form .info").length, 1, "it is said once");
  });

  test("a question about a form takes the place of the form's own button", async () => {
    // Specification 25 §5: "one question at a time with one main button". Catches `Add` beside `Continue`, where one of
    // the two only asks the same question again.
    const form = golden<Body>("devices_forms", "modbus_tcp_prefilled");
    const question = "Modbus device exchanges all outputs of the program, so the new values go to it too.";
    await openForm(form, () => asks(`form:${form.id}`, question));
    const main = () => page.all(".form-foot .button.primary").map(nameOf);
    assert.deepStrictEqual(main(), ["Add"]);
    page.click(page.button("Add", ".form-foot"));
    await page.until("the question", () => page.words(".form-foot").includes(question));
    assert.deepStrictEqual(main(), ["Continue"]);
    page.type(fieldOf("Address"), "192.168.1.51:502");
    page.key("Enter", fieldOf("Address"));
    const sent = page.asked.filter(({ body }) => body.op?.action === "connection.save");
    assert.strictEqual(sent.length, 1, "nothing is sent before the answer");
  });

  test("a double click on Add adds one device", async () => {
    // Specification 25 §5.14: "A form sends one request at a time". Catches two devices of one double click, and a button
    // that is dead after its first answer.
    const form = golden<Body>("devices_forms", "modbus_tcp_prefilled");
    const refused = { ok: false, effects: [], refresh: "none" };
    await openForm(form, () => refused);
    const sent = () => page.asked.filter(({ body }) => body.op?.action === "connection.save").length;
    page.click(page.button("Add", ".form-foot"));
    page.click(page.button("Add", ".form-foot"));
    assert.strictEqual(sent(), 1);
    await page.until("a second try", () => {
      page.click(page.button("Add", ".form-foot"));
      return sent() === 2;
    });
  });

  test("a device without values of its own says that it exchanges all of the program", async () => {
    // Specification 25 §5.14. Catches `Nothing` at a device that reads every input of the program.
    const form = golden<Body>("devices_forms", "modbus_tcp_edit");
    await openForm(form);
    const reads = () => page.one(`[id="${form.id}-input_points"]`);
    assert.ok(wordsOf(reads()).startsWith("All inputs of the program"), wordsOf(reads()));
    page.click([...reads().querySelectorAll("button")].find((button: any) => nameOf(button) === "Add"));
    await page.until("the value", () => reads().querySelector("fieldset"));
    page.click(reads().querySelector(".item-remove"));
    await page.until("the empty list", () => wordsOf(reads()).startsWith("Nothing"));
  });

  test("a window without kinds says why, and blames no search", async () => {
    // Specification 25 §5.2. Catches `Nothing in the list is called “”` where the runtime cannot say what it can use.
    const view = goldenView("servers_and_ads_client");
    view.add.groups = [];
    view.add.catalog_state = "truST cannot tell which devices this runtime can use. Update truST, then try again.";
    await open(view);
    page.click(page.one(".toolbar .button.primary"));
    await page.until("the window", () => page.one(".window"));
    assert.ok(page.words(".catalog").includes(view.add.catalog_state));
    assert.ok(!page.words(".catalog").includes("Nothing in the list"), page.words(".catalog"));
  });

  test("the terminals of a bus show their place, and the chosen bus stands out", async () => {
    // Specification 25 §5.7: "blue edge, blue line = chosen", and the number before a terminal's name is its place on the
    // bus. Catches a chosen bus that nothing on the canvas shows.
    const view = goldenView("ethercat_with_subdevices");
    await open(view);
    assert.deepStrictEqual(page.all(".card.device .position").map(wordsOf), ["0", "1", "2"]);
    const frame = () => page.one(".group").getAttribute("data-selected");
    assert.strictEqual(frame(), "false");
    page.click(page.one(".line-label"));
    await page.until("the panel of the bus", () => page.words(".side .side-head").includes("EtherCAT bus"));
    assert.strictEqual(frame(), "true");
    page.key("Escape");
    await page.until("the bus as before", () => frame() === "false");
  });

  test("the list of problems names each thing once, with what is wrong and the way there", async () => {
    // Specification 25 §5.10. Catches a problem without its place, and a button that leads to another thing.
    const view = goldenView("faults_and_warnings");
    await open(view);
    page.click(page.one("footer.bottom .problems"));
    await page.until("the problems", () => page.words(".side .side-head").includes("Issues"));
    const groups = page.all(".issue-group");
    assert.deepStrictEqual(groups.map((group) => wordsOf(group.querySelector("h3"))), view.issues.groups.map((group) => group.item_name));
    view.issues.groups.forEach((group, index) => {
      for (const issue of group.issues) {
        assert.ok(wordsOf(groups[index]).includes(issue.text), `${group.item_name}: ${issue.text}`);
        assert.ok(issue.detail === undefined || wordsOf(groups[index]).includes(issue.detail), issue.detail);
      }
    });
    page.click(page.button("Show", ".issue-group:last-child"));
    const last = view.issues.groups[view.issues.groups.length - 1];
    await page.until(`the panel of ${last.item_name}`, () => page.words(".side .side-head").includes(last.item_name));
  });

  test("Back leads from a chosen kind to the list again", async () => {
    // Specification 25 §5.11: a narrow window shows the list or the form. Catches one that keeps the user in a form.
    const form = golden<Body>("devices_forms", "mqtt_new");
    await openForm(form);
    const step = () => page.one(".window-body").getAttribute("data-step");
    assert.strictEqual(step(), "form");
    page.click(page.button("Back", ".short-form"));
    await page.until("the list", () => step() === "list" && !page.words(".short-form").includes(form.title));
    page.click(page.one(".kind:not(:disabled)"));
    await page.until("the form of another choice", () => step() === "form");
  });

  test("a chip's form sends what the user typed, and forgets the password", async () => {
    // Catches a Wi-Fi password that stays in the page after it was sent.
    const form = golden<Body>("devices_forms", "chip_install");
    await openForm(form);
    page.type(fieldOf("Name"), "mixer");
    page.type(fieldOf("Wi-Fi network"), "plant");
    page.type(fieldOf("Wi-Fi password"), "s3cret-wifi");
    page.click(page.button("Install truST", ".short-form"));
    const sent = await page.until("the installation", () => page.asked.find(({ body }) => body.op?.action === "chip.install"));
    assert.deepStrictEqual(sent.body.op.payload, form.buttons[0].op.payload);
    assert.deepStrictEqual(sent.body.values, { name: "mixer", wifi: "plant", password: "s3cret-wifi", reset: false, folder: "" });
    assert.ok(!JSON.stringify(page.told).includes("s3cret-wifi"), "what the page keeps for later holds no password");
  });

  test("the choice of variables sends the ticked ones, and a question takes the place of Save", async () => {
    // Catches a tick that is lost between two answers of a device that is still being read, and a `Save` beside the
    // question that it asked.
    const browse = golden<Body>("devices_browse", "globals");
    const view = goldenView("simulator_running_with_connections");
    const pane = { kind: "browse", request: { kind: browse.kind, session: "s", source: {} } };
    const opening = { ...actionsOf(runtimesOf(view)[0].inspector)[0], id: "variables", label: "Choose variables", enabled: true };
    runtimesOf(view)[0].inspector.primary = [{ ...opening, op: { kind: "ui", ui: { kind: "open", pane } } } as unknown as Action];
    const question = "This turns on all Siemens S7 devices of the runtime Filling: Oven, Press and Mixer.";
    await open(view, (asked) => (asked.command === "browse" ? browse : asks("browse", question)));
    await page.select(runtimesOf(view)[0].id, runtimesOf(view)[0].inspector.title);
    page.click(page.button("Choose variables", ".side"));
    const box = await page.until("the variables", () => page.all(".side .tag-row input").find((input) => !input.checked && !input.disabled));
    page.click(box);
    await page.until("the count beside the button", () => page.words(".side .counted") === browse.save.add[0]);
    // Specification 25 §5.4: the text says what the save does, "such as `Adds 7 variables, removes 1.`".
    const ticked = () => page.all(".side .tag-row input").find((input) => input !== box && input.checked && !input.disabled);
    const used = ticked();
    page.click(used);
    const both = "Publishes 1 variable, stops publishing 1.";
    await page.until("what goes too", () => page.words(".side .counted") === both);
    page.click(used);
    await page.until("the count as before", () => page.words(".side .counted") === browse.save.add[0]);
    page.click(page.button("Save", ".side"));
    const saved = await page.until("the save", () => page.asked.find(({ body }) => body.op?.action === "browse.save"));
    assert.strictEqual((saved.body.values.add ?? []).length, 1, JSON.stringify(saved.body.values));
    await page.until("the question", () => page.words(".side").includes(question));
    assert.deepStrictEqual(page.all(".side .button.primary").map(nameOf), ["Continue"]);
  });

  test("a channel that nobody has ticked shows what the program calls it", async () => {
    // Specification 25 §5.4: the channel keeps the program's own variable, "and the window names it". Catches a name
    // that comes only after the tick, and one beside a channel that has none.
    const browse = golden<Body>("devices_browse", "channels");
    const view = goldenView("simulator_running_with_connections");
    const pane = { kind: "browse", request: { kind: browse.kind, session: "s", source: {} } };
    const [runtime] = runtimesOf(view);
    const opening = { ...actionsOf(runtime.inspector)[0], id: "variables", label: "Choose channels", enabled: true };
    runtime.inspector.primary = [{ ...opening, op: { kind: "ui", ui: { kind: "open", pane } } } as unknown as Action];
    await open(view, () => browse);
    await page.select(runtime.id, runtime.inspector.title);
    page.click(page.button("Choose channels", ".side"));
    await page.until("the channels", () => page.words(".side").includes("Channel 2"));
    const own = browse.parts[0].nodes[0].children.filter((node: Body) => node.variable !== undefined && !node.used);
    assert.deepStrictEqual(own.map((node: Body) => node.variable), ["Lamp"], "the recorded bus has such a channel");
    const rows = page.all(".side .tag-row").map(wordsOf);
    assert.strictEqual(rows.filter((row) => row.includes("Lamp")).length, 1, rows.join(" | "));
    assert.ok(rows.some((row) => row.includes("Channel 2") && row.includes("Lamp")), rows.join(" | "));
  });

  test("a setting offers what there is, and an empty list says what that means", async () => {
    // Specification 25 §5.9 and §5.14. Catches `mock` where the form offers `Without hardware`, which what the user
    // types then takes the place of, a path that is cut off beside its name, and a list without entries that leaves open what the device exchanges.
    const row = { present: true, removable: true, required: false, advanced: false };
    const address = "/etc/trust/certificates/the-broker-of-the-line.pem";
    const settings: SettingsAnswer = {
      title: "EtherCAT bus",
      owner: "connection",
      effect: "",
      revision: "1",
      problems: [],
      saved: false,
      sections: [
        {
          id: "device",
          title: "",
          document: "io.toml",
          nodes: [
            {
              ...row, id: "adapter", kind: "text", label: "Network port", key: "adapter", value: "mock",
              choices: [{ value: "mock", label: "Without hardware" }, { value: "enp3s0", label: "enp3s0" }],
            },
            { ...row, id: "ca", kind: "text", label: "CA certificate", key: "tls_ca_path", value: address },
            { ...row, id: "in", kind: "list", label: "The program reads", key: "input_points", summary: "Nothing", nodes: [], add: "Add value" },
          ],
        },
      ],
    };
    const view = goldenView("simulator_running_with_connections");
    const [runtime] = runtimesOf(view);
    runtime.inspector.settings = true;
    await open(view, ({ command }) => (command === "settings" ? settings : { ok: true, effects: [], refresh: "none" }));
    await page.select(runtime.id, runtime.inspector.title);
    page.click(page.all(".side [role=tab]").find((tab) => wordsOf(tab) === "Settings"));
    const setting = (id: string) => page.one(`.side [data-setting$="${id}"]`);
    await page.until("the settings", () => setting("adapter"));
    const offered = () => page.all(".side .suggestions .button").map((button) => [wordsOf(button), button.getAttribute("aria-pressed")]);
    assert.deepStrictEqual(offered(), [["Without hardware", "true"], ["enp3s0", "false"]]);
    const port = () => setting("adapter").querySelector("input");
    assert.strictEqual(port().value, "Without hardware");
    port().focus();
    await page.until("room for another port", () => port().value === "");
    port().blur();
    await page.until("its name again", () => port().value === "Without hardware");
    page.click(page.button("enp3s0", ".side"));
    await page.until("the chosen port", () => port().value === "enp3s0");
    assert.deepStrictEqual(offered(), [["Without hardware", "false"], ["enp3s0", "true"]]);
    assert.strictEqual(setting("adapter").getAttribute("data-wide"), "false");
    assert.strictEqual(setting("ca").getAttribute("data-wide"), "true", "a long text has a line of its own");
    assert.strictEqual(page.words(".side .setting-note"), "Nothing");
  });

  const chipSettings: SettingsAnswer = {
    title: "Mixer",
    owner: "chip",
    effect: "The chip restarts to use them.",
    revision: "1",
    problems: [],
    saved: false,
    asks: { text: "Restart the chip to use these settings? Its program stops.", confirm: "Save and restart", cancel: "Cancel" },
    sections: [
      {
        id: "name",
        title: "Name",
        document: "device.toml",
        nodes: [
          { id: "device.name", kind: "text", label: "Name", key: "name", value: "mixer", present: true, removable: false, required: false, advanced: false },
        ],
      },
    ],
  };

  test("settings whose save stops a program ask first", async () => {
    // Specification 34 TARGET-02. Catches a Save that restarts a chip without a question, and a Cancel that saves.
    const view = goldenView("simulator_running_with_connections");
    const [runtime] = runtimesOf(view);
    runtime.inspector.settings = true;
    const modes = () => page.asked.filter(({ command }) => command === "settings").map(({ body }) => body.mode);
    await open(view, ({ command, body }) =>
      command === "settings" ? { ...chipSettings, saved: body.mode === "save" } : { ok: true, effects: [], refresh: "none" },
    );
    await page.select(runtime.id, runtime.inspector.title);
    page.click(page.all(".side [role=tab]").find((tab) => wordsOf(tab) === "Settings"));
    const input = await page.until("the setting", () => page.one(".side .setting input"));
    page.type(input, "press");
    await page.until("the checked change", () => modes().includes("preview"));
    const save = () => page.all(".save-bar .button").find((button) => nameOf(button) === "Save" && !button.disabled);
    const question = () => page.words(".save-bar").includes(chipSettings.asks!.text);
    page.click(await page.until("Save", save));
    await page.until("the question", question);
    page.click(page.button("Cancel", ".save-bar"));
    // The keys ask the same question as the button.
    page.key("s", input, { ctrlKey: true });
    await page.until("the question for the keys", question);
    page.click(page.button("Cancel", ".save-bar"));
    page.click(await page.until("Save again", save));
    assert.ok(!modes().includes("save"), "nothing is saved yet");
    await page.until("the question again", question);
    page.click(page.button("Save and restart", ".save-bar"));
    const saved = await page.until("the save", () => page.asked.find(({ body }) => body.mode === "save"));
    assert.strictEqual(saved.body.confirmed, true, "Rust saves nothing without the user's yes");
    await page.until("what comes next", () => page.words(".save-bar").includes("Saved"));
    assert.ok(!page.words(".save-bar").includes("Undo"), "a chip keeps no earlier settings");
  });

  test("a mistake of a file stands at its setting, and holds up only that file", async () => {
    // Specification 25 §5.10. Catches a Save that waits for a mistake in another file, one that does not wait for a
    // mistake in the same file, and a reason that says the name of its setting twice.
    const text = "Cycle time must be at least 1.";
    const answer: SettingsAnswer = {
      ...chipSettings,
      asks: undefined,
      problems: [{ document: "runtime.toml", id: "cycle", text }],
      sections: [
        ...chipSettings.sections,
        {
          id: "program",
          title: "Program",
          document: "runtime.toml",
          nodes: ["cycle", "level"].map((id) => ({
            id, kind: "text", label: id === "cycle" ? "Cycle time" : "Log", key: id, value: "0", present: true, removable: false, required: false, advanced: false,
          })),
        },
      ],
    };
    const view = goldenView("simulator_running_with_connections");
    const [runtime] = runtimesOf(view);
    runtime.inspector.settings = true;
    await open(view, ({ command }) => (command === "settings" ? answer : { ok: true, effects: [], refresh: "none" }));
    await page.select(runtime.id, runtime.inspector.title);
    page.click(page.all(".side [role=tab]").find((tab) => wordsOf(tab) === "Settings"));
    const inputOf = (id: string) => page.one(`.side [data-setting$="${id}"] input`);
    const lineOf = (title: string) => page.all(".side .setting-line").find((line) => wordsOf(line).startsWith(title));
    page.click(await page.until("the sections", () => lineOf("Name")));
    page.type(await page.until("the name", () => inputOf("device.name")), "press");
    const save = () => page.all(".save-bar .button").find((button) => nameOf(button) === "Save");
    await page.until("a change that can be saved", () => save()?.disabled === false);
    page.click(page.button("All settings", ".side"));
    page.click(await page.until("the other section", () => lineOf("Program")));
    await page.until("the reason at its setting", () => page.words('.side [data-setting$="cycle"]').includes(text));
    page.type(inputOf("level"), "debug");
    await page.until("the mistake that comes first", () => save()?.disabled === true);
    assert.strictEqual(page.words(".save-bar .problem-link"), text);
  });

  test("unsaved changes stand on the text that they were made on", async () => {
    // Specification 25 §5.9. Catches a preview that names the newest text as the one that the user edited, by which
    // a change reaches the connection that has the place now, and a change that stays after Rust took it back.
    const view = goldenView("simulator_running_with_connections");
    const [runtime] = runtimesOf(view);
    runtime.inspector.settings = true;
    let revision = 1;
    const back = { documents: ["device.toml"], text: "Your changes were taken back." };
    const settings = () => page.asked.filter(({ command }) => command === "settings").map(({ body }) => body);
    await open(view, ({ command, body }) => {
      if (command !== "settings") {
        return { ok: true, effects: [], refresh: "none" };
      }
      const now = { ...chipSettings, asks: undefined, revision: `${revision}` };
      return body.mode === "open" || revision < 3 ? now : { ...now, taken_back: back };
    });
    await page.select(runtime.id, runtime.inspector.title);
    page.click(page.all(".side [role=tab]").find((tab) => wordsOf(tab) === "Settings"));
    const input = await page.until("the setting", () => page.one(".side .setting input"));
    revision = 2;
    page.type(input, "press");
    const first = await page.until("the first look at the change", () => settings().find(({ mode }) => mode === "preview"));
    assert.strictEqual(first.revision, "1", "it was made on the first text");
    await new Promise((resolve) => setTimeout(resolve, 60));
    page.type(input, "press 2");
    const second = await page.until("the second look", () => settings().filter(({ mode }) => mode === "preview")[1]);
    assert.strictEqual(second.revision, "2", "the first look put it on the second text");
    revision = 3;
    page.click(await page.until("Save", () => page.all(".save-bar .button").find((button) => nameOf(button) === "Save" && !button.disabled)));
    await page.until("the message", () => page.words(".save-bar").includes(back.text));
    assert.strictEqual((page.one(".side .setting input") as HTMLInputElement).value, "mixer");
    assert.ok(!page.words(".save-bar").includes("1 change"), page.words(".save-bar"));
  });

  test("the traffic of a connection is shown as it was sent and can be kept", async () => {
    const view = goldenView("simulator_running_with_connections");
    const meter = devicesOf(runtimesOf(view)[0]).find((device) => device.name === "Modbus meter")!;
    meter.inspector.activity = true;
    const rows = [
      { seq: 1, time: "2026-12-22T12:00:00.001Z", direction: "out", length: 12, text: "............", hex: "00 01 00 00" },
      { seq: 2, time: "2026-12-22T12:00:00.004Z", direction: "in", length: 11, text: "...........", hex: "00 01 00 05" },
    ];
    await open(view, ({ command, body }) => {
      if (command !== "traffic") {
        return { ok: true, effects: [], refresh: "none" };
      }
      return body.save === undefined
        ? { rows: body.after === undefined ? rows : [], next: 2, lost: false, capture_name: "Modbus meter.pcapng" }
        : { saved: "/plant/Modbus meter.pcapng" };
    });
    await page.select(meter.id, meter.inspector.title);
    page.click(page.all(".side [role=tab]").find((tab) => wordsOf(tab) === "Activity"));
    await page.until("both pieces", () => page.all(".piece").length === rows.length);
    for (const row of rows) {
      assert.ok(page.words(".pieces").includes(row.hex));
    }
    page.click(page.button("Save capture…", ".side"));
    await page.until("where it is", () => page.words(".activity").includes("/plant/Modbus meter.pcapng"));
    assert.strictEqual(page.asked.at(-1)!.body.save, "Modbus meter.pcapng");
  });
});
