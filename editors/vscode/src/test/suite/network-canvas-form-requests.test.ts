import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: { url: string; pretendToBeVisual?: boolean }) => any;
};
const { buildSync } = require("esbuild") as {
  buildSync(options: Record<string, unknown>): void;
};

// The canvas's forms send one request at a time (specification 25 §5.9): from a form's action until
// the host answers it (`formAnswered`, which brings the request's result), the actions of every form
// are disabled and a second click sends nothing; a successful Apply of the add form closes it and
// selects the connection it added, as its Save does. The node of that connection is Rust's answer (the Rust
// test `apply_of_the_add_form_answers_the_node_of_the_connection_that_it_added`); the host's answer
// is proven in `network-canvas-commands.test.ts`.

interface Webview {
  AddDevicePanel: React.ComponentType<Record<string, unknown>>;
  NodeInspector: React.ComponentType<Record<string, unknown>>;
  useFormRequests: (post: (message: unknown) => void) => {
    busy: boolean;
    post: (message: unknown) => void;
  };
  useCanvasHostState: (options: Record<string, unknown>) => unknown;
}

/** The add form, the inspector and the canvas's form requests, bundled the way the extension ships
 * its webview, in one bundle so that they share their modules. */
function loadWebview(): Webview {
  const extensionRoot = path.resolve(__dirname, "..", "..", "..");
  const webview = path.join(extensionRoot, "src", "networkCanvas", "webview");
  const temp = fs.mkdtempSync(path.join(extensionRoot, "node_modules", ".trust-form-requests-test-"));
  const outfile = path.join(temp, "form-requests.cjs");
  try {
    buildSync({
      stdin: {
        contents: [
          'export { AddDevicePanel } from "./AddDevicePanel";',
          'export { NodeInspector } from "./NodeInspector";',
          'export { useFormRequests } from "./formRequests";',
          'export { useCanvasHostState } from "./useCanvasHostState";',
        ].join("\n"),
        resolveDir: webview,
        loader: "ts",
      },
      outfile,
      bundle: true,
      platform: "node",
      format: "cjs",
      external: ["react", "react-dom", "vscode"],
      logLevel: "silent",
    });
    return require(outfile) as Webview;
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

/** The catalog of one Modbus TCP protocol that holds several connections. */
const SCHEMA = {
  schema_version: 4,
  protocols: [
    {
      id: "modbus_tcp",
      driver: "modbus-tcp",
      title: "Modbus TCP",
      purpose: "",
      lifecycle_effect: "restart_required",
      supports_test: true,
      supports_multi_instance: true,
      actions: ["add", "edit", "upsert", "remove", "disable"],
      fields: [],
    },
  ],
};

/** A page with `form` rendered in it, as the canvas renders it with its form requests. */
interface Page {
  readonly root: any;
  readonly posted: Array<Record<string, unknown>>;
  /** Renders the form again with `props` over its first ones. */
  render(props?: Record<string, unknown>): Promise<void>;
  /** The host's answer to the form's request, with the request's result, if any. */
  answer(applyResult?: Record<string, unknown>): Promise<void>;
}

/** Renders `form` with `props` as the canvas does: its `post` and `busy` from the canvas's form
 * requests, and its result from the host's messages; runs `check` and unmounts it. */
async function withForm(
  form: "AddDevicePanel" | "NodeInspector",
  props: Record<string, unknown>,
  check: (page: Page) => Promise<void>,
): Promise<void> {
  // A visual page, whose animation frames the inspector's Cancel uses to give the focus back.
  const dom = new JSDOM('<!doctype html><body><div id="root"></div></body>', {
    url: "https://form-requests.test/",
    pretendToBeVisual: true,
  });
  const globals = globalThis as any;
  const previous = [
    globals.window,
    globals.document,
    globals.IS_REACT_ACT_ENVIRONMENT,
    globals.requestAnimationFrame,
    globals.cancelAnimationFrame,
  ];
  globals.window = dom.window;
  globals.document = dom.window.document;
  globals.IS_REACT_ACT_ENVIRONMENT = true;
  globals.requestAnimationFrame = dom.window.requestAnimationFrame.bind(dom.window);
  globals.cancelAnimationFrame = dom.window.cancelAnimationFrame.bind(dom.window);
  const webview = loadWebview();
  const Form = webview[form];
  const posted: Array<Record<string, unknown>> = [];
  const post = (message: unknown) => posted.push(message as Record<string, unknown>);
  let current = props;
  function Canvas(): React.ReactElement {
    const requests = webview.useFormRequests(post);
    const [result, setResult] = React.useState<unknown>();
    webview.useCanvasHostState({
      handleDiscoveryMessage: () => false,
      handleBrowseMessage: () => false,
      prepareDiscoveryReady: () => undefined,
      onFocusNode: () => undefined,
      onApplyResult: setResult,
    });
    return React.createElement(Form, {
      reachable: true,
      onClose: () => undefined,
      onFocus: () => undefined,
      applyResult: result,
      ...current,
      post: requests.post,
      busy: requests.busy,
    });
  }
  const root: Root = createRoot(dom.window.document.getElementById("root"));
  const page: Page = {
    root: dom.window.document.getElementById("root"),
    posted,
    async render(more = {}) {
      current = { ...current, ...more };
      await act(async () => {
        root.render(React.createElement(Canvas));
      });
    },
    async answer(applyResult) {
      await act(async () => {
        dom.window.dispatchEvent(
          new dom.window.MessageEvent("message", { data: { type: "formAnswered", applyResult } }),
        );
      });
    },
  };
  try {
    await page.render();
    await check(page);
  } finally {
    await act(async () => {
      root.unmount();
    });
    [
      globals.window,
      globals.document,
      globals.IS_REACT_ACT_ENVIRONMENT,
      globals.requestAnimationFrame,
      globals.cancelAnimationFrame,
    ] = previous;
    dom.window.close();
  }
}

/** The button that shows `label`. */
function button(root: any, label: string): any {
  const found = Array.from(root.querySelectorAll("button")).find(
    (candidate: any) => candidate.textContent === label,
  );
  assert.ok(found, `a ${label} button`);
  return found;
}

/** Clicks `element` `times` times before the page draws again, as a double click can. */
async function click(element: any, times = 1): Promise<void> {
  await act(async () => {
    for (let index = 0; index < times; index += 1) {
      element.click();
    }
  });
}

/** The form actions that `page` posted, by type. */
function formActions(page: Page): string[] {
  return page.posted.map((message) => String(message.type)).filter((type) => type.startsWith("comm"));
}

/** Whether each of `labels` is disabled. */
function disabled(root: any, labels: string[]): boolean[] {
  return labels.map((label) => button(root, label).disabled === true);
}

const ADD_FORM = {
  schema: SCHEMA,
  target: { id: "trust-fleet-v1:runtime", name: "line" },
  preselectProtocol: "modbus_tcp",
};

suite("Network canvas — the forms send one request at a time", () => {
  // Would catch a double click on the add form's Save that sends two adds, which added the device
  // twice (checklist G540), a form whose actions stay enabled while its request waits, and one whose
  // actions never work again after the answer.
  test("the add form's double-clicked Save sends one add, and its actions wait for the answer", async () => {
    await withForm("AddDevicePanel", ADD_FORM, async (page) => {
      await click(button(page.root, "Save"), 2);
      assert.deepStrictEqual(formActions(page), ["commSave"], "one add for a double click");
      assert.deepStrictEqual(
        disabled(page.root, ["Save", "Test", "Apply to running runtime", "Cancel"]),
        [true, true, true, false],
        "Save, Test and Apply wait for the answer; the form can still be closed",
      );
      await click(button(page.root, "Apply to running runtime"));
      assert.deepStrictEqual(formActions(page), ["commSave"], "nothing more while the add waits");

      await page.answer();
      assert.deepStrictEqual(disabled(page.root, ["Save", "Test", "Apply to running runtime"]), [false, false, false]);
      await click(button(page.root, "Test"));
      assert.deepStrictEqual(formActions(page), ["commSave", "commTest"]);
    });
  });

  // Would catch a double click on Confirm remove that sends two removes: the second removed the next
  // connection of the protocol, which took the removed one's place (checklist G540).
  test("the inspector's Confirm remove sends one remove, and its other actions wait for the answer", async () => {
    const node = {
      id: "trust-fleet-v1:the-first-modbus-connection",
      type: "endpoint",
      data: { protocol: "modbus_tcp", name: "Modbus TCP", kind: "device", health: "connected", detail: "", project: true },
    };
    await withForm("NodeInspector", { node, schema: SCHEMA }, async (page) => {
      await click(button(page.root, "Edit settings"));
      await click(button(page.root, "Remove"));
      await click(button(page.root, "Confirm remove"), 2);
      assert.deepStrictEqual(formActions(page), ["commRemove"], "one remove for a double click");
      assert.strictEqual(button(page.root, "Removing…").disabled, true);

      await page.answer();
      await click(button(page.root, "Cancel"));
      await click(button(page.root, "Save"));
      assert.deepStrictEqual(
        disabled(page.root, ["Save", "Test", "Disable", "Apply to running runtime"]),
        [true, true, true, true],
      );
      await page.answer();
      assert.deepStrictEqual(
        disabled(page.root, ["Save", "Test", "Disable", "Apply to running runtime"]),
        [false, false, false, false],
      );
      assert.deepStrictEqual(formActions(page), ["commRemove", "commSave"]);
    });
  });
});

suite("Network canvas — the inspector names what it showed", () => {
  // Specification 25 §5.9. Would catch an inspector whose actions name only the connection's node, so
  // that the runtime acts on whichever connection took the shown one's place in `io.toml`, as a
  // second Remove removed the next connection (checklist G549), and one that leaves out the parameters
  // that the project's files hold, which the server names in a write into those files while the
  // project's runtime runs other settings; the runtime's refusal is the Rust test
  // `a_second_remove_from_the_same_inspector_keeps_the_connection_that_took_its_place`, the choice the
  // Rust test `a_save_names_what_the_projects_files_held_while_the_runtime_runs_other_settings`.
  test("each action of the inspector's form names the parameters that the canvas showed", async () => {
    const params = { address: "10.0.0.1:502", unit_id: 1 };
    const projectParams = { address: "10.0.0.1:502", unit_id: 9 };
    const node = {
      id: "trust-fleet-v1:the-first-modbus-connection",
      type: "endpoint",
      data: {
        protocol: "modbus_tcp",
        name: "Modbus TCP",
        kind: "device",
        health: "connected",
        detail: "",
        project: true,
        params,
        projectParams,
      },
    };
    await withForm("NodeInspector", { node, schema: SCHEMA, params }, async (page) => {
      await click(button(page.root, "Edit settings"));
      for (const label of ["Save", "Disable", "Apply to running runtime"]) {
        await click(button(page.root, label));
        await page.answer();
      }
      await click(button(page.root, "Remove"));
      await click(button(page.root, "Confirm remove"));
      assert.deepStrictEqual(formActions(page), ["commSave", "commDisable", "commApplyLive", "commRemove"]);
      assert.deepStrictEqual(
        page.posted
          .filter((message) => String(message.type).startsWith("comm"))
          .map((message) => [message.expectedParams, message.projectParams]),
        [
          [params, projectParams],
          [params, projectParams],
          [params, projectParams],
          [params, projectParams],
        ],
      );
    });
  });
});

suite("Network canvas — the inspector's form edits the project's settings", () => {
  // Specification 25 §5.9 (checklist G555). The server gives the node the parameters that its form shows, the project's
  // files' while they configure the connection, and what the form says above its fields while the running runtime runs
  // other settings (the Rust tests in `canvas::form_params_tests`). Would catch a form filled with the running runtime's
  // parameters, whose Save writes the runtime's unit over the project's, and a form that leaves out the server's note.
  const FIELDS = {
    ...SCHEMA,
    protocols: [
      {
        ...SCHEMA.protocols[0],
        fields: [
          { id: "address", label: "Address", type: "string", required: true, advanced: false, secret: false, help: "" },
          { id: "unit_id", label: "Unit ID", type: "integer", required: true, advanced: false, secret: false, help: "" },
        ],
      },
    ],
  };
  const NOTE = "The running runtime runs other settings for this connection than the project's files hold.";

  /** The inspector's form of a Modbus connection with the node's `data` over the running runtime's unit 7. */
  async function inspect(data: Record<string, unknown>, check: (page: Page) => Promise<void>): Promise<void> {
    const params = { address: "10.0.0.1:502", unit_id: 7 };
    const node = {
      id: "trust-fleet-v1:the-first-modbus-connection",
      type: "endpoint",
      data: { protocol: "modbus_tcp", name: "Modbus TCP", kind: "device", health: "connected", detail: "", project: true, params, ...data },
    };
    await withForm("NodeInspector", { node, schema: FIELDS, params }, async (page) => {
      await click(button(page.root, "Edit settings"));
      await check(page);
    });
  }

  /** The value of each field that the form shows, by its label, and the note above the fields. */
  function shown(page: Page): [Record<string, string>, string | undefined] {
    const values: Record<string, string> = {};
    for (const field of Array.from(page.root.querySelectorAll(".trust-field")) as any[]) {
      values[field.querySelector("label").textContent.replace(" *", "")] = field.querySelector("input").value;
    }
    const note = page.root.querySelector(".trust-section--grow .trust-message");
    return [values, note ? note.textContent : undefined];
  }

  test("the form shows the parameters that the server gave it, says what the server said, and saves them", async () => {
    const inFiles = { address: "10.0.0.1:502", unit_id: 5 };
    await inspect({ projectParams: inFiles, formParams: inFiles, formNote: NOTE }, async (page) => {
      assert.deepStrictEqual(shown(page), [{ Address: "10.0.0.1:502", "Unit ID": "5" }, NOTE]);
      await click(button(page.root, "Save"));
      const saved = page.posted.filter((message) => message.type === "commSave");
      assert.deepStrictEqual(
        saved.map((message) => message.values),
        [{ address: "10.0.0.1:502", unit_id: "5" }],
      );
    });
    await inspect({ formParams: { address: "10.0.0.1:502", unit_id: 7 } }, async (page) => {
      assert.deepStrictEqual(shown(page), [{ Address: "10.0.0.1:502", "Unit ID": "7" }, undefined]);
    });
  });
});

suite("Network canvas — the add form adds its device once", () => {
  // Specification 25 §5.9. Would catch an add form that stays open after its Apply added the device,
  // so that its Save or a second Apply added the device again (checklist G540), one that does not
  // select the connection that the server names, and a host answer whose result the canvas drops,
  // so that the form worked again before it showed what its request did.
  test("a successful Apply closes the add form and selects the connection it added", async () => {
    const selected: Array<string | undefined> = [];
    await withForm(
      "AddDevicePanel",
      { ...ADD_FORM, onSaved: (nodeId?: string) => selected.push(nodeId) },
      async (page) => {
        await click(button(page.root, "Apply to running runtime"));
        assert.deepStrictEqual(formActions(page), ["commApplyLive"]);
        await page.answer({
          schema_version: 1,
          protocol: "modbus_tcp",
          driver: "modbus-tcp",
          action: "add",
          applied: true,
          lifecycle_effect: "restart_required",
          message: "I/O configuration saved. Restart the runtime to apply it.",
          instance_id: "modbus_tcp:2",
          node_id: "trust-fleet-v1:the-added-connection",
          field_errors: [],
        });
        assert.deepStrictEqual(selected, ["trust-fleet-v1:the-added-connection"]);
      },
    );
  });
});
