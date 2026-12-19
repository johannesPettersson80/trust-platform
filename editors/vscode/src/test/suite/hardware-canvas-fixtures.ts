// Inputs to trust-lsp.devicesTopology, never webview nodes. These schema 4 reports exercise
// specification 25 §§5.2, 5.5–5.7 and 5.13 without claiming any device was commissioned.
import type {
  FleetTopologyEndpoint, FleetTopologyExternal, FleetTopologyLink, FleetTopologyResponse,
} from "../../networkCanvas/fleetTopology";

function endpoint(protocol: string, name: string, role = "owned_driver", kind = "field", health = "connected"): FleetTopologyEndpoint {
  return {
    id: `endpoint:RESOURCE:${protocol}`, protocol, name, kind, role, health,
    detail: health === "connected" ? "Running." : "No live evidence.",
    owned: true, source: "self", supports_test: false,
  };
}

function report(hostname: string, name: string, endpoints: FleetTopologyEndpoint[],
                ip = "192.0.2.10", board?: string): FleetTopologyResponse {
  return {
    schema_version: 4,
    hosts: [{
      host_id: `host:${hostname}`, hostname, board, ips: [ip], containers: [],
      arch: board ? "embedded" : "aarch64", os: board ? "bare-metal" : "linux",
      runtimes: [{
        runtime_id: "RESOURCE", name, mode: "online", cycle_ms: 10, health: "connected",
        detail: "Running.", source: "self", endpoints,
      }],
    }],
    links: [], external: [], shared: [],
  };
}

function remote(id: string, name: string, protocol: string, kind: string, direction = "outbound"): FleetTopologyExternal {
  return { id, name, kind, direction, via_protocol: [protocol] };
}

function link(from: string, to: string, protocol: string, role: string,
              direction = "outbound", status = "connected"): FleetTopologyLink {
  return {
    id: `link:${to}`, from, to, protocol, role, direction, status, same_host: false,
    secure: protocol === "zenoh" || protocol === "mesh",
    detail: status === "connected" ? "Session established." : "No live session.",
  };
}

function integrations(): FleetTopologyResponse {
  const snapshot = report("raspberrypi", "Telemetry", [
    endpoint("mesh", "Cell mesh", "peer", "peer"),
    endpoint("runtime_cloud", "Runtime cloud / federation", "policy", "peer", "configured_policy"),
    endpoint("openot", "Evidence", "peer", "peer", "pending"),
    endpoint("realtime_t0", "Exchange", "same_host", "peer", "not_configured"),
    endpoint("mqtt", "Line events", "client", "field", "configured_policy"),
    endpoint("discovery", "Lab mDNS", "advertise", "service"),
  ]);
  snapshot.external = [
    remote("external:mesh:0", "tcp/192.0.2.31:7447", "mesh", "peer"),
    remote("external:mesh:1", "tcp/192.0.2.32:7447", "mesh", "peer"),
    remote("external:runtime_cloud:0", "runtime cloud target", "zenoh", "peer", "policy"),
    remote("external:runtime_cloud:1", "runtime cloud target", "mesh", "peer", "policy"),
  ];
  snapshot.shared = [{
    id: "shared:broker", kind: "broker", name: "Line broker",
    address: "192.0.2.33:1883", used_by: ["RESOURCE"],
  }];
  // fleet_handlers/links.rs names the runtime itself as a cloud policy's source. Mesh is
  // also a policy transport. A cloud preference must not enter the connected mesh bus.
  snapshot.links = [
    link("endpoint:RESOURCE:mesh", "external:mesh:0", "mesh", "peer"),
    link("endpoint:RESOURCE:mesh", "external:mesh:1", "mesh", "peer"),
    link("RESOURCE", "external:runtime_cloud:0", "zenoh", "peer", "policy", "configured_policy"),
    link("RESOURCE", "external:runtime_cloud:1", "mesh", "peer", "policy", "configured_policy"),
    link("endpoint:RESOURCE:mqtt", "shared:broker", "mqtt", "publish_subscribe", "publish_subscribe", "configured_policy"),
  ];
  return snapshot;
}

function controllers(): FleetTopologyResponse {
  const snapshot = report("beaglebone", "Controller links", [
    endpoint("ads", "Conveyor", "client"),
    endpoint("ads_server", "Line tags", "server", "service"),
    endpoint("opcua_client", "Mixer", "client"),
    endpoint("opcua", "SCADA", "server", "service"),
    endpoint("service", "Historian", "client", "service"),
    endpoint("web", "Operator HMI", "server", "service"),
  ]);
  snapshot.external = [
    remote("external:drive", "Drive PLC", "ads", "server"),
    remote("external:mix", "Mixer PLC", "opcua_client", "server"),
  ];
  snapshot.links = [
    link("endpoint:RESOURCE:ads", "external:drive", "ads", "client"),
    link("endpoint:RESOURCE:opcua_client", "external:mix", "opcua_client", "client"),
  ];
  return snapshot;
}

export function hardwareReports() {
  const simulator = report("raspberrypi", "Project", [endpoint("simulated", "Simulated I/O")]);
  const bench = report("builder", "Bench", [endpoint("loopback", "Loopback I/O")], "192.0.2.21");
  for (const snapshot of [simulator, bench]) {
    const runtime = snapshot.hosts[0].runtimes[0];
    runtime.mode = "simulate";
    runtime.health = "simulate";
  }
  const sockets = report("builder", "Gateway", [
    endpoint("tcp", "Reader", "client", "service"), endpoint("tcp_server", "Listener", "server", "service"),
    endpoint("udp", "Clock", "peer", "service"),
  ]);
  sockets.links.push({
    ...link("endpoint:RESOURCE:tcp", "endpoint:RESOURCE:tcp_server", "tcp", "client"), same_host: true,
  });
  return {
    boards: [
      report("ESP32-C6", "Ventilation", [
        endpoint("gpio", "Fan enable"), endpoint("pwm", "Fan speed"), endpoint("counter", "Tachometer"),
      ], "192.0.2.11", "esp32c6"),
      report("STM32U5A9", "Pressure", [
        endpoint("gpio", "Valve"), endpoint("analog", "Pressure tap"), endpoint("can", "Remote I/O"),
      ], "192.0.2.12", "stm32u5a9"),
    ],
    fieldbus: [report("raspberrypi", "Conveyor", [
      {
        ...endpoint("ethercat", "Rack A", "master"),
        children: [
          { id: "terminal:1", kind: "field_slave", slot: 1, name: "Inputs", model: "EL1008", channels: 8, health: "connected", detail: "Operational." },
          { id: "terminal:2", kind: "field_slave", slot: 2, name: "Outputs", model: "EL2008", channels: 8, health: "connected", detail: "Operational." },
        ],
      },
      endpoint("modbus_tcp", "Infeed", "client"),
      endpoint("modbus_rtu", "Meter"),
      endpoint("gpio", "Start switch"),
      endpoint("future_fieldbus", "Weigh cell", "master", "transducer", "unknown"),
    ])],
    controllers: [controllers()],
    // These are reported connections. Sparkplug B uses MQTT and has no separate driver.
    industrial: [report("gateway", "Industrial networks", [
      endpoint("enip", "Drive rack", "client"),
      endpoint("enip_msg", "Tag request", "client"),
      endpoint("s7", "Packaging PLC", "client"),
      endpoint("mqtt", "Sparkplug B", "client"),
    ])],
    sockets: [sockets],
    integrations: [integrations()],
    simulation: [simulator, bench],
  };
}
