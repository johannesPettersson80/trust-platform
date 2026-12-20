import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";

import { harness as lifecycleHarness } from "./runtime-lifecycle-observation.test";
import { projectRequest } from "../../projectRequest";
import type { SelectedRuntime } from "../../trustHomeModel";
import {
  runtimeNodeControlLayout,
  type RuntimeNodeControl,
} from "../../networkCanvas/webview/runtimeNodeControls";
import {
  normalizeIoState,
} from "../../runtimeLifecycle";
import { barStatusText, statusRefresher, type StatusBarView } from "../../runtimeControls";
import type { ControllerBar, ControllerControl } from "../../controllerBar";

// Specification 25 §§5.1 and 6.1. The controller bar and Devices & Connections share
// one controller session. Connect, program control and debug attachment have distinct actions.

type MenuItem = { command?: string; when?: string; group?: string };
type Pkg = {
  contributes?: {
    breakpoints?: Array<{ language: string }>;
    commands?: Array<{ command?: string }>;
    menus?: { "editor/title"?: MenuItem[] };
    viewsContainers?: { activitybar?: Array<{ id?: string }> };
    views?: Record<string, Array<{ id?: string; type?: string }>>;
  };
};

function extensionRoot(): string {
  return path.resolve(__dirname, "..", "..", "..");
}

function loadPackageJson(): Pkg {
  return JSON.parse(
    fs.readFileSync(path.join(extensionRoot(), "package.json"), "utf8")
  ) as Pkg;
}

function loadSource(file: string): string {
  return fs.readFileSync(path.join(extensionRoot(), "src", file), "utf8");
}

/** The simulator tests exercise the real language server. Only editor notifications and
 * the DAP transport are local to the harness. Never change the user's configured target. */
async function simulatorHarness() {
  const extension = vscode.extensions.getExtension("trust-platform.trust-lsp");
  assert.ok(extension);
  await extension.activate();
  // Wait for command registration before sending a DAP notification. The lifecycle transport
  // deliberately does not wait for server startup in a production window.
  const ready = await projectRequest("trust-lsp.runTargets", {
    action: "simulatorLifecycle",
    state: {},
    event: { kind: "clearFailure" },
  });
  assert.ok(ready.ok, "the running language server must answer simulatorLifecycle");
  const h = lifecycleHarness();
  h.service.setRuntimeMode = async () => {};
  return h;
}

// The targets, the selected target with its one action, the managed runtimes with their states, the outcome of a managed
// Start or Stop and the managed logs are the language server's answers (`trust-lsp.runTargets`), proven by the Rust tests in
// crates/trust-lsp/src/handlers/commands/run_targets/ (selection_tests.rs, managed_tests.rs, connect_tests.rs). These tests
// prove what the extension does with the answers.
suite("truST sidebar — selected target", () => {
  test("the editor accepts Structured Text breakpoints after attach with default settings (§6.1)", () => {
    // Declaring the debugger alone leaves the gutter and F9 inactive before DAP sees a request.
    const extension = vscode.extensions.getExtension("trust-platform.trust-lsp");
    assert.ok(extension, "VS Code loaded the truST extension manifest");
    const manifest = extension.packageJSON as Pkg;
    assert.ok(
      manifest.contributes?.breakpoints?.some((entry) => entry.language === "structured-text"),
      "VS Code must allow ST breakpoints without debug.allowBreakpointsEverywhere"
    );
  });

  // Catches an attach session opened before the runtime and its token were checked, and a Connect that opens a
  // debugger instead of the shared engineering connection.
  test("Connect uses controllerConnect without a debugger, and debug attach checks connect before starting a session", () => {
    const source = loadSource("runtimeLifecycle.ts");
    const connectMethod = source.indexOf("private async connectOnlineRuntime(");
    const attachMethod = source.indexOf("private async attachOnlineRuntime(");
    assert.ok(connectMethod >= 0, "the shared Connect method exists");
    assert.ok(attachMethod >= 0, "the explicit attach method exists");
    assert.ok(connectMethod < attachMethod, "Connect and debug attach are separate methods");
    const connectBody = source.slice(connectMethod, attachMethod);
    const attachBody = source.slice(attachMethod);
    assert.ok(
      connectBody.includes('action: "controllerConnect"') &&
        connectBody.includes('action: "controllerAccept"') &&
        !connectBody.includes('action: "controllerDisconnect"') &&
        !connectBody.includes("!== getSelectedRuntimeId()") &&
        connectBody.includes("answer.canvasFailure ?? answer.failure") &&
        connectBody.includes("answer.notice"),
      "Connect authenticates through controllerConnect and keeps the canvas failure and debug-disabled notice"
    );
    assert.ok(
      !connectBody.includes("startDebugging") && !connectBody.includes('request: "attach"'),
      "Connect never opens a debug session"
    );
    const check = attachBody.indexOf('action: "connect"');
    const attach = attachBody.indexOf("vscode.debug.startDebugging(folder, debugConfig)");
    assert.ok(check >= 0, "debug attach must ask the language server to check the runtime with the selected token");
    assert.ok(attach >= 0, "debug attach still attaches after the check succeeds");
    assert.ok(check < attach, "debug attach must not create an attach session before the check");
    assert.ok(
      attachBody.includes('if (answer.outcome === "failed")') && attachBody.includes("name: answer.sessionName"),
      "a failed check returns its failure; the session takes the remote name the language server gives it"
    );
  });
});

suite("Canvas runtime-node controls — honest per-runtime lifecycle (§8 P3b)", () => {
  test("Devices & Connections wires remote auth recovery through the SecretStorage command", () => {
    const inspector = loadSource("networkCanvas/webview/NodeInspector.tsx");
    const panel = loadSource("networkCanvas/networkCanvasPanel.ts");
    assert.ok(
      inspector.includes('type: "setRuntimeAuthToken"') &&
        inspector.includes('case "setAuthToken"') &&
        inspector.includes("node.data.controls"),
      "the inspector shows the language server's controls and sends Set auth token as a runtime auth request"
    );
    assert.ok(
      panel.includes('case "setRuntimeAuthToken"') &&
        panel.includes('"trust-lsp.runtime.setAuthToken"'),
      "inspector Set auth token must reuse the SecretStorage-backed runtime auth command"
    );
  });

  test("S-14: node inspector caps visible secondary actions at two with an overflow disclosure", () => {
    // The controls the language server gives a stopped managed runtime (trust-devices canvas::fleet).
    const controls: RuntimeNodeControl[] = [
      { action: "managedStart", label: "Start", kind: "primary", enabled: true },
      { action: "setAsRunTarget", label: "Set as run target", kind: "secondary", enabled: true },
      { action: "openRuntimeLogs", label: "Logs", kind: "secondary", enabled: true },
      { action: "openRuntimeSettings", label: "Settings", kind: "secondary", enabled: true },
    ];
    const layout = runtimeNodeControlLayout(
      controls,
      () => undefined,
      [{ key: "focus", label: "Focus", enabled: true, onClick: () => undefined }],
      false
    );
    assert.strictEqual(layout.primary?.action, "managedStart");
    assert.strictEqual(layout.visibleSecondary.length, 2);
    assert.ok(layout.hasOverflow, "managed footer has more secondary actions than can be shown");
    assert.ok(
      layout.overflowSecondary.some((item) => item.label === "Focus"),
      "Focus moves behind the overflow when runtime actions already fill the footer"
    );

    const inspector = loadSource("networkCanvas/webview/NodeInspector.tsx");
    const runtimeControlsSource = loadSource("networkCanvas/webview/runtimeNodeControls.ts");
    assert.ok(
      runtimeControlsSource.includes("MAX_VISIBLE_RUNTIME_NODE_SECONDARY = 2"),
      "runtime control layout must cap visible secondary actions at two (S-14)"
    );
    assert.ok(
      inspector.includes("runtimeNodeControlLayout"),
      "inspector must use the shared runtime control layout, not a separate footer policy"
    );
    assert.ok(
      inspector.includes("runtimeControlLayout.hasOverflow") &&
        inspector.includes("setShowAllActions") &&
        inspector.includes("More actions"),
      "extra secondary actions must collapse behind an overflow disclosure, not a toolbar of buttons"
    );
  });

});

suite("truST sidebar — control surface contract", () => {
  test("exactly one truST activity container + one view, and the view is a WebviewView", () => {
    const contributes = loadPackageJson().contributes ?? {};
    const containers = (contributes.viewsContainers?.activitybar ?? []).map(
      (container) => container.id
    );
    assert.deepStrictEqual(
      containers,
      ["trust"],
      "Exactly one truST activity-bar container."
    );
    const views = contributes.views?.trust ?? [];
    assert.deepStrictEqual(
      views.map((view) => view.id),
      ["trust.home"],
      "Exactly one truST sidebar view."
    );
    assert.strictEqual(
      views[0]?.type,
      "webview",
      "trust.home must be a WebviewView — the runtime selector needs a real dropdown."
    );
  });

  test("no status-bar / palette Start/Stop commands (one run surface)", () => {
    const runtimeCommands = (loadPackageJson().contributes?.commands ?? [])
      .map((command) => command.command)
      .filter(
        (command): command is string =>
          typeof command === "string" &&
          command.startsWith("trust-lsp.runtime.")
      );
    assert.deepStrictEqual(
      runtimeCommands,
      [],
      "There must be NO trust-lsp.runtime.* commands — the sidebar drives the lifecycle directly."
    );
  });

  test("the status bar is passive: it only reveals the sidebar, never starts/stops", () => {
    const source = loadSource("runtimeControls.ts");
    assert.ok(
      source.includes("trust.home.focus"),
      "status bar click must reveal the truST sidebar (trust.home.focus)"
    );
    assert.ok(
      !source.includes("registerCommand"),
      "the passive status bar must NOT register any command"
    );
    assert.ok(
      !source.includes("startLocalSimulator") &&
        !source.includes("stopRuntime"),
      "the passive status bar must NOT start/stop the runtime"
    );
  });

  test("the status bar follows the selected target, not a separate simulator-only state", () => {
    const source = loadSource("runtimeControls.ts");
    const model = loadSource("controllerBar.ts");
    assert.ok(
      source.includes("controllerModel.onDidChange(") && source.includes("controllerModel.current()"),
      "status bar must draw the controller model that the sidebar draws (specification 25 §6.9)"
    );
    assert.ok(
      model.includes("getSelectedRuntimeId") &&
        model.includes("onDidChangeSelectedRuntime") &&
        model.includes("onDidChangeManagedRuntimes"),
      "the controller model must read and refresh from the shared selected-run-target store and the managed runtimes"
    );
    assert.ok(
      model.includes("resolveRunTargets({") &&
        model.includes("listManagedRuntimes(context)"),
      "the controller model must read the same run-target answer for the sidebar and the status bar"
    );
    assert.ok(
      source.includes("statusTargetLabel(selected)") &&
        source.includes('selected.kind === "local" ? selected.id : selected.label'),
      "status bar text must name the selected target instead of always saying Simulator"
    );
  });

  test("stopping a runtime emits a fresh lifecycle refresh after the session is gone", async function () {
    this.timeout(30000);
    const h = await simulatorHarness();
    try {
      const session = h.start("owned");
      await h.idle();
      assert.strictEqual(h.service.getSimulatorSession(), session);
      const refreshed: Array<string | undefined> = [];
      const subscription = h.service.onDidChange(() => refreshed.push(h.service.getSimulatorSession()?.id));
      const stopped: unknown[] = [];
      h.debug.stopDebugging = async (target: typeof session) => {
        stopped.push(target);
        h.end(target);
        throw new vscode.CancellationError();
      };
      const answer = await h.service.stopSimulatorSession(session.id);
      await h.idle();
      subscription.dispose();
      assert.deepStrictEqual(stopped, [session], "the captured launch reached VS Code exactly once");
      assert.ok(answer.ok, "the termination event wins over the command cancellation");
      assert.ok(refreshed.length > 0, "the passive status bar received a lifecycle update");
      assert.strictEqual(refreshed[refreshed.length - 1], undefined, "the last update no longer reports a running session");
    } finally {
      h.dispose();
    }
  });

  test("the status bar does not pretend a simulator target exists before a project exists", () => {
    const source = loadSource("runtimeControls.ts");
    const projectSource = loadSource("workspaceProject.ts");
    assert.ok(
      source.includes("workspaceHasReadableTrustProject"),
      "status bar must check whether the workspace is a readable truST project before showing a runtime"
    );
    assert.ok(
      source.includes("truST: No project"),
      "no-project and non-truST workspaces must have a neutral status-bar state"
    );
    assert.ok(
      source.indexOf("workspaceHasReadableTrustProject(") < source.indexOf("view.targets.selected"),
      "project detection must happen before the selected target's bar is shown"
    );
    assert.ok(
      projectSource.includes('readonly kind: "none" | "nonTrust" | "trust" | "malformed"') &&
        projectSource.includes('"trust-lsp.manifestCheck"') &&
        projectSource.includes("vscode.workspace.fs.readFile(manifest)") &&
        projectSource.includes("workspaceHasReadableTrustProject"),
      "status bar and sidebar must share malformed-manifest project detection"
    );
    assert.ok(
      source.includes('createFileSystemWatcher(pattern)') &&
        source.includes('"**/trust-lsp.toml"') &&
        source.includes('"**/runtime.toml"'),
      "status bar must refresh when project marker files appear after first-run project creation"
    );
  });

  // The debug adapter writes the values as Live Values shows them (trust-runtime io/live_rows.rs and its tests). Catches
  // an extension that rewrites the adapter's values or drops the ADS group, and a raw event body sent to the webview.
  test("Live Values forwards the adapter's I/O state as the adapter wrote it", () => {
    const outputs = [
      { address: "%QX0.0", name: "Out", source: "MQTT topic trust/examples/mqtt/out", value: "TRUE" },
    ];
    const memory = [{ address: "%MD4", name: "Delay", value: "T#250ms", valueType: "TIME" }];
    const ads = [
      { address: "global:ads_read", name: "ads_read", source: "ADS plc_port_301 · port 301", value: "1.5", valueType: "REAL" },
    ];
    const state = normalizeIoState({ scan: 12841, inputs: [{ address: 7 }], outputs, memory, ads });
    assert.deepStrictEqual(state, { scan: 12841, inputs: [], outputs, memory, ads });

    const ioPanelSource = loadSource("ioPanel.ts");
    assert.ok(
      loadSource("runtimeLifecycle.ts").includes("normalizeIoState(event.body)") &&
        ioPanelSource.includes("runtimeLifecycleService.onDidIoStateChange(") &&
        !ioPanelSource.includes("onDidReceiveDebugSessionCustomEvent") &&
        !ioPanelSource.includes("payload: body ??"),
      "Live Values must not forward raw stIoState values directly to the webview"
    );
  });

  test("simulator launch keeps raw adapter logs out of the first-run surface", () => {
    const source = loadSource("debug.ts");
    assert.ok(
      source.includes('internalConsoleOptions: "neverOpen"'),
      "sidebar Start must not auto-open VS Code's Debug Console with raw adapter logs"
    );
  });

  test("ERR-04 control-endpoint override is test-mode only", () => {
    const source = loadSource("debug.ts");
    assert.ok(
      source.includes('"TRUST_UX_DEBUG_CONTROL_ENDPOINT"') &&
        source.includes("allowTestControlEndpointOverride"),
      "debug launch endpoint override must exist only for evidence/test runners"
    );
    assert.ok(
      source.includes("context.extensionMode === vscode.ExtensionMode.Test"),
      "the control-endpoint override must be disabled outside VS Code test mode"
    );
    assert.ok(
      source.indexOf("process.env[TEST_CONTROL_ENDPOINT_OVERRIDE_ENV]") <
        source.indexOf("localSimControl(folder?.uri.fsPath)"),
      "ERR-04 evidence must be able to force a real bind-conflict endpoint before the normal local-sim socket is chosen"
    );
    // The language server checks the port (`trust-lsp.simulatorControl`, its Rust tests hold the
    // refusal text); the launch asks it before VS Code starts the session.
    assert.ok(
      source.includes("await launchEndpointProblem(") &&
        source.indexOf("await launchEndpointProblem(") <
          source.indexOf("vscode.debug.startDebugging(folder, config)"),
      "local launch control-endpoint conflicts must be caught before VS Code starts the debug session"
    );
  });

  test("attach sessions keep raw adapter logs out of canvas and Live Values workflows", () => {
    const debugSource = loadSource("debug.ts");
    const lifecycleSource = loadSource("runtimeLifecycle.ts");
    const ioPanelSource = loadSource("ioPanel.ts");
    for (const [name, source] of [
      ["debug command attach", debugSource],
      ["runtime lifecycle attach", lifecycleSource],
    ] as const) {
      assert.ok(
        source.includes('request: "attach"') &&
          source.includes('internalConsoleOptions: "neverOpen"'),
        `${name} must not auto-open VS Code's Debug Console with raw adapter logs`
      );
    }
    // Live Values attaches through the runtime lifecycle and the debug command, both checked above;
    // its own copy of the attach, which started in the first workspace folder and had no caller,
    // was removed with G347.
    assert.ok(
      !ioPanelSource.includes('request: "attach"'),
      "Live Values must not start an attach session of its own"
    );
    assert.ok(
      // The session name comes from the remote-specific label helper, whatever the endpoint
      // variable is called (the endpoint is now resolved by `trust-runtime ctl endpoint`).
      debugSource.includes("name: remoteAttachDebugSessionName(") &&
        lifecycleSource.includes("name: answer.sessionName"),
      "native attach sessions must use remote-specific labels when VS Code surfaces the session"
    );
  });

  // The message of a runtime that does not answer is the language server's (connect_tests.rs,
  // a_runtime_that_accepts_no_connection: `Local runtime is stopped. Start it to connect.` for a local socket).
  test("unreachable runtime messages are human-facing and do not expose local socket paths", () => {
    const lifecycleSource = loadSource("runtimeLifecycle.ts");
    assert.ok(
      !lifecycleSource.includes("message: `Runtime not reachable: ${status.endpoint}`") &&
        !lifecycleSource.includes("message: `Runtime not reachable: ${endpoint}`"),
      "user-facing runtime-unreachable messages must not expose raw socket paths"
    );
  });

  // Whether the runtime keeps debugging disabled, and the text that says so, are the language server's (connect_tests.rs,
  // debugging_disabled_and_attach).
  test("debug attach refuses debug-disabled runtimes before launching the debug adapter", () => {
    const lifecycleSource = loadSource("runtimeLifecycle.ts");
    const disabled = lifecycleSource.indexOf('if (answer.outcome === "debugDisabled")');
    assert.ok(disabled >= 0, "debug attach must handle a runtime that keeps debugging disabled");
    assert.ok(
      disabled < lifecycleSource.indexOf("vscode.debug.startDebugging(folder, debugConfig)"),
      "debug-disabled status must be checked before launching the debug adapter"
    );
    // The Connect journey verifies the notice and values on an authenticated runtime
    // with debugging disabled. This case checks the separate, explicit attach route.
    const refusal = lifecycleSource.slice(disabled, lifecycleSource.indexOf("vscode.debug.startDebugging(folder, debugConfig)"));
    assert.ok(refusal.includes("failure: answer.failure") && refusal.includes("message: answer.failure.message"));
  });

  test("Connect failures show state-specific next actions, not auth for every failure", () => {
    const source = loadSource("controllerActions.ts");
    const start = source.indexOf("async function connect(");
    const body = source.slice(start, source.indexOf("\n}\n", start));
    assert.ok(
      body.includes("const { message, remedy } = answer.failure;") &&
        body.includes('remedy === "setAuthToken" ? [SET_AUTH_TOKEN] : remedy === "openDevices" ? [OPEN_DEVICES] : []'),
      "the language server's remedy chooses the notice's action (specification 25 §5.1): Set auth token or Devices & Connections"
    );
    assert.ok(
      !/message\.(test|includes|match|startsWith)\(|\.test\(message\)/.test(body),
      "the failure's text never chooses an action"
    );
    assert.ok(
      body.includes("hooks.offer(message, actions)") && body.includes("return { message, failed: true };"),
      "the bar and the notice show the language server's message, which names the target and the next step, unchanged"
    );
    assert.ok(
      !source.includes("isRuntimeUnreachableFailure") && !source.includes("isAuthTokenFailure"),
      "no copy of the failure classification may remain in the extension"
    );
  });

  test("Start compiles first and does not launch after a failed Compile", () => {
    const source = loadSource("trustHomeView.ts");
    const start = source.slice(
      source.indexOf("private async startSimulator("),
      source.indexOf("private async applyChanges(")
    );
    const compileIndex = start.indexOf("CHECK_PROGRAM_COMMAND");
    const launchIndex = start.indexOf("runtimeLifecycleService.startLocalSimulator()");
    assert.ok(compileIndex >= 0, "the Simulator's Start must invoke Compile");
    assert.ok(launchIndex >= 0, "the Simulator's Start still launches after a clean Compile");
    assert.ok(
      compileIndex < launchIndex,
      "Compile must happen before the launch so config/ST failures cannot still start debugging"
    );
    assert.ok(
      /if \(!compile\.ok\) \{[\s\S]*?return \{ message: summary, failed: true \};/.test(start),
      "a failed Compile must show its failure and return before the launch"
    );
  });

  test("Start and Online Change disable with reasons when compile/config validity cannot succeed", () => {
    const source = loadSource("trustHomeView.ts");
    const gateSource = loadSource("compileGate.ts");
    const model = loadSource("controllerBar.ts");
    // The language server's bar rules disable Start and Online Change with the gate's reasons (specification 25 §6.6;
    // trust-devices controller tests); the sidebar hands it the reasons.
    assert.ok(
      source.includes("controllerModel.setGate(gate.reasons)") && model.includes("gate: this.gate"),
      "the gate's reasons must reach the language server's bar rules"
    );
    assert.ok(
      source.includes("compileGate(this.gateState()") && gateSource.includes('"trust-lsp.compileGate"'),
      "the reasons come from the language server's gate (trust-lsp.compileGate)"
    );
    assert.ok(
      gateSource.includes("vscode.languages.getDiagnostics()") &&
        gateSource.includes("diagnostics: problemCounts()"),
      "every file's error count reaches the gate, which classifies runtime.toml/trust-lsp.toml errors as config blockers"
    );
  });

  test("simulator Start probes only its launch and preserves the failed I/O probe", async function () {
    this.timeout(30000);
    const h = await simulatorHarness();
    try {
      const probes: string[] = [];
      h.commands.set("trust-lsp.debug.start", (_program, marker) => {
        assert.ok(marker, "Start supplied its correlation id");
        h.start("unrelated", "launch", "different-marker");
        const launch = h.start("owned", "launch", marker);
        h.start("focused", "attach");
        // The three event-driven background requests have already been sent. Only the acceptance
        // probe must see this failure, even though another session now has focus.
        launch.customRequest = async () => {
          probes.push(launch.id);
          throw new Error("permission denied");
        };
        // VS Code already announced the launch. Waiting for the command promise would hang.
        return new Promise<boolean>(() => {});
      });
      const result = await h.service.startLocalSimulator();
      await h.idle();
      assert.deepStrictEqual(probes, ["owned"], "the acceptance probe used the launch despite the focused attachment");
      assert.strictEqual(result.ok, false, "Start cannot succeed with a refused probe");
      assert.strictEqual(result.failure.kind, "request_failed");
      assert.strictEqual(result.failure.message, "I/O state request failed: permission denied");
      assert.strictEqual(h.service.lifecycleFailure()?.message, result.failure.message, "the bar keeps the failure");
    } finally {
      h.dispose();
    }
  });

  test("a launch that ends during the settling window is a failed Start", async function () {
    this.timeout(30000);
    const h = await simulatorHarness();
    try {
      let answered = false;
      h.commands.set("trust-lsp.debug.start", async (_program, marker) => {
        const session = h.start("short-lived", "launch", marker);
        session.customRequest = async () => {
          answered = true;
          // Terminate after the probe succeeds, well inside the 2.5 s settling period (§5.10).
          setTimeout(() => h.end(session), 100);
          return {};
        };
        return true;
      });
      const result = await h.service.startLocalSimulator();
      await h.idle();
      assert.ok(answered, "the launch first answered its I/O probe");
      assert.strictEqual(result.ok, false);
      assert.strictEqual(result.failure.kind, "failed_spawn");
      assert.strictEqual(result.failure.message, "Simulator stopped during startup. Check the runtime port or target settings.");
      assert.strictEqual(h.service.lifecycleFailure()?.message, result.failure.message);
      assert.strictEqual(h.service.getSimulatorSession(), undefined);
    } finally {
      h.dispose();
    }
  });

  test("background I/O refresh failures do not persist as sidebar Start failures", async function () {
    this.timeout(30000);
    const h = await simulatorHarness();
    try {
      const session = h.start("background");
      session.customRequest = async () => { throw new Error("socket hang up"); };
      await h.idle();
      const answer = await h.service.requestIoState();
      assert.strictEqual(answer.ok, false);
      assert.strictEqual(answer.failure.kind, "connection_lost");
      assert.strictEqual(h.service.lifecycleFailure(), undefined, "a background read must not impersonate a Start");
    } finally {
      h.dispose();
    }
  });

  test("the Windows launch, settling and I/O deadlines stay independent", () => {
    const source = loadSource("runtimeLifecycle.ts");
    assert.ok(source.includes("SIMULATOR_LAUNCH_TIMEOUT_MS = 15_000"));
    assert.match(source, /timedOut: Date\.now\(\) - startedAt >= SIMULATOR_LAUNCH_TIMEOUT_MS/);
    assert.ok(source.includes("installing: !!install"), "Rust must know when the install owns the clock");
    assert.ok(!source.includes("DEBUG_START_COMMAND_TIMEOUT_MS"), "no shorter timeout for the Start command");
    assert.ok(source.includes("SESSION_START_STABILITY_MS = 2500"));
    assert.ok(source.includes("await delay(SESSION_START_STABILITY_MS)"));
    assert.ok(source.includes("IO_STATE_REQUEST_TIMEOUT_MS = 5_000"));
    assert.ok(!source.includes("Simulator stopped during startup"), "Rust owns the startup failure wording");
  });

  test("a silent I/O acceptance probe ends Start with the bounded timeout failure", async function () {
    this.timeout(30000);
    const h = await simulatorHarness();
    try {
      h.commands.set("trust-lsp.debug.start", async (_program, marker) => {
        const session = h.start("silent", "launch", marker);
        session.customRequest = () => new Promise<never>(() => {});
        return true;
      });
      const result = await h.service.startLocalSimulator();
      await h.idle();
      assert.strictEqual(result.ok, false);
      assert.strictEqual(result.failure.kind, "connection_lost");
      assert.match(result.failure.detail, /I\/O state request timed out/);
      assert.strictEqual(h.service.lifecycleFailure()?.kind, "connection_lost");
    } finally {
      h.dispose();
    }
  });

  test("a failed Start reaches the bar's rules, which show it while the Simulator stays stopped", () => {
    // Specification 25 §6.1: the language server words a failed Start (trust-lsp selection_tests and trust-devices
    // controller tests); the extension hands it the lifecycle's failure through the selection and draws the answer.
    const view = loadSource("trustHomeView.ts");
    const model = loadSource("controllerBar.ts");
    const bar = loadSource("controllerBarView.ts");
    assert.ok(
      model.includes("failure: selected.controller.failure"),
      "the selection's failure of the Simulator reaches the bar's rules"
    );
    assert.ok(
      bar.includes('next.dataset.tone = bar ? bar.tone : "neutral"') &&
        bar.includes('.next-line[data-tone="faulted"] { color: var(--trust-danger); }'),
      "the reason of a red state is drawn in red"
    );
    const start = view.slice(view.indexOf("private async startSimulator("), view.indexOf("private async applyChanges("));
    assert.ok(
      start.includes("await runtimeLifecycleService.startLocalSimulator();") &&
        !view.includes("withSidebarActionTimeout") &&
        !view.includes("SIDEBAR_ACTION_TIMEOUT_MS") &&
        !view.includes("Start timed out. Check the runtime port or target settings."),
      "sidebar Start must await the authoritative runtime lifecycle, with no shorter timeout of its own"
    );
    assert.ok(
      /this\.controlMessage = undefined;\s*void this\.render\(\);\s*this\.show\(await performControl\(/.test(view),
      "a control clears the last control's message before it runs, so a stale failure cannot stay"
    );
  });

  test("no ST editor-title Run/Stop controls", () => {
    const items = loadPackageJson().contributes?.menus?.["editor/title"] ?? [];
    const runtimeItems = items.filter((item) =>
      (item.command ?? "").startsWith("trust-lsp.runtime.")
    );
    assert.deepStrictEqual(
      runtimeItems,
      [],
      "editor/title must contribute no runtime Run/Stop — there is one run surface."
    );
  });

  test("the truST panel is a WebviewView with examples-first onboarding and a compact action surface", () => {
    const source = loadSource("trustHomeView.ts");
    const projectSource = loadSource("workspaceProject.ts");
    assert.ok(
      source.includes("registerWebviewViewProvider"),
      "trust.home must be a WebviewViewProvider"
    );
    // Two sidebar states.
    assert.ok(source.includes('id="welcome"'), "must render the no-project welcome state");
    assert.ok(source.includes('id="project"'), "must render the project-open state");
    // No-project welcome = Examples first, then Create/Open; no transport controls.
    assert.ok(source.includes(">+ Create project<"), "welcome offers Create project");
    assert.ok(source.includes(">Open project<"), "welcome offers Open project");
    assert.ok(source.includes("Start from example"), "welcome offers Start from example");
    assert.ok(
      source.indexOf("Start from example") < source.indexOf("+ Create project"),
      "Start from example must be the headline first-run action"
    );
    const welcomeStart = source.indexOf('id="welcome"');
    const welcomeEnd = source.indexOf('id="project"', welcomeStart);
    const welcome = source.slice(welcomeStart, welcomeEnd);
    assert.ok(
      !welcome.includes('id="action"') && !welcome.includes('id="compile"'),
      "no-project state must not show transport/compile controls"
    );
    assert.ok(
      source.includes("No truST project") &&
        source.includes("does not contain a truST project yet"),
      "an open non-truST folder must explain that it can be initialized as a truST project"
    );
    assert.ok(
      source.includes("Initialize truST here"),
      "an open non-truST folder must offer an explicit initialize action"
    );
    assert.ok(
      source.includes("targetUri: workspaceState.folder.uri") &&
        source.includes("openWorkspace: false"),
      "initializing an open non-truST folder must scaffold that folder instead of opening an unrelated picker"
    );
    assert.ok(
      projectSource.includes('"trust" | "malformed"') &&
        projectSource.includes('"trust-lsp.manifestCheck"') &&
        projectSource.includes("vscode.workspace.fs.readFile(manifest)") &&
        source.includes('msg.workspaceKind === "malformed"'),
      "a folder with an unreadable truST manifest must not be classified as an active project"
    );
    assert.ok(
      source.includes("Project needs repair") &&
        source.includes("project settings file cannot be read"),
      "malformed project manifests must render a clear repair state before Compile/Start"
    );
    // The controller bar (§6.1, as the owner approved it on 13 and 14 December 2026): the target with the connection button
    // to its right, then the toolbar's places.
    const bar = loadSource("controllerBarView.ts");
    assert.ok(bar.includes(">Target<"), "the target label must read 'Target'");
    assert.ok(bar.includes('id="compile"'), "the bar must keep Compile in its place");
    assert.ok(
      ['place("run")', 'place("debug")', 'place("transfer", true)'].every((place) => bar.includes(place)),
      "the toolbar must keep the run place, Debug and the labelled transfer place"
    );
    assert.ok(
      source.includes("node_modules") &&
        source.includes("@vscode") &&
        source.includes("codicons") &&
        [
          "codicon-debug-disconnect",
          "codicon-debug-connected",
          "codicon-debug-start",
          "codicon-debug-stop",
          "codicon-cloud-download",
          "codicon-edit-code",
          "codicon-debug-alt",
          "codicon-bug",
        ].every((icon) => bar.includes(icon)),
      "the bar's controls must use VS Code's own debug Codicons, not emoji/text glyphs"
    );
    assert.ok(
      ![source, bar].some((text) => text.includes("🐞") || text.includes("⚒") || text.includes("⤓")),
      "the bar's controls must not use emoji glyphs that can render as missing squares"
    );
    assert.ok(
      source.includes("showQuickPick") && source.includes("QuickPickItemKind.Separator"),
      "the Target button must open a grouped native QuickPick"
    );
    assert.ok(source.includes("Devices &amp; Connections"), "nav must offer Devices & Connections");
    assert.ok(source.includes(">Libraries<"), "nav must offer Libraries as a first-class destination");
    assert.ok(source.includes(">Live Values<"), "nav must offer Live Values");
    // Specification 39, decision 12: the legacy HMI launcher is removed.
    assert.ok(!source.includes('id="navHmi"'), "the legacy HMI launcher must not remain");
    assert.ok(
      !source.includes('id="navProject"') && !source.includes("projectActionsMenu"),
      "the retired Project bucket must not remain in the sidebar"
    );
    // Honesty / no jargon.
    assert.ok(
      !source.includes("Network Canvas"),
      "the panel must not surface the jargon 'Network Canvas' (command id stays the same)"
    );
    assert.ok(
      !/>\s*Runtime\s*<\/label>/.test(source),
      "the target label must not regress to the bare backend word 'Runtime'"
    );
  });

  test("stopRuntime is idempotent after the session and its I/O have gone", async function () {
    this.timeout(30000);
    const h = await simulatorHarness();
    try {
      const session = h.start("stopping");
      await h.idle();
      h.send(session, 5);
      assert.strictEqual(h.service.lastIoState.scan, 5);
      h.debug.stopDebugging = async (target: typeof session) => h.end(target);
      assert.ok((await h.service.stopRuntime()).ok);
      await h.idle();
      assert.strictEqual(h.service.lastIoState.scan, undefined);
      h.service.snapshot = async () => ({ status: { runtimeMode: "simulate", runtimeState: "stopped" } });
      const again = await h.service.stopRuntime();
      await h.idle();
      assert.strictEqual(again.ok, true, "a missing session is already stopped");
      assert.strictEqual(again.message, "Runtime already stopped.");
      assert.strictEqual(h.service.lifecycleFailure(), undefined);
    } finally {
      h.dispose();
    }
  });

  test("managed Stop disconnects Live Values even when fleet stop omits the endpoint", () => {
    const managedSession = loadSource("managedRuntimeSession.ts");
    const actions = loadSource("controllerActions.ts");
    const canvas = loadSource("networkCanvas/networkCanvasPanel.ts");
    assert.ok(
      managedSession.includes('action: "managedStopEndsSession"') &&
        managedSession.includes("stoppedLabel: result.label") &&
        managedSession.includes("runtimeLifecycleService.stopRuntime()"),
      "managed Stop asks the language server whether it ends the attached session (by endpoint or label)"
    );
    assert.ok(
      actions.includes("const id = view.targets.selected.id;") &&
        actions.includes("disconnectManagedRuntimeAfterStop(id, result)"),
      "the bar's Stop path must pass the stopped managed runtime name"
    );
    assert.ok(
      canvas.includes("disconnectManagedRuntimeAfterStop(name, result)"),
      "the canvas Stop path must pass the stopped managed runtime name"
    );
  });

  test("Update running simulation cannot hang forever on a stuck stReload request", () => {
    const source = loadSource("debug.ts");
    const homeSource = loadSource("trustHomeView.ts");
    const reloadCommand = source.slice(
      source.indexOf('registerCommand("trust-lsp.debug.reload"'),
      source.indexOf("\n  );\n}", source.indexOf('registerCommand("trust-lsp.debug.reload"'))
    );
    assert.ok(
      source.includes("HOT_RELOAD_REQUEST_TIMEOUT_MS"),
      "Update running simulation must define an explicit timeout"
    );
    assert.ok(
      source.includes("function withTimeout"),
      "Update running simulation must use a timeout helper for adapter requests"
    );
    assert.ok(
      reloadCommand.includes('session.customRequest("stReload"') &&
        reloadCommand.includes("withTimeout(") &&
        reloadCommand.includes("HOT_RELOAD_REQUEST_TIMEOUT_MS"),
      "trust-lsp.debug.reload must bound the stReload custom request"
    );
    assert.ok(
      reloadCommand.includes("(await compileGate()).reasons.update") &&
        reloadCommand.includes("return { ok: false, message: gateReason, gated: true }") &&
        reloadCommand.indexOf("compileGate()") <
          reloadCommand.indexOf('session.customRequest("stReload"'),
      "trust-lsp.debug.reload must share the sidebar compile gate before attempting update"
    );
    assert.ok(
      reloadCommand.includes("Update running simulation timed out") &&
        reloadCommand.includes("try again or restart"),
      "a timed-out Update running simulation must fail with a user-facing recovery message"
    );
    assert.ok(
      reloadCommand.includes("Update failed: ${message}") &&
        !source.includes("summarizeReloadCommandMessage") &&
        !source.includes("sourceErrorCount"),
      "Update notifications show the debug adapter's summary of a failed reload (specification 25 §6.3), with no copy of its rule"
    );
    assert.ok(
      source.includes("onDidDebugReload") &&
        source.includes("debugReloadEmitter.fire({ ok: true })") &&
        source.includes("debugReloadEmitter.fire({ ok: false, message })"),
      "reload command must publish success/failure so the sidebar stays in sync"
    );
    assert.ok(
      homeSource.includes("onDidDebugReload") &&
        homeSource.includes("this.sourceChanged = false") &&
        homeSource.includes("Running simulation updated.") &&
        homeSource.includes("Update failed:") &&
        homeSource.includes("value.gated === true") &&
        // The debug adapter writes the summary of a failed reload (lifecycle_tests.rs); the sidebar shows it.
        homeSource.includes("return value.message.trim();"),
      "sidebar must clear or explain pending Update state from the shared reload result"
    );
  });
});

// Specification 25 §6.9: the status bar names a runtime connected while a debug session is attached to it. Its reads ask the
// language server, so two reads that overlapped could answer out of order (W51: the rust-service journey's bar still said
// "not connected" 20 s after Connect had attached the session that Live Values showed).
suite("Status bar — the controller bar's state (spec 25 section 6.9)", () => {
  const line: SelectedRuntime = {
    id: "tcp://10.0.0.7:9000",
    label: "Line 3",
    kind: "remote",
    status: "disconnected",
    statusLabel: "Not connected",
  };
  const control = (id: string): ControllerControl => ({ id, label: id, enabled: true, primary: false });
  const bar = (state: string, tone: ControllerBar["tone"], session?: string): ControllerBar => ({
    state,
    tone,
    dot: tone,
    session: session ? control(session) : undefined,
    start: control("start"),
    stop: control("stop"),
    restart: control("restart"),
    download: control("download"),
    onlineChange: control("onlineChange"),
    debug: control("debug"),
    run: "start",
    transfer: "download",
    line: state,
  });

  // Catches a status bar that says "connected" or "not connected" from the lifecycle while the sidebar's bar shows the
  // runtime's state, and one that drops the debug session's mark or names another target.
  test("it names the selected target and its bar's state in lower case, with an icon for the bar's tone", () => {
    assert.strictEqual(barStatusText(line, bar("Not connected", "neutral", "connect")), "$(circle-outline) truST: Line 3 not connected");
    assert.strictEqual(barStatusText(line, bar("Stopped", "neutral", "disconnect")), "$(plug) truST: Line 3 stopped");
    assert.strictEqual(
      barStatusText(line, bar("Running · Debugging", "running", "disconnect")),
      "$(circle-filled) truST: Line 3 running · debugging"
    );
    assert.strictEqual(barStatusText(line, bar("Paused", "paused", "disconnect")), "$(debug-pause) truST: Line 3 paused");
    assert.strictEqual(barStatusText(line, bar("Not reachable", "faulted", "connect")), "$(error) truST: Line 3 not reachable");
    const managed: SelectedRuntime = { ...line, id: "cell1", label: "cell1 (managed)", kind: "local" };
    assert.strictEqual(
      barStatusText(managed, bar("Running", "running")),
      "$(circle-filled) truST: cell1 running",
      "a managed runtime is named by its name"
    );
  });
});

suite("Status bar — refresh order", () => {
  const view = (text: string): StatusBarView => ({ text, simulatorRunning: false, speedBehind: false });

  // Catches reads that run side by side: the first read, slow and older, would answer last and leave "not connected".
  test("an older read that answers later never replaces a newer read's view", async () => {
    const shown: string[] = [];
    let answerFirst: (value: StatusBarView) => void = () => undefined;
    const answers = [
      new Promise<StatusBarView>((resolve) => {
        answerFirst = resolve;
      }),
      Promise.resolve(view("$(plug) truST: Cpu connected")),
    ];
    let reads = 0;
    const refresh = statusRefresher(() => answers[reads++], (next) => {
      shown.push(next.text);
    });

    const whileConnecting = refresh();
    const afterAttach = refresh();
    answerFirst(view("$(circle-outline) truST: Cpu not connected"));
    await Promise.all([whileConnecting, afterAttach]);

    assert.strictEqual(reads, 2, "the second ask reads again once the first read has answered");
    assert.deepStrictEqual(shown, [
      "$(circle-outline) truST: Cpu not connected",
      "$(plug) truST: Cpu connected",
    ]);
  });

  // Catches a burst that reads once per change: three asks while a read runs come to one more read, of the newest state.
  test("asks while a read runs come to one more read", async () => {
    let answerFirst: (value: StatusBarView) => void = () => undefined;
    let reads = 0;
    const refresh = statusRefresher(
      () => {
        reads += 1;
        return reads === 1
          ? new Promise<StatusBarView>((resolve) => {
            answerFirst = resolve;
          })
          : Promise.resolve(view(`read ${reads}`));
      },
      () => undefined
    );

    const asked = [refresh(), refresh(), refresh(), refresh()];
    answerFirst(view("read 1"));
    await Promise.all(asked);

    assert.strictEqual(reads, 2);
  });
});
