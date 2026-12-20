// The workspace project's runtime runs on this computer, started from the command line as its README says (`trust-runtime
// build`, `trust-runtime run`), and VS Code opens the project folder it runs in. The side panel's Target picker offers it by
// its own name, the resource name of its runtime.toml, while it answers (specification 25, section 5.1); choosing it and
// pressing Connect connects to it
// with the endpoint and token that trust-runtime reports for the project, and the side panel's controller bar and the status
// bar show it running (sections 6.1 and 6.9); when the runtime stops the bar says it is not running. Choosing the Simulator puts
// every surface back on the Simulator. E2E_RUNTIME_PID is the runtime's process, which the journey stops as the user would
// stop it outside VS Code.
import * as vscode from "vscode";

import * as cdp from "../cdp";
import { assertNoFailedStep, describe as describeScreen, expect, open, openScreen, pressHome, Session, step } from "../session";

/** The tank example's runtime, by the resource name of its runtime.toml. */
const PROJECT = "Cpu";

type Panel = { panel: string; buttons: string[]; status: string[] };
type InspectorButton = { label: string; disabled: boolean; title: string };
type Inspector = { present: boolean; debugNotice: boolean; title: string; body: string; buttons: InspectorButton[] };

/** Reads `read` until `holds` or `ms` pass, and gives the last value. */
async function until<T>(read: () => Promise<T>, holds: (value: T) => boolean, ms: number): Promise<T> {
  const deadline = Date.now() + ms;
  let value = await read();
  while (!holds(value) && Date.now() < deadline) {
    await cdp.sleep(500);
    value = await read();
  }
  return value;
}

/** Opens the side panel's Target picker and gives its question. */
async function openPicker(s: Session): Promise<{ opened: string; question: cdp.QuickInput | null }> {
  await vscode.commands.executeCommand("workbench.view.extension.trust");
  await cdp.sleep(1_000);
  const opened = await cdp.evalWebview(s.wb, s.home ?? "",
    "var b=d.getElementById('targetButton');if(!b)return 'NONE';b.click();return 'CLICKED';");
  await cdp.sleep(1_500);
  return { opened, question: await cdp.quickInput(s.wb) };
}

async function panel(s: Session): Promise<Panel> {
  let shown: { body: string; [part: string]: unknown };
  try {
    shown = await describeScreen(s, s.home ?? "");
  } catch (error) {
    // The side panel may have been reloaded while the canvas was in front of it.
    s.home = await cdp.attachWebview(s.wb, "truST side panel",
      "d.body && /TARGET/.test(d.body.innerText) && [...d.querySelectorAll('button')].some(function (b) { return /Compile/.test(b.getAttribute('aria-label') || b.innerText); })",
      30_000);
    shown = await describeScreen(s, s.home);
  }
  return {
    panel: shown.body.slice(0, 400),
    buttons: Array.isArray(shown.buttons) ? shown.buttons.map(String) : [],
    status: await cdp.statusBar(s.wb),
  };
}

const CANVAS_READY = "d.querySelector('.react-flow') && d.body && /Devices & Connections/.test(d.body.innerText)";

/** Reads the open runtime inspector of Devices & Connections: its title and visible buttons. */
const INSPECTOR = String.raw`var text=function(e){return (e.innerText||e.textContent||'').replace(/\s+/g,' ').trim();};var aside=[...d.querySelectorAll('aside.trust-inspector')].find(function(a){return a.offsetParent!==null;});if(!aside)return JSON.stringify({present:false,title:'',body:'',buttons:[]});var titleEl=aside.querySelector('.trust-inspector__title')||aside.querySelector('header strong')||aside.querySelector('strong');return JSON.stringify({present:true,debugNotice:/Remote debugging is disabled/i.test(d.body.innerText),title:titleEl?text(titleEl):'',body:text(aside),buttons:[...aside.querySelectorAll('button')].filter(function(b){return b.offsetParent!==null;}).map(function(b){return {label:text(b)||b.getAttribute('aria-label')||b.title||'',disabled:Boolean(b.disabled||b.getAttribute('aria-disabled')==='true'),title:b.getAttribute('title')||''};})});`;

async function inspector(s: Session, canvas: string): Promise<Inspector> {
  return JSON.parse(await cdp.evalWebview(s.wb, canvas, INSPECTOR)) as Inspector;
}

/** Selects the runtime's own card on the Devices & Connections canvas as a pointer click does. */
function selectRuntimeCard(s: Session, canvas: string): Promise<string> {
  return cdp.evalWebview(s.wb, canvas, [
    "var w=d.defaultView||window;",
    `var wanted=${JSON.stringify(PROJECT)};`,
    "var node=[...d.querySelectorAll('.react-flow__node-runtime')].find(function(n){return (n.textContent||'').includes(wanted);});",
    "if(!node)return 'NO_NODE';",
    "node.scrollIntoView({block:'center'});",
    "var r=node.getBoundingClientRect();",
    "var cx=r.left+r.width/2,cy=r.top+Math.min(18,r.height/2);",
    "['pointerdown','pointerup'].forEach(function(t){try{node.dispatchEvent(new w.PointerEvent(t,{bubbles:true,cancelable:true,clientX:cx,clientY:cy,pointerId:1,button:0,isPrimary:true}));}catch(e){}});",
    "try{node.dispatchEvent(new w.MouseEvent('click',{bubbles:true,cancelable:true,clientX:cx,clientY:cy,button:0}));}catch(e){}",
    "return 'CLICKED:'+(node.getAttribute('data-id')||'');",
  ].join("\n"));
}

/** Clicks the visible button `label` of the open runtime inspector. */
function clickInspector(s: Session, canvas: string, label: string): Promise<string> {
  return cdp.evalWebview(s.wb, canvas, [
    `var wanted=${JSON.stringify(label)};`,
    "var text=function(e){return (e.innerText||e.textContent||'').replace(/\\s+/g,' ').trim();};",
    "var aside=[...d.querySelectorAll('aside.trust-inspector')].find(function(a){return a.offsetParent!==null;});",
    "if(!aside)return 'NO_INSPECTOR';",
    "var b=[...aside.querySelectorAll('button')].find(function(x){return x.offsetParent!==null&&((text(x)||x.getAttribute('aria-label')||x.title||'')==wanted);});",
    "if(!b)return 'NO_BUTTON';",
    "if(b.disabled||b.getAttribute('aria-disabled')==='true')return 'DISABLED';",
    "b.click();",
    "return 'CLICKED';",
  ].join("\n"));
}

type LiveValues = {
  state: string;
  target: string;
  scan: number | null;
  rows: { name: string; address: string; value: string }[];
};

/** Read the open pane in place. Refocusing it would refresh the header and mask a stale status (§4.4). */
async function readLive(s: Session, live: string): Promise<LiveValues> {
  const raw = await cdp.evalWebview(s.wb, live, `
    const text = (selector, root = d) => root.querySelector(selector)?.innerText.trim() || "";
    const scan = text("#scanLabel").match(/^scan #([0-9]+)$/);
    return JSON.stringify({
      state: text("#runtimeStatusText"),
      target: text("#targetLabel"),
      scan: scan ? Number(scan[1]) : null,
      rows: [...d.querySelectorAll("#sections .row")].map(row => ({
        name: text(".name div", row), address: text(".name .address", row), value: text(".value", row)
      }))
    });`);
  return JSON.parse(raw) as LiveValues;
}

function connectedLiveValues(view: LiveValues): boolean {
  return view.state === "Connected" && view.target === PROJECT && view.scan !== null &&
    ["%IL0", "%QL0"].every((address) =>
      view.rows.some((row) => row.address === address && row.name && row.value));
}

async function advancingLiveValues(s: Session, live: string, stableMs = 0): Promise<LiveValues> {
  const first = await cdp.pollValue("the project's connected Live Values and tank rows",
    () => readLive(s, live), connectedLiveValues, 30_000);
  const started = Date.now();
  // After reconnect, check every sample beyond both delayed disconnect notices (100 and 500 ms).
  // Fail immediately on a regression, even if a later refresh would recover.
  let shown = first;
  do {
    await cdp.sleep(100);
    shown = await readLive(s, live);
    expect(connectedLiveValues(shown), `Live Values lost its connected header, scan or rows: ${JSON.stringify(shown)}`);
    if (Date.now() - started >= stableMs && (shown.scan ?? -1) > (first.scan ?? -1)) return shown;
  } while (Date.now() - started < 15_000);
  throw new Error(`The live scan did not advance from ${first.scan}: ${JSON.stringify(shown)}`);
}

/** Finds the open Devices & Connections webview again, keeping `current` when it is still alive. */
async function canvasWebview(s: Session, current: string): Promise<string> {
  try {
    return await cdp.attachWebview(s.wb, "Devices & Connections", CANVAS_READY, 15_000);
  } catch (error) {
    if (current) {
      const alive = await cdp.evalWebview(s.wb, current, "return String(Boolean(d.querySelector('.react-flow')));")
        .catch(() => "false");
      if (alive === "true") return current;
    }
    throw error;
  }
}

const offers = (question: cdp.QuickInput | null, label: string) => (question?.items ?? []).some((item) => item.includes(label));
const names = (status: string[], label: string) => (status || []).some((item) => item.includes(label));

suite("F23: the project's own runtime in the Target picker", () => {
  let s: Session;
  let live = "";
  let canvas = "";
  const debugStarts: string[] = [];
  let debugListener: vscode.Disposable | undefined;
  suiteSetup(async () => {
    debugListener = vscode.debug.onDidStartDebugSession((session) => {
      debugStarts.push(`${session.type}:${session.name}`);
    });
    s = await open(process.env.E2E_SESSION || "f23-project-runtime");
  });
  suiteTeardown(() => { debugListener?.dispose(); });

  test("offers, selects and connects to the runtime started outside VS Code", async () => {
    await step(s, "offered", async () => {
      const picker = await openPicker(s);
      expect(picker.opened === "CLICKED", `the side panel has its Target button: ${picker.opened}`);
      expect(offers(picker.question, PROJECT), `the picker offers ${PROJECT}: ${JSON.stringify(picker.question)}`);
      return { ...(await panel(s)), ...picker };
    });
    await step(s, "selected", async () => {
      const picked = await cdp.answerQuickInput(s.wb, { pattern: `^\\s*${PROJECT}` });
      expect(picked !== "NO_ITEM", `the picker lets the user choose ${PROJECT}`);
      const shown = await until(() => panel(s), (p) => p.panel.includes(PROJECT), 10_000);
      expect(shown.panel.includes(PROJECT), `the side panel's Target names ${PROJECT}: ${shown.panel}`);
      return { picked, ...shown };
    });
    await step(s, "connected", async () => {
      const clicked = await pressHome(s, "^Connect$");
      // Connect connects without a debug session (specification 25, section 6.1): the button beside the Target becomes
      // Disconnect, and the status bar names the runtime and its state (section 6.9). The tank example keeps debugging
      // disabled (`debug_enabled = false`), which the bar's Debug says.
      const answered = (p: Panel) =>
        names(p.status, `${PROJECT} running`) && p.buttons.some((button) => /^Disconnect$/.test(button));
      const shown = await until(() => panel(s), answered, 20_000);
      const notes = await cdp.notifications(s.wb).catch(() => [] as string[]);
      expect(!notes.some((note) => /Could not connect/.test(note)), `Connect reached the runtime: ${JSON.stringify(notes)}`);
      expect(answered(shown), `the status bar and the side panel show the runtime Connect reached: ${JSON.stringify(shown.status)} ${JSON.stringify(shown.buttons)} ${shown.panel}`);
      return { clicked, ...shown };
    });
    await step(s, "live-values", async () => {
      // Connect may have opened Live Values to say why there is no session; a closed one opens anew.
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      live = await openScreen(s, "Live Values", () => pressHome(s, "Live Values"));
      const shown = await advancingLiveValues(s, live);
      const text = (await describeScreen(s, live)).body.slice(0, 900);
      expect(!/Target\s+Simulator/.test(text), `Live Values is on the project's runtime, not the Simulator: ${text}`);
      return { text, live: shown };
    });
    await step(s, "canvas", async () => {
      // The external keeps_control runtime that the sidebar connected owns only its session and its program's
      // Start/Stop, decided by the bar's rules (specification 25 sections 5.1, 5.12 and 6.1). Selecting its card opens
      // the real runtime inspector, whose actions are blocking checks and never change the running program.
      canvas = await openScreen(s, "Devices & Connections", () => pressHome(s, "Devices & Connections"));
      await cdp.pollValue("the Devices & Connections canvas", () =>
        cdp.evalWebview(s.wb, canvas, "return String(Boolean(d.querySelector('.react-flow')));"),
        (value) => value === "true", 30_000);
      const selected = await cdp.pollValue(`the ${PROJECT} runtime card`, () => selectRuntimeCard(s, canvas),
        (value) => value.startsWith("CLICKED:"), 30_000);
      expect(selected.startsWith("CLICKED:"), `the canvas draws the ${PROJECT} runtime card: ${selected}`);
      const shown = await cdp.pollValue("the runtime inspector", () => inspector(s, canvas),
        (value) => value.present && value.title.includes(PROJECT) && value.buttons.length > 0 && value.debugNotice, 30_000);
      expect(shown.present && shown.title.includes(PROJECT),
        `selecting the ${PROJECT} card opens its runtime inspector: ${JSON.stringify(shown)}`);
      expect(shown.debugNotice, "the inspector reports disabled debugging after sidebar Connect");
      const disconnect = shown.buttons.find((button) => button.label === "Disconnect");
      expect(disconnect && !disconnect.disabled,
        `the inspector offers an enabled Disconnect while connected: ${JSON.stringify(shown.buttons)}`);
      const stop = shown.buttons.find((button) => button.label === "Stop");
      expect(stop && !stop.disabled,
        `the inspector shows a visible enabled Stop for the running program: ${JSON.stringify(shown.buttons)}`);
      const start = shown.buttons.find((button) => button.label === "Start");
      expect(start && start.disabled,
        `the inspector shows a visible disabled Start while the program runs: ${JSON.stringify(shown.buttons)}`);
      expect(!shown.buttons.some((button) => button.label === "Connect"),
        `the inspector offers no Connect while connected: ${JSON.stringify(shown.buttons)}`);
      expect(!vscode.debug.activeDebugSession,
        `selecting the runtime attaches no debugger: ${vscode.debug.activeDebugSession?.name}`);
      expect(debugStarts.length === 0, `no debug session attached to the runtime: ${JSON.stringify(debugStarts)}`);
      return { selected, inspector: shown };
    });
    await step(s, "inspector-disconnect-reconnect", async () => {
      // One controller session is shared by the side panel and the active inspector (specification 25 sections 5.1,
      // 5.12 and 6.1). Disconnect ends only the connection; the inspector's Connect reconnects without starting the
      // program or attaching a debugger, and the program stays running throughout. Live Values stays where it was
      // opened: opening or refocusing it would take a fresh snapshot and hide a delayed status from the old view.
      canvas = await canvasWebview(s, canvas);
      const connectedLive = await advancingLiveValues(s, live);
      const clickedDisconnect = await clickInspector(s, canvas, "Disconnect");
      expect(clickedDisconnect === "CLICKED", `the inspector's Disconnect: ${clickedDisconnect}`);
      const disconnected = await cdp.pollValue("both controls offer Connect and Live Values clears the old scan", async () => ({
        live: await readLive(s, live),
        side: await panel(s),
        inspector: await inspector(s, canvas),
      }), (value) =>
        value.live.state === "Not connected" && value.live.target === PROJECT &&
        value.live.rows.length === 0 && value.live.scan === null &&
        value.side.buttons.some((button) => /^Connect$/.test(button)) &&
        value.inspector.buttons.some((button) => button.label === "Connect" && !button.disabled) &&
        !value.inspector.debugNotice && !value.inspector.buttons.some((button) => button.label === "Disconnect"), 30_000);
      expect(!disconnected.inspector.debugNotice, "Disconnect clears the previous controller's capability notice");
      expect(disconnected.side.buttons.some((button) => /^Connect$/.test(button)),
        `the sidebar offers Connect after Disconnect: ${JSON.stringify(disconnected.side)}`);
      expect(disconnected.inspector.buttons.some((button) => button.label === "Connect" && !button.disabled),
        `the inspector offers enabled Connect after Disconnect: ${JSON.stringify(disconnected.inspector)}`);
      const clickedConnect = await clickInspector(s, canvas, "Connect");
      expect(clickedConnect === "CLICKED", `the inspector's Connect: ${clickedConnect}`);
      const reconnectedLive = await advancingLiveValues(s, live, 1_500);
      const reconnected = await cdp.pollValue("the sidebar and inspector show Disconnect with the running target", async () => ({
        side: await panel(s),
        inspector: await inspector(s, canvas),
      }), (value) =>
        value.side.buttons.some((button) => /^Disconnect$/.test(button)) &&
        value.inspector.buttons.some((button) => button.label === "Disconnect" && !button.disabled) &&
        names(value.side.status, `${PROJECT} running`) &&
        /Running/.test(value.side.panel) && /Running/.test(value.inspector.body) &&
        value.inspector.buttons.some((button) => button.label === "Stop" && !button.disabled) &&
        value.inspector.buttons.some((button) => button.label === "Start" && button.disabled) &&
        value.inspector.debugNotice && !value.inspector.buttons.some((button) => button.label === "Connect"), 30_000);
      const notes = await cdp.notifications(s.wb).catch(() => [] as string[]);
      expect(!notes.some((note) => /Could not (connect|disconnect)/i.test(note)),
        `the inspector's Connect reached the runtime: ${JSON.stringify(notes)}`);
      expect(reconnected.inspector.debugNotice, "inspector Connect shows the same capability notice");
      expect(reconnected.side.buttons.some((button) => /^Disconnect$/.test(button)),
        `the sidebar shows Disconnect after the inspector reconnected: ${JSON.stringify(reconnected.side)}`);
      expect(reconnected.inspector.buttons.some((button) => button.label === "Disconnect" && !button.disabled),
        `the inspector shows Disconnect after reconnecting: ${JSON.stringify(reconnected.inspector)}`);
      expect(names(reconnected.side.status, `${PROJECT} running`),
        `the status bar shows ${PROJECT} running after reconnecting: ${JSON.stringify(reconnected.side.status)}`);
      expect(/Running/.test(reconnected.side.panel) && /Running/.test(reconnected.inspector.body),
        `the sidebar and inspector show the running program: ${reconnected.side.panel} ${reconnected.inspector.body.slice(0, 400)}`);
      expect(!vscode.debug.activeDebugSession,
        `reconnecting through the inspector attaches no debugger: ${vscode.debug.activeDebugSession?.name}`);
      expect(debugStarts.length === 0,
        `no debug session started during the inspector disconnect and reconnect: ${JSON.stringify(debugStarts)}`);
      return {
        clickedDisconnect,
        disconnected: disconnected.inspector,
        clickedConnect,
        reconnected: reconnected.inspector,
        sidebar: reconnected.side.buttons,
        live: {
          connected: connectedLive,
          disconnected: disconnected.live,
          reconnected: reconnectedLive,
        },
      };
    });
    await step(s, "runtime-stopped", async () => {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      const pid = Number(process.env.E2E_RUNTIME_PID);
      let stopped = "NO_PID";
      if (pid > 0) {
        try {
          process.kill(pid, "SIGTERM");
          stopped = "SIGTERM";
        } catch (error) {
          stopped = (error as Error).message;
        }
      }
      expect(stopped === "SIGTERM", `the journey stops the runtime: ${stopped}`);
      const shown = await until(() => panel(s), (p) => /not running/i.test(p.panel), 30_000);
      // The picker opens before the checks, so that the next step can choose the Simulator whatever they find.
      const picker = await openPicker(s);
      expect(/not running/i.test(shown.panel), `the side panel says the project's runtime is not running: ${shown.panel}`);
      expect(offers(picker.question, PROJECT), `the selected entry stays in the picker: ${JSON.stringify(picker.question)}`);
      return { stopped, ...shown, ...picker };
    });
    await step(s, "simulator-selected", async () => {
      const picked = await cdp.answerQuickInput(s.wb, { pattern: "^\\s*Simulator" });
      expect(picked !== "NO_ITEM", "the picker lets the user choose the Simulator");
      const shown = await until(() => panel(s), (p) => names(p.status, "Simulator"), 10_000);
      expect(names(shown.status, "Simulator"), `the status bar is back on the Simulator: ${JSON.stringify(shown.status)}`);
      return { picked, ...shown };
    });
    await step(s, "picker-closed", async () => {
      await cdp.pressKey(s.wb, "Escape");
      await cdp.sleep(500);
      return panel(s);
    });
    assertNoFailedStep(s);
  });
});
