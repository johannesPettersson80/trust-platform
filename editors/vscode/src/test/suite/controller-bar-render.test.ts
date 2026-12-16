// Specification 25 §6.1: the sidebar draws the controller bar that the language server answers and sends the control the
// user chose; it decides nothing itself. The bars below are written by hand from §6.1's table and texts: a runtime that
// the extension does not launch, connected, with a stopped program installed; the same runtime known not to answer; and
// the Simulator running at ×10. The page is the sidebar's own, with its own script.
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

/** Stopped with program #3 installed, on another computer: §6.1's `Stopped` row and its next step. */
const STOPPED = {
  location: "10.0.0.7:9000",
  state: "Stopped",
  tone: "neutral",
  session: on("disconnect", "Disconnect"),
  start: on("start", "Start", true),
  stop: off("stop", "Stop", "The program is stopped."),
  restart: { ...on("restart", "Restart"), items: [on("warmRestart", "Warm restart"), on("coldRestart", "Cold restart")] },
  download: on("download", "Download"),
  onlineChange: off("onlineChange", "Online Change", "The program is stopped. Download installs a program."),
  debug: off("debug", "Debug", "Start the program before you debug it."),
  speed: false,
  next: "Start runs installed program #3 (0123456789ab).",
};

const NOT_REACHABLE = "Not reachable — open Devices & Connections to start or diagnose this runtime.";

/** The same runtime while its probe fails (§6.1, a runtime that the extension knows does not answer). */
const ABSENT = {
  location: "10.0.0.7:9000",
  state: "Not reachable",
  tone: "faulted",
  session: off("connect", "Connect", NOT_REACHABLE),
  start: off("start", "Start", "Connect to the target first."),
  stop: off("stop", "Stop", "Connect to the target first."),
  restart: off("restart", "Restart", "Connect to the target first."),
  download: off("download", "Download", "Connect to the target first."),
  onlineChange: off("onlineChange", "Online Change", "Connect to the target first."),
  debug: off("debug", "Debug", "Connect to the target first."),
  speed: false,
  next: NOT_REACHABLE,
};

/** The Simulator while it runs: no Connect, Debug disabled because it runs under the debugger (§6.1). */
const SIMULATOR = {
  location: "on this computer",
  state: "Running",
  tone: "running",
  start: off("start", "Start", "The program is running."),
  stop: on("stop", "Stop"),
  restart: on("restart", "Restart"),
  download: off("download", "Download", "Start runs the saved project."),
  onlineChange: off("onlineChange", "Online Change", "There is no saved change to apply."),
  debug: off("debug", "Debug", "The Simulator runs under the debugger."),
  speed: true,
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
            projectOpen: true,
            workspaceKind: "trust",
            workspaceName: "Bottling",
            workspaceIssue: "",
            options: [],
            selectedId: "tcp://10.0.0.7:9000",
            selected: { id: "tcp://10.0.0.7:9000", label: "Line 3" },
            message: null,
            compile: COMPILE,
            speed: "",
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

function button(page: Page, id: string): { label: string; icon: string; disabled: boolean; primary: string; title: string; description: string | null } {
  const element = page.document.getElementById(id);
  return {
    label: (element.querySelector(".label").textContent ?? "").trim(),
    icon: element.querySelector(".codicon:not(.menu-mark)").className,
    disabled: element.disabled,
    primary: element.dataset.primary,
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

  test("it draws every control of the answer in its place, with its icon, and only the main one filled", () => {
    // Catches a bar that drops a control it cannot use, fills more than the next step's control, or loses the reason of
    // a disabled one, which the tooltip and the screen reader must give.
    page.show({ bar: STOPPED });
    assert.strictEqual(text(page, "targetValue"), "Line 3");
    assert.strictEqual(text(page, "targetLocation"), "10.0.0.7:9000");
    assert.strictEqual(text(page, "statusText"), "Stopped");
    assert.strictEqual(page.document.getElementById("statusDot").dataset.tone, "neutral");
    const rows = [...page.document.querySelectorAll(".control-row")].map((row: any) =>
      [...row.querySelectorAll("button")].map((control: any) => control.id));
    assert.deepStrictEqual(rows, [
      ["ctl-start", "ctl-stop", "ctl-restart"],
      ["ctl-download", "ctl-onlineChange"],
      ["compile", "ctl-debug"],
    ]);
    assert.deepStrictEqual(button(page, "ctl-session"), {
      label: "Disconnect",
      icon: "codicon codicon-debug-disconnect",
      disabled: false,
      primary: "false",
      title: "Disconnect",
      description: null,
    });
    assert.strictEqual(page.document.getElementById("ctl-session").hidden, false);
    assert.deepStrictEqual(button(page, "ctl-start"), {
      label: "Start",
      icon: "codicon codicon-play",
      disabled: false,
      primary: "true",
      title: "Start",
      description: null,
    });
    assert.deepStrictEqual(button(page, "ctl-stop"), {
      label: "Stop",
      icon: "codicon codicon-primitive-square",
      disabled: true,
      primary: "false",
      title: "Stop — The program is stopped.",
      description: "The program is stopped.",
    });
    assert.strictEqual(button(page, "ctl-restart").icon, "codicon codicon-debug-restart");
    assert.ok(page.document.querySelector("#ctl-restart .menu-mark"), "Restart opens a menu");
    assert.strictEqual(button(page, "ctl-download").icon, "codicon codicon-arrow-circle-down");
    assert.strictEqual(button(page, "ctl-onlineChange").description, "The program is stopped. Download installs a program.");
    assert.strictEqual(button(page, "ctl-onlineChange").icon, "codicon codicon-zap");
    assert.strictEqual(button(page, "ctl-debug").description, "Start the program before you debug it.");
    const filled = [...page.document.querySelectorAll('[data-primary="true"]')].map((control: any) => control.id);
    assert.deepStrictEqual(filled, ["ctl-start"], "only the control that the next step names is filled");
    assert.strictEqual(text(page, "nextLine"), "Start runs installed program #3 (0123456789ab).");
    assert.strictEqual(text(page, "controlMessage"), "");
    assert.strictEqual(page.document.getElementById("speedLine").hidden, true, "a target without a simulated clock has no speed row");
  });

  test("a click sends the control's id, and a disabled control sends nothing", () => {
    // Catches a sidebar that acts on a control the language server disabled, or sends its own verb instead of the id the
    // answer gave.
    page.show({ bar: STOPPED });
    page.click("ctl-stop");
    page.click("ctl-onlineChange");
    assert.deepStrictEqual(page.posted, []);
    page.click("ctl-start");
    page.click("ctl-restart");
    page.click("ctl-session");
    assert.deepStrictEqual(page.posted, [
      { type: "control", id: "start" },
      { type: "control", id: "restart" },
      { type: "control", id: "disconnect" },
    ]);
  });

  test("a runtime known not to answer shows why Connect waits, in red", () => {
    // Catches a bar that keeps the previous state's filled control, or shows no reason for a Connect it disabled.
    page.show({ bar: STOPPED });
    page.show({ bar: ABSENT });
    assert.strictEqual(text(page, "statusText"), "Not reachable");
    assert.strictEqual(page.document.getElementById("statusDot").dataset.tone, "faulted");
    assert.deepStrictEqual(button(page, "ctl-session"), {
      label: "Connect",
      icon: "codicon codicon-plug",
      disabled: true,
      primary: "false",
      title: `Connect — ${NOT_REACHABLE}`,
      description: NOT_REACHABLE,
    });
    assert.deepStrictEqual([...page.document.querySelectorAll('[data-primary="true"]')], []);
    assert.strictEqual(text(page, "nextLine"), NOT_REACHABLE);
    assert.strictEqual(page.document.getElementById("nextLine").dataset.tone, "faulted", "the reason of a red state is red");
    assert.match(CONTROLLER_BAR_STYLE, /\.next-line\[data-tone="faulted"\] \{ color: var\(--trust-danger\); \}/);
  });

  test("an outcome replaces the next step until the next one, and the Simulator shows its speed and no Connect", () => {
    // Catches an outcome shown beside a next step that it makes stale, a failure shown as a success, and a Simulator
    // offered a Connect.
    page.show({ bar: STOPPED, message: { text: "The runtime refused the request: role viewer.", failed: true } });
    assert.strictEqual(text(page, "controlMessage"), "The runtime refused the request: role viewer.");
    assert.strictEqual(page.document.getElementById("controlMessage").dataset.kind, "error");
    assert.strictEqual(text(page, "nextLine"), "");
    page.show({
      bar: SIMULATOR,
      selected: { id: "simulator", label: "Simulator" },
      speed: "Speed ×10",
      message: { text: "Running simulation updated.", failed: false },
    });
    assert.strictEqual(page.document.getElementById("controlMessage").dataset.kind, "success");
    assert.strictEqual(page.document.getElementById("ctl-session").hidden, true);
    assert.strictEqual(text(page, "targetLocation"), "on this computer");
    assert.strictEqual(page.document.getElementById("statusDot").dataset.tone, "running");
    assert.strictEqual(page.document.getElementById("speedLine").hidden, false);
    assert.strictEqual(text(page, "speedText"), "Speed ×10");
    assert.strictEqual(button(page, "ctl-debug").description, "The Simulator runs under the debugger.");
    page.show({ bar: SIMULATOR, selected: { id: "simulator", label: "Simulator" }, speed: "Speed ×10" });
    assert.strictEqual(text(page, "controlMessage"), "");
  });

  test("below 245 px the labels hide and the controls keep their height", () => {
    // Catches labels that wrap or clip in a narrow sidebar (§6.1: at 245 px or less the labels hide and the controls keep
    // a height of at least 32 px).
    assert.match(CONTROLLER_BAR_STYLE, /@media \(max-width: 245px\) \{[^}]*\.control \.label,[^}]*display: none;/);
    assert.match(CONTROLLER_BAR_STYLE, /\.control,\s*\.session-button \{[^}]*min-height: 32px;/);
  });
});
