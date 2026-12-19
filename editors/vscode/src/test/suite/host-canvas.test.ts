import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as React from "react";
import { act } from "react";
import type { Root } from "react-dom/client";
import type { CommSchemaResponse } from "../../communication/schemaForm";
import { canvasGraph } from "../../networkCanvas/graphData";
import type { CanvasFleetHost, CanvasFleetRuntime } from "../../networkCanvas/fleetModel";
import { buildGraph, wireBounds } from "../../networkCanvas/webview/layout";
import type { NCGraph } from "../../networkCanvas/webview/types";

type Frame = ReturnType<typeof buildGraph>["nodes"][number];
const slotButtons = "[data-runtime-slot], [data-canvas-add], [data-workspace-add], [data-connection-add]";
const { JSDOM } = require("jsdom");
const { buildSync } = require("esbuild");

// Specification 25 §§5.2, 5.5–6 and 5.12. These identities and display
// addresses are the server's answers. Nothing infers ownership from a name.
function runtime(id: string, controlAddress?: string): CanvasFleetRuntime {
  return {
    id, name: "Controller", controlAddress, mode: "online", health: "connected",
    detail: "", endpointCount: 0, endpoints: [], managed: false, attached: true,
    runTarget: false, identify: { enabled: false }, controls: [], discovery: { ready: false },
    stateWord: "Running", statePill: { word: "Running", tone: "ok", live: true },
    look: "normal", summary: [], hover: [],
  };
}

function host(id: string, hostname: string, runtimes: CanvasFleetRuntime[]): CanvasFleetHost {
  return {
    id, hostname, label: "", health: "connected", runtimeCount: runtimes.length, endpointCount: 0,
    containers: [], runtimes, reachabilityWord: "Reachable", reachabilityTone: "ok",
    look: "normal", kindLabel: "Computer", summary: [], hover: [],
  };
}

function fleet(withRoutes = false): NCGraph {
  return canvasGraph({
    hosts: [
      {
        ...host("pi", "This computer", [{ ...runtime("pi-a"), icon: "simulator", name: "Simulator" }, runtime("pi-b")]),
        localSetup: true,
      },
      {
        ...host("builder", "Builder", [runtime("a", "builder:5680"), runtime("b", "builder:5681")]),
        computerId: "saved-1", computerAddress: "builder:2222", platform: "Linux x86_64",
        controlRoute: withRoutes ? {
          from: "pi", label: "Forwarded TCP", state: "1 of 2 online", tone: "warning", established: false,
        } : undefined,
      },
      {
        ...host("bone", "BeagleBone", []), computerId: "saved-2", computerAddress: "192.168.7.2",
        health: "unknown", reachabilityWord: "No runtime", reachabilityTone: "neutral",
      },
      {
        ...host("chip", "ESP32-C6", [{ ...runtime("esp"), icon: "chip", cycle: "4.2 ms" }]),
        kindLabel: "Chip", platform: "ESP32-C6 chip",
        controlRoute: withRoutes ? {
          from: "pi", label: "USB serial", state: "Connected", tone: "ok", established: true,
        } : undefined,
      },
    ],
    links: [], external: [], externalCount: 0, sharedCount: 0, summary: "4 hosts · 5 runtimes", faults: [],
    addDraft: {
      name: "", role: "", health: "pending", detail: "", draft: true, stateWord: "Pending",
      hoverText: "", roleWord: "", roleCaption: "", hover: [],
    },
  });
}

function discoveryGraph(): NCGraph {
  const graph = fleet();
  graph.hosts = [graph.hosts[0], graph.hosts[3]];
  graph.summary = "2 hosts · 3 runtimes";
  for (const rt of graph.hosts[0].runtimes) {
    const from = rt.id + "-discovery";
    rt.endpoints.push({
      id: from, protocol: "discovery", name: "Runtime discovery", kind: "service", health: "connected",
      draft: false, stateWord: "Connected", detail: "", hoverText: "",
    });
    for (const to of [rt.id === "pi-a" ? "pi-b" : "pi-a", "esp"]) {
      graph.links.push({
        id: from + "-" + to, from, to, protocol: "discovery", protocolName: "Discovery",
        role: "advertise", status: "connected", proven: true, tone: "ok", secure: false,
      });
    }
  }
  return graph;
}

function catalog(...ids: string[]): CommSchemaResponse {
  return {
    schema_version: 4, protocols: ids.map(id => ({
      id, title: id.toUpperCase(), driver: id, purpose: "", lifecycle_effect: "restart_required",
      actions: ["add", "edit", "disable", "browse_symbols"], supports_test: true, supports_multi_instance: true,
      fields: [{ id: "address", label: "Address", type: "string", required: true,
        advanced: false, secret: false, help: "", default: id + "-address" }],
    })),
  };
}

// Two controllers have the same display name. Only one can add MQTT.
function contextualFleet(): NCGraph {
  const graph = fleet(true);
  graph.hosts[0].runtimes[0].emptyHint = "No devices yet";
  graph.hosts[1].runtimes[1].endpoints = ["line-b", "line-c"].map((id) => ({
    id, kind: "field", protocol: "ethercat", protocolName: "EtherCAT", name: id, project: true,
    roleWord: "Master", draft: false, stateWord: "Connected", health: "connected", detail: "", hoverText: "",
  }));
  graph.addOptions = {
    "pi-a": { menu: true, destination: "This computer › Simulator", groups: [], plant: true, connections: {} },
    b: {
      schema: catalog("modbus_tcp", "mqtt", "ethercat"), reachable: true, can_save: true,
      menu: true, destination: "Builder › Controller B", plant: false, connections: { "line-b": "Add channels" },
      groups: [{
        label: "Devices and I/O", advanced: false,
        entries: [{ protocol: "modbus_tcp", title: "Modbus TCP", badge: "MB", purpose: "Connect a meter." }],
      }, {
        label: "Send and receive messages", advanced: false,
        entries: [{ protocol: "mqtt", title: "MQTT", badge: "MQTT", purpose: "Connect to a broker." }],
      }],
    },
  };
  return graph;
}

// JSDOM has no layout engine. Replace the React Flow viewport only. The actual
// app, message bridge, toolbar, layout, node components and drawers run together.
function loadCanvas(): {
  NetworkCanvasApp: React.ComponentType;
  createRoot: (container: unknown) => Root;
} {
  const extension = path.resolve(__dirname, "../../..");
  const temp = fs.mkdtempSync(path.join(extension, "node_modules", ".trust-host-canvas-"));
  const outfile = path.join(temp, "canvas.cjs");
  try {
    const flow = path.join(temp, "node_modules", "@xyflow", "react");
    fs.mkdirSync(path.join(flow, "dist"), { recursive: true });
    fs.writeFileSync(path.join(flow, "dist", "style.css"), "");
    fs.writeFileSync(path.join(flow, "index.js"), `
      const React = require("react");
      exports.ReactFlowProvider = React.Fragment;
      exports.ViewportPortal = React.Fragment;
      exports.useNodesState = exports.useEdgesState = React.useState;
      const viewport = { fitView: async (options) => { window.autoFit = options; return true; } };
      exports.useReactFlow = () => viewport;
      exports.Background = exports.NodeToolbar = exports.Handle = () => null;
      exports.Controls = ({ fitViewOptions }) => { window.manualFit = fitViewOptions; return null; };
      exports.BackgroundVariant = exports.Position = exports.MarkerType = {};
      exports.ReactFlow = ({ nodes, nodeTypes, onNodeClick, children }) => {
        window.framesOnCanvas = nodes;
        return React.createElement(React.Fragment, null, children, nodes.filter(n => !n.hidden).map((node) => React.createElement(
          "div", { key: node.id, "data-id": node.id, onClick: (event) => onNodeClick(event, node) },
          React.createElement(nodeTypes[node.type], { id: node.id, data: node.data, height: node.height })
        )));
      };
    `);
    buildSync({
      stdin: {
        contents: 'export { NetworkCanvasApp } from "./NetworkCanvasApp"; export { createRoot } from "react-dom/client";',
        resolveDir: path.join(extension, "src", "networkCanvas", "webview"),
        loader: "ts",
      },
      outfile, bundle: true, platform: "node", format: "cjs", loader: { ".css": "empty" },
      // VS Code's extension host does not expose a browser navigator.
      define: { navigator: "window.navigator" },
      external: ["react", "@xyflow/react", "vscode"], logLevel: "silent",
    });
    return require(outfile);
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

function separated(nodes: Frame[]) {
  for (const [index, a] of nodes.entries()) {
    assert.ok(a.width && a.height && a.width > 0 && a.height > 0, `missing dimensions on ${a.id}`);
    assert.deepStrictEqual(a.measured, { width: a.style?.width, height: a.style?.height },
      `an unchanged refresh must retain the measured bounds of ${a.id}`);
    for (const b of nodes.slice(index + 1)) {
      if (a.parentId !== b.parentId) continue;
      assert.ok(
        a.position.x + Number(a.style?.width) <= b.position.x ||
        b.position.x + Number(b.style?.width) <= a.position.x ||
        a.position.y + Number(a.style?.height) <= b.position.y ||
        b.position.y + Number(b.style?.height) <= a.position.y,
        `${a.id} must not cover ${b.id}`,
      );
    }
    if (a.parentId) {
      const parent = nodes.find((other) => other.id === a.parentId)!;
      assert.ok(a.position.x >= 0 && a.position.x + Number(a.style?.width) <= Number(parent.style?.width), a.id);
      assert.ok(a.position.y > 0 && a.position.y + Number(a.style?.height) <= Number(parent.style?.height), a.id);
    }
  }
}

// Edit cells are peers of the items being added. Never use space in the owner's header,
// another row, or outside the frame to make room for a button.
function editCells(nodes: Frame[]) {
  separated(nodes);
  for (const cell of nodes.filter((node) => node.type === "slot" && node.parentId)) {
    const owner = nodes.find((node) => node.id === cell.parentId)!;
    const siblings = nodes.filter((node) => node.parentId === owner.id && node.id !== cell.id);
    const request = cell.data.slot as { add: string; targetId: string };
    assert.strictEqual(request.targetId, owner.id);
    assert.strictEqual(request.add, owner.type === "host" ? "runtime" : "device");
    assert.ok(cell.position.y >= (owner.type === "host" ? 56 : 64), cell.id + " must clear the header");
    assert.ok(cell.position.x > 0 && cell.position.x + Number(cell.width) < Number(owner.width));
    assert.ok(cell.position.y + Number(cell.height) < Number(owner.height));
    assert.ok(Number(cell.height) >= 44 && Number(cell.width) >= 44, cell.id + " must be a full cell");
    if (owner.type === "runtime") {
      assert.strictEqual(owner.data.headerSlotWidth, undefined);
    }
    if (!siblings.length) continue;
    const row = siblings.filter((item) => item.position.y === cell.position.y);
    if (owner.type === "host") assert.ok(row.length, cell.id + " belongs beside an existing runtime");
    for (const item of row) {
      assert.ok(item.position.x + Number(item.width) < cell.position.x, cell.id + " follows " + item.id);
    }
  }
}

suite("Devices & Connections host canvas", function () {
  this.timeout(15000);

  async function withCanvas(check: (page: {
    document: any;
    window: any;
    messages: Array<Record<string, unknown>>;
    click: (selector: string) => Promise<void>;
    receive: (data: object) => void;
  }) => Promise<void>) {
    const dom = new JSDOM('<div id="root"></div>', { url: "https://canvas.test/", pretendToBeVisual: true });
    const { window } = dom;
    const document = window.document;
    const messages: Array<Record<string, unknown>> = [];
    window.__NC__ = contextualFleet();
    const globals = globalThis as any;
    const previous = [globals.window, globals.document, globals.IS_REACT_ACT_ENVIRONMENT, globals.acquireVsCodeApi];
    globals.window = window;
    globals.document = document;
    globals.IS_REACT_ACT_ENVIRONMENT = true;
    globals.acquireVsCodeApi = () => ({
      postMessage: (message: Record<string, unknown>) => messages.push(message),
      getState: () => undefined, setState: () => undefined,
    });
    const click = async (selector: string) => {
      const element = document.querySelector(selector);
      assert.ok(element, selector);
      await act(async () => { element.click(); });
    };
    let root: Root | undefined;
    try {
      const { NetworkCanvasApp, createRoot } = loadCanvas();
      root = createRoot(document.getElementById("root"));
      await act(async () => { root!.render(React.createElement(NetworkCanvasApp)); });
      const receive = (data: object) => window.dispatchEvent(new window.MessageEvent("message", { data }));
      await check({ document, window, messages, click, receive });
    } finally {
      await act(async () => { root?.unmount(); });
      [globals.window, globals.document, globals.IS_REACT_ACT_ENVIRONMENT, globals.acquireVsCodeApi] = previous;
      window.close();
    }
  }

  test("workspace_add_menu separates discovery and manual setup, with installs and forwarded endpoints pinned to their computer", () =>
    withCanvas(async ({ document, window, messages, click, receive }) => {
      const header = document.querySelector("header");
      const edit = "header [data-canvas-edit]";
      const search = "header [data-search-devices]";
      assert.strictEqual(document.querySelector(search).textContent, "Search for devices");
      assert.doesNotMatch(header.textContent, /Add connection|Search for hosts|Discover devices|Connect runtime/);
      assert.strictEqual(document.querySelector(slotButtons), null);
      assert.match(document.querySelector('[data-id="pi-a"]').textContent, /Search for devices/);
      assert.doesNotMatch(document.querySelector('[data-id="pi-b"]').textContent, /No devices/);
      await click(search);
      assert.ok(document.querySelector('[aria-label="Discovered devices"]'));
      assert.deepStrictEqual(messages.filter((m) => m.type === "searchDevices"), [{ type: "searchDevices" }]);
      await click(edit);
      assert.strictEqual(document.querySelector('[aria-label="Discovered devices"]'), null);
      assert.strictEqual(document.querySelector(edit).textContent, "Done");
      await click(edit);
      assert.strictEqual(document.querySelector(edit).textContent, "Edit");
      assert.strictEqual(document.querySelector(slotButtons), null);
      const bone = document.querySelector('[data-id="bone"]');
      assert.match(bone.textContent, /BeagleBone/);
      assert.match(bone.textContent, /192\.168\.7\.2/);
      assert.match(bone.textContent, /No runtime/);
      for (const id of ["pi", "builder", "bone", "chip"]) {
        assert.strictEqual(document.querySelector(`[data-id="${id}"] button`), null, id + " has no setup in its header");
      }
      assert.strictEqual(document.querySelector('[data-id="pi"] [title*="SSH"]'), null);
      assert.strictEqual(document.querySelector('[data-id="chip"] button'), null);
      assert.strictEqual(document.querySelector('[data-control-route="bone"]'), null, "no link for an SSH address alone");
      const partial = document.querySelector('[data-control-route="builder"]');
      assert.strictEqual(partial.dataset.controlFrom, "pi");
      assert.match(partial.textContent, /Forwarded TCP/);
      assert.match(partial.textContent, /1 of 2 online/);
      assert.ok(document.querySelector('[data-control-path="builder"] path[stroke-dasharray]'));
      assert.match(document.querySelector('[data-control-route="chip"]').textContent, /USB serial.*Connected/);
      assert.ok(document.querySelector('[data-control-path="chip"] path'));
      assert.strictEqual(document.querySelector('[data-control-path="chip"] path[stroke-dasharray]'), null);
      const keySelector = '.trust-canvas-summary [aria-label="Connection key"]';
      const key = document.querySelector(keySelector);
      assert.match(key.parentElement.textContent, /4 hosts · 5 runtimes/);
      assert.match(key.textContent, /Established.*Unconfirmed or partial/);
      assert.strictEqual(key.querySelector('[aria-label="Solid"]').style.borderTopStyle, "solid");
      assert.strictEqual(key.querySelector('[aria-label="Dashed"]').style.borderTopStyle, "dashed");
      const showLocal = async () => {
        await click('[data-runtime-slot="pi"]');
        const form = document.querySelector('aside[aria-label="Add a runtime"]');
        assert.ok(form.querySelector("#local-runtime-name"));
        assert.match(form.textContent, /This computer/);
        assert.match(form.textContent, /Start/);
        assert.strictEqual(document.querySelector('aside[aria-label="Add device"]'), null);
        await click('aside button[aria-label="Close"]');
      };
      const remote = async (id: string, name: string) => {
        await click(`[data-runtime-slot="${id}"]`);
        const menu = document.querySelector('aside[aria-label="Add runtime"]');
        assert.ok(menu?.textContent.includes(name), `menu names ${name}`);
        assert.deepStrictEqual(Array.from(menu.querySelectorAll("[data-host-action]"),
          (action: any) => action.dataset.hostAction).sort(), ["connect", "install"]);
        assert.match(menu.textContent, /Connect existing runtime/);
        assert.strictEqual(menu.querySelector("button:disabled, select, [data-workspace-action]"), null);
        assert.strictEqual(document.querySelector(slotButtons), null);
      };
      await click(edit);
      await showLocal();
      await click("[data-workspace-add]");
      const setup = document.querySelector('aside[aria-label="Add device"]');
      assert.match(setup.textContent, /Workspace/);
      assert.match(setup.textContent, /Add computer by address/);
      assert.match(setup.textContent, /Connect existing runtime.*USB serial port/);
      assert.match(setup.textContent, /Install truST on a chip/);
      assert.doesNotMatch(setup.textContent, /Docker|coming soon|Add connection|Run a runtime/);
      assert.strictEqual(setup.querySelectorAll("button[data-workspace-action]").length, 3);
      assert.strictEqual(setup.querySelector("button:disabled"), null);
      assert.strictEqual(document.querySelector(slotButtons), null);
      await click('[data-workspace-action="connect"]');
      assert.ok(messages.some((m) => m.type === "listSerialPorts"));
      const port = document.querySelector("#runtime-port");
      await act(async () => {
        receive({ type: "serialPorts", ports: { items: [
          { label: "/dev/ttyACM1", description: "Espressif", endpoint: "serial:///dev/ttyACM1" },
        ] } });
      });
      assert.match(port.textContent, /Espressif/);
      await act(async () => {
        port.value = "serial:///dev/ttyACM1";
        port.dispatchEvent(new window.Event("change", { bubbles: true }));
      });
      assert.strictEqual(document.querySelector("#runtime-endpoint").value, "serial:///dev/ttyACM1");
      assert.ok(!messages.some((m) => m.type === "addHost"), "choosing a port must not contact the board");
      await click('aside button[aria-label="Close"]');
      await remote("bone", "BeagleBone");
      await click('aside button[aria-label="Close"]');
      await remote("builder", "Builder");
      await click('[data-host-action="connect"]');
      assert.match(document.querySelector('aside[aria-label="Connect existing runtime"]').textContent, /builder:2222/);
      await click('aside button[aria-label="Close"]');
      assert.strictEqual(document.querySelector('[data-id="builder"] strong').textContent, "Builder");
      assert.ok(document.querySelector('[data-id="builder"] [title="Builder · Linux x86_64"]'));
      assert.match(document.querySelector('[data-id="chip"]').textContent, /ESP32-C6 chip/);
      assert.match(document.querySelector('[data-id="esp"]').textContent, /4\.2 ms/);
      assert.ok(document.querySelector('[data-id="pi-a"] [title="simulator"] svg'));
      assert.ok(document.querySelector('[data-id="esp"] [title="chip"] svg'));
      // Re-sending an unchanged graph after adding the same host does not
      // trigger a DOM resize. Every replacement node must already have bounds.
      await act(async () => {
        receive({ type: "graph", graph: contextualFleet() });
      });
      separated(window.framesOnCanvas);
      await remote("bone", "BeagleBone");
      await click('[data-host-action="install"]');
      assert.strictEqual(document.querySelector(slotButtons), null);
      await click(edit);
      await remote("builder", "Builder");
      const reversed = contextualFleet();
      reversed.hosts.reverse();
      await act(async () => { receive({ type: "graph", graph: reversed }); });
      assert.match(document.querySelector('aside[aria-label="Add runtime"]').textContent, /Builder/);
      await click('[data-host-action="install"]');
      await act(async () => { receive({ type: "graph", graph: contextualFleet() }); });
      assert.match(document.querySelector('[data-id="a"]').textContent, /builder:5680/);
      assert.match(document.querySelector('[data-id="b"]').textContent, /builder:5681/);
      await click(edit);
      assert.strictEqual(document.querySelectorAll('[data-id="builder"] button, [data-id="pi"] button').length, 0);
      assert.deepStrictEqual(Array.from(document.querySelectorAll("[data-runtime-slot]"),
        (b: any) => b.dataset.runtimeSlot).sort(), ["bone", "builder", "pi"]);
      assert.strictEqual(document.querySelectorAll("[data-workspace-add]").length, 1);
      assert.strictEqual(document.querySelectorAll('[data-control-route]').length, 2);
      await showLocal();
      for (const [selector, action] of [
        ['[data-runtime-slot="bone"]', "Add runtime"], ['[data-runtime-slot="pi"]', "Add runtime"],
        ['[data-canvas-add="b"]', "Add connection"], ["[data-workspace-add]", "Add device"],
        ['[data-connection-add="line-b"]', "Add channels"],
      ]) {
        const button = document.querySelector(selector);
        assert.strictEqual(button.textContent.trim(), "+", selector);
        assert.ok(button.title.includes(action) && button.getAttribute("aria-label")?.includes(action), selector);
      }
      await click("[data-workspace-add]");
      await click('[data-workspace-action="install"]');
      await click("[data-workspace-add]");
      await click('[data-workspace-action="chip"]');
      assert.deepStrictEqual(Array.from(document.querySelectorAll("[data-canvas-add]"), (b: any) => b.dataset.canvasAdd),
        ["pi-a", "b"]);
      await click('[data-canvas-add="b"]');
      const picker = document.querySelector('aside[data-target-runtime-id="b"]');
      assert.match(picker.textContent, /Builder › Controller B.*Send and receive messages.*MQTT/);
      assert.doesNotMatch(picker.textContent, /Simulation|Discover|Install|Add computer/);
      assert.strictEqual(document.querySelector(slotButtons), null);
      const reordered = contextualFleet();
      reordered.hosts[1].runtimes.reverse();
      await act(async () => { receive({ type: "graph", graph: reordered }); });
      assert.match(document.querySelector('aside[data-target-runtime-id="b"]').textContent, /Builder › Controller B/);
      await click('aside button[aria-label="Close"]');
      await click('[data-canvas-add="pi-a"]');
      assert.match(document.querySelector('aside[data-target-runtime-id="pi-a"]').textContent, /This computer › Simulator.*Simulated plant/);
      assert.strictEqual(document.querySelector('[data-protocol="mqtt"]'), null);
      await click('aside button[aria-label="Close"]');
      assert.strictEqual(document.querySelector('[data-id="line-c"] button'), null, "same protocol, different permissions");
      await click('[data-id="line-b"] button[data-connection-add="line-b"]');
      const browse = messages.find((m) => m.type === "browseSymbols");
      assert.strictEqual(browse?.kind, "channels");
      assert.strictEqual((browse?.source as { connection: string }).connection, "line-b");
      await click('aside[aria-label="Browse tags"] button[aria-label="Close"]');
      await remote("builder", "Builder");
      await click('[data-host-action="connect"]');
      const connect = document.querySelector('aside[aria-label="Connect existing runtime"]');
      assert.match(connect.textContent, /builder:2222/);
      assert.match(connect.textContent, /forwarded address/);
      assert.doesNotMatch(connect.textContent, /serial:\/\//);
      const input = connect.querySelector("#runtime-endpoint");
      await act(async () => {
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")!.set!.call(input, "127.0.0.1:7777");
        input.dispatchEvent(new window.Event("input", { bubbles: true }));
      });
      await click('aside button.trust-button--primary');
      assert.deepStrictEqual(messages.filter((m) =>
        ["searchDevices", "dismissSearch", "searchHosts", "installHostRuntime", "installOverSsh", "addComputer", "installChip", "addHost"].includes(String(m.type))
      ), [
        { type: "searchDevices" },
        { type: "dismissSearch" },
        { type: "installHostRuntime", computerId: "saved-2" },
        { type: "installHostRuntime", computerId: "saved-1" },
        { type: "addComputer" },
        { type: "installChip" },
        { type: "addHost", computerId: "saved-1", endpoint: "127.0.0.1:7777", label: "", authToken: "" },
      ]);
      await act(async () => { receive({ type: "existingRuntimeAdded", ok: false }); });
      assert.strictEqual(document.querySelector("#runtime-endpoint").value, "127.0.0.1:7777");
      assert.match(document.querySelector('aside [role="alert"]').textContent, /try again/);
      await click('aside button.trust-button--primary');
      await act(async () => { receive({ type: "existingRuntimeAdded", ok: true }); });
      assert.strictEqual(document.querySelector("#runtime-endpoint"), null);
      assert.strictEqual(document.querySelector(slotButtons), null);
      // Stale top-level positions would let the BeagleBone expand over a neighbour.
      const graph = fleet();
      graph.hosts[2].runtimes = ["line", "oven", "fan"].map((id) => ({
        id, name: id, mode: "online", health: "connected", detail: "", endpoints: [],
      }));
      await act(async () => {
        window.dispatchEvent(new window.MessageEvent("message", { data: { type: "graph", graph } }));
      });
      assert.ok(document.querySelector('[data-id="fan"]'));
      assert.strictEqual(document.querySelector(keySelector), null, "an unlinked fleet needs no wire key");
      separated(window.framesOnCanvas);
      // A peer can use the same schema as the selected target. Keep its
      // settings visible without offering Test or Edit on the other runtime.
      graph.hosts[2].runtimes[0].endpoints.push({
        id: "peer-meter", kind: "device", protocol: "modbus_tcp", protocolName: "Modbus TCP",
        name: "Remote meter", health: "connected", detail: "", project: false,
        draft: false, stateWord: "Connected", hoverText: "Remote meter",
        summary: [{ label: "Device address", value: "meter:502", wide: false }],
      });
      await act(async () => {
        receive({ type: "meta", schema: { protocols: [{ id: "modbus_tcp", actions: ["edit"], supports_test: true }] }, reachable: true });
        receive({ type: "graph", graph: { ...graph } });
      });
      await click('[data-id="peer-meter"]');
      const meter = document.querySelector('aside[aria-label="Node summary"]');
      assert.match(meter.textContent, /meter:502/);
      assert.doesNotMatch(meter.textContent, /Edit settings|Test/);
      const show = Array.from(meter.querySelectorAll("button")).find((b: any) => b.textContent === "Show runtime") as HTMLButtonElement;
      assert.ok(show);
      await act(async () => { show.click(); });
      assert.match(document.querySelector("aside").textContent, /line/);
      await click('aside button[aria-label="Close"]');
      // A chip that answered only status reports its GPIO driver without
      // exposing the editable actions of a configured GPIO connection.
      graph.hosts[3].runtimes[0].endpoints.push({
        id: "gpio-status", kind: "driver", protocol: "gpio", protocolName: "GPIO",
        role: "owned_driver", roleCaption: "Driver", roleWord: "I/O", name: "Pins",
        health: "unknown", draft: false, stateWord: "Unknown", detail: "", hoverText: "",
        summary: [{ label: "Driver", value: "GPIO", wide: false }],
      });
      await act(async () => {
        const schema = { protocols: [{ id: "gpio", actions: ["browse_symbols"], supports_test: true }] };
        window.dispatchEvent(new window.MessageEvent("message", { data: { type: "meta", schema, reachable: true } }));
        window.dispatchEvent(new window.MessageEvent("message", { data: { type: "graph", graph: { ...graph } } }));
      });
      await click('[data-id="gpio-status"]');
      const inspector = document.querySelector('aside[aria-label="Node summary"]');
      assert.match(inspector.textContent, /GPIO/);
      assert.match(inspector.textContent, /ESP32/);
      assert.strictEqual(header.querySelector("[data-canvas-add]"), null, "a driver never offers the global add shortcut");
      assert.deepStrictEqual(Array.from(inspector.querySelectorAll("footer button"), (b: any) => b.textContent), ["Focus"]);
      await click('aside button[aria-label="Close"]');
      await click('[data-id="gpio-status"]');
      await click('header button[title="Filter connections by protocol"]');
      assert.strictEqual(document.querySelector('aside[aria-label="Node summary"]'), null);
      await click('header button[title="Filter connections by protocol"]');
      await click('[data-id="gpio-status"]');
      await click(search);
      assert.strictEqual(document.querySelector('aside[aria-label="Node summary"]'), null);
      await click('[aria-label="Discovered devices"] button:last-child');
      const empty = fleet();
      empty.hosts[0].runtimes = [];
      await act(async () => {
        window.dispatchEvent(new window.MessageEvent("message", { data: { type: "graph", graph: empty } }));
      });
      await click(edit);
      await showLocal();
      // The label alone cannot authorize a local setup button.
      const noLocal = fleet();
      delete noLocal.hosts[0].localSetup;
      await act(async () => {
        window.dispatchEvent(new window.MessageEvent("message", { data: { type: "graph", graph: noLocal } }));
      });
      assert.strictEqual(document.querySelector('[data-id="pi"] button'), null);
      assert.strictEqual(document.querySelector('[data-runtime-slot="pi"]'), null);
      await click(edit);
      await act(async () => { receive({ type: "graph", graph: discoveryGraph() }); });
      assert.ok(document.querySelector(keySelector), "program links without control routes also need a key");
      assert.strictEqual(window.framesOnCanvas.filter((node: Frame) => node.hidden).length, 1);
      assert.strictEqual(window.manualFit.includeHiddenNodes, true);
      await act(async () => {
        window.dispatchEvent(new window.Event("resize"));
        await new Promise((resolve) => setTimeout(resolve, 150));
      });
      assert.strictEqual(window.autoFit.includeHiddenNodes, true);
    }));

  test("independent_runtime_slots use each program's catalog and keep live and saved actions on that owner", () =>
    withCanvas(async ({ document, window, messages, click, receive }) => {
      const graph = contextualFleet();
      const [pi, builder, , chip] = graph.hosts;
      graph.defaultRuntimeId = "pi-a";
      pi.runtimes[0].runTarget = true;
      Object.assign(pi.runtimes[1], { managed: true, managedName: "Sort", health: "stopped", attached: false });
      const endpoint = builder.runtimes[1].endpoints[0];
      pi.runtimes[1].endpoints = [{ ...endpoint, id: "sort-bus", name: "Sort bus" }];
      builder.runtimes[0].endpoints = [{ ...endpoint, id: "a-ua", protocol: "opcua", protocolName: "OPC UA", name: "Peer UA" }];
      chip.runtimes[0].endpoints = [{ ...endpoint, id: "pins", kind: "driver", protocol: "gpio", name: "Pins", project: false }];
      const reason = "This controller reports status only. Connect to a runtime with a communication catalog to configure devices.";
      graph.editUnavailable = { esp: reason };
      const groups = (protocol: string) => [{ label: "Devices", advanced: false,
        entries: [{ protocol, title: protocol.toUpperCase(), purpose: "", badge: "I/O" }] }];
      graph.addOptions = {
        ...graph.addOptions,
        "pi-b": { destination: "This computer › Sort", schema: catalog("ethercat"), groups: groups("ethercat"),
          menu: true, reachable: false, can_save: true, plant: false, connections: { "sort-bus": "Add channels" } },
        a: { destination: "Builder › Controller A", schema: catalog("opcua"), groups: groups("opcua"),
          menu: true, reachable: true, can_save: false, plant: false, connections: {} },
      };
      const show = (next: NCGraph) => act(async () => { receive({ type: "graph", graph: next }); });
      await act(async () => { receive({ type: "meta", schema: catalog("gpio"), reachable: false }); });
      await show(graph);
      assert.strictEqual(document.querySelector("[data-edit-unavailable]"), null);
      await click("[data-canvas-edit]");
      editCells(window.framesOnCanvas);
      assert.deepStrictEqual(Array.from(document.querySelectorAll("[data-canvas-add]"), (el: any) => el.dataset.canvasAdd).sort(),
        ["a", "b", "pi-a", "pi-b"]);
      assert.strictEqual(document.querySelector('[data-id="esp"] [data-edit-unavailable]').textContent, reason);
      assert.ok(document.querySelector('[data-connection-add="sort-bus"]'));
      assert.strictEqual(document.querySelector('[data-connection-add="a-ua"]'), null);
      const button = (label: string) => Array.from(document.querySelectorAll("aside button"))
        .find((el: any) => el.textContent === label) as HTMLButtonElement | undefined;
      const press = async (label: string) => {
        const el = button(label);
        assert.ok(el && !el.disabled, label);
        await act(async () => { el.click(); });
        await act(async () => { receive({ type: "formAnswered" }); });
      };
      const close = () => click('aside button[aria-label="Close"]');
      const open = async (id: string, protocol: string, name: string) => {
        await click(`[data-canvas-add="${id}"]`);
        assert.deepStrictEqual(Array.from(document.querySelectorAll("aside [data-protocol]"), (el: any) => el.dataset.protocol), [protocol]);
        await click(`aside [data-protocol="${protocol}"]`);
        const pane = document.querySelector(`aside[data-form-runtime-id="${id}"]`);
        assert.ok(pane.textContent.includes(name));
        assert.strictEqual(pane.querySelector("input").value, protocol + "-address");
      };
      await open("pi-b", "ethercat", "This computer › Sort");
      assert.ok(!button("Test") && !button("Apply to running runtime"));
      await press("Save");
      await close();
      await open("a", "opcua", "Builder › Controller A");
      assert.ok(!button("Save"));
      await press("Test");
      await press("Apply to running runtime");
      const changed = { ...graph, addOptions: { ...graph.addOptions, a: graph.addOptions.b } };
      await show(changed);
      assert.match(document.querySelector("aside").textContent, /no longer available/);
      await show(graph);
      assert.strictEqual(document.querySelector("aside footer"), null, "restoring a catalog cannot rebind the withdrawn form");
      await close();
      await click('[data-id="a-ua"]');
      assert.ok(!button("Choose globals"));
      await press("Edit settings");
      assert.ok(!button("Save") && !button("Remove") && !button("Disable"));
      await press("Apply to running runtime");
      await close();
      await click('[data-id="sort-bus"]');
      assert.ok(button("Browse channels"));
      await press("Edit settings");
      assert.ok(!button("Test") && !button("Apply to running runtime"));
      await press("Save");
      assert.deepStrictEqual(messages.filter(m => String(m.type).startsWith("comm"))
        .map(m => [m.type, m.protocol, m.runtimeId ?? m.connection]), [
        ["commSave", "ethercat", "pi-b"], ["commTest", "opcua", "a"], ["commApplyLive", "opcua", "a"],
        ["commApplyLive", "opcua", "a-ua"], ["commSave", "ethercat", "sort-bus"],
      ]);
      assert.ok(!messages.some(m => ["setAsRunTarget", "runtimeConnect", "runtimeDisconnect"].includes(String(m.type))));
      assert.ok(document.querySelector('[data-id="pi-a"] [title="Selected run target"]'));
    }));

  test("device_preview streams cards and source details, switches prefills and dismisses without adopting a runtime", () =>
    withCanvas(async ({ document, window, messages, click, receive }) => {
      const search = "header [data-search-devices]";
      const preview = 'section[aria-label="Discovered devices"]';
      const card = (name: string) => `[data-discovery-card][aria-label="${name}"]`;
      const usb = {
        id: "usb1", label: "ESP32", address: "/dev/ttyACM1", via: "USB serial",
        protocols: ["Serial"], note: "Port only", actions: [
          { kind: "connect", label: "Connect", endpoint: "serial:///dev/ttyACM1" },
        ],
      };
      const bone = {
        id: "bone2", label: "BeagleBone Black", address: "192.168.7.3", via: "USB network",
        protocols: ["SSH", "truST runtime"], details: ["SSH · Network scan · Confirmed"], seenMs: 1800000000000,
        actions: [
          { kind: "computer", label: "Add host", ssh: "192.168.7.3:22" },
          { kind: "connect", label: "Connect", endpoint: "tcp://192.168.7.3:9900" },
        ],
      };
      const services = {
        id: "field", label: "Cell gateway", address: "192.168.7.4", via: "Ethernet",
        protocols: ["MQTT", "Modbus TCP"],
        actions: [
          { kind: "service", label: "Add MQTT", runtimeId: "b",
            candidate: { protocol: "mqtt", params: { address: "192.168.7.4:1883" } } },
          { kind: "service", label: "Add Modbus", runtimeId: "b",
            candidate: { protocol: "modbus_tcp", params: { address: "192.168.7.4:502" } } },
        ],
      };
      const saved = { ...bone, actions: [], note: "Already on canvas" };
      const stream = (running: boolean, cards: object[]) => act(async () => {
        receive({ type: "deviceSearchResults", running, result: { cards, sources: [
          { label: "Computers", status: running ? "searching" : "1 found" },
          { label: "Bluetooth", status: "skipped · No adapter" },
        ] } });
      });
      const original = window.framesOnCanvas.map((n: Frame) => n.id);
      await click(search);
      await stream(true, [usb]);
      assert.strictEqual(document.querySelector(search).disabled, true);
      assert.match(document.querySelector(card("ESP32")).textContent, /USB serial.*ttyACM1.*Port only/);
      await click(preview + " > details > summary");
      assert.match(document.querySelector(preview + " dl").textContent, /Computerssearching/);
      await stream(false, [usb, bone, services]);
      assert.strictEqual(document.querySelector(search).disabled, false);
      assert.strictEqual(document.querySelectorAll("[data-discovery-card]").length, 3);
      assert.match(document.querySelector(preview + " dl").textContent, /Computers1 found.*Bluetoothskipped · No adapter/);
      await click(card("BeagleBone Black") + " summary");
      assert.match(document.querySelector(card("BeagleBone Black")).textContent,
        /USB network.*192\.168\.7\.3.*SSH · truST runtime.*Network scan · Confirmed.*Last seen/);
      assert.deepStrictEqual(window.framesOnCanvas.map((n: Frame) => n.id), original, "search keeps the saved canvas");
      await click(card("ESP32") + " button");
      assert.strictEqual(document.querySelector("#runtime-endpoint").value, "serial:///dev/ttyACM1");
      assert.strictEqual(document.querySelector("#runtime-name").value, "ESP32");
      await click(card("BeagleBone Black") + " button:last-child");
      assert.strictEqual(document.querySelector("#runtime-endpoint").value, "tcp://192.168.7.3:9900");
      assert.strictEqual(document.querySelector("#runtime-name").value, "BeagleBone Black");
      assert.strictEqual(document.querySelector("#runtime-port"), null);
      await act(async () => {
        const protocols = ["mqtt", "modbus_tcp"].map((id) => ({
          id, title: id === "mqtt" ? "MQTT" : "Modbus TCP", actions: ["add"],
          fields: [{ id: "address", type: "string", label: "Address" }],
        }));
        receive({ type: "meta", schema: { protocols } });
      });
      for (const [selector, protocol, address] of [
        ["button:first-child", "mqtt", "192.168.7.4:1883"],
        ["button:last-child", "modbus_tcp", "192.168.7.4:502"],
      ]) {
        await click(card("Cell gateway") + " " + selector);
        const form = document.querySelector('aside[aria-label="Add device"]');
        assert.strictEqual(document.querySelector("#runtime-endpoint"), null);
        assert.match(form.textContent, /Builder › Controller B/);
        assert.strictEqual(form.querySelector("select").value, protocol);
        assert.strictEqual(form.querySelector("input").value, address);
      }
      await click('aside button[aria-label="Close"]');
      assert.ok(!messages.some(({ type }) => ["addComputer", "addHost", "commSave", "commApplyLive", "listSerialPorts"].includes(String(type))));
      await click(card("BeagleBone Black") + " button:first-child");
      assert.deepStrictEqual(messages.filter(({ type }) => type === "addComputer"), [
        { type: "addComputer", name: "BeagleBone Black", ssh: "192.168.7.3:22" },
      ]);
      await stream(false, [usb, saved, services]);
      assert.match(document.querySelector(card("BeagleBone Black")).textContent, /Already on canvas/);
      assert.strictEqual(document.querySelector(card("BeagleBone Black") + " button"), null);
      await click(preview + " > div:first-child button:last-child");
      await stream(false, [bone]);
      assert.strictEqual(document.querySelector(preview), null, "late replies cannot reopen dismissed results");
      await click(search);
      await stream(true, [usb]);
      assert.strictEqual(document.querySelectorAll("[data-discovery-card]").length, 1);
      await click(preview + " > div:first-child button:last-child");
      assert.deepStrictEqual(messages.filter(({ type }) => type === "dismissSearch" || type === "searchDevices"),
        [{ type: "searchDevices" }, { type: "dismissSearch" }, { type: "searchDevices" }, { type: "dismissSearch" }]);
      assert.ok(!messages.some(({ type }) => ["addHost", "installHostRuntime", "installChip"].includes(String(type))));
    }));

  test("Fit includes the final discovery label below the Pi and ESP32 without adding a visible item", () => {
    for (const edit of [false, true]) {
      const { nodes, edges } = buildGraph(discoveryGraph(), undefined, edit);
      assert.strictEqual(edges.length, 4);
      const lanes = edges.map((edge) => Number(edge.data?.centerY));
      assert.strictEqual(new Set(lanes).size, 4);
      const bounds = wireBounds(nodes, edges);
      assert.ok(bounds?.hidden);
      assert.ok(bounds.position.y >= Math.max(...lanes) + 10, "the whole label must clear the bottom of Fit");
      assert.ok(bounds.position.y < Math.max(...lanes) + 20, "avoid unused space below the last label");
      assert.strictEqual(wireBounds(nodes, []), undefined);
      const single = wireBounds(nodes, edges.slice(0, 1));
      assert.ok(single && single.position.y < bounds.position.y, "edge-only updates must adjust Fit");
    }
  });

  test("contextual_edit_slots cancels removed destinations and Done restores unchanged inventory", () =>
    withCanvas(async ({ document, window, messages, click, receive }) => {
      const toggle = "header [data-canvas-edit]";
      const snapshot = () => window.framesOnCanvas.filter((n: Frame) => n.type !== "slot")
        .map((n: Frame) => [n.id, n.parentId]);
      const inventory = snapshot();
      assert.strictEqual(document.querySelector(slotButtons), null);
      await click(toggle);
      await click('[data-runtime-slot="builder"]');
      assert.ok(document.querySelector('[data-host-action="install"]'));
      const removed = contextualFleet();
      removed.hosts.splice(1, 1);
      await act(async () => { receive({ type: "graph", graph: removed }); });
      assert.strictEqual(document.querySelector("[data-host-action]"), null, "removed host cannot receive an action");
      await act(async () => { receive({ type: "graph", graph: contextualFleet() }); });
      assert.strictEqual(document.querySelector("[data-host-action]"), null, "returning host cannot reopen a stale request");
      await click('[data-canvas-add="b"]');
      const changed = contextualFleet();
      changed.addOptions = {};
      await act(async () => { receive({ type: "graph", graph: changed }); });
      assert.strictEqual(document.querySelector("[data-target-runtime-id]"), null, "withdrawn protocol menu closes");
      await click(toggle);
      assert.deepStrictEqual(snapshot(), inventory);
      assert.strictEqual(document.querySelector(slotButtons), null);
      await click(toggle);
      await click('[data-runtime-slot="bone"]');
      await click(toggle);
      assert.strictEqual(document.querySelector("[data-host-action]"), null);
      assert.strictEqual(document.querySelector(slotButtons), null);
      assert.deepStrictEqual(snapshot(), inventory);
      assert.ok(!messages.some(({ type }) => ["installHostRuntime", "addHost", "addComputer", "commSave"].includes(String(type))));
    }));

  test("contextual_edit_slots keeps workspace, runtime and per-connection additions at their exact destinations", () => {
    const graph = contextualFleet();
    const normal = buildGraph(graph);
    assert.ok(normal.nodes.every((node) => node.type !== "slot" && !node.data.addLabel));
    const drawing = buildGraph(graph, undefined, true);
    editCells(drawing.nodes);
    const node = (id: string) => drawing.nodes.find((item) => item.id === id)!;
    assert.deepStrictEqual(Object.fromEntries(drawing.nodes.filter((n) => n.type === "slot").map((n) => [n.id, n.data.slot])), {
      "slot:rt:pi": { add: "runtime", targetId: "pi" },
      "slot:rt:builder": { add: "runtime", targetId: "builder", computerId: "saved-1", computerAddress: "builder:2222" },
      "slot:rt:bone": { add: "runtime", targetId: "bone", computerId: "saved-2", computerAddress: "192.168.7.2" },
      "slot:add:pi-a": { add: "device", targetId: "pi-a" },
      "slot:add:b": { add: "device", targetId: "b" },
      "slot:workspace": { add: "setup" },
    });
    assert.strictEqual(node("slot:workspace").parentId, undefined);
    assert.strictEqual(node("slot:rt:bone").parentId, "bone");
    assert.strictEqual(node("slot:rt:bone").position.y, node("slot:rt:builder").position.y);
    assert.strictEqual(node("slot:add:pi-a").parentId, "pi-a", "empty runtime has a first device position");
    assert.strictEqual(node("pi-a").data.plantSimulationSupported, true);
    assert.strictEqual(node("b").data.plantSimulationSupported, false);
    assert.strictEqual(node("a").data.headerSlotWidth, undefined, "an ineligible runtime retains its full title");
    assert.strictEqual(node("line-b").data.addLabel, "Add channels");
    assert.strictEqual(node("line-c").data.addLabel, undefined);
    assert.ok(Number(node("line-b").height) >= Number(node("line-c").height) + 22,
      "the endpoint reserves a button row without overlapping its role or outgoing lead");
    graph.addOptions = { b: {
      menu: false, plant: false, destination: "Builder › Controller B", groups: [], connections: { "line-b": "Add channels" },
    } };
    const channelsOnly = buildGraph(graph, undefined, true);
    assert.ok(!channelsOnly.nodes.some((n) => n.id === "slot:add:b"), "never open an empty runtime menu");
    assert.strictEqual(channelsOnly.nodes.find((n) => n.id === "line-b")?.data.addLabel, "Add channels");
    const noCatalog = buildGraph(fleet(true), undefined, true);
    assert.deepStrictEqual(noCatalog.nodes.filter((n) => n.type === "slot").map((n) => n.id).sort(),
      ["slot:rt:bone", "slot:rt:builder", "slot:rt:pi", "slot:workspace"]);
  });

  test("local setup and control routes stay separate from the program and avoid all frames in both views", () => {
    const graph = fleet(true);
    const [pi, builder, bone] = graph.hosts;
    bone.runtimes = [{ ...pi.runtimes[0], id: "pump", controlAddress: "192.168.7.2:9901" }];
    bone.controlRoute = { from: "pi", label: "TLS", state: "Offline", established: false, tone: "error" };
    for (const rt of [...pi.runtimes, ...builder.runtimes]) {
      rt.endpoints = [{
        id: rt.id + "-mesh", protocol: "mesh", name: "Mixing", kind: "peer",
        health: "connected", detail: "", draft: false, stateWord: "Connected", hoverText: "Connected",
      }];
    }
    graph.meshBus = {
      id: "bus:mesh", label: "Mesh fabric", draft: false,
      drops: ["pi-a-mesh", "pi-b-mesh", "a-mesh"].map((item) => ({
        item, proven: true, tone: "neutral" as const,
      })),
    };
    for (const edit of [false, true]) {
      const { nodes, edges } = buildGraph(graph, undefined, edit);
      separated(nodes);
      const node = (id: string) => nodes.find((item) => item.id === id)!;
      assert.strictEqual(node("pi").data.localSetup, true);
      assert.ok(!node("chip").data.localSetup && !node("builder").data.localSetup);
      assert.strictEqual(node("builder").data.computerId, "saved-1");
      assert.strictEqual(node("builder").data.computerAddress, "builder:2222");
      assert.strictEqual(node("slot:rt:builder")?.parentId, edit ? "builder" : undefined);
      assert.strictEqual(node("pi").position.y, node("builder").position.y);
      const controls = nodes.filter((item) => item.type === "control");
      assert.deepStrictEqual(controls.map((item) => item.data.to), ["bone", "chip", "builder"]);
      assert.deepStrictEqual(controls[0].data.route, {
        from: "pi", label: "TLS", state: "Offline", established: false, tone: "error",
      });
      for (const caption of controls) {
        assert.ok(caption.position.y > node("bone").position.y + Number(node("bone").height));
        assert.ok(caption.position.y + Number(caption.height) < node("pi").position.y);
      }
      assert.strictEqual(edges.length, 3, "the only program edges are the three reported mesh drops");
      assert.ok(edges.every((edge) => edge.target === "bus:mesh"));
      const data = node("bus:mesh").data;
      const handles = data.handles as Array<{ x: number }>;
      assert.ok(handles.every((item) => Math.abs(item.x - Number(data.labelX)) >= 48),
        "a disappearing member must not leave the mesh caption on top of a drop");
      const pair = { ...graph, hosts: [pi, bone], meshBus: undefined };
      const sideBySide = buildGraph(pair, undefined, edit);
      separated(sideBySide.nodes);
      if (edit) editCells(sideBySide.nodes);
      assert.strictEqual(sideBySide.nodes.filter((item) => item.type === "control").length, 1);
      assert.strictEqual(sideBySide.edges.length, 0);
    }
  });

  test("contextual_edit_slots fit the dense four-host fleet without covering mesh leads", () => {
    const graph = fleet();
    const [pi, builder, bone, chip] = graph.hosts;
    const endpoint = (id: string, protocol: string) => ({
      id, protocol, name: id, kind: "field", health: "connected",
      draft: false, stateWord: "Connected", detail: "", hoverText: "",
    });
    for (const rt of [...pi.runtimes, ...builder.runtimes]) {
      rt.endpoints = [endpoint(rt.id + "-io", "simulated"), endpoint(rt.id + "-mesh", "mesh")];
    }
    bone.runtimes = [{
      ...chip.runtimes[0], id: "pump",
      endpoints: ["simulated", "web", "discovery"].map((p) => endpoint(p, p)),
    }];
    chip.runtimes[0].endpoints = [endpoint("pins", "gpio")];
    graph.addOptions = Object.fromEntries(graph.hosts.flatMap((host) => host.runtimes.map((rt) => [
      rt.id, {
        menu: true, destination: host.hostname + " › " + rt.name, plant: false, connections: {},
        groups: [{ label: "Devices and I/O", advanced: false, entries: [
          { protocol: "gpio", title: "GPIO", badge: "GPIO", purpose: "Configure pins." },
        ] }],
      },
    ])));
    graph.meshBus = {
      id: "bus:mesh", label: "Mesh fabric", draft: false,
      drops: ["pi-a-mesh", "pi-b-mesh", "a-mesh", "b-mesh"].map((item) => ({
        item, proven: true, tone: "neutral" as const,
      })),
    };
    const normal = buildGraph(graph);
    const edit = buildGraph(graph, undefined, true);
    editCells(edit.nodes);
    const node = (id: string) => edit.nodes.find((item) => item.id === id)!;
    for (const host of graph.hosts) {
      const slot = node(`slot:rt:${host.id}`);
      assert.strictEqual(slot?.parentId, host.id === "chip" ? undefined : host.id);
      for (const rt of host.runtimes) {
        const add = node(`slot:add:${rt.id}`);
        assert.strictEqual(add.parentId, rt.id);
        for (const ep of rt.endpoints) {
          if (ep.protocol !== "mesh") continue;
          const port = node(ep.id);
          const x = port.position.x + Number(port.width) / 2;
          assert.ok(x < add.position.x || x > add.position.x + Number(add.width)
            || add.position.y + Number(add.height) <= port.position.y, ep.id + " has an unobstructed wire");
        }
      }
    }
    assert.strictEqual(node("slot:workspace").parentId, undefined);
    assert.deepStrictEqual(edit.edges.map((item) => [item.source, item.target]),
      normal.edges.map((item) => [item.source, item.target]));
    assert.strictEqual(edit.edges.length, 4);
  });

  test("a simulator fits above two linked Pi runtimes while all four mesh ports face the bus", () => {
    const graph = fleet();
    const endpoint = (id: string, protocol: string) => ({
      id, protocol, kind: "field", name: id, health: "connected",
      draft: false, detail: "", stateWord: "Connected", hoverText: "",
    });
    const [pi, builder, bone, chip] = graph.hosts;
    pi.runtimes[0].endpoints = ["simulated", "web", "discovery"].map((p) => endpoint(p, p));
    pi.runtimes.push({ ...pi.runtimes[1], id: "pi-c" });
    for (const rt of [...pi.runtimes.slice(1), ...builder.runtimes]) {
      rt.endpoints = [endpoint(rt.id + "-io", "simulated"), endpoint(rt.id + "-mesh", "mesh")];
    }
    graph.meshBus = {
      id: "bus:mesh", label: "Mesh fabric", draft: false,
      drops: ["pi-b-mesh", "pi-c-mesh", "a-mesh", "b-mesh"].map((item) => ({
        item, proven: true, tone: "neutral" as const,
      })),
    };
    bone.runtimes = [{ ...chip.runtimes[0], id: "pump", endpoints: [endpoint("io", "simulated")] }];
    chip.runtimes[0].endpoints = [endpoint("pins", "gpio")];
    const { nodes } = buildGraph(graph);
    separated(nodes);
    const card = (id: string) => nodes.find((node) => node.id === id)!;
    assert.ok(card("pi-a").position.y < card("pi-b").position.y);
    assert.strictEqual(card("pi-b").position.y, card("pi-c").position.y);
    assert.strictEqual(card("a").position.y, card("b").position.y);
    const bottom = (id: string) => card(id).position.y + Number(card(id).height);
    assert.strictEqual(bottom("pi"), bottom("builder"));
    assert.ok(bottom("chip") < card("builder").position.y);
    assert.ok(bottom("bone") < card("builder").position.y);
    assert.ok(bottom("builder") < card("bus:mesh").position.y);
    const hosts = nodes.filter((node) => node.type === "host");
    const rightEdge = Math.max(...hosts.map((node) => node.position.x + Number(node.width)));
    assert.ok(rightEdge <= 1280, "fit keeps the four-host fleet within the reference width");
  });

  test("a mesh-named port has no inferred fabric, and a projected drop uses the server's tone and proof", () => {
    const graph = fleet();
    graph.hosts[0].runtimes[0].endpoints = [{
      id: "port", kind: "peer", protocol: "mesh", name: "Cell", health: "connected",
      draft: false, stateWord: "Connected", detail: "", hoverText: "Connected",
    }];
    assert.ok(!buildGraph(graph).nodes.some((node) => node.type === "bus"));
    graph.meshBus = {
      id: "cell-bus", draft: true, label: "Workshop",
      drops: [{ item: "port", proven: false, tone: "muted", hover_text: "Waiting for peers" }],
    };
    const { nodes, edges } = buildGraph(graph);
    const bus = nodes.find((node) => node.id === "cell-bus")!;
    assert.strictEqual(bus.data.label, "Workshop");
    assert.strictEqual(bus.data.draft, true);
    assert.strictEqual(edges[0].target, "cell-bus");
    assert.strictEqual(edges[0].data?.dashed, true);
    assert.strictEqual(edges[0].data?.color, bus.data.color);
    assert.strictEqual(edges[0].data?.hoverText, "Waiting for peers");
  });

  test("Pi and builder runtimes stay side by side in distinct frames beside the linked BeagleBone and ESP32", () => {
    const graph = fleet();
    const pair = { ...graph, hosts: [graph.hosts[0], graph.hosts[2]] };
    const { nodes: small, edges } = buildGraph(pair);
    assert.strictEqual(edges.length, 0, "an empty host cannot introduce a connection");
    const pi = small.find((node) => node.id === "pi")!;
    const bone = small.find((node) => node.id === "bone")!;
    assert.strictEqual(bone.position.y, pi.position.y);
    assert.ok(bone.position.x >= pi.position.x + Number(pi.style?.width));
    const endpoint = {
      kind: "field", protocol: "modbus_tcp", health: "connected", detail: "",
      draft: false, stateWord: "Connected", hoverText: "",
    };
    graph.hosts[2].runtimes.push({
      id: "pump", name: "Pump", mode: "online", health: "connected", detail: "",
      endpoints: [{ ...endpoint, id: "source", name: "Client" }],
    });
    graph.hosts[3].runtimes[0].endpoints.push({ ...endpoint, id: "sink", name: "Server" });
    graph.links.push({
      id: "wire", from: "source", to: "sink", protocol: "modbus_tcp", role: "client",
      status: "connected", proven: true, tone: "ok", secure: false, arrow: "to",
    });
    for (const edit of [false, true]) {
      const drawn = buildGraph(graph, undefined, edit);
      const node = (id: string) => drawn.nodes.find((item) => item.id === id)!;
      separated(drawn.nodes);
      for (const [left, right, owner] of [["pi-a", "pi-b", "pi"], ["a", "b", "builder"]]) {
        assert.strictEqual(node(left).parentId, owner);
        assert.strictEqual(node(right).parentId, owner);
        assert.strictEqual(node(left).position.y, node(right).position.y);
      }
      assert.strictEqual(node("source").parentId, "pump");
      assert.strictEqual(node("pump").parentId, "bone");
      assert.strictEqual(node("sink").parentId, "esp");
      assert.strictEqual(node("esp").parentId, "chip");
      assert.strictEqual(node("chip").position.y, node("bone").position.y);
      assert.ok(node("chip").position.y > node("pi").position.y, "keep wired hosts next to their routing channel");
      assert.deepStrictEqual(drawn.edges.map((edge) => [edge.source, edge.target]), [["source", "sink"]]);
      assert.ok(drawn.edges[0].markerEnd);
      if (edit) {
        assert.strictEqual(node("slot:rt:chip"), undefined);
        editCells(drawn.nodes);
        assert.strictEqual(node("slot:rt:pi").parentId, "pi");
        assert.strictEqual(node("slot:rt:bone").parentId, "bone");
        assert.strictEqual(node("pi").data.localSetup, true);
        assert.strictEqual(node("bone").data.computerId, "saved-2");
        assert.strictEqual(node("bone").data.computerAddress, "192.168.7.2");
      }
    }
  });

  // §§5.7, 5.13. In particular a cloud policy over mesh starts on the
  // runtime itself. Folding it into the mesh bus would lose both its ends.
  test("mixed controllers retain their field I/O, services and connections, with only mesh peers on the fabric", () => {
    const graph = fleet();
    const controller = graph.hosts[1].runtimes[0];
    const protocols = [
      "modbus_tcp", "modbus_rtu", "ethercat", "gpio", "simulated", "loopback", "analog", "can", "counter",
      "pwm", "opcua_client", "ads", "opcua", "ads_server", "mqtt", "mesh", "openot", "realtime_t0",
      "runtime_cloud", "discovery", "web", "service", "tcp", "tcp_server", "udp", "future_driver",
    ];
    controller.endpoints = protocols.map((protocol) => ({
      id: protocol, protocol, protocolName: protocol === "gpio" ? "GPIO" : protocol,
      name: `Connection ${protocol}`, kind: "field", health: "connected", detail: "",
      draft: false, stateWord: "Connected", hoverText: "",
    }));
    controller.endpoints[2].children = [
      { id: "coupler", kind: "field_slave", name: "Coupler", slot: 1 },
      { id: "input", kind: "field_slave", name: "Inputs", slot: 2 },
    ];
    graph.external = [
      { id: "peer", name: "Pump", kind: "peer" },
      { id: "wan", name: "WAN", kind: "peer" },
      { id: "broker", name: "Plant A", kind: "broker" },
    ];
    const policy = { role: "peer", status: "configured_policy", proven: false, tone: "neutral", secure: true } as const;
    graph.links = [
      { ...policy, id: "cloud", from: "a", to: "wan", protocol: "zenoh", protocolName: "Zenoh" },
      { ...policy, id: "over-mesh", from: "a", to: "esp", protocol: "mesh", protocolName: "Mesh" },
      { ...policy, id: "publish", from: "mqtt", to: "broker", protocol: "mqtt", protocolName: "MQTT" },
      { ...policy, id: "drop", from: "mesh", to: "peer", protocol: "mesh", protocolName: "Mesh",
        status: "connected", proven: true, tone: "ok", arrow: "to" },
    ];
    graph.meshBus = {
      id: "bus:mesh", draft: false,
      drops: [
        { item: "mesh", proven: true, tone: "neutral" },
        { item: "peer", proven: true, tone: "neutral", hover_text: "Connected" },
      ],
    };
    const { nodes, edges } = buildGraph(graph);
    separated(nodes);
    const ports = nodes.filter((node) => node.parentId === "a" && node.type === "endpoint");
    assert.deepStrictEqual(ports.map((node) => node.id), protocols);
    const port = (id: string) => ports.find((node) => node.id === id)!;
    assert.strictEqual(port("gpio").data.protocolName, "GPIO");
    assert.strictEqual(port("gpio").data.name, "Connection gpio");
    assert.ok(Number(port("ethercat").style?.height) > Number(port("gpio").style?.height));
    const bottom = Math.max(...ports.map((node) => node.position.y));
    assert.ok(bottom > port("gpio").position.y, "long strips wrap within the runtime");
    assert.strictEqual(port("mqtt").position.y, bottom);
    assert.strictEqual(port("mesh").position.y, bottom);
    const edge = (id: string) => edges.find((item) => item.id === id)!;
    assert.strictEqual(edges.length, 5, "four reported links and the mesh port drop");
    assert.strictEqual(wireBounds(nodes, edges), undefined, "a bus and external row already frame the wires");
    assert.deepStrictEqual([edge("cloud").source, edge("cloud").target], ["a", "wan"]);
    assert.deepStrictEqual([edge("over-mesh").source, edge("over-mesh").target], ["a", "esp"]);
    assert.strictEqual(edge("cloud").data?.protocolName, "Zenoh");
    assert.strictEqual(edge("cloud").data?.secure, true);
    assert.strictEqual(edge("cloud").data?.dashed, true);
    assert.strictEqual(edge("over-mesh").data?.dashed, true);
    assert.strictEqual(edge("drop").data?.dashed, false);
    assert.strictEqual(edge("drop").target, "bus:mesh");
    assert.strictEqual(edge("mesh-mesh").target, "bus:mesh");
    assert.strictEqual(edge("publish").target, "broker");
    assert.ok(edge("drop").markerStart, "arrow points to the peer below the bus");
  });
});
