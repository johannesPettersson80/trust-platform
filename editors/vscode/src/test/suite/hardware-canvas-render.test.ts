import * as assert from "assert";
import { execFileSync } from "child_process";
import * as path from "path";
import * as vscode from "vscode";

import type { CommSchemaResponse } from "../../communication/schemaForm";
import { DEVICES_TOPOLOGY_COMMAND, requestCanvasTopology } from "../../networkCanvas/canvasCommands";
import type { FleetTopologyResponse } from "../../networkCanvas/fleetTopology";
import { canvasGraph, projectPlantRuntimeId } from "../../networkCanvas/graphData";
import {
  createPlantSessionRegistry, populatePlantTopology, ProjectPlantTopologyService,
} from "../../networkCanvas/plant/service";
import { buildGraph } from "../../networkCanvas/webview/layout";
import type { NCGraph } from "../../networkCanvas/webview/types";
import { networkCanvasWebviewHtml } from "../../networkCanvas/webviewHtml";
import { hardwareReports } from "./hardware-canvas-fixtures";
import {
  attachNetworkCanvas, captureRenderedWorkbenchCdp, connectCdp, devToolsPort, evaluateInWebview,
  httpJson, pollValue, requiredEnvironment, sleep,
} from "./plant-rendered-harness";

type Drawing = ReturnType<typeof buildGraph>;
type Card = Drawing["nodes"][number];

async function loadGraph(reports: FleetTopologyResponse[], schema: CommSchemaResponse, simulation: boolean, pauseFirst = false) {
  const targets = reports.map((topology, index) => ({
    endpoint: simulation && index === 0 ? "unix:///tmp/hardware-test.sock" : `tcp://${topology.hosts[0].ips[0]}:5680`,
    label: topology.hosts[0].runtimes[0].name,
    status: "online_reachable", topology: { ok: topology }, connectors: { ok: { connectors: [] } },
    control_status: { ok: {
      state: pauseFirst && index === 0 ? "paused" : "running",
      platform: topology.hosts[0].board, metrics: { cycle_ms: { last: 4.2 } },
    } },
  }));
  const [primary, ...peers] = targets;
  const project = path.resolve(__dirname, "../../../src/test/fixtures/plant-rendered-full-preservation");
  const answer = await requestCanvasTopology({
    project_dir: simulation ? project : undefined,
    primary, peers, schema, plant_available: simulation, session: { run_target: simulation ? "simulator" : primary.endpoint }, run_mode: simulation ? "simulate" : "online",
    simulator: simulation ? {
      running: true, starting: false, runtime_state: "running", io_values: true, speed_text: "",
    } : undefined,
    simulator_endpoint: simulation ? primary.endpoint : undefined, search_query: "", discovered: [],
  });
  assert.strictEqual(answer.topology_error, undefined);
  assert.ok(answer.fleet, "the language server must answer devicesTopology");
  const graph = canvasGraph(answer.fleet);
  graph.defaultRuntimeId = answer.default_runtime_id;
  graph.plantRuntimeId = answer.plant_runtime_id;
  graph.addOptions = answer.add_options;
  if (simulation) {
    // Specification 47 §20.6. Use the same plant.topology bridge as the canvas, without live samples.
    const registry = createPlantSessionRegistry(requiredEnvironment("ST_RUNTIME_TEST_BIN"));
    try {
      const owner = projectPlantRuntimeId(graph);
      assert.ok(owner);
      await populatePlantTopology(graph, owner,
        new ProjectPlantTopologyService(registry.forProject(project), async () => null));
    } finally {
      registry.dispose();
    }
  }
  return { graph, meta: { type: "meta", schema, reachable: true } };
}

function checkWiring(view: string, reports: FleetTopologyResponse[], graph: NCGraph, drawing: Drawing) {
  const { nodes, edges } = drawing;
  assert.strictEqual(new Set(nodes.map(node => node.id)).size, nodes.length, `${view}: duplicate node`);
  assert.strictEqual(new Set(edges.map(edge => edge.id)).size, edges.length, `${view}: duplicate wire`);
  for (const [index, { hosts: [host] }] of reports.entries()) {
    const runtime = host.runtimes[0];
    const label = view === "simulation" && index === 0 ? "Simulator" : runtime.name;
    const owner: Card | undefined = nodes.find(node => node.type === "runtime" && node.data.label === label);
    assert.ok(owner, `missing runtime ${label}`);
    assert.strictEqual(owner.parentId, host.host_id, `wrong host for ${label}`);
    if (host.board) {
      const chip: Card | undefined = nodes.find(node => node.id === owner.parentId);
      assert.strictEqual(chip?.data.kindLabel, "Chip");
      assert.strictEqual(chip?.data.label, `${host.hostname} ${host.ips[0]}`);
      assert.strictEqual(owner.data.icon, "chip");
      // §5.12 shows the current cycle. The paused chip still reports its last measurement.
      const paused = view === "boards-refresh" && index === 0;
      assert.strictEqual(owner.data.cycle, paused ? undefined : "4.2 ms");
    }
    if (view === "simulation") {
      assert.strictEqual(owner.data.icon, index === 0 ? "simulator" : "computer");
      assert.strictEqual(owner.data.controlAddress, index === 0 ? undefined : "192.0.2.21:5680");
    }
    for (const endpoint of runtime.endpoints) {
      const child: Card | undefined = nodes.find(node => node.parentId === owner.id && node.data.protocol === endpoint.protocol);
      assert.ok(child, `${label} lost ${endpoint.protocol}`);
      assert.deepStrictEqual([child.data.kind, child.data.name, child.data.health],
        [endpoint.kind, endpoint.name, endpoint.health], `${label} lost the identity of ${endpoint.protocol}`);
    }
  }
  const endpointId = (protocol: string) => {
    const node = nodes.find(candidate => candidate.data.protocol === protocol);
    assert.ok(node, `missing ${protocol}`);
    return node.id;
  };
  const wire = (source: string, target: string, dashed: boolean) => {
    const edge = edges.find(candidate => candidate.source === source && candidate.target === target);
    assert.ok(edge, `missing ${source} → ${target}`);
    assert.strictEqual(edge.data?.dashed, dashed, `incorrect evidence for ${source} → ${target}`);
  };
  if (view === "integrations") {
    const runtime = nodes.find(node => node.type === "runtime" && node.data.label === "Telemetry");
    assert.ok(runtime);
    assert.strictEqual(edges.length, 6, "three mesh drops, two cloud policies and one broker");
    wire(endpointId("mesh"), "bus:mesh", false);
    for (const peer of ["tcp/192.0.2.31:7447", "tcp/192.0.2.32:7447"]) {
      const remote = graph.external.find(node => node.name === peer);
      assert.ok(remote, `missing mesh peer ${peer}`);
      wire(remote.id, "bus:mesh", false);
    }
    wire(runtime.id, "external:runtime_cloud:0", true);
    wire(runtime.id, "external:runtime_cloud:1", true);
    wire(endpointId("mqtt"), "shared:broker", true);
  } else if (view === "controllers") {
    assert.strictEqual(edges.length, 2);
    wire(endpointId("ads"), "external:drive", false);
    wire(endpointId("opcua_client"), "external:mix", false);
  } else if (view === "sockets") {
    assert.strictEqual(edges.length, 1);
    wire(endpointId("tcp"), endpointId("tcp_server"), false);
  } else {
    assert.strictEqual(edges.length, 0, `${view}: containment must not invent a wire`);
  }
  if (view === "simulation") {
    const plants = nodes.filter(node => node.data.kind === "plant");
    assert.deepStrictEqual(plants.map(node => node.data.name).sort(), ["Full candidate tank", "Unrelated oven"]);
    assert.ok(plants.every(node => node.parentId === projectPlantRuntimeId(graph)));
  }
}

interface Tile {
  id: string;
  text: string;
  title?: string;
  live: boolean;
  visible: boolean;
  left: number;
  top: number;
  bottom: number;
  right: number;
}

function checkVisible(view: string, drawing: Drawing, snapshot: string) {
  const { tiles, wires, obscured } = JSON.parse(snapshot) as {
    tiles: Tile[];
    wires: { id: string; dashed: boolean; label?: string; secure: boolean }[];
    obscured: string[];
  };
  assert.deepStrictEqual(obscured, [], `${view}: a wire crosses the protocol text of ${obscured.join(", ")}`);
  assert.strictEqual(tiles.length, drawing.nodes.length, `${view}: wrong card count`);
  for (const { id, data, parentId, type } of drawing.nodes) {
    const tile = tiles.find(candidate => candidate.id === id);
    assert.ok(tile && tile.right > tile.left && tile.bottom > tile.top, `${view}: missing card ${id}`);
    assert.ok(tile.visible, `${view}: ${type} ${id} is still hidden after refresh`);
    if (parentId) {
      const parent = tiles.find(candidate => candidate.id === parentId);
      assert.ok(parent && tile.top >= parent.top && tile.left >= parent.left &&
        tile.bottom <= parent.bottom && tile.right <= parent.right, `${id} outside ${parentId}`);
    }
    if (type === "host" || type === "runtime" || type === "external") {
      assert.ok(tile.text.includes(String(data.label)), `missing label ${data.label} in ${tile.text}`);
    }
    if (id.startsWith("external:runtime_cloud:")) {
      assert.match(tile.text, /Configured/);
      assert.ok(!tile.live, "a cloud policy was marked as live");
    }
    if (type === "bus") assert.match(tile.text, /Mesh/);
    if (type === "runtime" && data.cycle) assert.ok(tile.text.includes(String(data.cycle)));
    if (type === "runtime" && data.label === "Ventilation") {
      assert.match(tile.text, view === "boards-refresh" ? /Paused/ : /Running/);
      if (view === "boards-refresh") {
        assert.doesNotMatch(tile.text, /4\.2 ms/, "a paused program has no current cycle");
        assert.ok(!tile.live, "a paused program cannot keep the running indicator");
      }
    }
    if (type !== "endpoint") continue;
    assert.ok(tile.text.includes(String(data.name)), `missing device name ${data.name} in ${tile.text}`);
    if (data.kind === "plant") continue;
    assert.ok(tile.text.includes(String(data.protocolName)), `missing protocol ${data.protocolName} in ${tile.text}`);
    assert.ok(tile.text.includes(String(data.roleWord)), `missing role ${data.roleWord} in ${tile.text}`);
    if (view === "industrial") {
      // §5.2. An OEM identity or message profile must not be reduced to the driver identifier.
      const titles: Record<string, string> = {
        enip: "EtherNet/IP", enip_msg: "EtherNet/IP message", s7: "Siemens S7", mqtt: "MQTT",
      };
      assert.strictEqual(tile.title, titles[String(data.protocol)], `wrong product name for ${data.name}`);
      if (data.protocol === "mqtt") assert.match(tile.text, /Sparkplug B/);
    }
    if (data.role === "owned_driver") assert.match(tile.text, /I\/O/);
    if (data.protocol === "ethercat") assert.match(tile.text, /EL1008.*EL2008/);
    if (data.protocol === "future_fieldbus") assert.match(tile.text, /future fieldbus/);
    if (data.protocol === "runtime_cloud") assert.match(tile.text, /DRAFT/);
    if (data.health !== "connected") assert.ok(!tile.live, `unproven live signal on ${data.name}`);
  }
  assert.strictEqual(wires.length, drawing.edges.length, `${view}: missing or extra rendered wires`);
  for (const edge of drawing.edges) {
    const wire = wires.find(candidate => candidate.id === edge.id);
    assert.ok(wire, `missing rendered wire ${edge.id}`);
    assert.strictEqual(wire.dashed, edge.data?.dashed, `incorrect wire style for ${edge.id}`);
    if (edge.data?.protocolName) {
      assert.strictEqual(wire.label, edge.data.protocolName, `incorrect protocol on ${edge.id}`);
      assert.strictEqual(wire.secure, edge.data.secure, `incorrect security symbol on ${edge.id}`);
    }
  }
}

suite("Hardware canvas", function () {
  this.timeout(120_000);
  let schema: CommSchemaResponse;
  let extensionPath: string;
  suiteSetup(async () => {
    const extension = vscode.extensions.getExtension("trust-platform.trust-lsp");
    assert.ok(extension);
    extensionPath = extension.extensionPath;
    await extension.activate();
    await pollValue("devicesTopology", () => Promise.resolve(vscode.commands.getCommands(true)),
      commands => commands.includes(DEVICES_TOPOLOGY_COMMAND), 30_000);
    schema = JSON.parse(execFileSync(requiredEnvironment("ST_RUNTIME_TEST_BIN"),
      ["comm", "schema", "--json"], { encoding: "utf8", timeout: 15_000 }));
  });

  test("keeps every catalog protocol, new drivers and simulated plants on their own runtime", async () => {
    const protocols = new Set<string>();
    for (const [view, reports] of Object.entries(hardwareReports())) {
      const { graph } = await loadGraph(reports, schema, view === "simulation");
      const drawing = buildGraph(graph);
      checkWiring(view, reports, graph, drawing);
      for (const node of drawing.nodes) {
        if (node.type === "endpoint") protocols.add(String(node.data.protocol));
      }
    }
    for (const { id } of schema.protocols) assert.ok(protocols.has(id), `no rendered fixture for ${id}`);
  });

  if (process.env.TRUST_PLANT_RENDERED_TEST === "1") {
    test("renders hardware and protocol ownership without implying live cloud links", async () => {
      // Use the production bundle in an isolated panel. The repeatable reports replace network
      // polling only. Rust merges the actual input, and React Flow draws the real nodes and edges.
      const port = await devToolsPort(requiredEnvironment("TRUST_PLANT_RENDERED_USER_DATA_DIR"), 15_000);
      const connection = await connectCdp((await httpJson(port, "/json/version")).webSocketDebuggerUrl);
      const panel = vscode.window.createWebviewPanel("trust.hardwareTest", "Devices & Connections",
        vscode.ViewColumn.One, { enableScripts: true, localResourceRoots: [vscode.Uri.file(extensionPath)] });
      try {
        panel.webview.html = networkCanvasWebviewHtml(panel.webview, { extensionPath } as vscode.ExtensionContext);
        const session = await attachNetworkCanvas(connection, port, 20_000);
        const read = (body: string) => evaluateInWebview(connection, session, body);
        const screenshot = requiredEnvironment("TRUST_CONTROL_STUDIO_RENDERED_SCREENSHOT");
        const views = hardwareReports();
        const { boards, ...rest } = views;
        let boardIds: string[] = [];
        // A live poll can change a running program's state without changing a single ID.
        // React Flow used to lose those cards' measurements and leave the DOM hidden.
        for (const [view, reports] of Object.entries({ boards, "boards-refresh": boards, ...rest })) {
          const refresh = view === "boards-refresh";
          const { graph, meta } = await loadGraph(reports, schema, view === "simulation", refresh);
          const drawing = buildGraph(graph);
          await panel.webview.postMessage({ type: "graph", graph });
          await panel.webview.postMessage(meta);
          const ids = drawing.nodes.map(node => node.id).sort();
          if (view === "boards") boardIds = ids;
          if (refresh) assert.deepStrictEqual(ids, boardIds, "a live poll keeps the same identities");
          await pollValue(`${view} cards`, () => read(`
            return JSON.stringify([...d.querySelectorAll('.react-flow__node')].map(n => n.dataset.id).sort());
          `), value => value === JSON.stringify(ids), 10_000);
          if (refresh) {
            await pollValue("the new state on the same runtime", () => read(`
              return [...d.querySelectorAll('.react-flow__node-runtime')]
                .find(n => n.textContent.includes('Ventilation'))?.textContent;
            `), value => value.includes("Paused"), 10_000);
          }
          await vscode.commands.executeCommand("notifications.clearAll");
          await sleep(850); // useCanvasViewport schedules its final animated fit after measurement.
          const snapshot = await read(`
            const tiles = [...d.querySelectorAll('.react-flow__node')].map(n => {
              const {left, top, bottom, right} = n.getBoundingClientRect();
              const style = d.defaultView.getComputedStyle(n);
              const visible = style.visibility === 'visible' && style.display !== 'none' && Number(style.opacity) > 0;
              return {id: n.dataset.id, text: n.textContent, title: n.querySelector('strong')?.textContent,
                live: !!n.querySelector('.trust-dot--live'),
                visible, left, top, bottom, right};
            });
            const labels = [...d.querySelectorAll('[data-link-protocol]')];
            const wires = [...d.querySelectorAll('.react-flow__edge-path')].map(p => {
              const label = labels.find(el => el.dataset.linkProtocol === p.id);
              return {id: p.id, dashed: !!p.style.strokeDasharray && p.style.strokeDasharray !== 'none',
                label: label?.textContent, secure: !!label?.querySelector('[aria-label="Secure link"]')};
            });
            // §5.3. Test paint order at the lettering, including the wire's wider casing.
            // Let the browser hit-test noninteractive labels without changing layout or stacking.
            const strokes = '.react-flow__edge-path, .react-flow__edge path:first-of-type';
            const hits = d.createElement('style');
            hits.textContent = '[data-link-protocol] { pointer-events: auto !important } ' +
              strokes + ' { pointer-events: stroke !important }';
            d.head.appendChild(hits);
            try {
              const obscured = labels.filter(label => {
                const {left, top, width, height} = label.getBoundingClientRect();
                return [0.25, 0.5, 0.75].some(fraction => {
                  const stack = d.elementsFromPoint(left + fraction * width, top + height / 2);
                  return stack.find(el => el === label || el.matches(strokes)) !== label;
                });
              }).map(label => label.textContent);
              return JSON.stringify({tiles, wires, obscured});
            } finally {
              hits.remove();
            }
          `);
          await captureRenderedWorkbenchCdp(connection, screenshot.replace(/\.png$/, `-${view}.png`));
          checkWiring(view, reports, graph, drawing);
          checkVisible(view, drawing, snapshot);
        }
      } finally {
        panel.dispose();
        connection.close();
      }
    });
  }
});
