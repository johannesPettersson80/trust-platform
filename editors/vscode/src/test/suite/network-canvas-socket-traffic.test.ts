import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import * as vscode from "vscode";

import { DEVICES_TRAFFIC_COMMAND } from "../../networkCanvas/canvasCommands";
import { readSocketTraffic, replyToAsker, saveSocketCapture, type ReplyPanel } from "../../networkCanvas/socketTraffic";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: { url: string }) => any;
};
const { buildSync } = require("esbuild") as {
  buildSync(options: Record<string, unknown>): void;
};

// A socket block's traffic in Devices & Connections (specification 25 §5.13): its inspector's
// `Traffic` opens a drawer that lists the rows `trust-lsp.devicesTraffic` reads, and `Save capture…`
// has the server write the capture where the user chose (§5.15). The rows, the errors and the file's
// name are the server's, proven by the Rust tests in crates/trust-devices/src/canvas/traffic_tests.rs
// and `a_socket_blocks_connection_opens_its_traffic_at_its_runtime`; these tests prove that the
// requests reach the server and that its answers are drawn. Expected texts are the specification's
// and the server's literals, never values read back from the components.

const NO_RUNTIME = "No runtime to read the traffic from: start or connect the block's runtime.";

/** A webview module, bundled the way the extension ships its webview. */
function loadWebview(file: string): Record<string, any> {
  const extensionRoot = path.resolve(__dirname, "..", "..", "..");
  const temp = fs.mkdtempSync(path.join(extensionRoot, "node_modules", ".trust-socket-traffic-test-"));
  const outfile = path.join(temp, "webview.cjs");
  try {
    buildSync({
      entryPoints: [path.join(extensionRoot, "src", "networkCanvas", "webview", file)],
      outfile,
      bundle: true,
      platform: "node",
      format: "cjs",
      external: ["react", "react-dom", "vscode"],
      logLevel: "silent",
    });
    return require(outfile);
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

/** Renders `element`, runs `check` on what it drew, and unmounts it. */
async function withRendered(
  element: () => React.ReactElement,
  check: (container: any) => void | Promise<void>,
): Promise<void> {
  const dom = new JSDOM('<!doctype html><body><div id="root"></div></body>', {
    url: "https://socket-traffic.test/",
  });
  const globals = globalThis as any;
  const previous = [globals.window, globals.document, globals.IS_REACT_ACT_ENVIRONMENT];
  globals.window = dom.window;
  globals.document = dom.window.document;
  globals.IS_REACT_ACT_ENVIRONMENT = true;
  const root: Root = createRoot(dom.window.document.getElementById("root"));
  try {
    await act(async () => {
      root.render(element());
    });
    await check(dom.window.document.getElementById("root"));
  } finally {
    await act(async () => {
      root.unmount();
    });
    [globals.window, globals.document, globals.IS_REACT_ACT_ENVIRONMENT] = previous;
    dom.window.close();
  }
}

/** The button whose text is `label`, or undefined. */
function button(container: any, label: string): any {
  return Array.from(container.querySelectorAll("button")).find(
    (candidate: any) => candidate.textContent.trim() === label,
  );
}

/** The text of each row the drawer lists. */
function listed(container: any): string[] {
  return Array.from(container.querySelectorAll('[role="listitem"]')).map((row: any) =>
    Array.from(row.children as ArrayLike<any>)
      .map((line: any) => line.textContent)
      .join(" / "),
  );
}

/** A socket block's connection, as the canvas draws it from the server's fleet view. */
const SCALE = {
  id: "endpoint:RESOURCE:tcp:Main.Scale",
  type: "endpoint",
  data: {
    name: "Main.Scale",
    protocol: "tcp",
    kind: "field",
    roleCaption: "Client",
    health: "connected",
    traffic: { link: "tcp:Main.Scale", controlEndpoint: "tcp://10.0.0.9:5510" },
  },
};

/** A drawer of `tcp:Main.Scale` with `view`'s facts. */
function drawer(view: Record<string, unknown>): Record<string, unknown> {
  return {
    nodeId: SCALE.id,
    name: "Main.Scale",
    target: SCALE.data.traffic,
    lost: false,
    reading: false,
    saving: false,
    ...view,
  };
}

/** Replaces `vscode.window[name]` while `body` runs, recording each call's arguments. */
async function withWindow<T>(
  name: "showSaveDialog" | "showWarningMessage" | "showInformationMessage",
  answer: unknown,
  body: (calls: unknown[][]) => Promise<T>,
): Promise<T> {
  const windowLike = vscode.window as unknown as Record<string, unknown>;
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

async function languageServerReady(): Promise<void> {
  const deadline = Date.now() + 30000;
  for (;;) {
    if ((await vscode.commands.getCommands(true)).includes(DEVICES_TRAFFIC_COMMAND)) return;
    if (Date.now() > deadline) assert.fail("the language server's traffic command is not available");
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

suite("Network Canvas — a socket block's traffic", function () {
  this.timeout(60000);

  test("a socket block's inspector offers Traffic, and a connection without traffic offers none", async () => {
    // Catches a Traffic button on every connection, or one that opens another node's traffic.
    const { NodeInspector } = loadWebview("NodeInspector.tsx");
    const opened: unknown[] = [];
    const common = {
      reachable: false,
      onClose: () => undefined,
      onFocus: () => undefined,
      post: () => undefined,
      onTraffic: (node: unknown) => opened.push(node),
    };
    await withRendered(
      () => React.createElement(NodeInspector, { ...common, node: SCALE }),
      async (container) => {
        const traffic = button(container, "Traffic");
        assert.ok(traffic, "a socket block's inspector offers Traffic");
        await act(async () => traffic.click());
        assert.deepStrictEqual(opened, [SCALE]);
      },
    );
    const modbus = { ...SCALE, id: "endpoint:RESOURCE:modbus_tcp:0", data: { ...SCALE.data, protocol: "modbus_tcp", traffic: undefined } };
    await withRendered(
      () => React.createElement(NodeInspector, { ...common, node: modbus }),
      (container) =>
        assert.strictEqual(button(container, "Traffic")?.textContent, undefined, "no Traffic on another connection"),
    );
  });

  test("the drawer lists each piece and event the server answers, oldest first", async () => {
    // Specification 25 §5.13: time in UTC, `in` or `out`, length, the bytes in hexadecimal and as
    // text; an event shows its time and its members. Catches rows drawn in another order, a lost
    // direction or length, or an event drawn as bytes.
    const { TrafficPanel } = loadWebview("TrafficPanel.tsx");
    const rows = [
      { seq: 4, time: "2026-12-13T10:15:42.123456Z", cycle: 7, direction: "out", length: 3, hex: "01 02 03", text: "..." },
      { seq: 5, time: "2026-12-13T10:15:42.223456Z", cycle: 8, direction: "in", length: 2, hex: "4f 4b", text: "OK" },
      { seq: 9, time: "2026-12-13T10:15:43.000000Z", event: '{"event":"closed","error":"PeerSilent"}' },
    ];
    await withRendered(
      () => React.createElement(TrafficPanel, { view: drawer({ rows }), onRefresh: () => undefined, onSave: () => undefined, onClose: () => undefined }),
      (container) => {
        assert.deepStrictEqual(listed(container), [
          "2026-12-13T10:15:42.123456Zout3 B / 01 02 03 / |...|",
          "2026-12-13T10:15:42.223456Zin2 B / 4f 4b / |OK|",
          '2026-12-13T10:15:43.000000Zevent / {"event":"closed","error":"PeerSilent"}',
        ]);
        assert.match(container.textContent, /tcp:Main\.Scale/);
        assert.doesNotMatch(container.textContent, /displaced/);
      },
    );
  });

  test("the drawer says when pieces were displaced, and shows an error in place of the list", async () => {
    // Catches a gap in the list that nothing reports, or an error shown beside stale rows.
    const { TrafficPanel } = loadWebview("TrafficPanel.tsx");
    const handlers = { onRefresh: () => undefined, onSave: () => undefined, onClose: () => undefined };
    const row = { seq: 4, time: "2026-12-13T10:15:42.123456Z", cycle: 7, direction: "out", length: 1, hex: "41", text: "A" };
    await withRendered(
      () => React.createElement(TrafficPanel, { view: drawer({ rows: [row], lost: true }), ...handlers }),
      (container) => {
        assert.match(container.textContent, /Pieces were displaced before they were read: the list has a gap\./);
        assert.strictEqual(listed(container).length, 1);
      },
    );
    await withRendered(
      () => React.createElement(TrafficPanel, { view: drawer({ rows: [row], error: NO_RUNTIME }), ...handlers }),
      (container) => {
        assert.strictEqual(container.querySelector('[role="alert"]')?.textContent, NO_RUNTIME);
        assert.deepStrictEqual(listed(container), []);
      },
    );
    await withRendered(
      () => React.createElement(TrafficPanel, { view: drawer({ rows: [] }), ...handlers }),
      (container) => assert.match(container.textContent, /The block has no traffic yet\./),
    );
  });

  test("Refresh and Save capture ask once, and wait while a request runs", async () => {
    // Catches a second request sent while the first runs, or buttons that do nothing.
    const { TrafficPanel } = loadWebview("TrafficPanel.tsx");
    const asked: string[] = [];
    const handlers = {
      onRefresh: () => asked.push("refresh"),
      onSave: () => asked.push("save"),
      onClose: () => asked.push("close"),
    };
    await withRendered(
      () => React.createElement(TrafficPanel, { view: drawer({ rows: [] }), ...handlers }),
      async (container) => {
        await act(async () => button(container, "Refresh").click());
        await act(async () => button(container, "Save capture…").click());
        await act(async () => container.querySelector('button[aria-label="Close"]').click());
        assert.deepStrictEqual(asked, ["refresh", "save", "close"]);
      },
    );
    await withRendered(
      () => React.createElement(TrafficPanel, { view: drawer({ rows: [], saving: true }), ...handlers }),
      (container) => {
        assert.strictEqual(button(container, "Refresh").disabled, true);
        assert.strictEqual(button(container, "Saving capture…").disabled, true);
      },
    );
  });

  test("the drawer reads at once, and drops an answer that a later request replaced", async () => {
    // Catches rows of an earlier read drawn over a later one, or a read without the block's runtime.
    const { useSocketTraffic } = loadWebview("useSocketTraffic.ts");
    const posted: Array<Record<string, unknown>> = [];
    let traffic: any;
    function Harness() {
      traffic = useSocketTraffic((message: Record<string, unknown>) => posted.push(message));
      return null;
    }
    await withRendered(
      () => React.createElement(Harness),
      async () => {
        await act(async () => traffic.open(SCALE.id, "Main.Scale", SCALE.data.traffic));
        assert.deepStrictEqual(posted, [
          { type: "trafficRead", request: 1, link: "tcp:Main.Scale", endpoint: "tcp://10.0.0.9:5510" },
        ]);
        await act(async () => traffic.handleMessage({ type: "trafficRows", request: 1, part: { rows: [], next: 0, lost: false } }));
        await act(async () => traffic.refresh());
        const stale = { seq: 4, time: "2026-12-13T10:15:42.123456Z", direction: "in", length: 1, hex: "41", text: "A" };
        await act(async () => traffic.handleMessage({ type: "trafficRows", request: 1, part: { rows: [stale], next: 4, lost: false } }));
        assert.deepStrictEqual(traffic.view.rows, [], "the replaced read's rows are dropped");
        assert.strictEqual(traffic.view.reading, true);
        await act(async () => traffic.handleMessage({ type: "trafficRows", request: 2, error: NO_RUNTIME }));
        assert.strictEqual(traffic.view.error, NO_RUNTIME);
        assert.strictEqual(traffic.view.reading, false);
        await act(async () => traffic.close());
        assert.strictEqual(traffic.view, undefined);
      },
    );
  });

  test("an answer goes to the panel that asked, and not after it closed", () => {
    // Catches the answer of a read that a closed panel asked posted to the panel opened after it,
    // whose drawer counts its requests from 1 again and would draw that answer as its own block's.
    const posted: Array<[string, unknown]> = [];
    const panelNamed = (name: string): ReplyPanel => ({
      webview: {
        postMessage: (message: unknown) => {
          posted.push([name, message]);
          return Promise.resolve(true);
        },
      },
    });
    const asker = panelNamed("asker");
    let open: ReplyPanel | undefined = asker;
    const post = replyToAsker(asker, () => open);
    const answer = { type: "trafficRows", request: 1, error: NO_RUNTIME };
    post(answer);
    assert.deepStrictEqual(posted, [["asker", answer]]);
    open = undefined;
    post(answer);
    open = panelNamed("reopened");
    post(answer);
    assert.deepStrictEqual(posted, [["asker", answer]], "a closed panel's answer is dropped");
  });

  suite("through the language server", function () {
    suiteSetup(languageServerReady);

    test("a read reaches the server, whose answer goes back to the drawer that asked", async () => {
      const posted: unknown[] = [];
      await readSocketTraffic({ link: "tcp:Main.Scale", request: 7 }, undefined, (message) => posted.push(message));
      assert.deepStrictEqual(posted, [{ type: "trafficRows", request: 7, error: NO_RUNTIME }]);
    });

    test("Save capture offers the server's name in the project's folder, and a cancel saves nothing", async () => {
      const folder = vscode.Uri.file(fs.mkdtempSync(path.join(os.tmpdir(), "trust-traffic-")));
      const posted: unknown[] = [];
      try {
        await withWindow("showSaveDialog", undefined, async (dialogs) => {
          await withWindow("showWarningMessage", undefined, async (warnings) => {
            await saveSocketCapture({ link: "tcp:Main.Scale", request: 3 }, undefined, folder, (m) => posted.push(m));
            const options = dialogs[0]?.[0] as vscode.SaveDialogOptions;
            assert.strictEqual(path.dirname(options.defaultUri?.fsPath ?? ""), folder.fsPath);
            assert.match(path.basename(options.defaultUri?.fsPath ?? ""), /^traffic-\d{8}T\d{6}Z\.pcapng$/);
            assert.deepStrictEqual(warnings, []);
          });
        });
        assert.deepStrictEqual(posted, [{ type: "trafficSaved", request: 3 }]);
        assert.deepStrictEqual(fs.readdirSync(folder.fsPath), []);
      } finally {
        fs.rmSync(folder.fsPath, { recursive: true, force: true });
      }
    });

    test("a capture the server cannot take warns with its reason, and the drawer hears it is done", async () => {
      const folder = fs.mkdtempSync(path.join(os.tmpdir(), "trust-traffic-"));
      const file = vscode.Uri.file(path.join(folder, "scale.pcapng"));
      const posted: unknown[] = [];
      try {
        await withWindow("showSaveDialog", file, async () => {
          await withWindow("showWarningMessage", undefined, async (warnings) => {
            await saveSocketCapture({ link: "tcp:Main.Scale", request: 4 }, undefined, undefined, (m) => posted.push(m));
            assert.deepStrictEqual(warnings.map((call) => call[0]), [NO_RUNTIME]);
          });
        });
        assert.deepStrictEqual(posted, [{ type: "trafficSaved", request: 4 }]);
        assert.strictEqual(fs.existsSync(file.fsPath), false);
      } finally {
        fs.rmSync(folder, { recursive: true, force: true });
      }
    });
  });
});
