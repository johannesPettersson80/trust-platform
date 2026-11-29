import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";

const { JSDOM } = require("jsdom") as {
  JSDOM: new (html: string, options: { url: string }) => any;
};
const { buildSync } = require("esbuild") as {
  buildSync(options: Record<string, unknown>): void;
};

// The canvas's setup forms show the words of the Rust communication catalog (specification 25 §5.9:
// "Picker and form texts both come from the Rust catalog"). Each field below is a field as the
// catalog sends it (specification 11, "Communication schema, capabilities, and Test"), and each
// expected text is that specification's, written out by hand; none is read back from the component.

/** A webview component under test, bundled the way the extension ships it. */
type WebviewComponent = React.ComponentType<Record<string, unknown>>;

/** Bundles the canvas's schema form fields and returns `Field`, as the extension ships it. */
function loadField(): WebviewComponent {
  const extensionRoot = path.resolve(__dirname, "..", "..", "..");
  const temp = fs.mkdtempSync(
    path.join(extensionRoot, "node_modules", ".trust-canvas-schema-fields-test-"),
  );
  const outfile = path.join(temp, "canvas-schema-fields.cjs");
  try {
    buildSync({
      entryPoints: [
        path.join(extensionRoot, "src", "networkCanvas", "webview", "SchemaFields.tsx"),
      ],
      outfile,
      bundle: true,
      platform: "node",
      format: "cjs",
      external: ["react", "react-dom", "vscode"],
      logLevel: "silent",
    });
    return require(outfile).Field as WebviewComponent;
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

/** A `json_array` field as the catalog sends it, with its list editor's words and seed. */
function listField(id: string, label: string, list: Record<string, unknown>): Record<string, unknown> {
  return {
    id,
    label,
    type: "json_array",
    required: false,
    advanced: false,
    secret: false,
    help: "",
    default: [],
    list,
  };
}

// An OPC UA server's patterns: without one, the server publishes every variable.
const opcuaExpose = listField("expose", "Exposed globals", {
  item_noun: "global",
  empty_text:
    "No patterns: the server publishes every variable, at most Max nodes. Use Choose globals to pick some, or add a pattern manually.",
  item_template: "",
});

// A mesh runtime's peer addresses: the template is the first item of an empty default, an empty string.
const meshConnect = listField("connect", "Peer addresses", {
  item_noun: "peer address",
  empty_text: "No peer addresses yet. Add an item below.",
  item_template: "",
});

// An ADS server's allowed clients, a described list: a new item holds `ams_net_id` and the first of
// the group `source_ip`, `source_cidr`.
const adsClients = listField("clients", "Allowed clients", {
  item_noun: "allowed client",
  empty_text: "No allowed clients yet. Add an item below.",
  item_template: { ams_net_id: "", source_ip: "" },
  item_fields: [
    { id: "ams_net_id", label: "AMS Net ID", type: "string", required: true },
    { id: "source_ip", label: "Source IP", type: "string", required: false },
    { id: "source_cidr", label: "Source CIDR", type: "string", required: false },
  ],
  item_one_of: [{ fields: ["source_ip", "source_cidr"], unless: "allow_unpinned_clients" }],
});

// An OPC UA client's connections, whose items come only from Discover or Browse: no template.
const opcuaConnections = listField("connections", "Connections", {
  item_noun: "connection",
  empty_text: "No connections yet. Use Discover or Browse to add one instead of typing JSON.",
  item_template: null,
});

// JSDOM's elements stay untyped, as in devices-list-editor.test.ts: the extension's tsconfig has no
// DOM lib, so a `HTMLElement` here would not name a type.
interface Rendered {
  container: any;
  unmount(): Promise<void>;
}

async function render(
  component: WebviewComponent,
  field: unknown,
  value: string,
  onChange: (value: string) => void,
): Promise<Rendered> {
  const dom = new JSDOM('<!doctype html><body><div id="root"></div></body>', {
    url: "https://canvas-schema-fields.test/",
  });
  const globals = globalThis as any;
  const previousWindow = globals.window;
  const previousDocument = globals.document;
  const previousActEnvironment = globals.IS_REACT_ACT_ENVIRONMENT;
  globals.window = dom.window;
  globals.document = dom.window.document;
  globals.IS_REACT_ACT_ENVIRONMENT = true;
  const container = dom.window.document.getElementById("root");
  const root: Root = createRoot(container);
  await act(async () => {
    root.render(React.createElement(component, { field, value, onChange }));
  });
  return {
    container,
    async unmount() {
      await act(async () => {
        root.unmount();
      });
      globals.window = previousWindow;
      globals.document = previousDocument;
      globals.IS_REACT_ACT_ENVIRONMENT = previousActEnvironment;
      dom.window.close();
    },
  };
}

/** The texts of the elements that `selector` finds, in their order. */
function texts(rendered: Rendered, selector: string): string[] {
  return Array.from(rendered.container.querySelectorAll(selector)).map((element: any) =>
    String(element.textContent).trim(),
  );
}

suite("Devices & Connections canvas schema fields", () => {
  test("an_empty_list_shows_the_catalogs_empty_text", async () => {
    const Field = loadField();
    const rendered = await render(Field, opcuaExpose, "[]", () => undefined);
    try {
      assert.deepStrictEqual(
        texts(rendered, ".trust-array__empty"),
        [
          "No patterns: the server publishes every variable, at most Max nodes. Use Choose globals to pick some, or add a pattern manually.",
        ],
        "an empty OPC UA server list says that the server publishes every variable, never the canvas's own 'No globals selected yet.'",
      );
      assert.deepStrictEqual(
        texts(rendered, ".trust-array__add"),
        ["Add global"],
        "the Add button names one item with the catalog's noun",
      );
    } finally {
      await rendered.unmount();
    }
  });

  test("add_appends_the_catalogs_item_template_never_a_copy_of_an_item", async () => {
    const Field = loadField();
    const changes: string[] = [];
    const rendered = await render(Field, meshConnect, '["peer-a"]', (value) => changes.push(value));
    try {
      assert.deepStrictEqual(
        texts(rendered, ".trust-array__item-header span"),
        ["Peer address 1"],
        "each item is drawn under the catalog's noun and its number from 1",
      );
      await act(async () => {
        rendered.container.querySelector(".trust-array__add").click();
      });
      assert.deepStrictEqual(
        changes.map((value) => JSON.parse(value)),
        [["peer-a", ""]],
        "Add appends the catalog's item template, an empty address, never a second 'peer-a' copied from the list",
      );
    } finally {
      await rendered.unmount();
    }
  });

  test("a_described_item_offers_each_property_under_its_catalog_label", async () => {
    const Field = loadField();
    const changes: string[] = [];
    const rendered = await render(
      Field,
      adsClients,
      '[{"ams_net_id":"192.168.0.10.1.1","source_cidr":"192.168.0.0/24"}]',
      (value) => changes.push(value),
    );
    try {
      assert.deepStrictEqual(
        texts(rendered, ".trust-array__property > span"),
        ["AMS Net ID", "Source IP", "Source CIDR"],
        "the item offers every property of the description in its order, under the catalog's labels, never 'Ams Net Id' made from the key or only the properties the item already holds",
      );
      await act(async () => {
        rendered.container.querySelector(".trust-array__add").click();
      });
      assert.deepStrictEqual(
        changes.map((value) => JSON.parse(value)),
        [
          [
            { ams_net_id: "192.168.0.10.1.1", source_cidr: "192.168.0.0/24" },
            { ams_net_id: "", source_ip: "" },
          ],
        ],
        "a new client holds the AMS Net ID and the first property of its group, never a copy of the first client's address",
      );
    } finally {
      await rendered.unmount();
    }
  });

  test("a_list_whose_items_come_from_discover_or_browse_offers_no_add", async () => {
    const Field = loadField();
    const empty = await render(Field, opcuaConnections, "[]", () => undefined);
    try {
      assert.deepStrictEqual(
        texts(empty, ".trust-array__empty"),
        ["No connections yet. Use Discover or Browse to add one instead of typing JSON."],
        "an empty connection list points to Discover and Browse",
      );
      assert.deepStrictEqual(texts(empty, ".trust-array__add"), [], "an empty connection list offers no Add");
    } finally {
      await empty.unmount();
    }
    const holding = await render(
      Field,
      opcuaConnections,
      '[{"name":"line-1","endpoint":"opc.tcp://192.168.0.20:4840"}]',
      () => undefined,
    );
    try {
      assert.deepStrictEqual(
        texts(holding, ".trust-array__add"),
        [],
        "a connection list that holds a connection still offers no Add, which would copy that connection",
      );
    } finally {
      await holding.unmount();
    }
  });

  test("an_enum_field_shows_the_catalogs_option_labels", async () => {
    const Field = loadField();
    const onError = {
      id: "on_error",
      label: "On error",
      type: "enum",
      required: false,
      advanced: false,
      secret: false,
      help: "",
      default: "fault",
      options: ["fault", "warn", "ignore"],
      option_labels: { fault: "Stop with fault", warn: "Warn and continue", ignore: "Ignore" },
    };
    const rendered = await render(Field, onError, "fault", () => undefined);
    try {
      const options = Array.from(rendered.container.querySelectorAll("option")).map((option: any) => [
        option.value,
        String(option.textContent),
      ]);
      assert.deepStrictEqual(
        options,
        [
          ["fault", "Stop with fault"],
          ["warn", "Warn and continue"],
          ["ignore", "Ignore"],
        ],
        "each option shows the catalog's label and keeps its value",
      );
    } finally {
      await rendered.unmount();
    }
  });
});
