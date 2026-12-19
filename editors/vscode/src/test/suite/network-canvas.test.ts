import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import type { FleetTopologyResponse } from "../../networkCanvas/fleetTopology";
import {
  DEVICES_TOPOLOGY_COMMAND,
  requestCanvasTopology,
  type CanvasAnswer,
  type CanvasRuntimeReport,
  type CanvasTopologyAnswer,
  type CanvasTopologyRequest,
} from "../../networkCanvas/canvasCommands";
import { canvasGraph } from "../../networkCanvas/graphData";
import { loadNetworkCanvasRefreshData } from "../../networkCanvas/refreshData";
import type { RuntimeTarget } from "../../runtimeTarget";
import { buildGraph } from "../../networkCanvas/webview/layout";
import type { EndpointNodeData, NCGraph } from "../../networkCanvas/webview/types";
import { classifyRuntimeStartFailure } from "../../networkCanvas/runtimeFailures";
import { applyFilter, filterReport } from "../../networkCanvas/webview/filter";
import { discoveryConfidenceLabel, discoverySourceLabel } from "../../networkCanvas/webview/connectorPresentation";
import {
  visibleSchemaFields,
  type CommProtocolSchema,
} from "../../communication/schemaForm";
import { protocolColor, protocolName } from "../../networkCanvas/webview/protocolMeta";
import { t } from "../../networkCanvas/webview/theme";
import { visibleFaultsForValidationState } from "../../networkCanvas/webview/faults";

/** The extension's lifecycle while the simulator runs. */
const RUNNING = { running: true, runtime_state: "running", starting: false, io_values: false, speed_text: "" };

/** The endpoint the canvas reached the runtime of these tests at. */
const LINE_ENDPOINT = "tcp://192.168.77.10:5680";
/** The control endpoint of the extension's own simulator in these tests. */
const SIMULATOR_ENDPOINT = "unix:///tmp/trust-local-sim.sock";

/** Waits until the language client has registered the server's devices commands. */
async function languageServerReady(): Promise<void> {
  const deadline = Date.now() + 30000;
  while (!(await vscode.commands.getCommands(true)).includes(DEVICES_TOPOLOGY_COMMAND)) {
    if (Date.now() > deadline) assert.fail("the language server's devices commands are not available");
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

/**
 * One drawing of the canvas as the panel runs it: `topology` is what the runtime at `LINE_ENDPOINT`
 * (or, with `simulator`, the extension's own simulator) answered, the language server merges it with
 * the extension's own facts `facts` (`trust-lsp.devicesTopology`), and the canvas maps the answer into
 * its graph. The merge's rules are the Rust tests' (crates/trust-devices/src/canvas); these tests
 * prove the wiring and what is drawn.
 */
async function served(
  topology: FleetTopologyResponse | undefined,
  options: {
    readonly connectors?: unknown;
    readonly searchQuery?: string;
    readonly peers?: readonly CanvasRuntimeReport[];
    readonly project?: FleetTopologyResponse;
    readonly simulator?: boolean;
    readonly runMode?: string;
    readonly endpoint?: string;
    readonly controlStatus?: CanvasAnswer;
    readonly facts?: Partial<CanvasTopologyRequest>;
  } = {}
): Promise<{
  answer: CanvasTopologyAnswer;
  graph: NCGraph;
}> {
  const endpoint = options.endpoint ?? (options.simulator ? SIMULATOR_ENDPOINT : LINE_ENDPOINT);
  const answer = await requestCanvasTopology({
    primary: topology
      ? {
          endpoint,
          label: "Line",
          status: "online_reachable",
          topology: { ok: topology },
          connectors: { ok: options.connectors ?? { connectors: [] } },
          control_status: options.controlStatus,
        }
      : undefined,
    peers: options.peers ?? [],
    project: options.project,
    simulator_endpoint: options.simulator ? SIMULATOR_ENDPOINT : undefined,
    run_mode: options.runMode ?? (options.simulator ? "simulate" : "online"),
    search_query: options.searchQuery ?? "",
    discovered: [],
    ...options.facts,
  });
  const graph = canvasGraph(answer.fleet, {
    searchQuery: options.searchQuery,
    topologyError: answer.topology_error,
  });
  return { answer, graph };
}

/** The graph's runtimes, on every host and in every container. */
function graphRuntimes(graph: NCGraph) {
  return graph.hosts.flatMap((host) => [
    ...host.runtimes,
    ...host.containers.flatMap((container) => container.runtimes),
  ]);
}

// §5.2. The single remote report at LINE_ENDPOINT leaves this computer
// available for setup. Its control route is independent of PLC run state
// and of any degraded program link reported by the remote runtime.
function remoteLineHost(graph: NCGraph, reportedId = "host:trust-pi") {
  assert.deepStrictEqual(graph.hosts.map((host) => host.id), ["host:this-computer", reportedId]);
  const [local, remote] = graph.hosts;
  assert.strictEqual(local.hostname, "This computer");
  assert.strictEqual(local.localSetup, true);
  assert.strictEqual(local.controlRoute, undefined);
  assert.deepStrictEqual(local.runtimes, []);
  assert.deepStrictEqual(local.containers, []);
  assert.strictEqual(remote.localSetup, undefined);
  assert.deepStrictEqual(remote.controlRoute, {
    from: "host:this-computer", label: "TCP", state: "Connected", tone: "ok", established: true,
  });
  assert.strictEqual(remote.runtimes.length, 1);
  assert.strictEqual(remote.runtimes[0].controlEndpoint, LINE_ENDPOINT);
  return remote;
}

/** The graph's connection named `name`. */
function graphEndpoint(graph: NCGraph, name: string) {
  const endpoint = graphRuntimes(graph)
    .flatMap((runtime) => runtime.endpoints)
    .find((candidate) => candidate.name === name);
  assert.ok(endpoint, `the graph draws the connection ${name}`);
  return endpoint;
}

suite("Network Canvas", function () {
  this.timeout(60000);
  suiteSetup(languageServerReady);

  test("package contributes the Network Canvas command", () => {
    const pkg = JSON.parse(
      fs.readFileSync(path.join(__dirname, "../../../package.json"), "utf8")
    );
    const commands: Array<{ command: string }> =
      pkg.contributes?.commands ?? [];
    assert.ok(
      commands.some((c) => c.command === "trust-lsp.networkCanvas.open"),
      "expected trust-lsp.networkCanvas.open command"
    );
  });

  // The language server gives each connection that the catalog describes the panel's settings summary (the Rust test
  // `a_server_connection_carries_the_panels_settings_summary`), and the canvas carries it from the answer through its
  // graph to the node that the inspector reads. Worked by hand for a catalog whose Modbus TCP has no field: the name,
  // then the state word `Connected` with the detail `Driver is healthy.`. Catches a link that drops or renames the rows,
  // which would leave every inspector at `No further details.` while the inspector's render test stays green.
  test("a connection's settings summary travels from the server's answer to the inspector's node", async () => {
    const schema = {
      schema_version: 4,
      protocols: [
        {
          id: "modbus_tcp",
          driver: "modbus_tcp",
          title: "Modbus TCP",
          purpose: "",
          lifecycle_effect: "restart_required",
          supports_test: true,
          supports_multi_instance: true,
          actions: [],
          fields: [],
        },
      ],
    };
    const { graph } = await served(fleetTopology(), { facts: { schema } });
    const rows = (summary: unknown) =>
      ((summary as Array<{ label: string; value: string; wide: boolean }> | undefined) ?? []).map(
        ({ label, value, wide }) => ({ label, value, wide })
      );
    const expected = [
      { label: "Name", value: "Modbus meter", wide: false },
      { label: "State", value: "Connected · Driver is healthy.", wide: false },
    ];
    assert.deepStrictEqual(rows(graphEndpoint(graph, "Modbus meter").summary), expected);
    const node = buildGraph(graph, undefined, false).nodes.find(
      (candidate) => (candidate.data as { name?: unknown }).name === "Modbus meter"
    );
    assert.ok(node, "the canvas draws the connection's node");
    assert.deepStrictEqual(rows((node.data as EndpointNodeData).summary), expected);
  });

  // Specification 25 §5.9: the server says which connections belong to the open project's own runtime, here the runtime
  // that answered at the project's control endpoint, and refuses a form on any other runtime's connection (the Rust test
  // `a_form_on_another_runtimes_connection_changes_nothing`). The canvas carries that word from the answer through its
  // graph to the node whose inspector posts it. Catches a link that drops it, which would make the server refuse every
  // form of the project's own connections, or one that marks another runtime's connection as the project's.
  test("whether a connection is the open project's travels from the server's answer to the inspector's node", async () => {
    const own = fleetTopology();
    const press: FleetTopologyResponse = {
      ...own,
      hosts: own.hosts.map((host) => ({
        ...host,
        host_id: "host:press",
        hostname: "press",
        ips: ["192.168.77.20"],
        runtimes: host.runtimes.map((runtime) => ({
          ...runtime,
          name: "Press runtime",
          endpoints: runtime.endpoints.map((endpoint) => ({ ...endpoint, name: `Press ${endpoint.name}` })),
        })),
      })),
      links: [],
      shared: [],
      external: [],
    };
    const { graph } = await served(own, {
      peers: [
        {
          endpoint: "tcp://192.168.77.20:5510",
          label: "Press",
          status: "online_reachable",
          topology: { ok: press },
          connectors: { ok: { connectors: [] } },
        },
      ],
    });
    const nodes = buildGraph(graph, undefined, false).nodes;
    const project = (name: string) => {
      const node = nodes.find((candidate) => (candidate.data as { name?: unknown }).name === name);
      assert.ok(node, `the canvas draws ${name}`);
      return (node.data as EndpointNodeData).project;
    };
    assert.strictEqual(project("Modbus meter"), true, "the project's runtime's connection");
    assert.strictEqual(project("Press Modbus meter"), false, "another runtime's connection");
  });

  // Specification 25 §5.9: while the project's runtime runs other settings than the project's files hold, as one deployed
  // from another folder does, the server gives its connection the running runtime's parameters, which the node shows,
  // and the files' as `projectParams`, which the inspector's writes into those files name (the Rust tests
  // `a_folded_connection_keeps_the_project_files_parameters_beside_the_live_ones` and
  // `a_save_names_what_the_projects_files_held_while_the_runtime_runs_other_settings`). The canvas carries both from the
  // answer through its graph to the node. Catches a link that drops the files' parameters, so that every Save of such a
  // connection names the running runtime's and is refused until the next deploy.
  test("the parameters that the project's files hold travel from the server's answer to the inspector's node", async () => {
    const running = { address: "10.0.0.5:502", unit_id: 7 };
    const inFiles = { address: "10.0.0.5:502", unit_id: 1 };
    const live = fleetTopology();
    const answered: FleetTopologyResponse = {
      ...live,
      hosts: live.hosts.map((host) => ({
        ...host,
        runtimes: host.runtimes.map((runtime) => ({
          ...runtime,
          endpoints: runtime.endpoints.map((endpoint) =>
            endpoint.protocol === "modbus_tcp" ? { ...endpoint, params: running } : endpoint
          ),
        })),
      })),
    };
    const project: FleetTopologyResponse = {
      schema_version: 4,
      hosts: [
        {
          host_id: "host:trust-pi",
          hostname: "trust-pi",
          arch: "aarch64",
          os: "linux",
          ips: ["192.168.77.10"],
          containers: [],
          runtimes: [
            {
              runtime_id: "runtime-a",
              name: "Line runtime",
              mode: "stopped",
              cycle_ms: 10,
              health: "configured_policy",
              detail: "Configured in project files; runtime is not running.",
              source: "config",
              endpoints: [
                {
                  id: "endpoint:runtime-a:modbus_tcp",
                  kind: "field",
                  protocol: "modbus_tcp",
                  name: "Modbus meter",
                  role: "owned_driver",
                  health: "configured_policy",
                  detail: "Configured in io.toml; runtime is not running.",
                  owned: true,
                  supports_test: true,
                  source: "config",
                  params: inFiles,
                },
              ],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };

    const { graph } = await served(answered, { project });

    // The inspector's form edits the files' parameters and says that the runtime runs others (checklist G555; the
    // Rust test `the_form_edits_the_settings_that_the_projects_files_hold_while_the_runtime_runs_others`).
    const note =
      "The running runtime runs other settings for this connection than the project's files hold. Save writes the " +
      "settings below into the project's files; Apply to running runtime applies them to the running runtime.";
    const endpoint = graphEndpoint(graph, "Modbus meter");
    assert.deepStrictEqual(
      [endpoint.params, endpoint.projectParams, endpoint.formParams, endpoint.formNote],
      [running, inFiles, inFiles, note]
    );
    const node = buildGraph(graph, undefined, false).nodes.find(
      (candidate) => (candidate.data as { name?: unknown }).name === "Modbus meter"
    );
    assert.ok(node, "the canvas draws the connection's node");
    const data = node.data as EndpointNodeData;
    assert.deepStrictEqual(
      [data.params, data.projectParams, data.formParams, data.formNote],
      [running, inFiles, inFiles, note]
    );
  });

  // --- Honesty invariant: status only from real evidence --------------------
  // The rules are the Rust tests `the_drawn_simulator_shows_its_lifecycle_in_its_node_banner_and_summary`,
  // `the_first_device_waits_for_io_values_before_it_is_connected` and
  // `the_simulator_holds_the_catalogs_local_connections_connected_only_with_evidence`
  // (crates/trust-devices/src/canvas/local_tests.rs); these tests prove that the canvas draws them.
  test("no step of the add flow draws a running simulator or a connected device without evidence", async () => {
    for (const stage of ["runtime_live", "intent", "add_device", "connected"] as const) {
      const { graph } = await served(undefined, {
        runMode: "simulate",
        facts: { setup: { stage, active_protocol: "simulated", device_requested: true } },
      });
      const simulator = graph.hosts[0]?.runtimes[0];
      assert.notStrictEqual(simulator?.health, "connected", `${stage} faked running`);
      assert.ok(
        simulator?.endpoints.every((endpoint) => endpoint.health !== "connected"),
        `${stage} faked a connected device`
      );
    }
  });

  test("the simulator goes green only from lifecycle evidence, and its first device only with I/O values", async () => {
    const stopped = (await served(undefined, { runMode: "simulate" })).graph;
    assert.notStrictEqual(stopped.hosts[0]?.runtimes[0]?.health, "connected");
    const asked = { setup: { stage: "connected", active_protocol: "simulated", device_requested: true } };
    const running = (await served(undefined, { runMode: "simulate", facts: { simulator: RUNNING, ...asked } })).graph;
    const simulator = running.hosts[0]?.runtimes[0];
    assert.strictEqual(simulator?.health, "connected");
    assert.strictEqual(simulator?.endpoints[0]?.health, "pending", "no I/O values yet");
    const live = (
      await served(undefined, {
        runMode: "simulate",
        facts: { simulator: { ...RUNNING, io_values: true }, ...asked },
      })
    ).graph;
    assert.strictEqual(live.hosts[0]?.runtimes[0]?.endpoints[0]?.health, "connected");
  });

  test("a runtime's card word comes from its status answer, not from its health", async () => {
    // Specification 25 §5.5 and §5.15: the canvas sends each runtime's `status` answer with its other
    // answers, and the server words the card from it. The runtime answers `fleet.topology` (its
    // connections roll its health up to degraded), but its `status` says its program is stopped, so
    // the card reads `Stopped`, not a word of its health.
    const { graph } = await served(fleetTopology(), { controlStatus: { ok: { state: "stopped" } } });
    assert.strictEqual(remoteLineHost(graph).runtimes[0].stateWord, "Stopped");
  });

  test("a run target that does not answer reaches the server as its probe", async () => {
    // Specification 25 §5.5 and §5.15: the refresh forwards the run target's probe also when nothing
    // answers there, and the server words the project's runtime by it, `Unknown`, never the `Stopped`
    // that the configuration alone rolls up to.
    const target: RuntimeTarget = {
      mode: "online",
      endpoint: LINE_ENDPOINT,
      endpointEnabled: true,
      reachable: false,
      status: "online_unreachable",
      label: "Line",
      credentialChannel: "untrusted_remote_plain_tcp",
    };
    const data = await loadNetworkCanvasRefreshData({ runtime: target, loadPeers: async () => [] });
    assert.deepStrictEqual(data.gathered.primary, {
      endpoint: LINE_ENDPOINT,
      label: "Line",
      status: "online_unreachable",
      auth_failure_kind: undefined,
    });
    const project: FleetTopologyResponse = {
      schema_version: 4,
      hosts: [
        {
          host_id: "host:line-pc",
          hostname: "line-pc",
          arch: "x86_64",
          os: "linux",
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "RESOURCE",
              name: "line",
              control_endpoint: LINE_ENDPOINT,
              mode: "stopped",
              cycle_ms: 100,
              health: "configured_policy",
              detail: "Configured in project files; runtime is not running.",
              source: "config",
              endpoints: [],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };
    const answer = await requestCanvasTopology({
      ...data.gathered,
      project,
      run_mode: "online",
      search_query: "",
      discovered: [],
    });
    const line = graphRuntimes(canvasGraph(answer.fleet, {})).find((runtime) => runtime.name === "line");
    assert.strictEqual(line?.stateWord, "Unknown");
  });

  test("computer, runtime and system nodes carry the server's words, tones and kinds", async () => {
    // Specification 25 §5.12, §5.13 and §5.15: the server words each node as the panel's card does,
    // and the canvas draws what it gets. The runtime answers `fleet.topology` (health `connected`) but
    // its `status` says its program is stopped, so its word is `Stopped` in the neutral tone, without
    // the pulse; the computer is `Reachable` in the ok tone and its inspector calls it `Computer`; the
    // broker is a shared system named and described from its MQTT link, used by `Line runtime`; the
    // mesh peer is an external system. These prove the wire's field names and the layout's wiring.
    const { graph } = await served(fleetTopology(), { controlStatus: { ok: { state: "stopped" } } });
    const host = remoteLineHost(graph);
    assert.deepStrictEqual(
      [host?.reachabilityWord, host?.reachabilityTone, host?.look, host?.kindLabel],
      ["Reachable", "ok", "normal", "Computer"]
    );
    const runtime = host?.runtimes[0];
    assert.deepStrictEqual(
      [runtime?.stateWord, runtime?.statePill?.tone, runtime?.statePill?.live, runtime?.look],
      ["Stopped", "neutral", false, "normal"]
    );
    const broker = graph.external.find((system) => system.id === "shared:mqtt:broker");
    assert.deepStrictEqual(
      [broker?.label, broker?.presents, broker?.kindLabel],
      ["MQTT broker", "MQTT broker", "Shared system"]
    );
    const brokerRows = (broker?.summary ?? []).map(({ label, value }) => [label, value]);
    assert.ok(
      brokerRows.some(([label, value]) => label === "Address" && value === "127.0.0.1:1883") &&
        brokerRows.some(([label, value]) => label === "Used by" && value === "Line runtime"),
      `the broker's rows: ${JSON.stringify(brokerRows)}`
    );
    const others = graph.external.filter((system) => system.id !== "shared:mqtt:broker");
    assert.ok(
      others.length > 0 && others.every((system) => system.kindLabel === "External system"),
      `the other systems: ${JSON.stringify(others.map((system) => [system.id, system.kindLabel]))}`
    );

    const nodes = buildGraph(graph, undefined, false).nodes;
    const data = (id: string | undefined) =>
      nodes.find((node) => node.id === id)?.data as Record<string, unknown> | undefined;
    assert.deepStrictEqual(
      [data(host?.id)?.reachabilityTone, data(host?.id)?.kindLabel, data(host?.id)?.look],
      ["ok", "Computer", "normal"]
    );
    const pill = data(runtime?.id)?.statePill as { tone?: string; live?: boolean } | undefined;
    assert.deepStrictEqual([pill?.tone, pill?.live, data(runtime?.id)?.look], ["neutral", false, "normal"]);
    assert.deepStrictEqual(
      [data("shared:mqtt:broker")?.kindLabel, data("shared:mqtt:broker")?.sub],
      ["Shared system", "MQTT broker"]
    );
  });

  test("the add flow's draft is drawn with the server's words of a draft", async () => {
    // Specification 25 §5.13: a connection is marked `DRAFT` while it is a draft of the add flow. The server words that
    // draft with its answer, the name `New device`, the detail `Draft: configure and Apply` and the mark `DRAFT`, and
    // the canvas places it on the runtime it is added to. Catches the draft tile that #944's review found no longer
    // drawn as a draft: in the protocol's colour, without its mark.
    const { graph } = await served(fleetTopology());
    const runtime = remoteLineHost(graph).runtimes[0];
    assert.ok(runtime, "the connected computer's runtime");
    const node = buildGraph(graph, { runtimeId: runtime.id, protocol: "modbus" }).nodes.find(
      (candidate) => candidate.id === "draft:modbus"
    );
    const data = node?.data as Record<string, unknown> | undefined;
    assert.strictEqual(node?.parentId, runtime.id);
    assert.deepStrictEqual(
      [data?.name, data?.detail, data?.draft, data?.stateWord, data?.roleWord],
      ["New device", "Draft: configure and Apply", true, "DRAFT", "DRAFT"]
    );
  });

  test("a connection's tile is titled with the server's product name of its protocol", async () => {
    // Specification 25 §5.13 and §5.15: the server words each connection's protocol, a socket block of the program as
    // `TCP client` or `TCP server` and a Modbus TCP connection as `Modbus TCP`, and the tile draws that word. Catches a
    // tile titled from the canvas's own table, which reads `tcp` and `tcp server`. The add flow's draft, which the canvas
    // places at the drop, is titled with the name of the protocol dropped.
    const topology = fleetTopology();
    topology.hosts[0]?.runtimes[0]?.endpoints.push(
      {
        id: "endpoint:runtime-a:tcp:Main.Scale",
        kind: "client",
        protocol: "tcp",
        name: "Main.Scale",
        role: "client",
        health: "connected",
        detail: "10.0.0.9:4001, open 3 s, 12 B in, 4 B out",
        owned: false,
        supports_test: false,
      },
      {
        id: "endpoint:runtime-a:tcp_server:Main.Hmi",
        kind: "service",
        protocol: "tcp_server",
        name: "Main.Hmi",
        role: "server",
        health: "connecting",
        detail: "every interface, port 2000",
        owned: false,
        supports_test: false,
      }
    );
    const { graph } = await served(topology);
    const runtime = remoteLineHost(graph).runtimes[0];
    assert.ok(runtime, "the connected computer's runtime");
    const nodes = buildGraph(graph, { runtimeId: runtime.id, protocol: "modbus" }).nodes;
    const title = (id: string) =>
      (nodes.find((node) => node.id === id)?.data as EndpointNodeData | undefined)?.protocolName;
    assert.deepStrictEqual(
      [
        graphEndpoint(graph, "Main.Scale").id,
        graphEndpoint(graph, "Main.Hmi").id,
        graphEndpoint(graph, "Modbus meter").id,
        "draft:modbus",
      ].map(title),
      ["TCP client", "TCP server", "Modbus TCP", "Modbus"]
    );
  });

  test("runtime rolls health up from raw endpoint evidence; host stays reachability", async () => {
    const { answer, graph } = await served(fleetTopology());
    assert.ok(answer.fleet, "expected the server's fleet view");
    // Host status is MACHINE reachability, not a health rollup: a host we reached (arch/os/ips present)
    // is "connected" even with a degraded endpoint inside — the degradation surfaces on the RUNTIME.
    const host = remoteLineHost(graph);
    assert.strictEqual(host.health, "connected");
    assert.strictEqual(host.runtimes[0].health, "degraded");
  });

  test("fleet host headlines are user-facing, not raw lab machine names", async () => {
    // The project's configuration is read on this computer, so the host it names is "This computer"
    // (specification 25 §5.5); the raw hostname stays as supporting detail.
    const local = fleetTopology();
    const { graph: localGraph } = await served(local, { project: local });
    assert.strictEqual(localGraph.hosts.length, 1);
    assert.strictEqual(localGraph.hosts[0].localSetup, true);
    assert.strictEqual(localGraph.hosts[0].controlRoute, undefined);
    assert.strictEqual(localGraph.hosts[0]?.hostname, "This computer");
    assert.ok(
      localGraph.hosts[0]?.label.includes("trust-pi"),
      "the raw local hostname stays available as supporting detail"
    );

    const remote = fleetTopology();
    remote.hosts[0].hostname = "remote-plc-host";
    remote.hosts[0].ips = ["192.168.77.10"];
    const { graph: remoteGraph } = await served(remote);
    const reported = remoteLineHost(remoteGraph);
    assert.strictEqual(reported.hostname, "Computer 192.168.77.10");
    assert.ok(
      reported.label.includes("remote-plc-host"),
      "the raw hostname remains available as supporting detail"
    );
  });

  test("unreachable configured peers keep their configured label, not 'This computer'", async () => {
    const { graph } = await served(undefined, {
      peers: [{ endpoint: "tcp://192.168.77.10:5510", label: "discoveredcell", status: "auth_failed", auth_failure_kind: "rejected" }],
    });
    assert.deepStrictEqual(
      graph.hosts.map((host) => host.hostname),
      ["This computer", "discoveredcell"]
    );
    assert.strictEqual(graph.hosts[0].localSetup, true);
    assert.strictEqual(graph.hosts[1].localSetup, undefined);
    assert.deepStrictEqual(graph.hosts[1].controlRoute, {
      from: "host:this-computer", label: "TCP", state: "Authentication failed", tone: "error", established: false,
    });
  });

  test("a refused unbound loopback runtime keeps its configured label under the local frame", async () => {
    const { graph } = await served(undefined, {
      peers: [{ endpoint: "tcp://127.0.0.1:5510", label: "discoveredcell", status: "auth_failed", auth_failure_kind: "rejected" }],
    });
    assert.deepStrictEqual(graph.hosts.map((host) => host.hostname), ["This computer"]);
    assert.strictEqual(graph.hosts[0].localSetup, true);
    assert.strictEqual(graph.hosts[0].controlRoute, undefined);
    const refused = graph.hosts[0].runtimes.find((rt) => rt.controlEndpoint === "tcp://127.0.0.1:5510");
    assert.strictEqual(refused?.name, "discoveredcell");
    assert.strictEqual(refused?.health, "error");
  });

  test("fleet search never hides degraded endpoints from the runtime rollup", async () => {
    // "modbus" does NOT match the degraded mqtt endpoint.
    const { graph } = await served(fleetTopology(), { searchQuery: "modbus" });
    const host = remoteLineHost(graph);
    assert.strictEqual(host.health, "connected"); // reachability, unaffected by search
    assert.strictEqual(host.runtimes[0].health, "degraded");
    const mqtt = host.runtimes[0].endpoints.find(
      (e) => e.protocol === "mqtt"
    );
    assert.strictEqual(mqtt?.health, "degraded", "raw health preserved");
    assert.strictEqual(mqtt?.dimmed, true, "non-match dimmed for display only");
  });

  test("connector status surface flows into endpoint graph metadata", async () => {
    const { graph } = await served(fleetTopology(), { connectors: {
      schema_version: 1,
      connectors: [
        {
          connector_id: "io:modbus-tcp",
          protocol: "modbus_tcp",
          kind: "process_image",
          state: "ready",
          health: "ok",
          confidence: "confirmed",
          point_counts: { total: 4, good: 4, degraded: 0, unavailable: 0 },
        },
        {
          connector_id: "io:mqtt",
          protocol: "mqtt",
          kind: "process_image",
          state: "stale",
          health: "degraded",
          confidence: "port_reachable",
          point_counts: { total: 3, good: 1, degraded: 1, unavailable: 1 },
        },
      ],
    } });
    const rendered = buildGraph(graph, undefined, false);
    const modbus = rendered.nodes.find((node) => node.id === graphEndpoint(graph, "Modbus meter").id);
    const mqtt = rendered.nodes.find((node) => node.id === graphEndpoint(graph, "MQTT broker").id);
    const modbusData = modbus?.data as EndpointNodeData | undefined;
    const mqttData = mqtt?.data as EndpointNodeData | undefined;
    assert.strictEqual(modbusData?.connector?.state, "ready");
    assert.strictEqual(modbusData?.connector?.health, "ok");
    assert.strictEqual(modbusData?.connector?.confidence, "confirmed");
    assert.deepStrictEqual(modbusData?.connector?.point_counts, {
      total: 4,
      good: 4,
      degraded: 0,
      unavailable: 0,
    });
    assert.strictEqual(mqttData?.connector?.state, "stale");
    assert.strictEqual(mqttData?.connector?.health, "degraded");
    assert.strictEqual(mqttData?.connector?.confidence, "port_reachable");
    assert.deepStrictEqual(mqttData?.connector?.point_counts, {
      total: 3,
      good: 1,
      degraded: 1,
      unavailable: 1,
    });
  });

  // A connection's connector rows (Connection, Health, Verification, Signals) are the server's, in the
  // hover card the panel words (specification 25 §5.15): the Rust test `connector_rows_use_product_words`.
  test("connector status presentation uses first-user vocabulary", () => {
    assert.strictEqual(discoveryConfidenceLabel("port_reachable"), "Port reachable only");
    assert.strictEqual(discoverySourceLabel("tcp_connect"), "Known address");
    assert.ok(!discoveryConfidenceLabel("port_reachable").includes("tcp-only"));
    assert.ok(!discoveryConfidenceLabel("port_reachable").includes("port_reachable"));
    assert.ok(!discoverySourceLabel("tcp_connect").includes("tcp_connect"));
  });

  test("fleet search dims external counterparts and wires without hiding warnings", async () => {
    const { graph } = await served(fleetTopology(), { searchQuery: "modbus" });
    const rendered = buildGraph(graph, undefined, false);
    const mqttEndpoint = rendered.nodes.find((node) => node.id === graphEndpoint(graph, "MQTT broker").id);
    const mqttBroker = rendered.nodes.find((node) => node.id === "shared:mqtt:broker");
    const mqttLink = rendered.edges.find((edge) => edge.target === "shared:mqtt:broker");
    const warning = graph.faults.find((fault) => /mqtt/i.test(fault.label));

    assert.strictEqual(mqttEndpoint?.data.dimmed, true, "nonmatching endpoint is dimmed");
    assert.strictEqual(mqttBroker?.data.dimmed, true, "counterpart external node is dimmed too");
    assert.strictEqual(mqttLink?.data?.dimmed, true, "counterpart wire is dimmed too");
    assert.ok(warning, "search preserves the degraded endpoint warning");
  });

  test("editing a rejected add form hides stale apply faults without hiding real faults", () => {
    // Which fault is the form's is the server's (`form`; the Rust test
    // `the_add_form_draws_its_draft_and_its_refused_result_is_the_forms_own_fault`).
    const faults = [
      {
        id: "apply:modbus_tcp",
        label: "Configuration was not applied. Fix the highlighted fields and try again.",
        targetNodeId: "draft:modbus_tcp",
        severity: "error" as const,
        form: true,
      },
      {
        id: "device:modbus",
        label: "Modbus TCP: unreachable",
        targetNodeId: "endpoint:modbus",
        severity: "warning" as const,
      },
    ];

    assert.deepStrictEqual(visibleFaultsForValidationState(faults, false), faults);
    assert.deepStrictEqual(visibleFaultsForValidationState(faults, true), [faults[1]]);
  });

  // --- Graph mapping (the React Flow canvas data) ---------------------------
  test("the canvas maps a real fleet to host/runtime/endpoint nodes + links", async () => {
    const { graph } = await served(fleetTopology());
    assert.strictEqual(graph.kind, "graph");
    assert.strictEqual(graph.hosts.length, 2);
    const host = remoteLineHost(graph);
    const runtime = host.runtimes[0];
    const { nodes } = buildGraph(graph);
    assert.strictEqual(nodes.find((node) => node.id === runtime.id)?.parentId, host.id);
    assert.strictEqual(nodes.find((node) => node.type === "control")?.data.to, host.id);
    assert.strictEqual(runtime.name, "Line runtime");
    const mqtt = graphEndpoint(graph, "MQTT broker");
    assert.ok(runtime.endpoints.some((e) => e.id === mqtt.id));
    assert.ok(graph.links.some((l) => l.protocol === "mesh"));
    assert.ok(graph.external.some((x) => x.name === "tcp/192.168.77.11:7447"));
    assert.ok(
      graph.external.some((x) => x.id === "shared:mqtt:broker"),
      "shared MQTT broker nodes must render so publish/subscribe links are not dangling"
    );
    assert.ok(graph.links.some((l) => l.to === "shared:mqtt:broker"));
    assert.ok(
      graph.faults.some((f) => f.targetNodeId === mqtt.id),
      "degraded endpoint surfaces as a fault"
    );
  });

  test("degraded and error fleet-link status and detail survive full canvas projection", async () => {
    const topology = fleetTopology();
    const degradedSource = topology.links.find((link) => link.status === "degraded");
    assert.ok(degradedSource, "expected a degraded fleet link fixture");
    degradedSource.detail = "Peer handshake is retrying.";

    topology.links.push({
      id: "link:mesh:error",
      from: degradedSource.from,
      to: degradedSource.to,
      protocol: degradedSource.protocol,
      role: degradedSource.role,
      direction: degradedSource.direction,
      same_host: degradedSource.same_host,
      status: "error",
      secure: degradedSource.secure,
      detail: "Peer certificate was rejected.",
    });

    const { graph: canvas } = await served(topology);
    const degraded = canvas.links.find((link) => link.detail === "Peer handshake is retrying.");
    const error = canvas.links.find((link) => link.detail === "Peer certificate was rejected.");
    assert.ok(degraded && error, "both links survive the merge");
    assert.strictEqual(
      (degraded as unknown as { detail?: string })?.detail,
      "Peer handshake is retrying."
    );
    assert.strictEqual(
      (error as unknown as { detail?: string })?.detail,
      "Peer certificate was rejected."
    );

    const rendered = buildGraph(canvas);
    const degradedEdge = rendered.edges.find((edge) => edge.id === degraded?.id);
    const errorEdge = rendered.edges.find((edge) => edge.id === error?.id);
    assert.deepStrictEqual(
      {
        status: degradedEdge?.data?.status,
        detail: degradedEdge?.data?.detail,
      },
      { status: "degraded", detail: "Peer handshake is retrying." }
    );
    assert.deepStrictEqual(
      { status: errorEdge?.data?.status, detail: errorEdge?.data?.detail },
      { status: "error", detail: "Peer certificate was rejected." }
    );
  });

  test("the canvas does not duplicate a runtime as an external system", async () => {
    const topology = fleetTopology();
    topology.external.push({
      id: "external:self",
      kind: "runtime",
      name: "Line runtime",
      via_protocol: ["discovery"],
      direction: "outbound",
    });
    const { graph } = await served(topology);
    assert.ok(
      remoteLineHost(graph).runtimes.some((runtime) => runtime.name === "Line runtime"),
      "the runtime itself stays visible"
    );
    assert.ok(
      !graph.external.some((external) => external.name === "Line runtime"),
      "the same runtime must not also appear as an external system"
    );
    assert.ok(
      graph.external.some((external) => external.name === "tcp/192.168.77.11:7447"),
      "unrelated external systems stay visible"
    );
  });

  test("the canvas never emits an edge to a node that does not exist", async () => {
    const { graph } = await served(fleetTopology());
    const ids = new Set<string>();
    for (const host of graph.hosts) {
      ids.add(host.id);
      for (const rt of [...host.runtimes, ...host.containers.flatMap((c) => c.runtimes)]) {
        ids.add(rt.id);
        rt.endpoints.forEach((e) => ids.add(e.id));
      }
    }
    graph.external.forEach((x) => ids.add(x.id));
    for (const link of graph.links) {
      assert.ok(
        ids.has(link.from) && ids.has(link.to),
        `link ${link.id} references known nodes`
      );
    }
  });

  // Where a link's arrow points is the server's, by the link's direction (specification 25 §5.7): the
  // Rust test `a_link_points_its_arrow_by_its_direction`. This proves that the edge draws it there.
  test("a link draws its arrow at the end the server names", () => {
    const link = (id: string, arrow: "from" | "to" | "none") => ({
      id,
      from: `endpoint:${id}`,
      to: `external:${id}`,
      protocol: "opcua",
      role: "client",
      status: "connected",
      proven: true,
      tone: "ok" as const,
      secure: false,
      arrow,
    });
    const ids = ["out", "in", "pubsub"];
    const graph = buildGraph({
      kind: "graph",
      title: "Devices & Connections",
      summary: "",
      hosts: [
        {
          id: "host:local",
          hostname: "this computer",
          label: "local host",
          health: "connected",
          containers: [],
          runtimes: [
            {
              id: "runtime:local",
              name: "truST runtime",
              mode: "online",
              health: "connected",
              detail: "",
              endpoints: ids.map((id) => ({
                id: `endpoint:${id}`,
                kind: "field",
                protocol: "opcua",
                name: id,
                role: "client",
                health: "connected",
                detail: "",
                draft: false,
                stateWord: "Connected",
                hoverText: "Connected",
              })),
            },
          ],
        },
      ],
      links: [link("out", "to"), link("in", "from"), link("pubsub", "none")],
      external: ids.map((id) => ({ id: `external:${id}`, name: id, kind: "server" })),
      faults: [],
    });
    const edge = (id: string) => graph.edges.find((candidate) => candidate.id === id);
    assert.ok(edge("out")?.markerEnd && !edge("out")?.markerStart, "outbound: the arrow points at the counterpart");
    assert.ok(edge("in")?.markerStart && !edge("in")?.markerEnd, "inbound: the arrow points at the runtime's end");
    assert.ok(!edge("pubsub")?.markerStart && !edge("pubsub")?.markerEnd, "another direction draws no arrow");
  });

  test("draft/pending wire links render dashed, connected links stay solid (honest: not yet a live link)", () => {
    const graph = buildGraph({
      kind: "graph",
      title: "Devices & Connections",
      summary: "",
      hosts: [
        {
          id: "host:local",
          hostname: "this computer",
          label: "local host",
          health: "connected",
          containers: [],
          runtimes: [
            {
              id: "runtime:local",
              name: "truST runtime",
              mode: "simulate",
              health: "stopped",
              detail: "",
              endpoints: [
                {
                  id: "endpoint:openot",
                  kind: "field",
                  protocol: "openot",
                  name: "OpenOT",
                  role: "client",
                  health: "pending",
                  detail: "",
                  draft: true,
                  stateWord: "DRAFT",
                  hoverText: "Pending",
                },
                {
                  id: "endpoint:ads",
                  kind: "field",
                  protocol: "ads",
                  name: "ADS",
                  role: "client",
                  health: "connected",
                  detail: "",
                  draft: false,
                  stateWord: "Connected",
                  hoverText: "Connected",
                },
              ],
            },
          ],
        },
      ],
      links: [
        {
          id: "link:openot",
          proven: false,
          tone: "neutral",
          from: "endpoint:openot",
          to: "external:openot",
          protocol: "openot",
          role: "client",
          status: "pending",
          secure: false,
        },
        {
          id: "link:ads",
          proven: true,
          tone: "ok",
          from: "endpoint:ads",
          to: "external:ads",
          protocol: "ads",
          role: "client",
          status: "connected",
          secure: false,
        },
        {
          id: "link:degraded",
          proven: true,
          tone: "warning",
          from: "endpoint:ads",
          to: "external:ads",
          protocol: "ads",
          role: "client",
          status: "degraded",
          secure: false,
        },
        {
          id: "link:configured",
          proven: false,
          tone: "neutral",
          from: "endpoint:ads",
          to: "external:ads",
          protocol: "ads",
          role: "client",
          status: "configured_policy",
          secure: false,
        },
        {
          id: "link:error",
          proven: true,
          tone: "error",
          from: "endpoint:ads",
          to: "external:ads",
          protocol: "ads",
          role: "client",
          status: "error",
          secure: false,
        },
        {
          id: "link:future-status",
          proven: false,
          tone: "neutral",
          from: "endpoint:ads",
          to: "external:ads",
          protocol: "ads",
          role: "client",
          status: "future_status",
          secure: false,
        },
      ],
      external: [
        { id: "external:openot", name: "openot peer", kind: "server" },
        { id: "external:ads", name: "ads server", kind: "server" },
      ],
      faults: [],
    });
    const draftEdge = graph.edges.find((edge) => edge.id === "link:openot");
    const liveEdge = graph.edges.find((edge) => edge.id === "link:ads");
    const degradedEdge = graph.edges.find((edge) => edge.id === "link:degraded");
    const configuredEdge = graph.edges.find((edge) => edge.id === "link:configured");
    const errorEdge = graph.edges.find((edge) => edge.id === "link:error");
    const futureStatusEdge = graph.edges.find((edge) => edge.id === "link:future-status");
    assert.ok(draftEdge, "expected the pending openot wire");
    assert.ok(liveEdge, "expected the connected ads wire");
    assert.strictEqual(draftEdge?.data?.dashed, true, "a pending link must render dashed, not as a live connection");
    assert.ok(!liveEdge?.data?.dashed, "a connected link must render solid");
    assert.strictEqual(configuredEdge?.data?.dashed, true, "configured intent is not a proven live link");
    assert.ok(!degradedEdge?.data?.dashed, "a proven degraded link stays solid and uses health styling");
    assert.ok(!errorEdge?.data?.dashed, "a proven failed link stays solid and uses error styling");
    assert.strictEqual(
      futureStatusEdge?.data?.dashed,
      true,
      "an unrecognized status must fail closed as unproven"
    );
  });

  test("draft/pending mesh peers drop a dashed bus wire; connected peers stay solid", () => {
    const graph = buildGraph({
      kind: "graph",
      meshBus: {
        id: "bus:mesh", label: "Mesh fabric", draft: true,
        drops: [
          { item: "endpoint:mesh-draft", proven: false, tone: "muted", hover_text: "Pending" },
          { item: "endpoint:mesh-live", proven: false, tone: "muted", hover_text: "Connected" },
          { item: "endpoint:mesh-future", proven: false, tone: "muted", hover_text: "Future Status" },
        ],
      },
      title: "Devices & Connections",
      summary: "",
      hosts: [
        {
          id: "host:local",
          hostname: "this computer",
          label: "local host",
          health: "connected",
          containers: [],
          runtimes: [
            {
              id: "runtime:local",
              name: "truST runtime",
              mode: "simulate",
              health: "stopped",
              detail: "",
              endpoints: [
                {
                  id: "endpoint:mesh-draft",
                  kind: "field",
                  protocol: "mesh",
                  name: "Mesh (draft)",
                  role: "peer",
                  health: "pending",
                  detail: "",
                  draft: true,
                  stateWord: "DRAFT",
                  hoverText: "Pending",
                },
                {
                  id: "endpoint:mesh-live",
                  kind: "field",
                  protocol: "mesh",
                  name: "Mesh (live)",
                  role: "peer",
                  health: "connected",
                  detail: "",
                  draft: false,
                  stateWord: "Connected",
                  hoverText: "Connected",
                },
                {
                  id: "endpoint:mesh-future",
                  kind: "field",
                  protocol: "mesh",
                  name: "Mesh (future status)",
                  role: "peer",
                  health: "future_status",
                  detail: "",
                  draft: false,
                  stateWord: "Future Status",
                  hoverText: "Future Status",
                },
              ],
            },
          ],
        },
      ],
      links: [],
      external: [],
      faults: [],
    });
    const draftMesh = graph.edges.find((edge) => edge.id === "mesh-endpoint:mesh-draft");
    const liveMesh = graph.edges.find((edge) => edge.id === "mesh-endpoint:mesh-live");
    const futureMesh = graph.edges.find((edge) => edge.id === "mesh-endpoint:mesh-future");
    const meshBus = graph.nodes.find((node) => node.id === "bus:mesh");
    assert.ok(draftMesh, "expected a bus wire for the draft mesh peer");
    assert.ok(liveMesh, "expected a bus wire for the live mesh peer");
    assert.strictEqual(draftMesh?.data?.dashed, true, "a pending mesh peer must render dashed");
    assert.strictEqual(liveMesh?.data?.dashed, true, "a mixed draft/live fabric stays dashed until all peers are live");
    assert.strictEqual(futureMesh?.data?.dashed, true, "an unrecognized mesh status must fail closed as unproven");
    assert.strictEqual(meshBus?.data?.draft, true, "mesh fabric must visibly carry the DRAFT state");
    assert.strictEqual(meshBus?.data?.showLabel, true, "a multi-peer mesh fabric needs its shared-bus label");
    assert.notStrictEqual(meshBus?.data?.color, "rgb(137,209,133)", "draft fabric must not use the live green");
    assert.strictEqual(draftMesh?.data?.color, meshBus?.data?.color, "draft mesh wires must use the same muted draft role as the bus");
    assert.strictEqual(liveMesh?.data?.color, meshBus?.data?.color, "mixed mesh fabric wires stay muted while any peer is draft");
  });

  test("an all-proven degraded/error mesh renders solid", () => {
    const graph = buildGraph({
      kind: "graph",
      meshBus: {
        id: "bus:mesh", label: "Mesh fabric", draft: false,
        drops: [
          { item: "endpoint:mesh-degraded", proven: true, tone: "warning", hover_text: "Degraded — Mesh peer latency is elevated." },
          { item: "endpoint:mesh-error", proven: true, tone: "error", hover_text: "Error — Mesh peer authentication failed." },
        ],
      },
      title: "Devices & Connections",
      summary: "",
      hosts: [
        {
          id: "host:local",
          hostname: "this computer",
          label: "local host",
          health: "connected",
          containers: [],
          runtimes: [
            {
              id: "runtime:local",
              name: "truST runtime",
              mode: "simulate",
              health: "connected",
              detail: "",
              endpoints: [
                {
                  id: "endpoint:mesh-degraded",
                  kind: "field",
                  protocol: "mesh",
                  name: "Mesh (degraded)",
                  role: "peer",
                  health: "degraded",
                  detail: "Mesh peer latency is elevated.",
                  draft: false,
                  stateWord: "Degraded",
                  hoverText: "Degraded — Mesh peer latency is elevated.",
                },
                {
                  id: "endpoint:mesh-error",
                  kind: "field",
                  protocol: "mesh",
                  name: "Mesh (error)",
                  role: "peer",
                  health: "error",
                  detail: "Mesh peer authentication failed.",
                  draft: false,
                  stateWord: "Error",
                  hoverText: "Error — Mesh peer authentication failed.",
                },
              ],
            },
          ],
        },
      ],
      links: [],
      external: [],
      faults: [],
    });

    const degradedMesh = graph.edges.find((edge) => edge.id === "mesh-endpoint:mesh-degraded");
    const errorMesh = graph.edges.find((edge) => edge.id === "mesh-endpoint:mesh-error");
    const meshBus = graph.nodes.find((node) => node.id === "bus:mesh");
    assert.strictEqual(degradedMesh?.data?.dashed, false);
    assert.strictEqual(errorMesh?.data?.dashed, false);
    assert.deepStrictEqual(
      {
        color: degradedMesh?.data?.color,
        status: degradedMesh?.data?.status,
        detail: degradedMesh?.data?.detail,
      },
      {
        color: t.warn,
        status: "degraded",
        detail: "Mesh peer latency is elevated.",
      }
    );
    assert.deepStrictEqual(
      {
        color: errorMesh?.data?.color,
        status: errorMesh?.data?.status,
        detail: errorMesh?.data?.detail,
      },
      {
        color: t.danger,
        status: "error",
        detail: "Mesh peer authentication failed.",
      }
    );
    assert.strictEqual(meshBus?.data?.draft, false);
  });

  test("production-shaped mesh links retain each configured peer status and detail on the shared fabric", async () => {
    const { graph: canvas } = await served(fleetTopology());
    const rendered = buildGraph(canvas);
    const peer = rendered.edges.find((edge) => edge.data?.detail === "tcp/192.168.77.11:7447");

    assert.ok(peer, "the runtime's configured mesh target must remain wired to the shared fabric");
    assert.deepStrictEqual(
      {
        dashed: peer?.data?.dashed,
        status: peer?.data?.status,
        detail: peer?.data?.detail,
      },
      {
        dashed: false,
        status: "degraded",
        detail: "tcp/192.168.77.11:7447",
      }
    );
  });

  test("single-peer mesh fabric suppresses redundant bus label", () => {
    const graph = buildGraph({
      kind: "graph",
      meshBus: {
        id: "bus:mesh", draft: true,
        drops: [{ item: "endpoint:mesh-draft", proven: false, tone: "muted", hover_text: "Pending" }],
      },
      title: "Devices & Connections",
      summary: "",
      hosts: [
        {
          id: "host:local",
          hostname: "this computer",
          label: "local host",
          health: "connected",
          containers: [],
          runtimes: [
            {
              id: "runtime:local",
              name: "truST runtime",
              mode: "simulate",
              health: "stopped",
              detail: "",
              endpoints: [
                {
                  id: "endpoint:mesh-draft",
                  kind: "field",
                  protocol: "mesh",
                  name: "Mesh (draft)",
                  role: "peer",
                  health: "pending",
                  detail: "",
                  draft: true,
                  stateWord: "DRAFT",
                  hoverText: "Pending",
                },
              ],
            },
          ],
        },
      ],
      links: [],
      external: [],
      faults: [],
    });
    const meshBus = graph.nodes.find((node) => node.id === "bus:mesh");
    const meshBusData = meshBus?.data as { handles?: Array<{ x: number }> } | undefined;
    const meshBusWidth = Number(meshBus?.style?.width ?? 0);
    assert.ok(meshBus, "expected a mesh fabric bus node");
    assert.strictEqual(meshBus?.data?.showLabel, false, "a one-peer mesh fabric should not add a redundant floating label");
    assert.strictEqual(
      meshBusData?.handles?.[0]?.x,
      meshBusWidth / 2,
      "a one-peer bus keeps the endpoint handle centered"
    );
  });

  // An external system's label and what it presents are the server's, worded by the panel's rules
  // (specification 25 §5.7 and §5.15): the Rust tests `external_counterparts_use_product_names`
  // (crates/trust-devices/src/view/tests/devices.rs) and
  // `an_external_system_is_named_and_described_from_its_link_as_the_panel_does` (canvas). This
  // proves that the node draws them, and words nothing of its own from the link.
  test("an external node draws the label and the presents line the server gives", () => {
    const graph = buildGraph({
      kind: "graph",
      title: "Devices & Connections",
      summary: "",
      hosts: [],
      links: [
        {
          id: "link:opcua-client",
          proven: true,
          tone: "ok",
          from: "endpoint:opcua-client",
          to: "external:opcua:server",
          protocol: "opcua_client",
          role: "client",
          status: "connected",
          secure: false,
        },
      ],
      external: [
        {
          id: "external:opcua:server",
          name: "opcua_client line-a",
          kind: "server",
          label: "OPC UA server line-a",
          presents: "OPC UA server",
          summary: [{ label: "Presents", value: "OPC UA server", wide: false }],
        },
      ],
      faults: [],
    });
    const external = graph.nodes.find((node) => node.id === "external:opcua:server");
    assert.ok(external, "expected the external system's node");
    assert.strictEqual(external?.data.label, "OPC UA server line-a");
    assert.strictEqual(external?.data.sub, "OPC UA server");
    assert.deepStrictEqual(external?.data.summary, [{ label: "Presents", value: "OPC UA server", wide: false }]);
  });

  // A server's summary (where it listens, what it exposes, its clients and what verifies them) is
  // the server's, as the panel's inspector words it (specification 25 §5.15): the Rust tests
  // `server_summaries_say_where_and_what` (crates/trust-devices/src/view/tests/connections.rs)
  // and `a_server_connection_carries_the_panels_settings_summary` (crates/trust-devices/src/canvas).

  test("ADS server live client count survives topology to endpoint node data", async () => {
    const topology: FleetTopologyResponse = {
      schema_version: 3,
      hosts: [
        {
          host_id: "host:local",
          hostname: "This computer",
          arch: "aarch64",
          os: "linux",
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "runtime:local",
              name: "truST runtime",
              control_endpoint: "tcp://127.0.0.1:9000",
              mode: "simulate",
              cycle_ms: 10,
              health: "connected",
              detail: "Running.",
              endpoints: [
                {
                  id: "endpoint:ads-server",
                  kind: "service",
                  protocol: "ads_server",
                  name: "ADS server",
                  role: "server",
                  health: "connected",
                  detail: "ADS server runtime is active and listening.",
                  live: {
                    value: {
                      connected_clients: 3,
                      proof_status: "external_client_verified",
                      external_client_verified: true,
                      external_client_kind: "loopback-ads-client",
                      external_client_name: "trust-runtime-doctor",
                    },
                    last_seen_ms: 99,
                  },
                  params: {
                    listen: "127.0.0.1:48898",
                    ams_net_id: "127.0.0.1.1.1",
                    ads_port: 851,
                    expose: ["global.TankLevel"],
                  },
                  owned: true,
                  supports_test: false,
                },
              ],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };

    const { graph: canvas } = await served(topology);
    const endpoint = remoteLineHost(canvas, "host:local").runtimes[0].endpoints[0];
    assert.deepStrictEqual(endpoint?.live?.value, {
      connected_clients: 3,
      proof_status: "external_client_verified",
      external_client_verified: true,
      external_client_kind: "loopback-ads-client",
      external_client_name: "trust-runtime-doctor",
    });

    const graph = buildGraph(canvas);
    const node = graph.nodes.find((item) => item.id === endpoint?.id);
    assert.deepStrictEqual(node?.data.live, {
      value: {
        connected_clients: 3,
        proof_status: "external_client_verified",
        external_client_verified: true,
        external_client_kind: "loopback-ads-client",
        external_client_name: "trust-runtime-doctor",
      },
      last_seen_ms: 99,
    });
  });

  test("protocol filtering reports hidden degraded/faulted endpoints instead of silently losing them", async () => {
    const { graph } = await served(fleetTopology());
    const hidden = new Set(["mqtt"]);
    const filtered = applyFilter(graph, hidden);
    const report = filterReport(graph, hidden);

    const remainingEndpoints = filtered.hosts.flatMap((host) =>
      host.runtimes.flatMap((runtime) => runtime.endpoints)
    );
    assert.ok(
      !remainingEndpoints.some((endpoint) => endpoint.protocol === "mqtt"),
      "the protocol filter hides MQTT endpoints"
    );
    assert.strictEqual(report.hiddenEndpointCount, 1);
    assert.strictEqual(report.hiddenAttentionCount, 1);
    assert.strictEqual(report.hiddenFaultCount, 1);
    assert.strictEqual(report.hiddenWarningCount, 1);
    assert.strictEqual(report.hiddenErrorCount, 0);
    remoteLineHost(filtered);
    assert.strictEqual(
      filtered.summary,
      "2 hosts · 1 runtime · 2 endpoints",
      "footer summary follows visible endpoint nodes after filtering"
    );
  });

  // --- Multi-runtime merge (§10/§12.10) ------------------------------------
  // The merge's rules (one host per identity, unioned runtimes, configured endpoints staying on
  // their live runtime) are the Rust tests `merge_unions_hosts_and_keeps_the_first_host_facts` and
  // `configured_endpoints_stay_on_the_live_runtime` (crates/trust-devices/src/topology/tests).
  test("configured ADS overlay on a live simulator says restart required, not stopped", async () => {
    const live: FleetTopologyResponse = {
      schema_version: 4,
      hosts: [
        {
          host_id: "host:local",
          hostname: "raspberrypi",
          arch: "aarch64",
          os: "linux",
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "RESOURCE",
              name: "RESOURCE",
              mode: "simulate",
              cycle_ms: 50,
              health: "simulate",
              detail: "Runtime answered fleet.topology from its control channel.",
              source: "self",
              endpoints: [],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };
    const configured: FleetTopologyResponse = JSON.parse(JSON.stringify(live));
    configured.hosts[0].runtimes[0] = {
      runtime_id: "ADS live TwinCAT",
      name: "ADS live TwinCAT",
      mode: "stopped",
      cycle_ms: 50,
      health: "configured_policy",
      detail: "Configured in project files; runtime is not running.",
      source: "config",
      endpoints: [
        {
          id: "endpoint:ADS live TwinCAT:ads",
          kind: "service",
          protocol: "ads",
          name: "ADS client",
          role: "client",
          health: "configured_policy",
          detail: "Configured in ADS project config; runtime is not running.",
          owned: true,
          supports_test: true,
          source: "config",
        },
      ],
    };

    const { graph } = await served(live, { simulator: true, project: configured });
    const runtime = graph.hosts[0]?.runtimes[0];
    assert.strictEqual(
      runtime?.health,
      "simulate",
      "a running simulator must not become Stopped because a new ADS endpoint needs restart"
    );
    assert.match(
      runtime?.endpoints[0]?.detail ?? "",
      /restart the runtime to apply/i,
      "the configured endpoint should tell the user to restart/apply, not claim the runtime is not running"
    );
  });

  test("a configured-but-unreachable fleet peer synthesizes an UNKNOWN node (not 'stopped'), never green", async () => {
    // The peer's probe as `runTargets` reports it; Rust reads it (specification 25, 5.1).
    const peer = (
      status: string,
      authFailureKind?: string,
      endpoint = "tcp://10.0.0.9:5510"
    ): CanvasRuntimeReport => ({ endpoint, label: "cell1", status, auth_failure_kind: authFailureKind });
    // With nothing that reports the project's runtime the simulator stands for it first on this
    // computer (specification 25 §5.6); the peer's computer follows.
    const peerHost = (graph: NCGraph) => graph.hosts[graph.hosts.length - 1];
    const unreachable = (await served(undefined, { peers: [peer("online_unreachable")] })).graph;
    const runtime = peerHost(unreachable).runtimes[0];
    // We don't know if it's stopped or just unreachable → "unknown" (grey/ghosted), never green.
    assert.strictEqual(runtime.health, "unknown", "unknown/grey, never connected/green");
    assert.strictEqual(runtime.mode, "unknown");
    assert.strictEqual(runtime.endpoints.length, 0);
    assert.strictEqual(peerHost(unreachable).hostname, "cell1");
    const missing = (await served(undefined, { peers: [peer("auth_failed", "missing")] })).graph;
    assert.strictEqual(peerHost(missing).runtimes[0].health, "error", "auth failure is a real error");
    assert.strictEqual(
      peerHost(missing).runtimes[0].detail,
      "No auth token provided — this runtime requires one."
    );
    const rejected = (await served(undefined, { peers: [peer("auth_failed", "rejected")] })).graph;
    assert.strictEqual(
      peerHost(rejected).runtimes[0].detail,
      "Auth token rejected — check it and try again."
    );
    const reachable = (
      await served(undefined, {
        peers: [
          {
            ...peer("online_reachable"),
            topology: { ok: fleetTopology() },
            connectors: { ok: { connectors: [] } },
          },
        ],
      })
    ).graph;
    assert.strictEqual(
      peerHost(reachable).runtimes[0].name,
      "Line runtime",
      "a reachable peer uses its real fleet.topology, not a synthetic node"
    );
    const endpointless = await served(undefined, { peers: [peer("online_unreachable", undefined, "")] });
    assert.ok(
      endpointless.graph.hosts.every((host) => host.hostname !== "cell1"),
      "no endpoint → no node for the peer"
    );
  });

  test("peer topology failures show in the banner without hiding the local view", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      peers: [
        {
          endpoint: "tcp://10.0.0.9:5510",
          label: "peer-a",
          status: "online_reachable",
          topology: { error: "unknown connector confidence" },
          connectors: { ok: { connectors: [] } },
        },
      ],
    });
    assert.ok(
      graph.hosts.some((host) => host.id === "host:this-computer"),
      "the local runtime remains visible"
    );
    assert.strictEqual(graph.banner?.kind, "error");
    assert.match(graph.banner?.text ?? "", /^Peer topology degraded: .*unknown connector confidence/);
  });

  test("auth-failed synthetic runtime nodes keep control endpoint for inspector actions", async () => {
    const endpoint = "tcp://127.0.0.1:33101";
    const { graph } = await served(undefined, {
      peers: [{ endpoint, label: "discoveredcell", status: "auth_failed", auth_failure_kind: "rejected" }],
    });
    const rendered = buildGraph(graph).nodes.find(
      (node) => node.type === "runtime" && node.data.label === "discoveredcell"
    );
    assert.ok(rendered, "synthetic auth-failed runtime node should render");
    assert.strictEqual(
      rendered?.data.controlEndpoint,
      endpoint,
      "runtime inspector actions need the endpoint for Set auth token and Set as run target"
    );
  });

  test("a new project with no configured runtime shows the local simulator node, not an empty screen", async () => {
    const { graph } = await served(undefined, { runMode: "simulate" });
    assert.strictEqual(graph.kind, "graph");
    assert.strictEqual(graph.hosts.length, 1);
    const runtime = graph.hosts[0].runtimes[0];
    assert.ok(runtime, "local simulator runtime node is always present");
    assert.notStrictEqual(runtime.health, "connected", "honest: not green until proven");
  });

  test("a stopped local control socket renders neutral stopped state, not an alarm fault", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      facts: {
        failure: {
          kind: "stale_runtime",
          message: "Runtime not reachable: unix:///tmp/trust-runtime-line-123.sock",
        },
      },
    });
    const runtime = graph.hosts[0].runtimes[0];
    assert.strictEqual(runtime.health, "stopped", "stopped local runtime is neutral, not red");
    assert.deepStrictEqual(graph.faults, [], "stopped local runtime must not spend the red issue channel");
    assert.strictEqual(graph.banner?.kind, "info", "guidance stays neutral/info");
    assert.ok(
      !JSON.stringify(graph).includes("unix:///tmp/trust-runtime-line"),
      "raw local socket paths must not leak into the rendered graph"
    );
  });

  test("a running local simulator renders as a connected runtime node", async () => {
    const { graph } = await served(undefined, { runMode: "simulate", facts: { simulator: RUNNING } });
    assert.strictEqual(graph.hosts[0].runtimes[0].health, "connected");
  });

  test("a live local simulator topology replaces the stopped project overlay instead of twinning", async () => {
    const liveTopology: FleetTopologyResponse = {
      schema_version: 3,
      hosts: [
        {
          host_id: "host:this-computer",
          hostname: os.hostname(),
          arch: process.arch,
          os: process.platform,
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "RESOURCE",
              name: "RESOURCE",
              control_endpoint: "unix:///tmp/trust-local-sim.sock",
              mode: "simulate",
              cycle_ms: 20,
              health: "simulate",
              detail: "Online",
              source: "self",
              endpoints: [
                {
                  id: "endpoint:live:simulated",
                  kind: "field",
                  protocol: "simulated",
                  name: "Simulated I/O",
                  role: "owned_driver",
                  health: "connected",
                  detail: "Live",
                  owned: true,
                  supports_test: true,
                },
              ],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };
    const offlineProjectTopology: FleetTopologyResponse = {
      schema_version: 4,
      hosts: [
        {
          host_id: "host:this-computer",
          hostname: os.hostname(),
          arch: process.arch,
          os: process.platform,
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "ADS live TwinCAT",
              name: "ADS live TwinCAT",
              control_endpoint: "unix:///tmp/trust-local-sim.sock",
              mode: "stopped",
              cycle_ms: 20,
              health: "configured_policy",
              detail: "Configured in project files; runtime is not running.",
              source: "config",
              endpoints: [
                {
                  id: "endpoint:ADS live TwinCAT:simulated",
                  kind: "field",
                  protocol: "simulated",
                  name: "Simulated I/O",
                  role: "owned_driver",
                  health: "configured_policy",
                  detail: "Configured in io.toml; runtime is not running.",
                  owned: true,
                  supports_test: true,
                  source: "config",
                },
                {
                  id: "endpoint:ADS live TwinCAT:ads",
                  kind: "service",
                  protocol: "ads",
                  name: "ADS client",
                  role: "client",
                  health: "configured_policy",
                  detail: "Configured in ADS project config; runtime is not running.",
                  owned: true,
                  supports_test: true,
                  source: "config",
                },
              ],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };
    const { graph } = await served(liveTopology, {
      simulator: true,
      project: offlineProjectTopology,
    });

    assert.strictEqual(graph.hosts.length, 1, "local simulator stays on one host");
    assert.strictEqual(graph.summary, "1 host · 1 runtime · 2 endpoints");
    const runtimes = graph.hosts[0].runtimes;
    assert.strictEqual(runtimes.length, 1, "one local simulator runtime, not RESOURCE + configured project twin");
    assert.strictEqual(runtimes[0].name, "Simulator", "ST resource names must not replace the run target");
    // The runtime's own state names its health (specification 25 §5.5): it simulates, drawn
    // "Running" in green, as a connected runtime is.
    assert.strictEqual(runtimes[0].health, "simulate");
    assert.strictEqual(
      runtimes[0].endpoints.filter((endpoint) => endpoint.protocol === "simulated").length,
      1,
      "the project-file overlay must not duplicate the already-live Simulated I/O endpoint"
    );
    assert.ok(
      runtimes[0].endpoints.some((endpoint) => endpoint.protocol === "ads"),
      "configured ADS endpoint stays visible while it waits for restart"
    );
    assert.match(
      runtimes[0].endpoints.find((endpoint) => endpoint.protocol === "ads")?.detail ?? "",
      /restart the runtime to apply/i,
      "pending ADS endpoint explains the required restart"
    );
  });

  test("a live local simulator topology hides raw ST resource names even when mode is missing", async () => {
    const liveTopology: FleetTopologyResponse = {
      schema_version: 3,
      hosts: [
        {
          host_id: "host:this-computer",
          hostname: os.hostname(),
          arch: process.arch,
          os: process.platform,
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "RESOURCE",
              name: "RESOURCE",
              control_endpoint: "unix:///tmp/trust-local-sim.sock",
              mode: "",
              cycle_ms: 20,
              health: "connected",
              detail: "Online",
              endpoints: [],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };

    const { graph } = await served(liveTopology, { simulator: true });

    assert.strictEqual(graph.hosts[0].runtimes[0].name, "Simulator");
  });

  test("automatic_inventory draws managed programs and unsaved runtime announcements on open and refresh", async () => {
    // §5.2 and §5.6. A report arrives independently of a user search or a saved controller.
    // Render the language server answer before opening Edit, then on a fresh inventory round.
    const announcement = JSON.stringify({
      event: "device", id: "discovery-card", addresses: ["192.0.2.3"],
      finds: [{
        protocol: "trust_runtime", source: "mdns", confidence: "confirmed",
        identity: { id: "b9e204f976fc4df1af98951f84708327", name: "Sorter", control: "tcp://192.0.2.3:9901" },
        params: { host: "192.0.2.3", name: "Sorter", control_endpoint: "tcp://192.0.2.3:9901" },
      }],
    });
    const facts = {
      computers: [{ name: "Cabinet", ssh: "192.0.2.3:22" }],
      managed: [
        { name: "Press", control_endpoint: "tcp://127.0.0.1:9901", state: "stopped" },
        { name: "Mixer", control_endpoint: "tcp://127.0.0.1:9902", state: "running" },
      ],
      runtime_inventory: [announcement],
    };
    const open = async () => {
      const { graph } = await served(undefined, { runMode: "simulate", facts });
      const local = graph.hosts.find((host) => host.hostname === "This computer");
      const cabinet = graph.hosts.find((host) => host.hostname === "Cabinet");
      assert.ok(local && cabinet);
      assert.deepStrictEqual(local.runtimes.map((rt) => rt.name).sort(), ["Mixer", "Press", "Simulator"]);
      assert.strictEqual(local.runtimes.find((rt) => rt.name === "Press")?.lifecycleState, "stopped");
      assert.strictEqual(cabinet.runtimes.length, 1);
      const sorter = cabinet.runtimes[0];
      assert.strictEqual(sorter.name, "Sorter");
      assert.strictEqual(sorter.stateWord, "Discovered");
      assert.strictEqual(sorter.controlAddress, "192.0.2.3:9901");
      assert.strictEqual(sorter.controlEndpoint, undefined);
      assert.deepStrictEqual(sorter.controls, []);
      assert.strictEqual(cabinet.controlRoute, undefined);
      const { nodes, edges } = buildGraph(graph);
      assert.strictEqual(edges.length, 0);
      assert.ok(!nodes.some((node) => node.type === "slot"));
      assert.strictEqual(nodes.filter((node) => node.type === "runtime").length, 4);
      assert.strictEqual(nodes.find((node) => node.id === sorter.id)?.parentId, cabinet.id);
      return nodes.filter((node) => node.type === "runtime").map((node) => node.id).sort();
    };
    const ids = await open();
    facts.runtime_inventory.push(announcement);
    facts.managed.reverse();
    assert.deepStrictEqual(await open(), ids, "repeated announcements never add a second program");
  });

  test("managed local runtimes are injected under the existing This computer host", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      facts: {
        managed: [
          { name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state: "stopped" },
          { name: "cell2", control_endpoint: "tcp://127.0.0.1:9903", state: "running" },
        ],
      },
    });
    assert.strictEqual(
      graph.hosts.filter((host) => host.hostname === "This computer").length,
      1,
      "local simulator and managed local runtimes share one This computer host"
    );
    assert.strictEqual(graph.hosts.length, 1, "managed injection must not draw a duplicate host");
    assert.strictEqual(graph.summary, "1 host · 3 runtimes · 0 endpoints");
    const managedHost = graph.hosts[0];
    const cell1 = managedHost?.runtimes.find((r) => r.managedName === "cell1");
    const cell2 = managedHost?.runtimes.find((r) => r.managedName === "cell2");
    assert.ok(cell1?.managed === true && cell2?.managed === true, "nodes are marked managed");
    assert.strictEqual(cell1?.health, "stopped", "stopped managed runtime is honest grey");
    assert.strictEqual(cell2?.health, "connected", "running managed runtime is green");
  });

  test("managed starting runtime is pending with an Updating control", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      facts: { managed: [{ name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state: "starting" }] },
    });
    const runtime = graph.hosts
      .flatMap((host) => host.runtimes)
      .find((candidate) => candidate.managedName === "cell1");
    assert.strictEqual(runtime?.health, "pending");
    assert.strictEqual(runtime?.lifecycleState, "starting");
    assert.strictEqual(runtime?.detail, "Starting managed local runtime…");

    const controls = runtime?.controls ?? [];
    assert.strictEqual(controls[0].action, "none");
    assert.strictEqual(controls[0].label, "Updating…");
    assert.strictEqual(controls[0].enabled, false);
  });

  test("managed stopping runtime is pending with an Updating control", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      facts: { managed: [{ name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state: "stopping" }] },
    });
    const runtime = graph.hosts
      .flatMap((host) => host.runtimes)
      .find((candidate) => candidate.managedName === "cell1");
    assert.strictEqual(runtime?.health, "pending");
    assert.strictEqual(runtime?.lifecycleState, "stopping");
    assert.strictEqual(runtime?.detail, "Stopping managed local runtime…");

    const controls = runtime?.controls ?? [];
    assert.strictEqual(controls[0].action, "none");
    assert.strictEqual(controls[0].label, "Updating…");
    assert.strictEqual(controls[0].enabled, false);
  });

  test("managed unavailable runtime fails closed with Start disabled", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      facts: { managed: [{ name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state: "unavailable" }] },
    });
    const runtime = graph.hosts
      .flatMap((host) => host.runtimes)
      .find((candidate) => candidate.managedName === "cell1");
    assert.strictEqual(runtime?.health, "error");
    assert.strictEqual(runtime?.lifecycleState, "unavailable");
    assert.strictEqual(runtime?.detail, "Status unavailable — refresh before starting.");

    const controls = runtime?.controls ?? [];
    assert.strictEqual(controls[0].action, "managedStart");
    assert.strictEqual(controls[0].label, "Start");
    assert.strictEqual(controls[0].enabled, false);
  });

  test("selected run target is projected onto the graph node and rendered node data", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      facts: {
        managed: [
          { name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state: "stopped" },
          { name: "cell2", control_endpoint: "tcp://127.0.0.1:9903", state: "running" },
        ],
        session: { run_target: "cell1" },
      },
    });
    const cell1 = graph.hosts[0].runtimes.find((runtime) => runtime.managedName === "cell1");
    const cell2 = graph.hosts[0].runtimes.find((runtime) => runtime.managedName === "cell2");
    const simulator = graph.hosts[0].runtimes.find((runtime) => runtime.id === "runtime:local");

    assert.strictEqual(cell1?.runTarget, true, "the selected managed runtime gets a run-target flag");
    assert.strictEqual(cell2?.runTarget, false, "non-selected managed runtimes are not flagged");
    assert.strictEqual(simulator?.runTarget, false, "the simulator is not flagged when a managed runtime is selected");

    const rendered = buildGraph(graph).nodes.find((node) => node.type === "runtime" && node.id === cell1?.id);
    assert.strictEqual(rendered?.data.runTarget, true, "React Flow runtime node data carries the flag");
  });

  test("a managed runtime already shown via fleet.topology is NOT doubled, and the surviving node stays OWNED (managed)", async () => {
    const peerTopology = {
      schema_version: 3 as const,
      hosts: [
        {
          host_id: "fleet:peer",
          hostname: "peer",
          arch: "",
          os: "",
          ips: [],
          containers: [],
          runtimes: [
            {
              runtime_id: "fleet:peer:rt",
              name: "cell1",
              control_endpoint: "tcp://127.0.0.1:9902",
              mode: "online",
              cycle_ms: 0,
              health: "connected",
              detail: "",
              endpoints: [],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };
    const { graph } = await served(undefined, {
      peers: [
        {
          endpoint: "tcp://127.0.0.1:9902",
          label: "peer",
          status: "online_reachable",
          topology: { ok: peerTopology },
          connectors: { ok: { connectors: [] } },
        },
      ],
      facts: { managed: [{ name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state: "running" }] },
    });
    // The endpoint is already shown via the peer topology → no separate managed host injected …
    assert.ok(
      !graph.hosts.some((h) => h.id === "host:managed-local"),
      "no duplicate managed node for an endpoint already on the canvas"
    );
    // … and the EXISTING node is annotated managed, so it keeps owned Start/Stop/Logs (not a remote).
    const surviving = graph.hosts
      .flatMap((h) => h.runtimes)
      .find((r) => r.controlEndpoint === "tcp://127.0.0.1:9902");
    assert.ok(surviving, "the topology node survives");
    assert.strictEqual(surviving?.managed, true, "surviving node is marked managed (owned lifecycle)");
    assert.strictEqual(surviving?.managedName, "cell1", "carries the managed runtime name");
    // It must therefore render managed Start/Stop (running → Stop), not remote Connect/Disconnect.
    const controls = surviving?.controls ?? [];
    assert.strictEqual(controls[0].action, "managedStop");
    assert.ok(controls.some((c) => c.action === "openRuntimeLogs"), "owned node offers Logs");
  });

  test("managed status overrides stale health on an existing fleet topology node", async () => {
    const expected = [
      ["running", "connected", "Running (managed local runtime).", "managedStop", true],
      ["stopped", "stopped", "Stopped — Start it from this node.", "managedStart", true],
      ["starting", "pending", "Starting managed local runtime…", "none", false],
      ["stopping", "pending", "Stopping managed local runtime…", "none", false],
      [
        "unavailable",
        "error",
        "Status unavailable — refresh before starting.",
        "managedStart",
        false,
      ],
    ] as const;

    for (const [state, health, detail, action, enabled] of expected) {
      const topology: FleetTopologyResponse = {
        schema_version: 3,
        hosts: [
          {
            host_id: "fleet:peer",
            hostname: "peer",
            arch: "",
            os: "",
            ips: [],
            containers: [],
            runtimes: [
              {
                runtime_id: "fleet:peer:rt",
                name: "cell1",
                control_endpoint: "tcp://127.0.0.1:9902",
                mode: "online",
                cycle_ms: 0,
                health: "connected",
                detail: "Stale topology health.",
                endpoints: [],
              },
            ],
          },
        ],
        links: [],
        shared: [],
        external: [],
      };
      const { graph } = await served(undefined, {
        peers: [
          {
            endpoint: "tcp://127.0.0.1:9902",
            label: "peer",
            status: "online_reachable",
            topology: { ok: topology },
            connectors: { ok: { connectors: [] } },
          },
        ],
        facts: { managed: [{ name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state }] },
      });
      const runtime = graph.hosts.flatMap((host) => host.runtimes).find((item) => item.name === "cell1");
      assert.strictEqual(runtime?.health, health, `${state} health must come from managed status`);
      assert.strictEqual(runtime?.lifecycleState, state, `${state} lifecycle label must remain authoritative`);
      assert.strictEqual(runtime?.detail, detail, `${state} detail must come from managed status`);
      const controls = runtime?.controls ?? [];
      assert.strictEqual(controls[0].action, action, `${state} must expose the correct primary action`);
      assert.strictEqual(controls[0].enabled, enabled, `${state} must use authoritative action availability`);
    }
  });

  test("live managed topology preserves the stopped project runtime instead of morphing the canvas", async () => {
    const liveTopology: FleetTopologyResponse = {
      schema_version: 3,
      hosts: [
        {
          host_id: "host:this-computer",
          hostname: "This computer",
          arch: "aarch64",
          os: "linux",
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "runtime:cell1",
              name: "cell1",
              control_endpoint: "tcp://127.0.0.1:9902",
              mode: "online",
              cycle_ms: 10,
              health: "connected",
              detail: "Running (managed local runtime).",
              endpoints: [
                {
                  id: "endpoint:cell1:simulated",
                  kind: "field",
                  protocol: "simulated",
                  name: "Simulated",
                  role: "owned_driver",
                  health: "connected",
                  detail: "Driver is healthy.",
                  owned: true,
                  supports_test: true,
                },
              ],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };
    const offlineProjectTopology: FleetTopologyResponse = {
      schema_version: 3,
      hosts: [
        {
          host_id: "host:this-computer",
          hostname: "This computer",
          arch: "aarch64",
          os: "linux",
          ips: ["127.0.0.1"],
          containers: [],
          runtimes: [
            {
              runtime_id: "runtime:project",
              name: "truST runtime",
              mode: "simulate",
              cycle_ms: 10,
              health: "configured_policy",
              detail: "Stopped - configured in this project.",
              endpoints: [
                {
                  id: "endpoint:project:simulated",
                  kind: "field",
                  protocol: "simulated",
                  name: "Simulated",
                  role: "owned_driver",
                  health: "configured_policy",
                  detail: "Configured in io.toml.",
                  owned: true,
                  supports_test: true,
                },
              ],
            },
          ],
        },
      ],
      links: [],
      shared: [],
      external: [],
    };

    const { graph } = await served(liveTopology, {
      endpoint: "tcp://127.0.0.1:9902",
      project: offlineProjectTopology,
      runMode: "simulate",
      facts: { managed: [{ name: "cell1", control_endpoint: "tcp://127.0.0.1:9902", state: "running" }] },
    });

    assert.strictEqual(graph.hosts.length, 1, "same computer stays one host");
    assert.strictEqual(graph.summary, "1 host · 2 runtimes · 2 endpoints");
    const runtimes = graph.hosts[0].runtimes;
    assert.deepStrictEqual(
      runtimes.map((runtime) => runtime.name).sort(),
      ["Simulator", "cell1"],
      "managed Start must not delete the project runtime the user just saw"
    );
    const cell1 = runtimes.find((runtime) => runtime.name === "cell1");
    const projectRuntime = runtimes.find((runtime) => runtime.name === "Simulator");
    assert.strictEqual(cell1?.managed, true, "managed runtime keeps owned lifecycle controls");
    assert.strictEqual(cell1?.health, "connected", "started managed runtime is honestly running");
    assert.strictEqual(
      projectRuntime?.health,
      "stopped",
      "project runtime remains visible with an honest stopped state"
    );
  });

  test("a runtime start failure renders an error node + retry banner, not a failure screen", async () => {
    const { graph } = await served(undefined, {
      runMode: "simulate",
      facts: { failure: { kind: "port_conflict", message: "The runtime port is already in use." } },
    });
    assert.strictEqual(graph.hosts[0].runtimes[0].health, "error");
    assert.ok(graph.banner, "failure surfaces an inline banner");
    assert.ok(graph.banner?.actions.some((a) => a.action === "startLocalSimulator"));
  });

  // --- Failure classification ----------------------------------------------
  // The kinds are the language server's (`trust-lsp.runTargets`, action `failure`), proven by
  // crates/trust-lsp/src/handlers/commands/run_targets/connect_tests.rs. Catches a failure that does not reach the server,
  // or comes back without its text.
  test("classifyRuntimeStartFailure takes the failure's kind from the language server", async () => {
    const failure = await classifyRuntimeStartFailure(new Error("spawn trust-runtime ENOENT"));
    assert.strictEqual(failure.kind, "missing_binary");
    assert.strictEqual(failure.message, "Required runtime/debug binary was not found.");
    assert.strictEqual(failure.detail, "spawn trust-runtime ENOENT");
  });

  // OPC UA client test failures render user-facing recovery text, not raw backend tokens: the Rust
  // test `opcua_test_failures_have_recovery_text` (crates/trust-devices/src/actions/tests/config.rs).

  // P2 regression guard (UX overhaul §9): the Network Canvas is the comms front door — it must own
  // communication setup in-canvas and never send the user (by command, panel import, OR copy) back to
  // the old Communication panel. (The shared ../communication/{schemaForm,capability,runtimeComm}
  // modules are fine — they're reused code, not the panel.)
  test("Network Canvas owns comms in-canvas — no Communication-panel command, import, or copy", () => {
    const root = path.resolve(__dirname, "..", "..", "..");
    const panelSource = fs.readFileSync(
      path.join(root, "src", "networkCanvas", "networkCanvasPanel.ts"),
      "utf8"
    );
    for (const forbidden of [
      "communication.openPanel",
      "communicationPanel",
      "Open Communication",
    ]) {
      assert.ok(
        !panelSource.includes(forbidden),
        `Network Canvas must not reference "${forbidden}" — comms setup lives in-canvas, not the old Communication panel.`
      );
    }
  });

  test("conditional schema fields render only for the selected backend", () => {
    const gpioSchema: CommProtocolSchema = {
      id: "gpio",
      driver: "Gpio",
      title: "GPIO",
      purpose: "Configure GPIO lines.",
      lifecycle_effect: "restart_required",
      supports_test: false,
      supports_multi_instance: true,
      actions: ["add", "upsert"],
      fields: [
        {
          id: "backend",
          label: "Backend",
          type: "enum",
          required: true,
          advanced: false,
          secret: false,
          help: "Backend.",
          default: "libgpiod",
          options: ["libgpiod", "sysfs"],
        },
        {
          id: "chip",
          label: "GPIO chip",
          type: "path",
          required: true,
          advanced: false,
          secret: false,
          help: "libgpiod chip.",
          default: "/dev/gpiochip0",
          visible_when: { field: "backend", equals: "libgpiod" },
        },
        {
          id: "sysfs_base",
          label: "Sysfs base",
          type: "path",
          required: true,
          advanced: false,
          secret: false,
          help: "sysfs root.",
          default: "/sys/class/gpio",
          visible_when: { field: "backend", equals: "sysfs" },
        },
      ],
    };

    assert.deepStrictEqual(
      visibleSchemaFields(gpioSchema, { backend: "libgpiod" }).map((field) => field.id),
      ["backend", "chip"]
    );
    assert.deepStrictEqual(
      visibleSchemaFields(gpioSchema, { backend: "sysfs" }).map((field) => field.id),
      ["backend", "sysfs_base"]
    );
    // On submit the server evaluates the predicates again and saves only the shown fields: the Rust
    // tests `a_saved_form_writes_only_the_fields_its_backend_shows` (crates/trust-devices/src/canvas)
    // and `hidden_conditional_fields_are_not_submitted`.
    const inspectorSource = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "src", "networkCanvas", "webview", "NodeInspector.tsx"),
      "utf8"
    );
    assert.ok(
      inspectorSource.includes("visibleSchemaFields(protoSchema, values)") &&
        inspectorSource.includes("visibleFields.map((field)"),
      "endpoint edits must render only visible conditional fields"
    );
  });
});

// A runtime's `fleet.topology` answer of schema version 3 (links with IDs and roles); the server
// reads versions 2 to 4 (specification 25 §5.6).
function fleetTopology(): FleetTopologyResponse {
  return {
    schema_version: 3,
    hosts: [
      {
        host_id: "host:trust-pi",
        hostname: "trust-pi",
        arch: "aarch64",
        os: "linux",
        ips: ["192.168.77.10"],
        containers: [],
        runtimes: [
          {
            runtime_id: "runtime-a",
            name: "Line runtime",
            web_listen: "0.0.0.0:8080",
            mode: "simulate",
            cycle_ms: 10,
            health: "connected",
            detail: "Runtime answered fleet.topology.",
            endpoints: [
              {
                id: "endpoint:runtime-a:modbus_tcp",
                kind: "field",
                protocol: "modbus_tcp",
                name: "Modbus meter",
                role: "owned_driver",
                health: "connected",
                detail: "Driver is healthy.",
                owned: true,
                supports_test: true,
              },
              {
                id: "endpoint:runtime-a:mqtt",
                kind: "field",
                protocol: "mqtt",
                name: "MQTT broker",
                role: "owned_driver",
                health: "degraded",
                detail: "Broker connection refused.",
                owned: true,
                supports_test: true,
              },
              {
                id: "endpoint:runtime-a:mesh",
                kind: "peer",
                protocol: "mesh",
                name: "Mesh / Zenoh",
                role: "peer",
                health: "degraded",
                detail: "One configured peer.",
                owned: true,
                supports_test: false,
              },
            ],
          },
        ],
      },
    ],
    links: [
      {
        id: "link:mqtt:broker",
        from: "endpoint:runtime-a:mqtt",
        to: "shared:mqtt:broker",
        protocol: "mqtt",
        role: "publish_subscribe",
        direction: "publish_subscribe",
        same_host: false,
        status: "configured_policy",
        secure: false,
        detail: "MQTT broker referenced by io.toml",
      },
      {
        id: "link:mesh:peer",
        from: "endpoint:runtime-a:mesh",
        to: "external:runtime-a:mesh:0",
        protocol: "mesh",
        direction: "outbound",
        same_host: false,
        status: "degraded",
        secure: true,
        detail: "tcp/192.168.77.11:7447",
      },
    ],
    shared: [
      {
        id: "shared:mqtt:broker",
        kind: "broker",
        name: "MQTT broker",
        address: "127.0.0.1:1883",
        used_by: ["runtime-a"],
      },
    ],
    external: [
      {
        id: "external:runtime-a:mesh:0",
        kind: "peer",
        name: "tcp/192.168.77.11:7447",
        via_protocol: ["mesh"],
        direction: "outbound",
      },
    ],
  };
}

// F-043/S-09: the Add picker presents backend protocols as first-user choices, not raw
// Field/Supervisory/Peer schema categories.
suite("Network Canvas — the endpoint a live runtime answered at", function () {
  // Specification 25, section 5.1. A runtime's own topology names no control endpoint (it does not know the address it
  // was reached at), so its node had Connect disabled and "Set as run target" selected the Simulator (found while fixing
  // acceptance finding F20). The language server gives the answering runtime its endpoint; these tests prove that the
  // canvas draws it.
  this.timeout(60000);
  suiteSetup(languageServerReady);

  const runtime = (runtime_id: string, source: string, control_endpoint?: string) => ({
    runtime_id, name: runtime_id, mode: "online", cycle_ms: 100, health: "connected", detail: "", endpoints: [], source,
    ...(control_endpoint ? { control_endpoint } : {}),
  });
  const topology: FleetTopologyResponse = {
    schema_version: 4,
    hosts: [{
      host_id: "host:cell", hostname: "cell", arch: "x86_64", os: "linux", ips: [],
      runtimes: [runtime("runtime:self", "self"), runtime("runtime:peer", "mesh", "tcp://10.0.0.9:9100")],
      containers: [],
    }],
    links: [], shared: [], external: [],
  };

  test("the runtime that answered gets the endpoint it answered at; a peer keeps its own", async () => {
    const { graph } = await served(topology, { endpoint: "tcp://127.0.0.1:9100" });
    const byName = new Map(graphRuntimes(graph).map((item) => [item.name, item]));
    assert.strictEqual(byName.get("runtime:self")?.controlEndpoint, "tcp://127.0.0.1:9100");
    assert.strictEqual(byName.get("runtime:peer")?.controlEndpoint, "tcp://10.0.0.9:9100", "a mesh peer names its own");
    assert.strictEqual(topology.hosts[0].runtimes[0].control_endpoint, undefined, "the answer itself is not changed");
  });

  test("the extension's own simulator gets no endpoint, so its node stays the Simulator with Start and Stop", async () => {
    const { graph } = await served(topology, { simulator: true });
    const simulator = graphRuntimes(graph).find((item) => item.name === "Simulator");
    assert.ok(simulator, "the simulator's node is named Simulator");
    assert.strictEqual(simulator?.controlEndpoint, undefined);
  });
});

suite("Network Canvas — add picker taxonomy", function () {
  // The picker's groups, their order, each entry's words, runtime discovery left out and the
  // protocols no group holds in an advanced Other choices are Rust's (specification 25 §5.9):
  // crates/trust-devices/src/canvas/add_tests.rs proves what the canvas receives, and
  // crates/trust-devices/src/panes/tests/add.rs the rule. plant-picker.test.ts draws them.
  test("canvas protocol names spell ADS direction instead of relying on the role band", () => {
    assert.strictEqual(protocolName("ads"), "ADS client");
    assert.strictEqual(protocolName("ads_server"), "ADS server");
    assert.strictEqual(
      protocolColor("ads_server"),
      protocolColor("opcua"),
      "equivalent benign server endpoints share a non-alarm protocol accent"
    );
  });

  test("local I/O endpoint titles leave the I/O role to the node band", () => {
    assert.strictEqual(protocolName("simulated"), "Simulated I/O");
    assert.strictEqual(protocolName("loopback"), "Loopback I/O");
  });
});

// The expose plan's rules (topology-only evidence dropped, exposure merged, reviewed writable names
// added) are the Rust test `expose_merges_into_the_owning_server_and_keeps_clients`
// (crates/trust-devices/src/actions/tests/plans.rs).
