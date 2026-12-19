import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";

import * as pickerPresentation from "../../networkCanvas/webview/grouping";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: { url: string }) => any;
};
const { buildSync } = require("esbuild") as {
  buildSync(options: Record<string, unknown>): void;
};

/** The add pane, bundled the way the extension ships its webview. */
function loadAddPane(): React.ComponentType<Record<string, unknown>> {
  const extensionRoot = path.resolve(__dirname, "..", "..", "..");
  const temp = fs.mkdtempSync(path.join(extensionRoot, "node_modules", ".trust-add-pane-test-"));
  const outfile = path.join(temp, "add-pane.cjs");
  try {
    buildSync({
      entryPoints: [path.join(extensionRoot, "src", "networkCanvas", "webview", "AddPane.tsx")],
      outfile,
      bundle: true,
      platform: "node",
      format: "cjs",
      external: ["react", "react-dom", "vscode"],
      logLevel: "silent",
    });
    return require(outfile).AddPane as React.ComponentType<Record<string, unknown>>;
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

/** Renders the add pane with `props`, runs `check` on what it drew, and unmounts it. */
async function withAddPane(
  props: Record<string, unknown>,
  check: (container: any) => Promise<void> | void,
): Promise<void> {
  const AddPane = loadAddPane();
  const dom = new JSDOM('<!doctype html><body><div id="root"></div></body>', {
    url: "https://add-pane.test/",
  });
  const globals = globalThis as any;
  const previous = [globals.window, globals.document, globals.IS_REACT_ACT_ENVIRONMENT];
  globals.window = dom.window;
  globals.document = dom.window.document;
  globals.IS_REACT_ACT_ENVIRONMENT = true;
  const root: Root = createRoot(dom.window.document.getElementById("root"));
  try {
    await act(async () => {
      root.render(
        React.createElement(AddPane, {
          target: { id: "sim", name: "This computer › Simulator" },
          onChoose: () => undefined,
          onClose: () => undefined,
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

/** Each group the pane shows: its label and each entry's badge, title and purpose. */
function shownGroups(container: any): Array<{ label: string; entries: string[][] }> {
  return Array.from(container.querySelectorAll('section[role="group"]')).map((section: any) => ({
    label: section.getAttribute("aria-label"),
    entries: Array.from(section.querySelectorAll("button")).map((button: any) =>
      Array.from(button.querySelectorAll("span"))
        .filter((span: any) => span.children.length === 0)
        .map((span: any) => span.textContent),
    ),
  }));
}

// The groups as the server answers them (`add_groups`, crates/trust-devices/src/canvas/add.rs), in
// the words of specification 11's picker table.
const SERVER_GROUPS = [
  {
    label: "Devices and I/O",
    advanced: false,
    entries: [
      {
        protocol: "modbus_tcp",
        title: "Modbus",
        badge: "MB",
        purpose: "Connect PLCs, drives, meters, and remote I/O.",
      },
    ],
  },
  {
    label: "Advanced integrations",
    advanced: true,
    entries: [
      {
        protocol: "mesh",
        title: "Mesh / Zenoh",
        badge: "MESH",
        purpose: "Configure a peer network; no live link is active until a runtime reports one.",
      },
    ],
  },
];

suite("Plant add picker", () => {
  // Would catch the pane regrouping or rewording what the server answered, dropping the plant's
  // own group, or hiding advanced protocols behind another step (§5.14).
  test("draws the plant's Simulation group, then the server's groups in the server's words", async () => {
    const chosen: string[] = [];
    await withAddPane(
      {
        groups: SERVER_GROUPS,
        plantOption: { eligible: true },
        onChoosePlant: () => chosen.push("plant"),
        onChoose: (protocol: string) => chosen.push(protocol),
      },
      async (container) => {
        assert.deepStrictEqual(shownGroups(container), [
          {
            label: "Simulation",
            entries: [["PLANT", "Simulated plant", "Models a process behind normal PLC I/O."]],
          },
          {
            label: "Devices and I/O",
            entries: [["MB", "Modbus", "Connect PLCs, drives, meters, and remote I/O."]],
          },
          {
            label: "Advanced integrations",
            entries: [
              [
                "MESH",
                "Mesh / Zenoh",
                "Configure a peer network; no live link is active until a runtime reports one.",
              ],
            ],
          },
        ]);
        assert.strictEqual(container.querySelector('[data-testid="add-picker-advanced-toggle"]'), null);
        assert.match(container.textContent, /This computer › Simulator/);
        const modbus = Array.from(container.querySelectorAll("button")).find(
          (button: any) => button.getAttribute("title") === "Connect PLCs, drives, meters, and remote I/O.",
        ) as any;
        await act(async () => {
          modbus.click();
          container.querySelector('[data-protocol="mesh"]').click();
          container.querySelector('[data-protocol="simulated_plant"]').click();
        });
        assert.deepStrictEqual(chosen, ["modbus_tcp", "mesh", "plant"], "each choice opens its own form");
      },
    );
  });

  test("connection_destinations shows only usable entries for the named controller", async () => {
    await withAddPane({
      target: { id: "runtime:b", name: "Builder › Conveyor B" },
      plantOption: { eligible: false, disabledReason: "Read-only" },
      groups: [SERVER_GROUPS[1], { label: "Unused", advanced: false, entries: [] }],
    }, (container) => {
      const pane = container.querySelector('aside[data-target-runtime-id="runtime:b"]');
      assert.strictEqual(pane.querySelector(".trust-inspector__title").textContent, "Builder › Conveyor B");
      assert.deepStrictEqual(shownGroups(pane).map((group) => group.label), ["Advanced integrations"]);
      assert.doesNotMatch(pane.textContent, /simulated plant|read-only|discover|install|add host|unused/i);
      assert.strictEqual(pane.querySelectorAll('button:not([aria-label="Close"])').length, 1);
      assert.strictEqual(pane.querySelector('[data-protocol="mesh"]').disabled, false);
    });
  });

  // Would catch the pane offering protocols while the canvas holds no catalog, or hiding the plant.
  test("keeps the plant and says so while the canvas holds no catalog", async () => {
    await withAddPane({ plantOption: { eligible: true } }, (container) => {
      assert.deepStrictEqual(
        shownGroups(container).map((group) => group.label),
        ["Simulation"],
      );
      assert.ok(
        container.textContent.includes(
          "Device catalog unavailable. Project simulation remains configurable while the runtime is stopped.",
        ),
      );
    });
  });

  test("keeps eligible plants actionable and explains why an ineligible runtime cannot accept one", () => {
    const api = pickerPresentation as unknown as {
      plantPickerPresentation?: (option: {
        eligible: boolean;
        disabledReason?: string;
      }) => { disabled: boolean; purpose: string };
    };

    assert.deepStrictEqual(api.plantPickerPresentation?.({ eligible: true }), {
      disabled: false,
      purpose: "Models a process behind normal PLC I/O.",
    });
    assert.deepStrictEqual(
      api.plantPickerPresentation?.({
        eligible: false,
        disabledReason: "This project is read-only.",
      }),
      {
        disabled: true,
        purpose: "Models a process behind normal PLC I/O. This project is read-only.",
      }
    );
  });

  // The proposal itself (temperature starting point, first free plant ID) is Rust's `open` edit
  // (specification 47 §7); the add flow only starts an unsaved draft on the chosen runtime.
  test("creates one local unsaved plant draft for the chosen runtime", () => {
    let api:
      | {
          createPlantDraft?: (target: { id: string; name: string }) => unknown;
        }
      | undefined;
    try {
      // Dynamic loading lets the missing production owner reach an assertion
      // red instead of failing TypeScript module resolution.
      api = require("../../networkCanvas/plant/addFlow") as typeof api;
    } catch {
      api = undefined;
    }

    assert.deepStrictEqual(
      api?.createPlantDraft?.({ id: "runtime:local", name: "Simulator" }),
      {
        id: "draft:plant:runtime:local",
        plantId: "",
        displayName: "",
        description: "",
        runtimeId: "runtime:local",
        runtimeName: "Simulator",
        enabled: true,
        startingPoint: "",
        model: "",
        parameters: {},
        initialState: [],
        modelValuesTouched: false,
        commandSources: [],
        feedbackTargets: [],
        dirty: true,
        persisted: false,
        focusSection: "plant",
      }
    );
  });

  test("accepts only the active versioned simulated-plant drag payload", () => {
    const api = require("../../networkCanvas/plant/addFlow") as {
      encodePlantDragPayload?: (dragSessionId: string) => string;
      decodePlantDragPayload?: (
        raw: string,
        activeDragSessionId: string
      ) => unknown;
    };
    const raw = api.encodePlantDragPayload?.("drag-17");

    assert.deepStrictEqual(raw && JSON.parse(raw), {
      schema_version: 1,
      kind: "simulated_plant",
      drag_session_id: "drag-17",
    });
    assert.deepStrictEqual(api.decodePlantDragPayload?.(raw ?? "", "drag-17"), {
      ok: true,
      dragSessionId: "drag-17",
    });
    assert.deepStrictEqual(api.decodePlantDragPayload?.("not-json", "drag-17"), {
      ok: false,
      code: "malformed_drag_payload",
    });
    assert.deepStrictEqual(
      api.decodePlantDragPayload?.(
        '{"schema_version":2,"kind":"simulated_plant","drag_session_id":"drag-17"}',
        "drag-17"
      ),
      { ok: false, code: "unsupported_drag_payload" }
    );
    assert.deepStrictEqual(
      api.decodePlantDragPayload?.(
        '{"schema_version":1,"kind":"simulated_plant","drag_session_id":"old"}',
        "drag-17"
      ),
      { ok: false, code: "stale_drag_payload" }
    );
    assert.deepStrictEqual(
      api.decodePlantDragPayload?.(
        '{"schema_version":1,"kind":"simulated_plant","drag_session_id":"drag-17","extra":true}',
        "drag-17"
      ),
      { ok: false, code: "malformed_drag_payload" }
    );
  });

  test("accepts drops only on eligible runtimes and returns safe explanations otherwise", () => {
    const api = require("../../networkCanvas/plant/addFlow") as {
      resolvePlantDrop?: (input: {
        raw: string;
        activeDragSessionId: string;
        targetRuntimeId?: string;
        eligibleRuntimeIds: string[];
      }) => unknown;
      plantDropPresentation?: (input: {
        runtimeId: string;
        eligible: boolean;
        activeTargetRuntimeId?: string;
        ineligibleReason?: string;
      }) => unknown;
    };
    const raw = JSON.stringify({
      schema_version: 1,
      kind: "simulated_plant",
      drag_session_id: "drag-17",
    });

    assert.deepStrictEqual(
      api.resolvePlantDrop?.({
        raw,
        activeDragSessionId: "drag-17",
        targetRuntimeId: "runtime:local",
        eligibleRuntimeIds: ["runtime:local"],
      }),
      { ok: true, runtimeId: "runtime:local" }
    );
    assert.deepStrictEqual(
      api.resolvePlantDrop?.({
        raw,
        activeDragSessionId: "drag-17",
        eligibleRuntimeIds: ["runtime:local"],
      }),
      {
        ok: false,
        code: "invalid_drop_target",
        message: "Drop the plant onto a runtime.",
      }
    );
    assert.deepStrictEqual(
      api.resolvePlantDrop?.({
        raw,
        activeDragSessionId: "drag-17",
        targetRuntimeId: "runtime:remote",
        eligibleRuntimeIds: ["runtime:local"],
      }),
      {
        ok: false,
        code: "ineligible_drop_target",
        message: "This runtime cannot accept a simulated plant.",
      }
    );
    assert.deepStrictEqual(
      api.resolvePlantDrop?.({
        raw: "not-json",
        activeDragSessionId: "drag-17",
        targetRuntimeId: "runtime:local",
        eligibleRuntimeIds: ["runtime:local"],
      }),
      {
        ok: false,
        code: "malformed_drag_payload",
        message: "Unsupported plant drag. Start again from Simulated plant.",
      }
    );
    assert.deepStrictEqual(
      api.plantDropPresentation?.({
        runtimeId: "runtime:local",
        eligible: true,
        activeTargetRuntimeId: "runtime:local",
      }),
      { state: "current", label: "Add simulated plant" }
    );
    assert.deepStrictEqual(
      api.plantDropPresentation?.({
        runtimeId: "runtime:remote",
        eligible: false,
        ineligibleReason: "Simulation is not supported by this runtime.",
      }),
      {
        state: "ineligible",
        label: "Simulation is not supported by this runtime.",
      }
    );
  });

  test("restores the prior node after cancel and falls back to the owning runtime", () => {
    const api = require("../../networkCanvas/plant/addFlow") as {
      plantDraftCancelTarget?: (input: {
        previousSelectedId?: string;
        runtimeId: string;
        availableNodeIds: string[];
      }) => string | undefined;
    };

    assert.strictEqual(
      api.plantDraftCancelTarget?.({
        previousSelectedId: "host:this-computer",
        runtimeId: "runtime:local",
        availableNodeIds: ["host:this-computer", "runtime:local"],
      }),
      "host:this-computer"
    );
    assert.strictEqual(
      api.plantDraftCancelTarget?.({
        previousSelectedId: "removed",
        runtimeId: "runtime:local",
        availableNodeIds: ["runtime:local"],
      }),
      "runtime:local"
    );
    assert.strictEqual(
      api.plantDraftCancelTarget?.({
        previousSelectedId: "removed",
        runtimeId: "removed-runtime",
        availableNodeIds: ["host:this-computer"],
      }),
      undefined
    );
  });
});
