// Specification 25 §6.1: the sidebar draws the controller bar that the language server answers and sends the control the
// user chose; it decides nothing itself. The layout is the one the owner approved on 13 and 14 December 2026: the square
// connection button to the right of the Target, the status line with the debugger's mark at its end, and one toolbar like
// VS Code's debug toolbar with Compile, the run place (Start or Stop), Debug and the labelled transfer place (Download or
// Online Change). The bars below are written by hand from §6.1's table and texts: a runtime that the extension does not
// launch, connected, with a stopped program installed; the same runtime running under a debugger and held at a
// breakpoint; the same runtime known not to answer; and the Simulator running at 10×. Each speed row is the approved one:
// the speed as the button that changes it, or the step that makes it changeable. The page is the sidebar's own, with its
// own script.
import * as assert from "assert";
import * as path from "path";
import * as vscode from "vscode";

import { CONTROLLER_BAR_STYLE } from "../../controllerBarView";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: Record<string, unknown>) => any;
};

const EXTENSION_ROOT = path.resolve(__dirname, "..", "..", "..");

interface Control {
  readonly id: string;
  readonly label: string;
  readonly enabled: boolean;
  readonly primary: boolean;
  readonly reason?: string;
  readonly items?: readonly Control[];
}

const on = (id: string, label: string, primary = false): Control => ({ id, label, enabled: true, primary });
const off = (id: string, label: string, reason: string): Control => ({ id, label, enabled: false, primary: false, reason });

/** Stopped with program #3 installed, on another computer, connected: §6.1's `Stopped` row, its dot green while
 * connected, and no attention line. */
const STOPPED = {
  location: "10.0.0.7:9000",
  state: "Stopped",
  line: "Connected · Stopped",
  tone: "neutral",
  dot: "running",
  run: "start",
  transfer: "download",
  session: on("disconnect", "Disconnect"),
  start: on("start", "Start", true),
  stop: off("stop", "Stop", "The program is stopped."),
  restart: { ...on("restart", "Restart"), items: [on("warmRestart", "Warm restart"), on("coldRestart", "Cold restart")] },
  download: on("download", "Download"),
  onlineChange: off("onlineChange", "Online Change", "The program is stopped. Download installs a program."),
  debug: off("debug", "Debug", "Start the program before you debug it."),
  speed: { reason: "Start first" },
  next: undefined,
};

/** The same runtime running with a debug session attached: Stop and Online Change take the places (§6.1). */
const DEBUGGED = {
  ...STOPPED,
  state: "Running · Debugging",
  line: "Connected · Running",
  tone: "running",
  run: "stop",
  transfer: "onlineChange",
  debugger: { kind: "attached", label: "Debugger attached" },
  start: off("start", "Start", "The program is running."),
  stop: on("stop", "Stop"),
  download: off("download", "Download", "Stop the program before you download it."),
  onlineChange: on("onlineChange", "Online Change"),
  debug: on("endDebug", "End Debug"),
  speed: { text: "1×", scale: 1 },
  next: undefined,
};

/** The same session held at a breakpoint: the status line says Paused, and the mark says why (§6.1). */
const HELD = {
  ...DEBUGGED,
  state: "Paused · Debugging",
  line: "Connected · Paused",
  tone: "paused",
  dot: "running",
  debugger: { kind: "breakpoint", label: "Breakpoint" },
  speed: { text: "1×", scale: 1, reason: "Paused" },
};

const NOT_REACHABLE = "Not reachable — open Devices & Connections to start or diagnose this runtime.";

/** The same runtime while its probe fails (§6.1, a runtime that the extension knows does not answer). */
const ABSENT = {
  location: "10.0.0.7:9000",
  state: "Not reachable",
  line: "Not reachable",
  tone: "faulted",
  dot: "faulted",
  run: "start",
  transfer: "download",
  session: off("connect", "Connect", NOT_REACHABLE),
  start: off("start", "Start", "Connect to the target first."),
  stop: off("stop", "Stop", "Connect to the target first."),
  restart: off("restart", "Restart", "Connect to the target first."),
  download: off("download", "Download", "Connect to the target first."),
  onlineChange: off("onlineChange", "Online Change", "Connect to the target first."),
  debug: off("debug", "Debug", "Connect to the target first."),
  speed: { reason: "Connect first" },
  next: NOT_REACHABLE,
};

/** The Simulator while it runs: no Connect, Debug disabled because it runs under the debugger (§6.1). */
const SIMULATOR = {
  location: "on this computer",
  state: "Running",
  line: "Running",
  tone: "running",
  dot: "running",
  run: "stop",
  transfer: "onlineChange",
  start: off("start", "Start", "The program is running."),
  stop: on("stop", "Stop"),
  restart: on("restart", "Restart"),
  download: off("download", "Download", "Start runs the saved project."),
  onlineChange: off("onlineChange", "Online Change", "There is no saved change to apply."),
  debug: off("debug", "Debug", "The Simulator runs under the debugger."),
  speed: { text: "10×", scale: 10 },
};

const COMPILE = { enabled: true, title: "Compile project", state: "idle", tone: "neutral", label: "Compile", icon: "codicon-tools" };

interface Page {
  readonly document: any;
  readonly posted: unknown[];
  show(state: Record<string, unknown>): void;
  click(id: string): void;
  close(): void;
}

/** The sidebar's page as the extension writes it, its script running and what it posts kept. */
function sidebarPage(): Page {
  const { registerTrustHome } = require("../../trustHomeView");
  const registerProvider = vscode.window.registerWebviewViewProvider;
  const registerCommand = vscode.commands.registerCommand;
  const subscriptions: vscode.Disposable[] = [];
  const none = new vscode.Disposable(() => undefined);
  let provider: any;
  (vscode.window as any).registerWebviewViewProvider = (_id: string, value: unknown) => {
    provider = value;
    return none;
  };
  (vscode.commands as any).registerCommand = () => none;
  try {
    registerTrustHome({
      subscriptions,
      extensionMode: vscode.ExtensionMode.Test,
      extensionPath: EXTENSION_ROOT,
      extensionUri: vscode.Uri.file(EXTENSION_ROOT),
    } as unknown as vscode.ExtensionContext);
  } finally {
    (vscode.window as any).registerWebviewViewProvider = registerProvider;
    (vscode.commands as any).registerCommand = registerCommand;
  }
  const webview = {
    html: "",
    options: {},
    cspSource: "vscode-webview://controller-bar-test",
    asWebviewUri: (uri: vscode.Uri) => uri,
    // The extension's own state messages are not this test's: it shows its own.
    postMessage: async () => true,
    onDidReceiveMessage: () => none,
  };
  provider.resolveWebviewView({ visible: true, webview, onDidChangeVisibility: () => none });
  const dom = new JSDOM(webview.html, { runScripts: "outside-only", url: "https://controller-bar.test/" });
  const posted: unknown[] = [];
  // A message is copied out of the page's realm, whose objects never deep-equal this test's.
  dom.window.acquireVsCodeApi = () => ({
    postMessage: (message: unknown) => posted.push(JSON.parse(JSON.stringify(message))),
  });
  dom.window.eval(dom.window.document.querySelector("script").textContent);
  posted.length = 0;
  const document = dom.window.document;
  return {
    document,
    posted,
    show: (state) =>
      dom.window.dispatchEvent(
        new dom.window.MessageEvent("message", {
          data: {
            type: "state",
            controlRevision: 7,
            projectOpen: true,
            workspaceKind: "trust",
            workspaceName: "Bottling",
            workspaceIssue: "",
            options: [],
            selectedId: "tcp://10.0.0.7:9000",
            selected: { id: "tcp://10.0.0.7:9000", label: "Line 3" },
            message: null,
            compile: COMPILE,
            ...state,
          },
        }),
      ),
    click: (id) => document.getElementById(id).dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true })),
    close: () => {
      dom.window.close();
      subscriptions.forEach((subscription) => subscription.dispose());
    },
  };
}

function text(page: Page, id: string): string {
  return (page.document.getElementById(id).textContent ?? "").trim();
}

function button(page: Page, id: string): { id: string; icon: string; disabled: boolean; name: string; title: string; description: string | null } {
  const element = page.document.getElementById(id);
  return {
    id: element.dataset.id,
    icon: element.querySelector(".codicon").className,
    disabled: element.disabled,
    name: element.getAttribute("aria-label"),
    title: element.title,
    description: element.getAttribute("aria-description"),
  };
}

suite("The sidebar's controller bar (spec 25 section 6.1)", () => {
  let page: Page;

  setup(() => {
    page = sidebarPage();
  });

  teardown(() => page.close());

  test("it draws the approved toolbar: the plug beside the Target, the status line and four places", () => {
    // Catches a bar that goes back to rows of large labelled buttons, a Connect away from the Target it connects, a
    // control without its accessible name, and a disabled control without the reason that its tooltip and the screen
    // reader must give.
    page.show({ bar: STOPPED });
    assert.strictEqual(text(page, "targetValue"), "Line 3");
    assert.strictEqual(page.document.getElementById("targetButton").title, "Target: Line 3 — 10.0.0.7:9000");
    const targetRow = [...page.document.querySelector(".target-row").children].map((child: any) => child.id);
    assert.deepStrictEqual(targetRow, ["targetButton", "ctl-session"], "the plug is to the right of the Target");
    assert.deepStrictEqual(button(page, "ctl-session"), {
      id: "disconnect",
      icon: "codicon codicon-debug-connected",
      disabled: false,
      name: "Disconnect",
      title: "Disconnect",
      description: null,
    });
    assert.strictEqual(text(page, "statusText"), "Connected · Stopped");
    assert.strictEqual(page.document.getElementById("statusDot").dataset.tone, "running",
      "the dot is green while the window is connected, whatever the program does");
    assert.strictEqual(page.document.getElementById("debuggerMark").hidden, true);
    const places = [...page.document.querySelectorAll(".toolbar button")].map((control: any) => control.id);
    assert.deepStrictEqual(places, ["compile", "ctl-run", "ctl-debug", "ctl-transfer"]);
    assert.ok(page.document.querySelector(".toolbar #ctl-transfer.labelled"), "the transfer place is the labelled one");
    assert.match(CONTROLLER_BAR_STYLE, /\.tool\.labelled::before \{[^}]*background: var\(--trust-toolbar-border\);/,
      "a separator before the transfer place");
    assert.deepStrictEqual(button(page, "ctl-run"), {
      id: "start",
      icon: "codicon codicon-debug-start",
      disabled: false,
      name: "Start",
      title: "Start",
      description: null,
    });
    assert.deepStrictEqual(button(page, "ctl-debug"), {
      id: "debug",
      icon: "codicon codicon-debug-alt",
      disabled: true,
      name: "Debug",
      title: "Debug — Start the program before you debug it.",
      description: "Start the program before you debug it.",
    });
    assert.deepStrictEqual(button(page, "ctl-transfer"), {
      id: "download",
      icon: "codicon codicon-cloud-download",
      disabled: false,
      name: "Download",
      title: "Download",
      description: null,
    });
    assert.strictEqual(text(page, "ctl-transfer"), "Download", "the transfer place keeps its label");
    assert.strictEqual(text(page, "nextLine"), "", "the speed row says what to do first");
    assert.strictEqual(text(page, "controlMessage"), "");
    assert.strictEqual(page.document.getElementById("speedLine").hidden, false, "a connected runtime shows its speed row");
    assert.strictEqual(text(page, "speedReason"), "Start first");
    assert.strictEqual(text(page, "speedValue"), "");
    assert.strictEqual(page.document.getElementById("speedChange").disabled, true);
  });

  test("the speed row shows the speed as its button, or the step that makes it changeable", () => {
    // Catches a speed row that offers a change while the runtime cannot take one, hides the speed of a held program
    // (the approved `1× · Paused`), or posts nothing when the speed is chosen.
    page.show({ bar: DEBUGGED });
    assert.strictEqual(text(page, "speedValue"), "1×");
    assert.strictEqual(text(page, "speedReason"), "");
    const change = page.document.getElementById("speedChange");
    assert.strictEqual(change.disabled, false);
    assert.strictEqual(change.getAttribute("aria-label"), "Change simulation speed · 1×");
    page.click("speedChange");
    assert.deepStrictEqual(page.posted, [{ type: "changeSpeed", controlRevision: 7 }]);
    page.show({ bar: HELD });
    assert.strictEqual(text(page, "speedValue"), "1×");
    assert.strictEqual(text(page, "speedReason"), "Paused");
    assert.strictEqual(change.disabled, true);
    assert.strictEqual(change.title, "Paused");
    page.show({ bar: ABSENT });
    assert.strictEqual(text(page, "speedReason"), "Connect first");
    assert.match(CONTROLLER_BAR_STYLE, /\.speed-change:has\(#speedValue:not\(:empty\)\) \+ #speedReason:not\(:empty\)::before \{ content: "· "; \}/);
    page.show({ bar: { ...ABSENT, speed: undefined } });
    assert.strictEqual(page.document.getElementById("speedLine").hidden, true, "a bar without a speed row hides it");
  });

  test("no control is a filled button", () => {
    // Catches the big blue filled buttons that replaced the approved toolbar: the places are transparent icon buttons with
    // a hover highlight, as in VS Code's debug toolbar.
    page.show({ bar: STOPPED });
    assert.deepStrictEqual([...page.document.querySelectorAll("[data-primary]")], []);
    assert.doesNotMatch(CONTROLLER_BAR_STYLE, /button-background|action-primary/);
    assert.match(CONTROLLER_BAR_STYLE, /\.tool \{[^}]*background: transparent;[^}]*height: 32px;/);
    assert.match(CONTROLLER_BAR_STYLE, /\.plug \{[^}]*background: transparent;[^}]*height: 32px;/);
    assert.match(CONTROLLER_BAR_STYLE, /\.tool:enabled:hover,[^{]*\{[^}]*background: var\(--trust-hover\);/);
  });

  test("a running program puts Stop and Online Change in their places, and the status line marks the debugger", () => {
    // Catches a Start left in the run place while the program runs, an Online Change that appears beside Download instead
    // of in its place, a debug session shown as part of the program's state, and a breakpoint not told apart from an
    // attached debugger.
    page.show({ bar: DEBUGGED });
    assert.strictEqual(text(page, "statusText"), "Connected · Running");
    assert.strictEqual(page.document.getElementById("debuggerMark").hidden, false);
    assert.strictEqual(page.document.getElementById("debuggerMark").dataset.kind, "attached");
    assert.strictEqual(text(page, "debuggerMark"), "Debugger attached");
    assert.strictEqual(button(page, "ctl-run").id, "stop");
    assert.strictEqual(button(page, "ctl-run").icon, "codicon codicon-debug-stop");
    assert.strictEqual(button(page, "ctl-debug").id, "endDebug");
    assert.strictEqual(button(page, "ctl-debug").icon, "codicon codicon-bug");
    assert.deepStrictEqual(button(page, "ctl-transfer"), {
      id: "onlineChange",
      icon: "codicon codicon-edit-code",
      disabled: false,
      name: "Online Change",
      title: "Online Change",
      description: null,
    });
    page.show({ bar: HELD });
    assert.strictEqual(text(page, "statusText"), "Connected · Paused");
    assert.strictEqual(page.document.getElementById("debuggerMark").dataset.kind, "breakpoint");
    assert.strictEqual(text(page, "debuggerMark"), "Breakpoint");
    assert.strictEqual(page.document.querySelector("#debuggerMark .codicon").className, "codicon codicon-debug-pause");
    page.show({ bar: STOPPED });
    assert.strictEqual(page.document.getElementById("debuggerMark").hidden, true, "the mark goes with the session");
  });

  test("a click sends the control's id, and a disabled control sends nothing", () => {
    // Catches a sidebar that acts on a control the language server disabled, or sends its own verb instead of the id the
    // answer gave for the place.
    page.show({ bar: STOPPED });
    page.click("ctl-debug");
    assert.deepStrictEqual(page.posted, []);
    page.click("ctl-run");
    page.click("ctl-transfer");
    page.click("ctl-session");
    page.show({ bar: DEBUGGED, controlRevision: 8 });
    page.click("ctl-run");
    page.click("ctl-transfer");
    page.click("ctl-debug");
    assert.deepStrictEqual(page.posted, [
      { type: "control", id: "start", controlRevision: 7 },
      { type: "control", id: "download", controlRevision: 7 },
      { type: "control", id: "disconnect", controlRevision: 7 },
      { type: "control", id: "stop", controlRevision: 8 },
      { type: "control", id: "onlineChange", controlRevision: 8 },
      { type: "control", id: "endDebug", controlRevision: 8 },
    ]);
  });

  test("a runtime known not to answer shows why Connect waits, in red", () => {
    // Catches a bar that keeps the previous state's controls, or shows no reason for a Connect it disabled.
    page.show({ bar: STOPPED });
    page.show({ bar: ABSENT });
    assert.strictEqual(text(page, "statusText"), "Not reachable");
    assert.strictEqual(page.document.getElementById("statusDot").dataset.tone, "faulted");
    assert.deepStrictEqual(button(page, "ctl-session"), {
      id: "connect",
      icon: "codicon codicon-debug-disconnect",
      disabled: true,
      name: "Connect",
      title: `Connect — ${NOT_REACHABLE}`,
      description: NOT_REACHABLE,
    });
    assert.strictEqual(text(page, "nextLine"), NOT_REACHABLE);
    assert.strictEqual(page.document.getElementById("nextLine").dataset.tone, "faulted", "the reason of a red state is red");
    assert.match(CONTROLLER_BAR_STYLE, /\.next-line\[data-tone="faulted"\] \{ color: var\(--trust-danger\); \}/);
  });

  test("an outcome replaces the attention line until the next one, and the Simulator shows its speed and no plug", () => {
    // Catches an outcome shown beside an attention line that it makes stale, a failure shown as a success, and a Simulator
    // offered a Connect.
    page.show({
      bar: { ...STOPPED, next: "Debugging is turned off on this runtime. Turn on Allow debugging in its settings." },
      message: { text: "The runtime refused the request: role viewer.", failed: true },
    });
    assert.strictEqual(text(page, "controlMessage"), "The runtime refused the request: role viewer.");
    assert.strictEqual(page.document.getElementById("controlMessage").dataset.kind, "error");
    assert.strictEqual(text(page, "nextLine"), "");
    page.show({
      bar: SIMULATOR,
      selected: { id: "simulator", label: "Simulator" },
      message: { text: "Running simulation updated.", failed: false },
    });
    assert.strictEqual(page.document.getElementById("controlMessage").dataset.kind, "success");
    assert.strictEqual(page.document.getElementById("ctl-session").hidden, true);
    assert.strictEqual(text(page, "statusText"), "Running");
    assert.strictEqual(page.document.getElementById("statusDot").dataset.tone, "running");
    assert.strictEqual(page.document.getElementById("speedLine").hidden, false);
    assert.strictEqual(text(page, "speedValue"), "10×");
    assert.match(text(page, "speedLine"), /^Simulation speed/);
    assert.strictEqual(button(page, "ctl-debug").description, "The Simulator runs under the debugger.");
    page.show({ bar: SIMULATOR, selected: { id: "simulator", label: "Simulator" } });
    assert.strictEqual(text(page, "controlMessage"), "");
  });

  test("a transfer label that would clip collapses to its icon, and the places keep 32 px", () => {
    // Catches "Online Ch…" in a narrow sidebar: the label hides and the icon with its tooltip stays, as the toolbar's
    // other places are drawn.
    assert.match(CONTROLLER_BAR_STYLE, /\.tool\.labelled\.label-clipped \.label \{ display: none; \}/);
    assert.match(CONTROLLER_BAR_STYLE, /@media \(max-width: 245px\) \{[^}]*\.toolbar \{ grid-template-columns:/);
  });
});
