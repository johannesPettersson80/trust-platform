import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import {
  runtimeNodeControlLayout,
  type RuntimeNodeControl,
} from "../../networkCanvas/webview/runtimeNodeControls";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: { url: string }) => any;
};
const { buildSync } = require("esbuild") as {
  buildSync(options: Record<string, unknown>): void;
};

// The canvas's node inspector draws a connection's settings summary as the server answers it
// (`summary` of `trust-lsp.devicesTopology`, crates/trust-devices/src/canvas; specification 25
// §5.15). The expected values are the literals of that contract, never values read back from the
// component; the rows' words are proven by the Rust tests
// `a_server_connection_carries_the_panels_settings_summary` and `server_summaries_say_where_and_what`.

/** The node inspector, bundled the way the extension ships its webview. */
function loadInspector(): React.ComponentType<Record<string, unknown>> {
  const extensionRoot = path.resolve(__dirname, "..", "..", "..");
  const temp = fs.mkdtempSync(path.join(extensionRoot, "node_modules", ".trust-node-inspector-test-"));
  const outfile = path.join(temp, "node-inspector.cjs");
  try {
    buildSync({
      entryPoints: [path.join(extensionRoot, "src", "networkCanvas", "webview", "NodeInspector.tsx")],
      outfile,
      bundle: true,
      platform: "node",
      format: "cjs",
      external: ["react", "react-dom", "vscode"],
      logLevel: "silent",
    });
    return require(outfile).NodeInspector as React.ComponentType<Record<string, unknown>>;
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

/** Renders the inspector with `props`, runs `check` on what it drew, and unmounts it. */
async function withInspector(
  props: Record<string, unknown>,
  check: (container: any) => void | Promise<void>,
): Promise<void> {
  const dom = new JSDOM('<!doctype html><body><div id="root"></div></body>', {
    url: "https://node-inspector.test/",
  });
  const globals = globalThis as any;
  const previous = [globals.window, globals.document, globals.IS_REACT_ACT_ENVIRONMENT];
  globals.window = dom.window;
  globals.document = dom.window.document;
  globals.IS_REACT_ACT_ENVIRONMENT = true;
  const NodeInspector = loadInspector();
  const root: Root = createRoot(dom.window.document.getElementById("root"));
  try {
    await act(async () => {
      root.render(
        React.createElement(NodeInspector, {
          reachable: false,
          onClose: () => undefined,
          onFocus: () => undefined,
          post: () => undefined,
          ...props,
        }),
      );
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

/** Each row the summary shows: its label and value. */
function shownRows(container: any): string[][] {
  const body = container.querySelector(".trust-section--grow");
  return Array.from(body.children).map((row: any) =>
    Array.from(row.children).map((cell: any) => cell.textContent),
  );
}

/** The catalog entry the inspector needs to treat `protocol` as a known protocol. */
function catalogOf(protocol: string, title: string): Record<string, unknown> {
  return {
    schema_version: 4,
    protocols: [
      {
        id: protocol,
        driver: protocol,
        title,
        purpose: "",
        lifecycle_effect: "restart_required",
        supports_test: false,
        supports_multi_instance: false,
        actions: [],
        fields: [],
      },
    ],
  };
}

suite("Network canvas — the inspector's settings summary", () => {
  // Would catch the inspector wording its own summary again, dropping or reordering a row the
  // server sent, squeezing a value that the server marks wide into one line, or widening a row that
  // it does not mark (a state whose detail holds a line break).
  test("draws the server's summary rows in their order and words", async () => {
    await withInspector(
      {
        node: {
          id: "endpoint:RESOURCE:opcua_client",
          type: "endpoint",
          data: {
            protocol: "opcua_client",
            name: "Line A",
            kind: "peer",
            role: "client",
            health: "connected",
            detail: "Polling",
            summary: [
              { label: "Name", value: "Line A", wide: false },
              {
                label: "Connections",
                value: "line-a · opc.tcp://10.0.0.5:4840\n- Level ← ns=2;s=Level",
                wide: true,
              },
              { label: "State", value: "Connected · Polling\nevery 100 ms", tone: "ok", wide: false },
            ],
          },
        },
        schema: catalogOf("opcua_client", "OPC UA client"),
      },
      (container) => {
        assert.deepStrictEqual(shownRows(container), [
          ["Name", "Line A"],
          ["Connections", "line-a · opc.tcp://10.0.0.5:4840\n- Level ← ns=2;s=Level"],
          ["State", "Connected · Polling\nevery 100 ms"],
        ]);
        const [, connections, state] = Array.from(
          container.querySelector(".trust-section--grow").children,
        ) as any[];
        assert.strictEqual(
          connections.children[1].style.whiteSpace,
          "pre-line",
          "a value that the server marks wide keeps its lines",
        );
        assert.strictEqual(state.children[1].style.whiteSpace, "", "a row the server does not mark stays narrow");
      },
    );
  });

  // Would catch the inspector wording its own rows for a connection whose protocol the catalog
  // lacks, as it did in TypeScript: its own words would read `Connected · Driver is healthy.` from
  // the node's health and detail, where the server's rows say `Connected` (the expected values are
  // the server's, from the Rust test
  // `a_connection_the_catalog_does_not_describe_carries_its_protocol_role_and_state`).
  test("draws the server's rows for a connection that the catalog does not describe", async () => {
    await withInspector(
      {
        node: {
          id: "endpoint:RESOURCE:mystery_link",
          type: "endpoint",
          data: {
            protocol: "mystery_link",
            name: "Mystery link",
            role: "client",
            health: "connected",
            detail: "Driver is healthy.",
            summary: [
              { label: "Protocol", value: "mystery link", wide: false },
              { label: "Role", value: "CLIENT", wide: false },
              { label: "State", value: "Connected", tone: "ok", wide: false },
            ],
          },
        },
        schema: catalogOf("opcua", "OPC UA server"),
      },
      (container) => {
        assert.deepStrictEqual(shownRows(container), [
          ["Protocol", "mystery link"],
          ["Role", "CLIENT"],
          ["State", "Connected"],
        ]);
      },
    );
  });

  // Would catch rows made up from the configuration when the server sent none.
  test("shows no further details while the server sends no summary", async () => {
    await withInspector(
      {
        node: {
          id: "endpoint:RESOURCE:opcua",
          type: "endpoint",
          data: { protocol: "opcua", name: "OPC UA server", kind: "service", health: "connected", detail: "" },
        },
        schema: catalogOf("opcua", "OPC UA server"),
        params: { listen: "127.0.0.1:4840", expose: ["global.TankLevel"] },
      },
      (container) => {
        assert.strictEqual(
          container.querySelector(".trust-section--grow").textContent,
          "No further details.",
        );
      },
    );
  });
});

/** The button that shows `label`. */
function button(container: any, label: string): any {
  const found = Array.from(container.querySelectorAll("button")).find(
    (candidate: any) => candidate.textContent === label,
  );
  assert.ok(found, `a ${label} button`);
  return found;
}

/** Clicks `element` as the user does. */
async function click(element: any): Promise<void> {
  await act(async () => {
    element.click();
  });
}

/** What the inspector's form of the Modbus TCP connection `node` posts when the user clicks Save,
 * Disable, Apply to running runtime and Remove; `project` is the server's word on whether it is the
 * open project's. */
async function formPosts(node: string, project: boolean): Promise<Array<Record<string, unknown>>> {
  const posted: Array<Record<string, unknown>> = [];
  await withInspector(
    {
      node: {
        id: node,
        type: "endpoint",
        data: { protocol: "modbus_tcp", name: "Modbus TCP", kind: "device", health: "connected", detail: "", project },
      },
      schema: {
        schema_version: 4,
        protocols: [
          {
            id: "modbus_tcp",
            driver: "modbus-tcp",
            title: "Modbus TCP",
            purpose: "",
            lifecycle_effect: "restart_required",
            supports_test: false,
            supports_multi_instance: true,
            actions: ["add", "edit", "upsert", "remove", "disable"],
            fields: [],
          },
        ],
      },
      reachable: true,
      post: (message: Record<string, unknown>) => posted.push(message),
    },
    async (container) => {
      await click(button(container, "Edit settings"));
      await click(button(container, "Save"));
      await click(button(container, "Disable"));
      await click(button(container, "Apply to running runtime"));
      await click(button(container, "Remove"));
      await click(button(container, "Confirm remove"));
    },
  );
  return posted
    .filter((message) => String(message.type).startsWith("comm"))
    .map(({ type, action, connection, project: own }) => ({ type, action, connection, project: own }));
}

suite("Network canvas — the runtime inspector's shared controller controls", () => {
  const ENDPOINT = "tcp://10.0.0.9:5510";
  const CONTROLLER_REASONS = {
    start: "Connect first.",
    resume: "The program is not paused.",
    stop: "Not connected.",
    debug: "Debugging is disabled on this runtime.",
    endDebug: "No debug session is attached.",
    liveValues: "Connect first.",
  } as const;
  const CONTROLLER_LABELS = {
    start: "Start",
    resume: "Resume",
    stop: "Stop",
    debug: "Debug",
    endDebug: "End Debug",
    liveValues: "Live Values",
  } as const;
  const CONTROLLER_ACTIONS = Object.keys(CONTROLLER_LABELS) as Array<keyof typeof CONTROLLER_LABELS>;

  function runtimeNode(controls: RuntimeNodeControl[]): Record<string, unknown> {
    return {
      id: "runtime:remote",
      type: "runtime",
      data: {
        label: "Line runtime",
        health: "stopped",
        controlEndpoint: ENDPOINT,
        controls,
      },
    };
  }

  const disabledControllerControls: RuntimeNodeControl[] = [
    { action: "runtimeConnect", label: "Connect", kind: "primary", enabled: true },
    ...CONTROLLER_ACTIONS.map((action) => ({
      action,
      label: CONTROLLER_LABELS[action],
      kind: "controller" as const,
      enabled: false,
      reason: CONTROLLER_REASONS[action],
    })),
    { action: "setAsRunTarget", label: "Set as run target", kind: "secondary", enabled: true },
    { action: "openRuntimeLogs", label: "Logs", kind: "secondary", enabled: true },
    { action: "openRuntimeSettings", label: "Settings", kind: "secondary", enabled: true },
  ];

  // Specification 25 §6.1. Would catch a layout that drops a shared controller action, hides one
  // behind More actions, or loses the reason a disabled control cannot run.
  test("every shared controller action and its disabled reason stays visible with More actions collapsed", async () => {
    const layout = runtimeNodeControlLayout(
      disabledControllerControls,
      () => undefined,
      [{ key: "focus", label: "Focus", enabled: true, onClick: () => undefined }],
      false,
    );
    assert.strictEqual(layout.primary?.action, "runtimeConnect");
    assert.strictEqual(layout.hasOverflow, true, "the secondary actions overflow behind More actions");
    assert.strictEqual(layout.visibleSecondary.length, 2, "More actions starts collapsed");
    assert.deepStrictEqual(
      layout.controller.map((item) => [item.action, item.label, item.enabled, item.reason]),
      CONTROLLER_ACTIONS.map((action) => [
        action,
        CONTROLLER_LABELS[action],
        false,
        CONTROLLER_REASONS[action],
      ]),
    );
    const expanded = runtimeNodeControlLayout(disabledControllerControls, () => undefined, [], true);
    assert.deepStrictEqual(
      expanded.controller.map((item) => item.key),
      layout.controller.map((item) => item.key),
      "expanding More actions leaves the shared controller controls unchanged",
    );

    await withInspector({ node: runtimeNode(disabledControllerControls) }, async (container) => {
      const footer = container.querySelector("footer");
      const group = footer.querySelector('[role="group"][aria-label="Controller"]');
      assert.ok(group, "the active runtime inspector has a controller control group below its primary action");
      const buttons = Array.from(group.querySelectorAll("button")) as any[];
      assert.deepStrictEqual(
        buttons.map((candidate) => candidate.textContent),
        CONTROLLER_ACTIONS.map((action) => CONTROLLER_LABELS[action]),
      );
      for (const [index, action] of CONTROLLER_ACTIONS.entries()) {
        const button = buttons[index];
        assert.strictEqual(button.tagName, "BUTTON", `${action} is a real button`);
        assert.ok(button.classList.contains("trust-button"), `${action} uses the shared theme button`);
        assert.strictEqual(button.disabled, true, `${action} keeps its disabled state`);
        assert.strictEqual(
          button.title,
          `${CONTROLLER_LABELS[action]} — ${CONTROLLER_REASONS[action]}`,
          `${action} shows a readable disabled title with its reason`,
        );
        assert.strictEqual(
          button.getAttribute("aria-description"),
          CONTROLLER_REASONS[action],
          `${action} exposes its disabled reason as aria-description`,
        );
      }
      const footerButtons = Array.from(footer.querySelectorAll("button")) as any[];
      const primaryIndex = footerButtons.findIndex((candidate) => candidate.textContent === "Connect");
      const controllerIndex = footerButtons.indexOf(buttons[0]);
      const secondaryIndex = footerButtons.findIndex((candidate) => candidate.textContent === "Set as run target");
      assert.ok(primaryIndex >= 0 && primaryIndex < controllerIndex, "controller controls sit below the primary action");
      assert.ok(controllerIndex < secondaryIndex, "controller controls sit above the existing secondary actions");
      const more = footerButtons.find((candidate) => candidate.getAttribute("aria-label") === "More actions");
      assert.ok(more, "More actions starts collapsed");
      await click(more);
      const afterExpanding = Array.from(footer.querySelectorAll('[role="group"][aria-label="Controller"] button')) as any[];
      assert.deepStrictEqual(
        afterExpanding.map((candidate) => candidate.textContent),
        CONTROLLER_ACTIONS.map((action) => CONTROLLER_LABELS[action]),
        "every shared controller action stays visible after expanding More actions",
      );
      const expandedFooterButtons = Array.from(footer.querySelectorAll("button")) as any[];
      assert.ok(
        expandedFooterButtons.indexOf(afterExpanding[0]) <
          expandedFooterButtons.findIndex((candidate) => candidate.textContent === "Set as run target"),
        "controller controls stay above the secondary actions after expanding More actions",
      );
    });
  });

  // Specification 25 §5.1 and §6.1. Would catch a controller control posting the local canvas
  // action, dropping the endpoint, or sending the wrong control id.
  test("clicking each shared controller control posts runtimeController with its action and endpoint", async () => {
    const controls: RuntimeNodeControl[] = [
      { action: "runtimeConnect", label: "Connect", kind: "primary", enabled: true },
      ...CONTROLLER_ACTIONS.map((action) => ({
        action,
        label: CONTROLLER_LABELS[action],
        kind: "controller" as const,
        enabled: true,
      })),
    ];
    const posted: Array<Record<string, unknown>> = [];
    await withInspector(
      { node: runtimeNode(controls), post: (message: Record<string, unknown>) => posted.push(message) },
      async (container) => {
        for (const action of CONTROLLER_ACTIONS) {
          await click(button(container, CONTROLLER_LABELS[action]));
        }
      },
    );
    assert.deepStrictEqual(
      posted,
      CONTROLLER_ACTIONS.map((action) => ({
        type: "runtimeController",
        control: action,
        endpoint: ENDPOINT,
      })),
    );
  });
});

suite("Network canvas — the inspector's form names its connection", () => {
  // Specification 25 §5.9. Would catch the form posting no connection, which made the server write
  // the protocol's first connection in place of the one that the inspector shows (checklist G536), a
  // post that names another node, or one that drops the server's word on whether the connection is
  // the open project's, which the server needs to refuse a form on another runtime's connection. The
  // server's resolution of the node is proven by the Rust tests in `canvas::save_tests`.
  test("Save, Disable, Apply and Remove each post the node they edit and whether it is the project's", async () => {
    const node = "trust-fleet-v1:the-second-modbus-connection";
    assert.deepStrictEqual(await formPosts(node, true), [
      { type: "commSave", action: "upsert", connection: node, project: true },
      { type: "commDisable", action: "disable", connection: node, project: true },
      { type: "commApplyLive", action: "upsert", connection: node, project: true },
      { type: "commRemove", action: undefined, connection: node, project: true },
    ]);
    const peers = "trust-fleet-v1:a-connection-of-another-runtime";
    assert.deepStrictEqual(
      (await formPosts(peers, false)).map(({ connection, project }) => [connection, project]),
      [
        [peers, false],
        [peers, false],
        [peers, false],
        [peers, false],
      ],
    );
  });
});
