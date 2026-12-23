import * as assert from "assert";

import type { Action, Connection, DevicesView, Inspector, Runtime } from "../../devicesPanel/webview/types";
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
      if (view.empty === undefined) {
        const drawn = page.all(".card.plc").map(wordsOf);
        for (const runtime of runtimesOf(view).filter((candidate) => candidate.hidden !== true)) {
          assert.ok(
            drawn.some((words) => words.includes(runtime.name) && words.includes(runtime.state.word)),
            `${runtime.name} stands there as ${runtime.state.word}: ${drawn.join(" | ")}`,
          );
        }
        const said = page.words(".scene");
        for (const card of runtimesOf(view).flatMap((runtime) => runtime.branches.flatMap((branch) => branch.cards))) {
          assert.ok(said.includes(card.name) || /\d+ devices/.test(said), `${card.name} stands there`);
        }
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
    const items = [runtime, ...devicesOf(runtime)];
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

  test("Edit shows the free places and Done hides them", async () => {
    // Owner, 19 December 2026: "there shall be … empty slots with a plus sign". Catches places that are always there, and
    // a computer without a runtime that says nothing of how to get one.
    const view = goldenView("computers_of_the_user");
    await open(view);
    const bare = [
      ...view.computers.filter((computer) => computer.runtimes.length === 0),
      ...runtimesOf(view).filter((runtime) => runtime.empty_hint !== undefined),
    ].flatMap(({ slot }) => (slot === undefined ? [] : [slot.label]));
    assert.deepStrictEqual(page.all("button.slot").map(nameOf).sort(), bare.sort());
    page.click(page.one(".button.edit"));
    await page.until("the free places", () => page.all("button.slot").length > bare.length);
    const slots = view.computers.flatMap((computer) => (computer.slot === undefined ? [] : [computer.slot.label]));
    assert.ok(slots.length > 1, "the plant has several computers");
    for (const label of slots) {
      page.button(label, ".scene");
    }
    assert.strictEqual(nameOf(page.one(".button.edit")), view.toolbar.edit.done);
    page.click(page.one(".button.edit"));
    await page.until("the canvas without them", () => page.all("button.slot").length === bare.length);
    assert.strictEqual(page.told.filter((message) => message.type === "remember").at(-1)!.memory.editing, false);
  });

  test("the list has a row for every item and opens the same panel", async () => {
    const view = goldenView("servers_and_ads_client");
    await open(view);
    page.click(page.button(view.toolbar.view_switch?.list ?? "List", ".toolbar"));
    await page.until("the list", () => page.one(".table"));
    assert.deepStrictEqual(page.all(".row-name").map(wordsOf), view.list.rows.map((row) => row.cells.name));
    page.click(page.all(".row-name").at(-1));
    await page.until("its panel", () => page.words(".side .side-head").includes(view.list.rows.at(-1)!.cells.name));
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
    page.click(page.button(cards[0].add!.label, ".shelf"));
    const asked = await page.until("the form", () => page.asked[0]);
    assert.deepStrictEqual(asked.body.op.payload, (cards[0].add!.actions[0].op as { payload: unknown }).payload);
    // A chip can be used in two ways, so its Add asks which.
    const chip = cards.find((card) => card.title === "ESP32-C6")!;
    page.click(page.button(chip.add!.label, ".shelf"));
    await page.until("the two ways", () => page.one(".menu"));
    for (const way of chip.add!.actions) {
      assert.ok(page.words(".menu").includes(way.label));
    }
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
    await page.until("the form", () => page.words(".short-form").includes(form.title));
  };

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
    const field = (label: string) =>
      page.all(".short-form input").find((input) => [...(input.labels ?? [])].some((own) => wordsOf(own).startsWith(label)));
    page.type(field("Name"), "mixer");
    page.type(field("Wi-Fi network"), "plant");
    page.type(field("Wi-Fi password"), "s3cret-wifi");
    page.click(page.button("Install truST", ".short-form"));
    const sent = await page.until("the installation", () => page.asked.find(({ body }) => body.op?.action === "chip.install"));
    assert.deepStrictEqual(sent.body.op.payload, form.buttons[0].op.payload);
    assert.deepStrictEqual(sent.body.values, { name: "mixer", wifi: "plant", password: "s3cret-wifi", reset: false, folder: "" });
    assert.ok(!JSON.stringify(page.told).includes("s3cret-wifi"), "what the page keeps for later holds no password");
  });

  test("the choice of variables sends the ticked ones", async () => {
    // Catches a tick that is lost between two answers of a device that is still being read.
    const browse = golden<Body>("devices_browse", "globals");
    const view = goldenView("simulator_running_with_connections");
    const pane = { kind: "browse", request: { kind: browse.kind, session: "s", source: {} } };
    const opening = { ...actionsOf(runtimesOf(view)[0].inspector)[0], id: "variables", label: "Choose variables", enabled: true };
    runtimesOf(view)[0].inspector.primary = [{ ...opening, op: { kind: "ui", ui: { kind: "open", pane } } } as unknown as Action];
    await open(view, (asked) => (asked.command === "browse" ? browse : { ok: true, effects: [], refresh: "none" }));
    await page.select(runtimesOf(view)[0].id, runtimesOf(view)[0].inspector.title);
    page.click(page.button("Choose variables", ".side"));
    const box = await page.until("the variables", () => page.all(".side .tag-row input").find((input) => !input.checked && !input.disabled));
    page.click(box);
    await page.until("the counted button", () => page.all(".side .button.primary").some((button) => nameOf(button) === browse.save.add[0]));
    page.click(page.button(browse.save.add[0], ".side"));
    const saved = await page.until("the save", () => page.asked.find(({ body }) => body.op?.action === "browse.save"));
    assert.strictEqual((saved.body.values.add ?? []).length, 1, JSON.stringify(saved.body.values));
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
