//! Inventory of the hardware canvas (specification 25 §§5.2, 5.5–5.7, 5.12–5.13).
//! These are reports and catalogs, never evidence of a physical connection.

use std::collections::BTreeSet;

use serde_json::{json, Value};
use trust_runtime::io::{link_protocol, IoDriverRegistry};

use super::tests::{answered, catalog, endpoint, fleet_of, merged, report, runtime};
use crate::view::types::{ArrowAt, RuntimeIcon, Tone};

#[test]
fn the_ssh_address_cannot_turn_an_unproven_report_green() {
    // A runtime in an unknown state on a machine without architecture or address used to
    // gain a Reachable pill from a remembered SSH alias alone (§5.2).
    let mut snapshot = report("host:line", "", "line", "unknown", &[]);
    snapshot["hosts"][0]["ips"] = json!([]);
    snapshot["hosts"][0]["arch"] = json!("");
    let fleet = fleet_of(json!({
        "computers": [{"ssh":"line.local:2222","name":"Line"}],
        "primary": answered("tcp://line.local:9901", "line", snapshot),
        "run_mode":"online"
    }));
    assert_eq!(fleet.hosts.len(), 2);
    let line = &fleet.hosts[1];
    assert_eq!(line.computer_address.as_deref(), Some("line.local:2222"));
    assert_eq!(line.runtime_count, 1);
    assert_eq!(line.reachability_word, "Unreachable");
    assert_eq!(line.reachability_tone, Tone::Warning);
}

#[test]
fn the_chip_catalog_drives_the_frame_and_the_running_card() {
    // Catch a generic computer, a swallowed chip with the same address as a saved SSH target,
    // or a nominal cycle interval displayed in place of the measured cycle (§5.12).
    let chips = trust_chips::Catalog::embedded().expect("chip files");
    assert!(chips.names().contains(&"esp32c6") && chips.names().contains(&"stm32u5a9"));
    for chip in chips.chips() {
        let model = &chip.identity.model;
        let mut peer = answered(
            "tcp://192.0.2.4:9901",
            "controller",
            report("host:chip", "192.0.2.4", "controller", "connected", &[]),
        );
        peer["control_status"] = json!({"ok":{
            "platform": chip.identity.name, "state":"running", "metrics":{"cycle_ms":{"last":4.2}}
        }});
        let fleet = fleet_of(json!({
            "peers":[peer], "computers":[{"ssh":"192.0.2.4:22"}]
        }));
        assert_eq!(fleet.hosts.len(), 3);
        assert_eq!(fleet.hosts[1].runtimes.len(), 0);
        let host = &fleet.hosts[2];
        assert_eq!(host.kind_label, "Chip");
        assert_eq!(host.hostname, format!("{model} 192.0.2.4"));
        assert_eq!(host.platform, Some(format!("{model} chip")));
        let card = &host.runtimes[0];
        assert_eq!(card.icon, RuntimeIcon::Chip);
        assert_eq!(card.cycle.as_deref(), Some("4.2 ms"));
        assert_eq!(card.control_address.as_deref(), Some("192.0.2.4:9901"));
    }
}

#[test]
fn the_drawn_simulator_keeps_every_configured_io_driver_and_no_unconfigured_one() {
    // Specification 11 §6.5 and specification 42 §2: even a newer schema can list any registered
    // driver. The six-entry filter hid Analog, CAN, Counter, Modbus RTU and PWM. Services have
    // no local driver and a catalog entry without an instance is no configured device.
    let mut protocols = vec![
        json!({"id":"mesh", "instances":[{"id":"mesh:0"}]}),
        json!({"id":"gpio", "instances":[]}),
    ];
    let mut capabilities = Vec::new();
    // The host registry has ten drivers. Specification 42 also names the Modbus RTU link,
    // which a remote controller can report without a matching host driver.
    let mut drivers = IoDriverRegistry::default_registry().canonical_driver_names();
    drivers.push("modbus-rtu".to_owned());
    drivers.sort();
    drivers.dedup();
    for driver in drivers {
        let protocol = link_protocol(&driver).expect("registered link");
        protocols.push(json!({
            "id": protocol, "instances":[{"id":format!("{protocol}:0"), "display_name":driver}]
        }));
        capabilities.push(json!({"id":protocol,"health":"connected"}));
    }
    let draw = |values: bool| {
        fleet_of(json!({
            "simulator": {"running":true, "runtime_state":"running", "io_values":values},
            "schema":{"protocols":protocols}, "capabilities":{"capabilities":capabilities}
        }))
    };
    let shown = draw(true);
    let simulator = runtime(&shown, "Simulator");
    assert_eq!(simulator.icon, RuntimeIcon::Simulator);
    assert!(simulator.control_address.is_none() && simulator.cycle.is_none());
    let devices = &simulator.endpoints;
    let names: Vec<_> = devices
        .iter()
        .map(|device| device.protocol_name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Analog I/O",
            "CAN",
            "Counter",
            "EtherCAT",
            "GPIO",
            "Loopback I/O",
            "Modbus RTU",
            "Modbus TCP",
            "MQTT",
            "PWM",
            "Simulated I/O"
        ]
    );
    for device in devices {
        assert_eq!(device.id, format!("{}:0", device.protocol));
        assert_eq!(device.health, "connected");
        if !matches!(device.protocol.as_str(), "ethercat" | "modbus_tcp" | "mqtt") {
            assert_eq!(device.role_word, "I/O");
        }
    }
    let no_values = draw(false);
    for device in &runtime(&no_values, "Simulator").endpoints {
        if matches!(device.protocol.as_str(), "simulated" | "loopback") {
            assert_eq!(device.health, "pending");
        }
    }
}

#[test]
fn every_catalog_protocol_keeps_its_identity_on_the_canvas_and_in_a_draft() {
    // Specification 11 §6.8.1a: all 15 protocols can appear in reports. Discovery has no add
    // form. A blocked add must focus its own draft and never silently switch to simulated I/O.
    let mut schema = catalog();
    let mut connections = Vec::new();
    for entry in schema["protocols"].as_array_mut().expect("protocols") {
        entry["instances"] = json!([]);
        let protocol = entry["id"].as_str().expect("protocol ID");
        connections.push(endpoint(
            &format!("endpoint:RESOURCE:{protocol}"),
            protocol,
            protocol,
            "disabled",
            "Disabled.",
        ));
    }
    assert_eq!(connections.len(), 15);
    let fleet = fleet_of(json!({
        "schema":schema, "run_mode":"online",
        "primary":answered("tcp://192.0.2.1:9901","line",
            report("host:line","192.0.2.1","line","connected",&connections))
    }));
    let line = runtime(&fleet, "line");
    assert_eq!(line.icon, RuntimeIcon::Computer);
    assert_eq!(line.endpoints.len(), 15);
    let mut ids = BTreeSet::new();
    for (expected, card) in connections.iter().zip(&line.endpoints) {
        let protocol = expected["protocol"].as_str().expect("protocol ID");
        assert_eq!(card.protocol, protocol);
        assert!(ids.insert(&card.id));
        assert_eq!(card.state_word, "Disabled");
        assert!(card.owned && !card.draft);
        if protocol == "discovery" {
            continue;
        }
        let draft = fleet_of(json!({
            "schema":schema, "setup":{
                "stage":"add_device","active_protocol":protocol,
                "apply_result":{"protocol":protocol,"lifecycle_effect":"blocked","message":"Review."}
            }
        }));
        let device = &runtime(&draft, "Simulator").endpoints[0];
        assert_eq!(device.protocol, protocol);
        assert_eq!(device.id, format!("draft:{protocol}"));
        assert!(device.draft);
        assert_eq!(device.state_word, "DRAFT");
        assert_eq!(draft.faults[0].target_node_id, device.id);
    }
}

#[test]
fn runtime_services_sockets_and_unfamiliar_hardware_keep_their_owners_and_evidence() {
    // Program sockets and Rust services are runtime reports, outside comm.schema (§5.13).
    // New hardware can also arrive before a dedicated illustration or inspector exists.
    let mut connections = Vec::new();
    let services = [
        ("web", "Web", "server"),
        ("service", "Rust service", "client"),
        ("tcp", "TCP client", "client"),
        ("tcp_server", "TCP server", "server"),
        ("udp", "UDP socket", "peer"),
        ("s7", "Siemens S7", "client"),
        ("enip", "EtherNet/IP", "client"),
        ("enip_msg", "EtherNet/IP message", "client"),
    ];
    for (protocol, name, role) in services {
        let mut service = endpoint(
            &format!("endpoint:RESOURCE:{protocol}"),
            protocol,
            name,
            "configured",
            "Waiting.",
        );
        service["role"] = json!(role);
        service["kind"] = json!("service");
        connections.push(service);
    }
    let mut bus = endpoint(
        "bus",
        "ethercat",
        "Bus",
        "degraded",
        "One terminal missing.",
    );
    bus["children"] = json!([{
        "id":"terminal:1","name":"Terminal 1","kind":"field_slave","slot":1,
        "model":"EL1008","channels":8,"health":"unknown","detail":"Waiting for terminal."
    }]);
    connections.push(bus);
    let mut sensor = endpoint("field:1", "future_sensor", "Probe", "unknown", "Waiting.");
    sensor["kind"] = json!("transducer");
    sensor["owned"] = json!(false);
    connections.push(sensor);

    let fleet = fleet_of(json!({
        "schema":catalog(), "run_mode":"online",
        "primary":answered("tcp://192.0.2.1:9901","line",
            report("host:line","192.0.2.1","line","connected",&connections))
    }));
    let line = runtime(&fleet, "line");
    assert_eq!(line.endpoint_count, 10);
    for ((protocol, name, role), card) in services.into_iter().zip(&line.endpoints) {
        assert_eq!(card.kind, "service");
        assert_eq!(card.protocol, protocol);
        assert_eq!(card.protocol_name, name);
        assert_eq!(card.role.as_deref(), Some(role));
        assert_eq!(card.role_word, role.to_ascii_uppercase());
    }
    let bus = &line.endpoints[services.len()];
    assert_eq!(bus.health, "degraded");
    assert_eq!(bus.children.len(), 1);
    let terminal = &bus.children[0];
    assert_eq!(terminal.kind, "field_slave");
    assert_eq!(terminal.model.as_deref(), Some("EL1008"));
    assert_eq!((terminal.slot, terminal.channels), (Some(1), Some(8)));
    assert_eq!(terminal.health, "unknown");
    let probe = &line.endpoints[services.len() + 1];
    assert!(!probe.owned);
    assert_eq!(probe.protocol_name, "future sensor");
    assert_eq!(probe.kind, "transducer");
    assert_eq!(probe.name, "Probe");
    assert_eq!(probe.state_word, "Unknown");
    assert!(probe.summary.iter().any(|row| row.value == "future sensor"));
    assert_eq!(fleet.links.len(), 0);
}

#[test]
fn mesh_cloud_and_shared_broker_links_keep_the_reported_ends_and_proof() {
    // A mesh link starts at an endpoint, a cloud preference at a runtime, and MQTT reaches
    // a shared broker. Dropping non-endpoint links, swapping owners, rendering a policy as a
    // live connection, or treating a new status as established breaks §§5.2, 5.6 and 5.7.
    let connections = [
        endpoint("mesh-node", "mesh", "Mesh / Zenoh", "connected", "Up."),
        endpoint(
            "cloud",
            "runtime_cloud",
            "Cloud",
            "configured_policy",
            "Policy.",
        ),
        endpoint("mqtt", "mqtt", "Broker", "pending", "Waiting."),
    ];
    let mut view = report("host:line", "192.0.2.1", "line", "connected", &connections);
    view["shared"] = json!([{
        "id":"shared:broker","kind":"broker","name":"MQTT broker",
        "address":"broker.local:1883","used_by":["RESOURCE"]
    }]);
    view["external"] = json!([
        {"id":"external:mesh:0","kind":"peer","name":"Peer A","via_protocol":["mesh"],"direction":"outbound"},
        {"id":"external:mesh:1","kind":"peer","name":"Peer B","via_protocol":["mesh"],"direction":"outbound"},
        {"id":"external:runtime_cloud:0","kind":"peer","name":"Cloud","via_protocol":["zenoh"],"direction":"policy"}
    ]);
    view["links"] = json!([
        {"from":"mesh-node","to":"external:mesh:0","protocol":"mesh","role":"peer",
         "direction":"outbound","same_host":false,"secure":true,"status":"connected"},
        {"from":"mesh-node","to":"external:mesh:1","protocol":"mesh","role":"peer",
         "direction":"outbound","same_host":false,"secure":true,"status":"future_status"},
        {"from":"RESOURCE","to":"external:runtime_cloud:0","protocol":"zenoh","role":"peer",
         "direction":"policy","same_host":false,"secure":true,"status":"configured_policy"},
        {"from":"mqtt","to":"shared:broker","protocol":"mqtt","role":"publish_subscribe",
         "direction":"publish_subscribe","same_host":false,"secure":false,"status":"pending"}
    ]);
    // A configured Cloud policy that also uses mesh transport is not a third peer.
    let mut policy = view.clone();
    policy["links"][1]["status"] = json!("connected");
    policy["links"][2]["protocol"] = json!("mesh");
    policy["external"][2]["via_protocol"] = json!(["mesh"]);
    let projected = fleet_of(json!({
        "primary":answered("tcp://192.0.2.1:9901","line",policy), "run_mode":"online"
    }));
    let bus = projected.mesh_bus.as_ref().expect("two live peers");
    assert_eq!(bus.id.as_str(), "bus:mesh");
    assert_eq!(bus.label.as_deref(), Some("Mesh fabric"));
    assert!(!bus.draft);
    assert_eq!(bus.drops.len(), 3);
    assert!(bus.drops.iter().all(|member| member.proven));
    assert!(!projected.links[2].proven);
    assert!(bus
        .drops
        .iter()
        .all(|member| member.item.as_str() != projected.links[2].to));

    let fleet = fleet_of(json!({
        "computers":[{"name":"Line", "ssh":"192.0.2.1:22"}],
        "primary":answered("tcp://192.0.2.1:9901","line",view), "run_mode":"online"
    }));
    assert_eq!((fleet.shared_count, fleet.external_count), (1, 3));
    assert_eq!(fleet.links.len(), 4);
    let line = &fleet.hosts[1].runtimes[0];
    assert!(line.endpoints[1].draft);
    let [broker, a, b, cloud] = fleet.external.as_slice() else {
        panic!("one broker, two mesh peers and one cloud preference");
    };
    assert_eq!(broker.kind_label, "Shared system");
    assert_eq!(a.state_pill.as_ref().unwrap().tone, Tone::Ok);
    assert_eq!(b.state_pill.as_ref().unwrap().tone, Tone::Neutral);
    assert_eq!(cloud.state_pill.as_ref().unwrap().word, "Configured");
    let links = &fleet.links;
    for (link, target) in links[..2].iter().zip([a, b]) {
        assert_eq!(link.from, line.endpoints[0].id);
        assert_eq!(link.to, target.id);
        assert_eq!(link.protocol_name, "Mesh");
        assert_eq!(link.arrow, ArrowAt::To);
        assert!(link.secure);
    }
    assert!(links[0].proven && !links[1].proven);
    assert_eq!(links[1].status, "future_status");
    let bus = fleet.mesh_bus.as_ref().expect("one unproven peer");
    assert!(bus.draft);
    assert!(bus.drops.iter().all(|member| !member.proven));
    assert_eq!(links[2].from, line.id);
    assert_eq!(links[2].to, cloud.id);
    assert_eq!(links[2].protocol_name, "Zenoh");
    assert_eq!(links[2].state_pill.as_ref().unwrap().word, "Configured");
    assert_eq!(links[3].from, line.endpoints[2].id);
    assert_eq!(links[3].to, broker.id);
    assert!(!links[3].secure);
    for link in &links[2..] {
        assert!(!link.proven);
        assert_eq!(link.tone, Tone::Neutral);
        assert_eq!(link.arrow, ArrowAt::None);
    }
}

#[test]
fn the_configured_and_live_simulator_keep_their_io_beside_a_remote_simulation() {
    // Configured-only and live local simulators are one card. A second runtime reporting
    // mode simulate has its own lifecycle, address and connections (§§5.5–5.6).
    let mut local = report(
        "host:pi",
        "192.0.2.1",
        "demo",
        "simulate",
        &[endpoint(
            "endpoint:RESOURCE:simulated",
            "simulated",
            "Test",
            "connected",
            "Up.",
        )],
    );
    local["hosts"][0]["runtimes"][0]["mode"] = json!("simulate");
    let mut remote = report(
        "host:server",
        "192.0.2.2",
        "bench",
        "simulate",
        &[endpoint(
            "endpoint:RESOURCE:loopback",
            "loopback",
            "Echo",
            "connected",
            "Up.",
        )],
    );
    remote["hosts"][0]["runtimes"][0]["mode"] = json!("simulate");
    let mut request = json!({
        "run_mode":"simulate", "project":local, "computers":[{"ssh":"192.0.2.2"}],
        "peers":[answered("tcp://192.0.2.2:9901","bench",remote)]
    });
    let configured = fleet_of(request.clone());
    let card = runtime(&configured, "Simulator");
    assert_eq!(card.icon, RuntimeIcon::Simulator);
    assert_eq!(card.state_word, "Stopped");
    request["simulator"] = json!({"running":true,"runtime_state":"running"});
    request["simulator_endpoint"] = json!("unix:///tmp/demo.sock");
    request["primary"] = answered("unix:///tmp/demo.sock", "demo", local);
    let live = fleet_of(request);
    assert_eq!(live.hosts.len(), 2);
    assert_eq!(live.hosts[0].runtime_count, 1);
    let simulator = runtime(&live, "Simulator");
    assert_eq!(simulator.icon, RuntimeIcon::Simulator);
    assert!(simulator.control_address.is_none());
    assert_eq!(simulator.endpoints[0].name, "Simulated I/O");
    let bench = &live.hosts[1].runtimes[0];
    assert_eq!(bench.icon, RuntimeIcon::Computer);
    assert_eq!(bench.mode, "simulate");
    assert_eq!(bench.control_address.as_deref(), Some("192.0.2.2:9901"));
    assert_eq!(bench.endpoints[0].name, "Loopback I/O");
}

/// A controller running an older release that offers status but no topology.
fn status_only(platform: &str) -> Value {
    json!({
        "endpoint":"tcp://192.0.2.9:9901", "label":"Station", "status":"online_reachable",
        "topology":{"error":"unsupported request"}, "connectors":{"error":"unsupported request"},
        "control_status":{"ok":{
            "platform":platform,"state":"running","version":"0.42.0",
            "plc_name":"G213Res","resource":"G213Res","runtime_id":"station-9",
            "metrics":{"cycle_ms":{"last":3.5}}, "io_drivers":[{"name":"gpio","status":"ok"}]
        }}
    })
}

#[test]
fn a_status_only_target_shows_the_driver_without_inventing_a_connection() {
    // The real ESP32-C6 answer lost the entire runtime when topology was unsupported (§5.6).
    // Choosing the target must not turn a reported driver into an editable project instance.
    let mut chip = status_only("esp32c6");
    chip["control_status"]["ok"]["program_control"] = json!("keeps_control");
    let answer = merged(json!({"primary":chip, "run_mode":"online", "schema":catalog()}));
    assert!(answer.topology_error.is_none());
    let fleet = answer.fleet.expect("the selected runtime");
    assert_eq!(fleet.hosts.len(), 2);
    assert_eq!(fleet.hosts[0].hostname, "This computer");
    assert!(fleet.hosts[0].local_setup);
    assert_eq!(fleet.hosts[1].hostname, "ESP32-C6 192.0.2.9");
    assert!(!fleet.hosts[1].local_setup);
    assert_eq!(fleet.hosts[1].control_route.as_ref().unwrap().label, "TCP");
    let card = runtime(&fleet, "G213Res");
    assert_eq!(card.icon, RuntimeIcon::Chip);
    assert_eq!(card.state_word, "Running");
    assert_eq!(card.cycle.as_deref(), Some("3.5 ms"));
    assert_eq!(card.control_address.as_deref(), Some("192.0.2.9:9901"));
    assert!(card.detail.contains("Status only"));
    assert_eq!(card.endpoint_count, 1);
    let gpio = &card.endpoints[0];
    assert_eq!(gpio.protocol_name, "GPIO");
    assert_eq!(gpio.kind, "driver");
    assert_eq!(gpio.state_word, "Unknown");
    assert_eq!(gpio.role_word, "I/O");
    assert!(!gpio.owned && !gpio.project);
    assert!(gpio.params.is_none() && gpio.form_params.is_none() && gpio.live.is_none());
    assert!(gpio.browse_target.is_none() && gpio.traffic.is_none());
    assert_eq!(
        answer.local.unwrap()["hosts"][0]["runtimes"][0]["endpoints"][0]["supports_test"],
        json!(false)
    );
    assert!(fleet.links.is_empty() && fleet.external.is_empty() && fleet.faults.is_empty());
}

#[test]
fn a_status_only_computer_peer_keeps_its_platform_and_real_connector_failure() {
    // This is a control protocol capability, not a chip-specific product path. Only an
    // unsupported connectors.status is redundant. Any real error must remain visible.
    let mut peer = status_only("linux-aarch64");
    peer["connectors"] = json!({"error":"link timed out"});
    peer["control_status"]["ok"]["state"] = json!("paused");
    peer["control_status"]["ok"]["io_drivers"] = json!([
        {"name":"can","status":"degraded"}, {}, {"name":"can","status":"ok"}
    ]);
    let answer = merged(json!({"peers":[peer], "computers":[{"ssh":"192.0.2.9"}]}));
    assert!(answer.topology_error.unwrap().contains("link timed out"));
    let fleet = answer.fleet.expect("the peer and the local simulator");
    assert_eq!(fleet.hosts.len(), 2);
    assert_eq!(fleet.hosts[1].platform.as_deref(), Some("linux-aarch64"));
    let card = &fleet.hosts[1].runtimes[0];
    assert_eq!(card.icon, RuntimeIcon::Computer);
    assert_eq!(card.state_word, "Paused");
    assert_eq!(card.endpoint_count, 2);
    assert_ne!(card.endpoints[0].id, card.endpoints[1].id);
    assert!(card.endpoints[0].detail.contains("degraded"));
    assert!(card
        .endpoints
        .iter()
        .all(|driver| driver.health == "unknown"));
}

#[test]
fn unsupported_topology_needs_a_reachable_target_and_valid_status() {
    // Never hide malformed replies and transport errors or trust stale status on auth failure.
    for (field, answer) in [
        ("topology", json!({"error":"timeout"})),
        ("topology", json!({"ok":{"schema_version":999}})),
        ("control_status", json!({"error":"refused"})),
        ("control_status", json!({"ok":{}})),
    ] {
        let mut peer = status_only("esp32c6");
        peer[field] = answer;
        let result = merged(json!({"peers":[peer]}));
        assert!(result.topology_error.is_some());
        assert_eq!(result.fleet.unwrap().hosts.len(), 1);
    }
    let mut refused = status_only("esp32c6");
    refused["status"] = json!("auth_failed");
    let fleet = fleet_of(json!({"peers":[refused]}));
    let station = runtime(&fleet, "Station");
    assert_eq!(station.state_word, "Authentication failed");
    assert_eq!(station.endpoints.len(), 0);
}

#[test]
fn an_answered_topology_supersedes_driver_status() {
    // A real report must replace the read-only GPIO tile without leaving a twin or its notice.
    let mut peer = status_only("esp32c6");
    peer["topology"] = json!({"ok":report(
        "host:actual", "192.0.2.9", "line", "connected",
        &[endpoint("io", "gpio", "Inputs", "connected", "Polling.")]
    )});
    peer["connectors"] = json!({"ok":{"connectors":[]}});
    let fleet = fleet_of(json!({"peers":[peer]}));
    let card = runtime(&fleet, "line");
    assert!(!card.detail.contains("Status only"));
    assert_eq!(card.endpoint_count, 1);
    assert_eq!(card.endpoints[0].kind, "field");
    assert_eq!(card.endpoints[0].health, "connected");
    assert!(card.endpoints[0].owned);
}
