import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import {
  DEVICES_CANVAS_ACT_COMMAND,
  DEVICES_TOPOLOGY_COMMAND,
  presentCanvasReply,
  requestCanvasAct,
  requestCanvasTopology,
} from "../../networkCanvas/canvasCommands";
import { formRoutes } from "../../networkCanvas/formRoutes";
import { NetworkCanvasConfigurationActions } from "../../networkCanvas/configurationActions";
import { NetworkCanvasProtocolActions } from "../../networkCanvas/protocolActions";
import type { CommApplyResponse } from "../../communication/schemaForm";

// The canvas forwards each request to `trust-lsp.devicesTopology` or `trust-lsp.devicesCanvasAct`
// and shows the answer (specification 25 §5.15). The rules are the Rust tests'
// (crates/trust-devices/src/canvas/tests.rs); these tests prove that the requests reach the
// language server and that its answers reach the user and the webview.

async function languageServerReady(): Promise<void> {
  const deadline = Date.now() + 30000;
  for (;;) {
    const commands = await vscode.commands.getCommands(true);
    if (commands.includes(DEVICES_TOPOLOGY_COMMAND) && commands.includes(DEVICES_CANVAS_ACT_COMMAND)) {
      return;
    }
    if (Date.now() > deadline) assert.fail("the language server's devices commands are not available");
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

type WindowLike = Record<string, unknown>;

/** Replaces `vscode.window[name]` while `body` runs, recording each call. */
async function withMessages<T>(
  name: "showWarningMessage" | "showInformationMessage",
  answer: string | undefined,
  body: (calls: unknown[][]) => Promise<T>
): Promise<T> {
  const windowLike = vscode.window as unknown as WindowLike;
  const original = windowLike[name];
  const calls: unknown[][] = [];
  windowLike[name] = async (...args: unknown[]) => {
    calls.push(args);
    return answer;
  };
  try {
    return await body(calls);
  } finally {
    windowLike[name] = original;
  }
}

/** A webview panel stand-in that records what the canvas posts to it. */
function recordingPanel(): { panel: vscode.WebviewPanel; posted: unknown[] } {
  const posted: unknown[] = [];
  const panel = {
    visible: true,
    webview: {
      postMessage: async (message: unknown) => {
        posted.push(message);
        return true;
      },
    },
  } as unknown as vscode.WebviewPanel;
  return { panel, posted };
}

/** The browse panes' actions of a canvas whose webview is `panel`, with the extension's own binaries. */
function protocolActionsOf(panel: vscode.WebviewPanel): NetworkCanvasProtocolActions {
  const context = {
    extensionPath:
      vscode.extensions.getExtension("trust-platform.trust-lsp")?.extensionPath ?? process.cwd(),
    extensionMode: vscode.ExtensionMode.Test,
    subscriptions: [],
  } as unknown as vscode.ExtensionContext;
  return new NetworkCanvasProtocolActions({
    panel: () => panel,
    extensionContext: () => context,
    runtimeTarget: () => undefined,
    refresh: async () => undefined,
    startRuntime: async () => undefined,
  });
}

/** Adds `root` to the workspace's folders, or removes it, and waits until VS Code has. */
async function workspaceFolder(root: vscode.Uri, add: boolean): Promise<void> {
  const current = vscode.workspace.workspaceFolders ?? [];
  const index = add ? current.length : current.findIndex((item) => item.uri.toString() === root.toString());
  if (index < 0) return;
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      change.dispose();
      reject(new Error("workspace change timed out"));
    }, 10000);
    const change = vscode.workspace.onDidChangeWorkspaceFolders(() => {
      clearTimeout(timer);
      change.dispose();
      resolve();
    });
    if (!vscode.workspace.updateWorkspaceFolders(index, add ? 0 : 1, ...(add ? [{ uri: root }] : []))) {
      clearTimeout(timer);
      change.dispose();
      reject(new Error("workspace change refused"));
    }
  });
}

suite("Network Canvas — language server commands", function () {
  this.timeout(60000);
  suiteSetup(languageServerReady);

  test("a topology request reaches the server and its fleet view comes back", async () => {
    const answer = await requestCanvasTopology({
      peers: [{ endpoint: "tcp://10.0.0.9:5510", label: "cell1", status: "online_unreachable" }],
      run_mode: "online",
      search_query: "",
      discovered: [],
    });
    assert.strictEqual(answer.topology_error, undefined);
    // Nothing reports the project's runtime, so the simulator stands for it first (§5.6).
    const peer = answer.fleet?.hosts.find((host) => host.hostname === "cell1");
    assert.strictEqual(answer.fleet?.hosts[0]?.hostname, "This computer");
    assert.strictEqual(peer?.runtimes[0]?.controlEndpoint, "tcp://10.0.0.9:5510");
    assert.deepStrictEqual(answer.discovered, []);
  });

  test("an action reaches the server, and a refused one warns with the server's reason", async () => {
    const port = await requestCanvasAct("ads_port", { text: " 301 " });
    assert.deepStrictEqual(port.result, { port: 301 });

    const unknown = await requestCanvasAct("format_disk", {});
    assert.strictEqual(unknown.applied, false);
    assert.strictEqual(unknown.notice?.tone, "warning");
    assert.match(unknown.notice?.text ?? "", /format_disk is not an action/);
  });

  test("a reply's notice is shown with its detail and actions, and the chosen action is answered", async () => {
    const chosen = await withMessages("showWarningMessage", "Start runtime", async (calls) => {
      const id = await presentCanvasReply({
        applied: false,
        refresh: false,
        notice: {
          tone: "warning",
          text: "Write-enabled ADS imports need a running runtime.",
          detail: "Start the runtime, then import again.",
          modal: true,
          actions: [{ id: "start_runtime", label: "Start runtime" }],
        },
      });
      assert.deepStrictEqual(calls, [
        [
          "Write-enabled ADS imports need a running runtime.",
          { modal: true, detail: "Start the runtime, then import again." },
          "Start runtime",
        ],
      ]);
      return id;
    });
    assert.strictEqual(chosen, "start_runtime");
  });

  test("a reply opens the generated documents it names so their diagnostics refresh", async () => {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), "trust-canvas-reply-"));
    try {
      const generated = path.join(folder, "ads_generated.st");
      fs.writeFileSync(generated, "PROGRAM Generated\nEND_PROGRAM\n");
      await presentCanvasReply({ applied: true, refresh: true, open_documents: [generated] });
      assert.ok(
        vscode.workspace.textDocuments.some((document) => document.uri.fsPath === generated),
        "the generated document is open"
      );
    } finally {
      fs.rmSync(folder, { recursive: true, force: true });
    }
  });

  test("a form applied without a reachable runtime shows the server's blocked result", async () => {
    // The workspace of the tests runs the simulator, so no runtime target answers.
    const committed: Array<{ protocol: string; result: CommApplyResponse }> = [];
    let refreshed = 0;
    const actions = new NetworkCanvasConfigurationActions({
      commit: (protocol, result) => committed.push({ protocol, result }),
      refresh: async () => {
        refreshed += 1;
      },
      answered: () => undefined,
    });
    await actions.apply({ type: "commApplyLive", protocol: "Modbus-TCP", values: { address: "10.0.0.9:502" } });
    assert.strictEqual(committed.length, 1);
    assert.strictEqual(committed[0].protocol, "modbus_tcp");
    assert.strictEqual(committed[0].result.lifecycle_effect, "blocked");
    assert.strictEqual(
      committed[0].result.message,
      "Select a reachable online runtime before applying Communication setup."
    );
    assert.strictEqual(refreshed, 1, "the canvas reads its data again");
  });

  test("Identify of a runtime goes to the server, which sends nothing without a runtime that answers", async () => {
    // The request, the ten seconds and the notice texts are the Rust test
    // `identify_asks_the_runtime_for_ten_seconds_and_shows_its_answer`.
    const reply = await requestCanvasAct("identify", { name: "line" });
    assert.strictEqual(reply.notice?.tone, "warning");
    assert.strictEqual(reply.notice?.text, "line did not answer, so nothing was sent.");
  });

  test("a Save names the runtime it saves to, and the canvas selects the node the server answers", async () => {
    // Specification 25 §5.9; the node's identity is the Rust test
    // `a_saved_connection_is_selected_on_the_node_the_canvas_draws`.
    const commands = vscode.commands as unknown as Record<string, unknown>;
    const original = commands.executeCommand as (...args: unknown[]) => Thenable<unknown>;
    const scope = { runtime_id: "trust-fleet-v1:runtime", connections: {} };
    let sent: { op?: string; args?: { form_scope?: unknown; target?: string; run_target?: string; runtime_id?: string; action?: string } } | undefined;
    commands.executeCommand = async (command: unknown, ...rest: unknown[]) => {
      if (command === DEVICES_CANVAS_ACT_COMMAND) {
        sent = rest[0] as typeof sent;
        return {
          applied: true,
          refresh: false,
          result: {
            schema_version: 1,
            protocol: "gpio",
            driver: "gpio",
            action: "upsert",
            applied: true,
            lifecycle_effect: "restart_required",
            message: "I/O configuration saved.",
            instance_id: "gpio:0",
            node_id: "trust-fleet-v1:saved",
          },
        };
      }
      return original.call(vscode.commands, command, ...rest);
    };
    try {
      const committed: CommApplyResponse[] = [];
      const actions = new NetworkCanvasConfigurationActions({
        route: () => ({ scope }),
        commit: (_protocol, result) => committed.push(result),
        refresh: async () => undefined,
        answered: () => undefined,
      });
      await actions.save({
        type: "commSave",
        protocol: "gpio",
        values: {},
        runtimeId: "trust-fleet-v1:runtime",
        form_scope: { runtime_id: "untrusted" },
      });
      assert.strictEqual(sent?.op, "comm_save");
      assert.deepStrictEqual(sent?.args?.form_scope, scope, "only Rust's last drawing can authorize the form");
      assert.ok(sent?.args?.run_target, "the current Target must be supplied at submission");
      assert.strictEqual(sent?.args?.runtime_id, "trust-fleet-v1:runtime");
      assert.strictEqual(sent?.args?.action, "", "the add form names no action: the server chooses it");
      assert.strictEqual(committed[0]?.node_id, "trust-fleet-v1:saved");
      const late = actions.test({ type: "commTest", protocol: "gpio", target: "line-b-pins" });
      actions.dismissResult();
      await late;
      assert.strictEqual(sent?.args?.target, "line-b-pins", "summary Test preserves the selected endpoint ID");
      assert.strictEqual(committed.length, 1, "an old response cannot appear on another GPIO card");
    } finally {
      commands.executeCommand = original;
    }
    const panel = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "src", "networkCanvas", "webview", "AddDevicePanel.tsx"),
      "utf8"
    );
    assert.ok(panel.includes("onSaved(applyResult.node_id)"), "the add form selects the server's node");
  });

  test("independent_runtime_slots route Save, Apply, Test and tag actions by their own displayed node", async () => {
    // Specification 25 §§5.8, 5.9. A first-folder fallback here would edit the simulator
    // when the user clicked Feed. A global control target would test the wrong controller.
    const commands = vscode.commands as unknown as Record<string, unknown>;
    const original = commands.executeCommand;
    const calls: Array<{ op: string; project?: string; runtime?: { endpoint: string };
      args: { action?: string; form_scope?: { runtime_id: string } } }> = [];
    commands.executeCommand = async (command: string, arg: typeof calls[number]) => {
      assert.strictEqual(command, DEVICES_CANVAS_ACT_COMMAND);
      calls.push(arg);
      return { applied: false, refresh: false };
    };
    try {
      const feed = { runtime_id: "feed", project_dir: "/projects/feed", connections: { pins: "gpio", tags: "ads_server" } };
      const peer = { runtime_id: "packing", endpoint: "tcp://127.0.0.1:30102", connections: { meter: "modbus_tcp" } };
      const route = formRoutes({ discovered: [], form_scopes: { feed, packing: peer } }, [
        { endpoint: "tcp://127.0.0.1:30101" }, { endpoint: peer.endpoint },
      ]);
      const refresh = async () => undefined;
      const config = new NetworkCanvasConfigurationActions({ route, refresh, commit() {}, answered() {} });
      const browser = new NetworkCanvasProtocolActions({ route, refresh, panel: () => undefined,
        extensionContext: () => undefined, runtimeTarget: () => undefined, startRuntime: refresh });
      await config.save({ runtimeId: "feed", protocol: "gpio", project_dir: "/wrong" });
      await config.save({ connection: "pins", protocol: "gpio", action: "upsert", project_dir: "/wrong" }, "disable");
      assert.strictEqual(calls[1].args.action, "disable", "Disable must override a previous Save on the same form");
      await config.apply({ runtimeId: "packing", protocol: "mqtt", endpoint: "wrong" });
      await config.test({ target: "meter", protocol: "modbus_tcp" });
      await browser.addExpose({ connection: "tags", protocol: "ads_server", paths: ["global.Speed"] });
      await browser.addTags({ runtimeId: "feed", protocol: "ads", paths: ["Main.Speed"] });
      await browser.addTags({ runtimeId: "packing", protocol: "ads", paths: ["Main.Start"] });
      await browser.addOpcuaConnection({ runtimeId: "feed", nodes: [] });
      await browser.addEthercatChannels({ runtimeId: "feed", paths: [] });
      await browser.addTags({ runtimeId: "withdrawn", protocol: "ads", paths: ["Main.Speed"] });
      await config.save({ runtimeId: "withdrawn", protocol: "gpio", form_scope: feed });
      assert.deepStrictEqual(calls.map(c => [c.op, c.project, c.runtime?.endpoint, c.args.form_scope?.runtime_id]), [
        ["comm_save", "/projects/feed", undefined, "feed"],
        ["comm_save", "/projects/feed", undefined, "feed"],
        ["comm_apply", undefined, peer.endpoint, "packing"],
        ["comm_test", undefined, peer.endpoint, "packing"],
        ["expose", "/projects/feed", undefined, "feed"],
        ["ads_tags_import", "/projects/feed", undefined, "feed"],
        ["ads_tags_import", undefined, peer.endpoint, "packing"],
        ["opcua_add", "/projects/feed", undefined, "feed"],
        ["ethercat_channels", "/projects/feed", undefined, "feed"],
        ["ads_tags_import", undefined, undefined, undefined],
        ["comm_save", undefined, undefined, undefined],
      ]);
    } finally {
      commands.executeCommand = original;
    }
  });

  test("the inspector's form names its connection to the server, and the add form names none", async () => {
    // Specification 25 §5.9: the server resolves the node to the configured connection, refuses a
    // form on another runtime's connection, chooses the add form's action, and has the runtime
    // refuse a form whose connection changed since the canvas showed it (the Rust tests in
    // `canvas::save_tests`). Would catch the host dropping the node, so that the server wrote the
    // protocol's first connection (checklist G536), dropping the view's word that the connection is
    // the open project's, so that every form was refused, dropping the parameters that the canvas
    // showed, so that the runtime acted on whichever connection took its place (checklist G549),
    // dropping the parameters that the project's files hold, which a write into those files names
    // while the project's runtime runs other settings, or naming an action for the add form.
    const commands = vscode.commands as unknown as Record<string, unknown>;
    const original = commands.executeCommand as (...args: unknown[]) => Thenable<unknown>;
    const sent: Array<{ op?: string; args?: Record<string, unknown> }> = [];
    commands.executeCommand = async (command: unknown, ...rest: unknown[]) => {
      if (command === DEVICES_CANVAS_ACT_COMMAND) {
        sent.push(rest[0] as { op?: string; args?: Record<string, unknown> });
        return { applied: false, refresh: false };
      }
      return original.call(vscode.commands, command, ...rest);
    };
    try {
      const actions = new NetworkCanvasConfigurationActions({
        commit: () => undefined,
        refresh: async () => undefined,
        answered: () => undefined,
      });
      const connection = "trust-fleet-v1:connection";
      const shown = { address: "10.0.0.1:502", unit_id: 1 };
      const inFiles = { address: "10.0.0.1:502", unit_id: 9 };
      const form = {
        protocol: "modbus_tcp",
        values: {},
        connection,
        project: true,
        expectedParams: shown,
        projectParams: inFiles,
      };
      await actions.save({ type: "commSave", ...form, action: "upsert" });
      await actions.save({ type: "commDisable", ...form, action: "disable" }, "disable");
      await actions.save({ type: "commRemove", ...form }, "remove");
      await actions.apply({ type: "commApplyLive", ...form, action: "upsert" });
      await actions.save({ type: "commSave", ...form, project: false, action: "upsert" });
      await actions.save({
        type: "commSave",
        protocol: "modbus_tcp",
        values: {},
        runtimeId: "trust-fleet-v1:runtime",
        target: "trust-fleet-v1:runtime",
      });
      assert.deepStrictEqual(
        sent.map(({ op, args }) => [
          op,
          args?.action,
          args?.connection,
          args?.project,
          args?.expected_params,
          args?.project_params,
        ]),
        [
          ["comm_save", "upsert", connection, true, shown, inFiles],
          ["comm_save", "disable", connection, true, shown, inFiles],
          ["comm_save", "remove", connection, true, shown, inFiles],
          ["comm_apply", "upsert", connection, true, shown, inFiles],
          ["comm_save", "upsert", connection, false, shown, inFiles],
          ["comm_save", "", undefined, false, undefined, undefined],
        ]
      );
    } finally {
      commands.executeCommand = original;
    }
  });

  test("the channels and globals of a browse pane name the connection that it came from", async () => {
    // Specification 25 §5.8: the server writes the channels on the bus whose pane they were chosen
    // in, by its instance and from the parameters that the canvas showed of it, writes the globals
    // on the server's section of the project's files, refuses another runtime's connection, and
    // writes a found SubDevice's channels on the project's bus on its adapter (the Rust tests in
    // `canvas::plans_tests`). Would catch the host dropping the node, so that the server wrote the
    // project's first bus (checklist G556), dropping the view's word that the connection is the open
    // project's, or the parameters that the canvas showed, or naming a connection for a found
    // device's pane.
    const commands = vscode.commands as unknown as Record<string, unknown>;
    const original = commands.executeCommand as (...args: unknown[]) => Thenable<unknown>;
    const sent: Array<{ op?: string; args?: Record<string, unknown> }> = [];
    commands.executeCommand = async (command: unknown, ...rest: unknown[]) => {
      if (command === DEVICES_CANVAS_ACT_COMMAND) {
        sent.push(rest[0] as { op?: string; args?: Record<string, unknown> });
        return { applied: false, refresh: false };
      }
      return original.call(vscode.commands, command, ...rest);
    };
    try {
      const { panel } = recordingPanel();
      const actions = new NetworkCanvasProtocolActions({
        panel: () => panel,
        extensionContext: () => undefined,
        runtimeTarget: () => undefined,
        refresh: async () => undefined,
        startRuntime: async () => undefined,
      });
      const bus = "trust-fleet-v1:bus";
      const running = { adapter: "eth1", timeout_ms: 400 };
      const inFiles = { adapter: "eth1", timeout_ms: 250 };
      const found = { adapter: "eth1", model: "EL1008", slot: 1 };
      const server = "trust-fleet-v1:server";
      const serverRunning = { listen: "0.0.0.0:4841" };
      await actions.addEthercatChannels({
        type: "addEthercatChannels",
        target: running,
        paths: ["ethercat.slot1.channel0"],
        connection: bus,
        project: true,
        expectedParams: running,
        projectParams: inFiles,
      });
      await actions.addEthercatChannels({
        type: "addEthercatChannels",
        target: found,
        paths: ["ethercat.slot1.channel0"],
      });
      await actions.addExpose({
        type: "addExpose",
        protocol: "opcua",
        target: { local: true },
        paths: ["global.Level"],
        writable: false,
        connection: server,
        project: false,
        expectedParams: serverRunning,
      });
      assert.deepStrictEqual(
        sent.map(({ op, args }) => [
          op,
          args?.connection,
          args?.project,
          args?.expected_params,
          args?.project_params,
          args?.target,
        ]),
        [
          ["ethercat_channels", bus, true, running, inFiles, running],
          ["ethercat_channels", undefined, false, undefined, undefined, found],
          ["expose", server, false, serverRunning, undefined, undefined],
        ]
      );
      assert.ok(
        sent.every(({ args }) => args !== undefined && !("topology" in args)),
        "the server reads the project's files itself, never the canvas's topology"
      );
    } finally {
      commands.executeCommand = original;
    }
  });

  test("each form request is answered to the canvas after its result, also when it fails", async () => {
    // Specification 25 §5.9: the forms' actions work again once the canvas holds the request's answer,
    // which brings the result. Would catch an answer before the result reached the canvas, or one
    // without the result, which the canvas's own refresh may post late, so that a second click added the
    // device again (checklist G540), no answer after a failed request or a failed read of the
    // canvas, so that the forms' actions never worked again, and an answer that waited until the user
    // closed the warning.
    const commands = vscode.commands as unknown as Record<string, unknown>;
    const original = commands.executeCommand as (...args: unknown[]) => Thenable<unknown>;
    let serverStopped = false;
    commands.executeCommand = async (command: unknown, ...rest: unknown[]) => {
      if (command === DEVICES_CANVAS_ACT_COMMAND) {
        if (serverStopped) {
          throw new Error("the language server stopped");
        }
        return {
          applied: true,
          refresh: true,
          result: {
            schema_version: 1,
            protocol: "modbus_tcp",
            driver: "modbus-tcp",
            action: "add",
            applied: true,
            lifecycle_effect: "restart_required",
            message: "I/O configuration saved. Restart the runtime to apply it.",
            field_errors: [],
          },
        };
      }
      return original.call(vscode.commands, command, ...rest);
    };
    const events: string[] = [];
    const actions = new NetworkCanvasConfigurationActions({
      commit: () => events.push("result"),
      refresh: async () => {
        await new Promise((resolve) => setTimeout(resolve, 20));
        events.push("canvas read again");
      },
      answered: (result) => events.push(`answered with ${result?.lifecycle_effect ?? "no result"}`),
    });
    const windowLike = vscode.window as unknown as WindowLike;
    const originalWarning = windowLike.showWarningMessage;
    try {
      const form = { protocol: "modbus_tcp", values: {}, runtimeId: "trust-fleet-v1:runtime" };
      await actions.save({ type: "commSave", ...form });
      await actions.apply({ type: "commApplyLive", ...form });
      await actions.test({ type: "commTest", ...form });
      const answeredRequest = ["result", "canvas read again", "answered with restart_required"];
      assert.deepStrictEqual(events, [...answeredRequest, ...answeredRequest, ...answeredRequest]);

      events.length = 0;
      serverStopped = true;
      const warnings: unknown[][] = [];
      let closeWarning: () => void = () => undefined;
      windowLike.showWarningMessage = (...args: unknown[]) => {
        warnings.push(args);
        return new Promise<undefined>((resolve) => {
          closeWarning = () => resolve(undefined);
        });
      };
      const saving = actions.save({ type: "commSave", ...form });
      const deadline = Date.now() + 5000;
      while (warnings.length === 0 && Date.now() < deadline) {
        await new Promise((resolve) => setTimeout(resolve, 10));
      }
      assert.strictEqual(warnings.length, 1, "the failed request's warning is shown");
      assert.deepStrictEqual(events, ["answered with no result"], "answered while its warning is still open");
      closeWarning();
      await saving;

      events.length = 0;
      serverStopped = false;
      const unreadable = new NetworkCanvasConfigurationActions({
        commit: () => events.push("result"),
        refresh: async () => {
          throw new Error("the canvas could not be read");
        },
        answered: (result) => events.push(`answered with ${result?.lifecycle_effect ?? "no result"}`),
      });
      await assert.rejects(unreadable.save({ type: "commSave", ...form }), /the canvas could not be read/);
      assert.deepStrictEqual(
        events,
        ["result", "answered with restart_required"],
        "answered when the canvas could not be read",
      );
    } finally {
      windowLike.showWarningMessage = originalWarning;
      commands.executeCommand = original;
    }
  });

  test("Browse channels of an EtherCAT bus lists the bus that the server names", async () => {
    // Specification 25 §5.8 (checklist G566): the host asks the server which browse a pane sends
    // and runs it. A bus's browse names the bus's io.toml instance and no target, so the runtime
    // lists that bus's modules (the Rust tests in `canvas::browse_tests`). Would catch the host
    // sending the pane's target, the bus's settings, which the runtime refuses (`unknown field
    // adapter`), dropping the instance that the server names, so that the runtime lists the
    // packing line's EL1008, or dropping the pane's connection, so that the server lists the
    // open project's bus for a bus of another runtime, which it refuses.
    const workspace = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    assert.ok(workspace, "the suite opens a workspace folder");
    const ioToml = path.join(workspace, "io.toml");
    assert.ok(!fs.existsSync(ioToml), "the suite's workspace holds no io.toml");
    // A loopback driver, then the packing line's bus on eth0 with an 8-channel EL1008 in slot 1,
    // then the palletizer's bus on eth1, the third driver, with a 4-channel EL2004 in slot 3.
    fs.writeFileSync(
      ioToml,
      [
        "[[io.drivers]]",
        'name = "loopback"',
        "",
        "[[io.drivers]]",
        'name = "ethercat"',
        'params = { adapter = "eth0", timeout_ms = 250, modules = [{ model = "EL1008", slot = 1, channels = 8 }] }',
        "",
        "[[io.drivers]]",
        'name = "ethercat"',
        'params = { adapter = "eth1", timeout_ms = 300, modules = [{ model = "EL2004", slot = 3, channels = 4 }] }',
        "",
      ].join("\n")
    );
    try {
      const { panel, posted } = recordingPanel();
      const actions = protocolActionsOf(panel);
      // The canvas's identity of the palletizer's bus of the runtime `line`: `trust-fleet-v1:` and
      // the unpadded base64url of its owner tuple (crates/trust-devices/src/topology/identity.rs).
      const owner = ["endpoint", "host:line-pc", null, "line", "endpoint:line:ethercat:2"];
      const palletizer = { adapter: "eth1", timeout_ms: 300 };
      await actions.browseSymbols({
        type: "browseSymbols",
        browseSessionId: "browse-g566",
        browseRequestId: 1,
        protocol: "ethercat",
        kind: "channels",
        target: palletizer,
        source: {
          connection: `trust-fleet-v1:${Buffer.from(JSON.stringify(owner)).toString("base64url")}`,
          project: true,
          expectedParams: palletizer,
          projectParams: palletizer,
        },
      });

      assert.strictEqual(posted.length, 1);
      const answer = posted[0] as {
        type: string;
        browseSessionId: string;
        browseRequestId: number;
        tree: Array<{ name: string; children?: unknown[] }>;
        errorView?: unknown;
      };
      assert.strictEqual(answer.type, "symbolTree");
      assert.strictEqual(answer.browseSessionId, "browse-g566");
      assert.strictEqual(answer.browseRequestId, 1);
      assert.deepStrictEqual(answer.errorView, undefined, JSON.stringify(answer.errorView));
      assert.deepStrictEqual(
        answer.tree.map((module) => [module.name, module.children?.length ?? 0]),
        [["EL2004 (slot 3)", 4]]
      );

      // The same bus of the runtime `press` of another computer, which runs the same files.
      const press = ["endpoint", "host:press-pc", null, "press", "endpoint:press:ethercat:2"];
      await actions.browseSymbols({
        type: "browseSymbols",
        browseSessionId: "browse-g566",
        browseRequestId: 2,
        protocol: "ethercat",
        kind: "channels",
        target: palletizer,
        source: {
          connection: `trust-fleet-v1:${Buffer.from(JSON.stringify(press)).toString("base64url")}`,
          project: false,
          expectedParams: palletizer,
        },
      });

      assert.strictEqual(posted.length, 2);
      const refused = posted[1] as {
        browseSessionId: string;
        browseRequestId: number;
        tree: unknown[];
        errorView?: { title?: string; detail?: string };
      };
      assert.strictEqual(refused.browseSessionId, "browse-g566");
      assert.strictEqual(refused.browseRequestId, 2);
      assert.deepStrictEqual(refused.tree, []);
      assert.deepStrictEqual(
        [refused.errorView?.title, refused.errorView?.detail],
        [
          "EtherCAT browse failed",
          "This connection belongs to another runtime, not to the open project. Open that runtime's project to change it.",
        ]
      );
    } finally {
      fs.rmSync(ioToml, { force: true });
    }
  });

  test("a browse reads the runtime project of the active file, in its bundle folder", async () => {
    // Specification 11 and 25 §5.15: the canvas browses in the runtime project of the active
    // file's workspace folder, as the language server finds it (`trust-lsp.projectRoot`): the
    // folder when it holds runtime.toml, else its `bundle` folder. The bus's io.toml lies there,
    // and the OPC UA client's certificate store that the runtime trusts. The project here keeps
    // its files in `bundle/`, with the palletizer's bus of the test above, and the first workspace
    // folder holds no io.toml. Would catch a browse that reads the first workspace folder, which
    // names no bus, so that its OPC UA browse trusts certificates in a store that the runtime
    // does not read (Codex on #1220).
    const root = vscode.Uri.file(fs.mkdtempSync(path.join(os.tmpdir(), "trust-canvas-bundle-")));
    const bundle = path.join(root.fsPath, "bundle");
    fs.mkdirSync(path.join(bundle, "src"), { recursive: true });
    fs.writeFileSync(
      path.join(bundle, "runtime.toml"),
      ["[bundle]", "version = 1", "", "[resource]", 'name = "main"', "cycle_interval_ms = 100", ""].join("\n")
    );
    fs.writeFileSync(path.join(bundle, "src", "Main.st"), "PROGRAM Main\nEND_PROGRAM\n");
    fs.writeFileSync(
      path.join(bundle, "io.toml"),
      [
        "[[io.drivers]]",
        'name = "loopback"',
        "",
        "[[io.drivers]]",
        'name = "ethercat"',
        'params = { adapter = "eth0", timeout_ms = 250, modules = [{ model = "EL1008", slot = 1, channels = 8 }] }',
        "",
        "[[io.drivers]]",
        'name = "ethercat"',
        'params = { adapter = "eth1", timeout_ms = 300, modules = [{ model = "EL2004", slot = 3, channels = 4 }] }',
        "",
      ].join("\n")
    );
    await workspaceFolder(root, true);
    try {
      await vscode.window.showTextDocument(vscode.Uri.file(path.join(bundle, "src", "Main.st")));
      const { panel, posted } = recordingPanel();
      const owner = ["endpoint", "host:line-pc", null, "line", "endpoint:line:ethercat:2"];
      const palletizer = { adapter: "eth1", timeout_ms: 300 };
      await protocolActionsOf(panel).browseSymbols({
        type: "browseSymbols",
        browseSessionId: "browse-bundle",
        browseRequestId: 1,
        protocol: "ethercat",
        kind: "channels",
        target: palletizer,
        source: {
          connection: `trust-fleet-v1:${Buffer.from(JSON.stringify(owner)).toString("base64url")}`,
          project: true,
          expectedParams: palletizer,
          projectParams: palletizer,
        },
      });

      assert.strictEqual(posted.length, 1);
      const answer = posted[0] as {
        tree: Array<{ name: string; children?: unknown[] }>;
        errorView?: unknown;
      };
      assert.deepStrictEqual(answer.errorView, undefined, JSON.stringify(answer.errorView));
      assert.deepStrictEqual(
        answer.tree.map((module) => [module.name, module.children?.length ?? 0]),
        [["EL2004 (slot 3)", 4]]
      );
    } finally {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await workspaceFolder(root, false);
      fs.rmSync(root.fsPath, { recursive: true, force: true });
    }
  });

  test("a client pane's browse runs with the target that the server names", async () => {
    // Specification 25 §5.15 (checklist G566): the host runs the browse that the server's
    // `browse_request` names; an OPC UA client pane's names the endpoint that the pane opened
    // with. Nothing listens on port 1 of this computer, so the runtime answers the transport
    // failure `endpoint_unreachable` (specification 11, client error classification). Would catch
    // the host dropping the target, for which the runtime answers `OPC UA client browse requires
    // target endpoint settings`, a failure that it does not classify.
    const { panel, posted } = recordingPanel();
    await protocolActionsOf(panel).browseSymbols({
      type: "browseSymbols",
      browseSessionId: "browse-g566-client",
      browseRequestId: 7,
      protocol: "opcua_client",
      kind: "nodes",
      target: { endpoint_url: "opc.tcp://127.0.0.1:1", name: "Filler" },
    });

    assert.strictEqual(posted.length, 1);
    const answer = posted[0] as {
      type: string;
      browseSessionId: string;
      browseRequestId: number;
      tree: unknown[];
      errorView?: { code?: string };
    };
    assert.deepStrictEqual(
      [answer.type, answer.browseSessionId, answer.browseRequestId, answer.tree],
      ["symbolTree", "browse-g566-client", 7, []]
    );
    assert.strictEqual(answer.errorView?.code, "endpoint_unreachable", JSON.stringify(answer.errorView));
  });

  test("a typed ADS port is checked by the server and its answer goes back to the pane", async () => {
    const { panel, posted } = recordingPanel();
    const actions = new NetworkCanvasProtocolActions({
      panel: () => panel,
      extensionContext: () => undefined,
      runtimeTarget: () => undefined,
      refresh: async () => undefined,
      startRuntime: async () => undefined,
    });
    await actions.checkAdsPort({ type: "checkAdsPort", requestId: 7, text: "65536" });
    await actions.checkAdsPort({ type: "checkAdsPort", requestId: 8, text: "" });
    assert.deepStrictEqual(posted, [
      {
        type: "adsPortChecked",
        requestId: 7,
        text: "65536",
        port: undefined,
        error: "ADS port must be between 1 and 65535.",
      },
      { type: "adsPortChecked", requestId: 8, text: "", port: 851, error: undefined },
    ]);
  });

  test("a tag removal's result goes back to the tag browser that asked for it", async () => {
    const { panel, posted } = recordingPanel();
    let refreshed = 0;
    const actions = new NetworkCanvasProtocolActions({
      panel: () => panel,
      extensionContext: () => undefined,
      runtimeTarget: () => undefined,
      refresh: async () => {
        refreshed += 1;
      },
      startRuntime: async () => undefined,
    });
    await actions.removeAdsTag({
      type: "removeAdsTag",
      browseSessionId: "browse-1",
      adsImportRequestId: 3,
      target: { host: "192.168.77.11", target_net_id: "100.67.6.217.1.1" },
      selection: { port: 301, path: "Task 4.Inputs.Var 1" },
    });
    assert.strictEqual(posted.length, 1);
    const message = posted[0] as { type: string; browseSessionId: string; adsImportRequestId: number; result: { operation: string; summary: string } };
    assert.strictEqual(message.type, "adsTagsResult");
    assert.strictEqual(message.browseSessionId, "browse-1");
    assert.strictEqual(message.adsImportRequestId, 3);
    assert.strictEqual(message.result.operation, "remove");
    assert.strictEqual(typeof message.result.summary, "string");
    assert.ok(refreshed <= 1);
  });
});
