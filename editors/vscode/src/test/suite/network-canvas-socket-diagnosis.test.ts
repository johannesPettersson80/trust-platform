import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import * as vscode from "vscode";

import { DEVICES_CANVAS_ACT_COMMAND } from "../../networkCanvas/canvasCommands";
import { diagnoseSocket } from "../../networkCanvas/socketDiagnosis";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: { url: string }) => any;
};
const { buildSync } = require("esbuild") as {
  buildSync(options: Record<string, unknown>): void;
};

// A socket block's `Diagnose` in Devices & Connections (specification 25 §5.13): its inspector's
// `Diagnose` opens a drawer that shows the steps and the cause that `trust-lsp.devicesCanvasAct`
// `diagnose` answers (§5.15). The steps, their words and the errors are the server's, proven by the
// Rust tests in crates/trust-devices/src/canvas/diagnose_tests.rs; these tests prove that the request
// reaches the server and that its answer is drawn. Expected texts are the specification's and the
// server's literals, never values read back from the components.

const NO_RUNTIME = "No runtime to diagnose tcp:Main.Scale: start or connect the block's runtime.";

/** A webview module, bundled the way the extension ships its webview. */
function loadWebview(file: string): Record<string, any> {
  const extensionRoot = path.resolve(__dirname, "..", "..", "..");
  const temp = fs.mkdtempSync(path.join(extensionRoot, "node_modules", ".trust-socket-diagnosis-test-"));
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
    url: "https://socket-diagnosis.test/",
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

/** The text of each step the drawer lists: its head line, then its result. */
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
    health: "error",
    traffic: { link: "tcp:Main.Scale", controlEndpoint: "tcp://10.0.0.9:5510" },
  },
};

/** The steps of specification 49 §8 item 4's example of `ctl diagnose`, as the server words them. */
const STEPS = [
  { step: "name", outcome: "ok", time: "3 ms", result: "scale.plant.local resolves to 10.0.1.7", ok: true },
  { step: "port", outcome: "failed", time: "1 ms", result: "connection refused by 10.0.1.7:4001 (os error 111)", ok: false },
];
const CAUSE = "Nothing listens on port 4001 of 10.0.1.7: the host refused the test connection in 1 ms.";

/** A drawer of `tcp:Main.Scale` with `view`'s facts. */
function drawer(view: Record<string, unknown>): Record<string, unknown> {
  return { nodeId: SCALE.id, name: "Main.Scale", target: SCALE.data.traffic, testing: false, ...view };
}

async function languageServerReady(): Promise<void> {
  const deadline = Date.now() + 30000;
  for (;;) {
    if ((await vscode.commands.getCommands(true)).includes(DEVICES_CANVAS_ACT_COMMAND)) return;
    if (Date.now() > deadline) assert.fail("the language server's canvas command is not available");
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

suite("Network Canvas — a socket block's diagnosis", function () {
  this.timeout(60000);

  test("a socket block's inspector offers Diagnose, and a connection that is no socket block does not", async () => {
    // Catches a Diagnose button on every connection, or one that diagnoses another node.
    const { NodeInspector } = loadWebview("NodeInspector.tsx");
    const diagnosed: unknown[] = [];
    const common = {
      reachable: false,
      onClose: () => undefined,
      onFocus: () => undefined,
      post: () => undefined,
      onTraffic: () => undefined,
      onDiagnose: (node: unknown) => diagnosed.push(node),
    };
    await withRendered(
      () => React.createElement(NodeInspector, { ...common, node: SCALE }),
      async (container) => {
        assert.ok(button(container, "Traffic"), "Traffic stays beside it");
        const diagnose = button(container, "Diagnose");
        assert.ok(diagnose, "a socket block's inspector offers Diagnose");
        await act(async () => diagnose.click());
        assert.deepStrictEqual(diagnosed, [SCALE]);
      },
    );
    const modbus = { ...SCALE, id: "endpoint:RESOURCE:modbus_tcp:0", data: { ...SCALE.data, protocol: "modbus_tcp", traffic: undefined } };
    await withRendered(
      () => React.createElement(NodeInspector, { ...common, node: modbus }),
      (container) =>
        assert.strictEqual(button(container, "Diagnose")?.textContent, undefined, "no Diagnose on another connection"),
    );
  });

  test("the drawer shows each step with its outcome, time and result, then the cause", async () => {
    // Specification 25 §5.13: a row for each step, its name, `ok` or `failed`, its time and its result,
    // then the cause. Catches steps drawn in another order, a lost outcome or time, or the cause
    // dropped.
    const { DiagnosisPanel } = loadWebview("DiagnosisPanel.tsx");
    await withRendered(
      () =>
        React.createElement(DiagnosisPanel, {
          view: drawer({ steps: STEPS, cause: CAUSE, ok: false }),
          onAgain: () => undefined,
          onClose: () => undefined,
        }),
      (container) => {
        assert.deepStrictEqual(listed(container), [
          "nameok3 ms / scale.plant.local resolves to 10.0.1.7",
          "portfailed1 ms / connection refused by 10.0.1.7:4001 (os error 111)",
        ]);
        assert.strictEqual(container.querySelector('[role="status"]')?.textContent, CAUSE);
        assert.match(container.textContent, /tcp:Main\.Scale/);
        assert.strictEqual(button(container, "Diagnose again")?.disabled, false);
      },
    );
  });

  test("the drawer says that it tests until the answer comes, and shows an error in place of the steps", async () => {
    // Catches a drawer that looks empty or finished while the test runs, and steps or a cause drawn
    // beside the runtime's refusal.
    const { DiagnosisPanel } = loadWebview("DiagnosisPanel.tsx");
    const props = { onAgain: () => undefined, onClose: () => undefined };
    await withRendered(
      () => React.createElement(DiagnosisPanel, { ...props, view: drawer({ testing: true }) }),
      (container) => {
        assert.match(container.textContent, /Testing the link…/);
        assert.strictEqual(button(container, "Diagnosing…")?.disabled, true);
      },
    );
    await withRendered(
      () => React.createElement(DiagnosisPanel, { ...props, view: drawer({ error: NO_RUNTIME }) }),
      (container) => {
        assert.strictEqual(container.querySelector('[role="alert"]')?.textContent, NO_RUNTIME);
        assert.deepStrictEqual(listed(container), []);
        assert.strictEqual(container.querySelector('[role="status"]')?.textContent, undefined, "no cause beside an error");
      },
    );
  });

  test("the drawer tests at once, asks again once a test answered, and drops a replaced answer", async () => {
    // Catches a second test started while one runs, an answer of an earlier test drawn over a later
    // one, and a test sent without the block's runtime.
    const { useSocketDiagnosis } = loadWebview("useSocketDiagnosis.ts");
    const posted: Array<Record<string, unknown>> = [];
    let diagnosis: any;
    function Harness() {
      diagnosis = useSocketDiagnosis((message: Record<string, unknown>) => posted.push(message));
      return null;
    }
    await withRendered(
      () => React.createElement(Harness),
      async () => {
        await act(async () => diagnosis.open(SCALE.id, "Main.Scale", SCALE.data.traffic));
        await act(async () => diagnosis.again());
        assert.deepStrictEqual(posted, [
          { type: "diagnoseSocket", request: 1, link: "tcp:Main.Scale", endpoint: "tcp://10.0.0.9:5510" },
        ]);
        await act(async () =>
          diagnosis.handleMessage({ type: "diagnosis", request: 1, result: { steps: STEPS, cause: CAUSE, ok: false } }),
        );
        assert.deepStrictEqual(diagnosis.view.steps, STEPS);
        assert.strictEqual(diagnosis.view.cause, CAUSE);
        assert.strictEqual(diagnosis.view.testing, false);
        await act(async () => diagnosis.again());
        assert.strictEqual(posted.length, 2);
        assert.strictEqual(posted[1].request, 2);
        await act(async () => diagnosis.handleMessage({ type: "diagnosis", request: 1, result: { error: "stale" } }));
        assert.strictEqual(diagnosis.view.error, undefined, "the replaced test's answer is dropped");
        assert.strictEqual(diagnosis.view.testing, true);
        await act(async () => diagnosis.handleMessage({ type: "diagnosis", request: 2, result: { error: NO_RUNTIME } }));
        assert.strictEqual(diagnosis.view.error, NO_RUNTIME);
        assert.strictEqual(diagnosis.view.steps, undefined);
        await act(async () => diagnosis.close());
        assert.strictEqual(diagnosis.view, undefined);
      },
    );
  });

  test("traffic or diagnosis, one drawer at a time, closed when another node is selected", async () => {
    // Specification 25 §5.13. Catches both drawers open at once, and a drawer left open when another node is
    // selected, which would come back when its node is selected again.
    const { useSocketDrawers, useSocketDrawerRoutes } = loadWebview("useSocketDrawers.ts");
    const posted: Array<Record<string, unknown>> = [];
    let drawers: any;
    let routes: any;
    let select: (nodeId: string | undefined) => void = () => undefined;
    function Harness() {
      const [selected, setSelected] = React.useState<string | undefined>(SCALE.id);
      select = setSelected;
      drawers = useSocketDrawers((message: Record<string, unknown>) => posted.push(message));
      routes = useSocketDrawerRoutes(drawers, selected);
      return null;
    }
    await withRendered(
      () => React.createElement(Harness),
      async () => {
        await act(async () => drawers.onTraffic(SCALE));
        assert.deepStrictEqual(Object.keys(routes), ["traffic"]);
        await act(async () => drawers.onDiagnose(SCALE));
        assert.deepStrictEqual(Object.keys(routes), ["diagnosis"]);
        await act(async () => drawers.onTraffic(SCALE));
        assert.deepStrictEqual(Object.keys(routes), ["traffic"]);
        assert.deepStrictEqual(
          posted.map((message) => message.type),
          ["trafficRead", "diagnoseSocket", "trafficRead"],
        );
        await act(async () => select("runtime:WeighingRes"));
        assert.deepStrictEqual(Object.keys(routes), []);
        await act(async () => select(SCALE.id));
        assert.deepStrictEqual(Object.keys(routes), [], "the drawer stays closed");
        await act(async () => drawers.onDiagnose(SCALE));
        assert.deepStrictEqual(Object.keys(routes), ["diagnosis"]);
        await act(async () => select(undefined));
        await act(async () => select(SCALE.id));
        assert.deepStrictEqual(Object.keys(routes), [], "the diagnosis closes as the traffic does");
      },
    );
  });

  suite("through the language server", function () {
    suiteSetup(languageServerReady);

    test("a diagnosis reaches the server, whose answer goes back to the drawer that asked", async () => {
      const posted: unknown[] = [];
      await diagnoseSocket({ link: "tcp:Main.Scale", request: 7 }, undefined, (message) => posted.push(message));
      assert.deepStrictEqual(posted, [{ type: "diagnosis", request: 7, result: { error: NO_RUNTIME } }]);
    });
  });
});
