//! The connections and their inspectors (specification 25 §5.4, §5.5, §5.7, §5.8 and §5.13).

use serde_json::{json, Value};

use super::fixtures::host;
use super::peers::{
    connection, connector_answer, endpoint_of, peer, peer_view, plain, topology_of, value, view_of,
    PEER,
};
use crate::request::RunMode;
use crate::texts::connections::protocol_name;
use crate::topology::tests::fixtures::fleet_topology;
use crate::view::types::{DevicesView, Op, Tone, UiOp};

/// An endpoint of a server that `Line runtime` serves.
fn server(id: &str, protocol: &str, name: &str, params: Value, live: Option<Value>) -> Value {
    let mut server = endpoint_of(id, protocol, name, "connected", "Serving.");
    server["kind"] = json!("service");
    server["role"] = json!("server");
    server["params"] = params;
    if let Some(live) = live {
        server["live"] = live;
    }
    server
}

/// Specification 25 §5.12: a connection's tile tells how many of its variables were received.
/// One of the MQTT broker's three has. Catches one degraded and one unavailable variable that count
/// as one, and a word about how truST verified the connection, which helps nobody.
#[test]
fn a_connections_tile_tells_how_many_variables_came_in() {
    let view = peer_view(fleet_topology(), Some(connector_answer()), plain());
    let tiles = |name: &str| {
        connection(&view, name)
            .inspector
            .tiles
            .iter()
            .filter(|tile| ["Verification", "Variables"].contains(&tile.label.as_str()))
            .map(|tile| (tile.value.clone(), tile.note.clone(), tile.tone))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        tiles("MQTT broker"),
        [("1 of 3 received".to_owned(), None, Some(Tone::Warning))]
    );
    assert_eq!(
        tiles("Modbus meter"),
        [("4 of 4 received".to_owned(), None, None)]
    );
}

/// Specification 25 §5.5: "What a device said last no longer counts once its program has ended", and "none shows a
/// value". A runtime keeps its clients' last counts too. Catches `4 of 4 received` at a device that nothing reads.
#[test]
fn a_device_of_an_ended_program_counts_no_variables() {
    let view = |state: &str| {
        let answers = peer(PEER, state, fleet_topology(), Some(connector_answer()));
        view_of(vec![answers], host(RunMode::Online, ""), plain())
    };
    for name in ["Modbus meter", "MQTT broker"] {
        let shown = |state: &str| {
            let view = view(state);
            let shown = connection(&view, name);
            (shown.state.word.clone(), shown.inspector.tiles.len())
        };
        assert!(shown("running").1 > 0, "{name}");
        assert_eq!(shown("stopped"), ("Not connected".to_owned(), 0), "{name}");
    }
}

/// Specification 25 §5.8: a server publishes its variables, so its tile does not say that they were
/// received. Catches the words of a device on truST's own server.
#[test]
fn a_servers_tile_tells_how_many_variables_it_publishes() {
    let ads = server(
        "endpoint:runtime-a:ads_server",
        "ads_server",
        "ADS server",
        json!({ "enabled": true, "listen": "192.168.10.20", "expose": ["global.Level"] }),
        None,
    );
    let answer = json!({
        "schema_version": 1,
        "connectors": [
            {"connector_id": "ads:server", "protocol": "ads", "kind": "supervisory_server",
             "state": "ready", "health": "ok", "confidence": "confirmed",
             "point_counts": {"total": 2, "good": 2, "degraded": 0, "unavailable": 0}},
        ],
    });
    let topology = topology_of(vec![ads], Vec::new(), Vec::new());
    let view = peer_view(topology, Some(answer), plain());
    let tiles = &connection(&view, "ADS server").inspector.tiles;
    let variables = tiles.iter().find(|tile| tile.label == "Variables");
    assert_eq!(
        variables.map(|tile| tile.value.as_str()),
        Some("2 of 2 published")
    );
}

/// Specification 25 §5.13: the live values of a device are those that it exchanges itself. A runtime of
/// truST 0.48 reports the first values of all its devices at each of them. Worked out by hand: the EL1008
/// has the first byte of the inputs, the meter the word at %IW2 and the lamp %QX1.0. Catches a meter whose
/// panel shows the inputs of the bus beside it.
#[test]
fn a_device_shows_only_the_values_that_it_exchanges_itself() {
    let sample = json!([
        { "direction": "input", "name": "Start_button", "address": "%IX0.0", "value": "TRUE" },
        { "direction": "input", "name": "Level", "address": "%IW2", "value": "1650" },
        { "direction": "output", "name": "Lamp", "address": "%QX1.0", "value": "FALSE" },
        { "direction": "memory", "name": "Counter", "address": "%MW4", "value": "7" },
    ]);
    let live = json!({ "value": { "sample": sample }, "last_seen_ms": 1 });
    let device = |protocol: &str, name: &str, params: Value| {
        let id = format!("endpoint:runtime-a:{protocol}");
        let mut device = endpoint_of(&id, protocol, name, "connected", "Driver is healthy.");
        device["params"] = params;
        device["live"] = live.clone();
        device
    };
    let bus = device(
        "ethercat",
        "Terminals",
        json!({ "adapter": "mock", "modules": [
            { "model": "EK1100", "slot": 0 }, { "model": "EL1008", "slot": 1, "channels": 8 },
        ] }),
    );
    let meter = device(
        "modbus_tcp",
        "Meter",
        json!({
            "address": "192.168.1.50:502",
            "input_points": [{
                "name": "Level", "function": "read_holding_registers", "address": 0,
                "data_type": "u16", "image_offset": 2,
            }],
            "output_points": [{
                "name": "Lamp", "function": "write_single_coil", "address": 0,
                "image_offset": 1, "image_bit": 0,
            }],
        }),
    );
    let view = peer_view(
        topology_of(vec![bus, meter], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let values = |name: &str| -> Vec<(String, String)> {
        let sections = &connection(&view, name).inspector.sections;
        let live = sections
            .iter()
            .filter(|section| section.heading.as_deref() == Some("Live values"));
        live.flat_map(|section| &section.rows)
            .map(|row| (row.label.clone(), row.value.clone()))
            .collect()
    };
    let shown = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        let owned = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        pairs.iter().map(owned).collect()
    };
    assert_eq!(values("Terminals"), shown(&[("Start_button", "TRUE")]));
    assert_eq!(
        values("Meter"),
        shown(&[("Level", "1650"), ("Lamp", "FALSE")])
    );
}

#[test]
fn secret_values_never_appear_in_any_row() {
    let mut mqtt = endpoint_of(
        "endpoint:runtime-a:mqtt",
        "mqtt",
        "Plant broker",
        "connected",
        "Connected.",
    );
    mqtt["params"] = json!({
        "broker": "10.0.0.7:1883", "username": "plc", "password": "hunter2-hidden", "tls": true,
    });
    let mut mesh = endpoint_of(
        "endpoint:runtime-a:mesh",
        "mesh",
        "Mesh / Zenoh",
        "connected",
        "Two peers.",
    );
    mesh["params"] = json!({
        "role": "peer", "auth_token": "tok-hidden-123",
        "subscribe": { "plant/level": "Level", "password": "nested-hidden" },
    });
    let mut opcua = endpoint_of(
        "endpoint:runtime-a:opcua_client",
        "opcua_client",
        "OPC UA client",
        "connected",
        "Reading.",
    );
    opcua["params"] = json!({ "connections": [{
        "name": "line-a", "endpoint_url": "opc.tcp://10.0.0.5:4840", "password": "pw-hidden",
        "points": [{
            "var": "Level", "node_id": "ns=2;s=Level", "type": "REAL", "password": "point-hidden",
        }],
    }] });
    let view = peer_view(
        topology_of(vec![mqtt, mesh, opcua], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let shown = serde_json::to_string(&view).expect("a view serializes to JSON");
    for hidden in [
        "hunter2-hidden",
        "tok-hidden-123",
        "nested-hidden",
        "pw-hidden",
        "point-hidden",
    ] {
        assert!(!shown.contains(hidden), "the view shows {hidden}");
    }
    let broker = &connection(&view, "Plant broker").inspector.sections;
    assert_eq!(value(broker, "Password"), Some("Set"));
    assert_eq!(value(broker, "User name"), Some("plc"));
    assert_eq!(
        value(broker, "Encrypt"),
        Some("On"),
        "a switch reads On or Off"
    );
    assert_eq!(
        value(
            &connection(&view, "Mesh / Zenoh").inspector.sections,
            "Shared secret"
        ),
        Some("Set")
    );
    assert_eq!(
        value(&connection(&view, "line-a").inspector.sections, "Level"),
        Some("REAL"),
        "the variables stay, their secrets do not"
    );
}

/// Specification 25 §5.8: a server that listens in every network of its computer says so in words. Catches
/// `0.0.0.0`, which nobody can connect to, as the address that somebody types into a SCADA system.
#[test]
fn a_server_in_every_network_says_so_in_words() {
    let opcua = |path: &str| {
        let params = json!({ "listen": "0.0.0.0:4840", "endpoint_path": path });
        let id = "endpoint:runtime-a:opcua";
        server(id, "opcua", "OPC UA server", params, None)
    };
    let mut mesh = endpoint_of(
        "endpoint:runtime-a:mesh",
        "mesh",
        "Mesh / Zenoh",
        "connecting",
        "",
    );
    mesh["address"] = json!("[::]:5200");
    let address = |endpoint: Value, name: &str| {
        let view = peer_view(
            topology_of(vec![endpoint], Vec::new(), Vec::new()),
            None,
            plain(),
        );
        let sections = &connection(&view, name).inspector.sections;
        value(sections, "Address").map(str::to_owned)
    };
    for (endpoint, name, expected) in [
        (
            opcua("/"),
            "OPC UA server",
            "Every address of its computer, port 4840",
        ),
        (
            opcua("/trust"),
            "OPC UA server",
            "Every address of its computer, port 4840, path /trust",
        ),
        (
            mesh,
            "Mesh / Zenoh",
            "Every address of its computer, port 5200",
        ),
    ] {
        assert_eq!(address(endpoint, name).as_deref(), Some(expected));
    }
}

/// Specification 25 §5.9: what the panel says of a secret is true. A runtime's report leaves the shared secret
/// of its mesh out, whether there is one or not. Catches `Not set` at a mesh that has its secret, which sends
/// the user to set it again, or lets them think that everybody can join.
#[test]
fn the_panel_says_nothing_of_a_secret_that_the_report_leaves_out() {
    let mut mesh = endpoint_of(
        "endpoint:runtime-a:mesh",
        "mesh",
        "Mesh / Zenoh",
        "configured_policy",
        "",
    );
    mesh["params"] = json!({ "role": "peer", "connect": ["192.168.0.21:5200"] });
    let view = peer_view(
        topology_of(vec![mesh], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let mesh = &connection(&view, "Mesh / Zenoh").inspector.sections;
    assert_eq!(value(mesh, "Connects to"), Some("192.168.0.21:5200"));
    assert_eq!(value(mesh, "Shared secret"), None);
}

#[test]
fn server_summaries_say_where_and_what() {
    // Specification 25 §5.8: a server's panel says where it listens and which variables it offers, "as
    // the program does". Catches a summary that counts patterns in place of naming them, and the word
    // `global.` of the file before a name.
    let opcua = server(
        "endpoint:runtime-a:opcua",
        "opcua",
        "OPC UA server",
        json!({
            "listen": "127.0.0.1:4840", "endpoint_path": "/trust",
            "expose": ["global.TankLevel", "Main.Speed", "global.Oven*"],
        }),
        None,
    );
    let ads = server(
        "endpoint:runtime-a:ads_server",
        "ads_server",
        "ADS server",
        json!({
            "listen": "127.0.0.1:48898", "ams_net_id": "127.0.0.1.1.1", "ads_port": 851,
            "expose": ["global.*"], "writable": [],
        }),
        Some(json!({ "value": { "connected_clients": 2 }, "last_seen_ms": 12 })),
    );
    let view = peer_view(
        topology_of(vec![opcua, ads], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let opcua = &connection(&view, "OPC UA server").inspector.sections;
    assert_eq!(
        value(opcua, "Address"),
        Some("opc.tcp://127.0.0.1:4840/trust")
    );
    assert_eq!(
        value(opcua, "Variables"),
        Some("TankLevel, Main.Speed, global.Oven*")
    );
    let ads = &connection(&view, "ADS server").inspector.sections;
    assert_eq!(
        value(ads, "Address"),
        Some("127.0.0.1:48898 · AMS Net ID 127.0.0.1.1.1 · ADS port 851")
    );
    assert_eq!(value(ads, "Clients"), Some("2 clients connected"));
    assert_eq!(value(ads, "Variables"), Some("Every global variable"));
    assert_eq!(value(ads, "Allow writes"), Some("Off"));
    assert_eq!(value(ads, "On"), None, "its state says whether it is on");
    assert!(
        !ads.iter()
            .flat_map(|section| &section.rows)
            .any(|row| row.label.starts_with("Most ") || row.label.starts_with("Largest ")),
        "the ADS server's summary keeps its allowlist: no transport limits"
    );
}

/// Specification 25 §5.4: the summary reads like the form: a choice by its name, a number with its
/// unit, a long list only as far as it fits, and what the form keeps under `More settings` only when it
/// is not as usual. Catches `opt_in`-like words of the file in a panel, `Timeout (ms): 750`, and a panel
/// filled with settings that nobody touched.
#[test]
fn a_summary_reads_like_the_form() {
    let mut modbus = endpoint_of(
        "endpoint:runtime-a:modbus_tcp",
        "modbus_tcp",
        "Level meter",
        "connected",
        "Reading.",
    );
    modbus["params"] = json!({
        "address": "10.0.0.9:502", "unit_id": 1, "timeout_ms": 750, "on_error": "warn",
    });
    let topics: Vec<String> = (1..=8).map(|n| format!("Tank{n}")).collect();
    let opcua = server(
        "endpoint:runtime-a:opcua",
        "opcua",
        "OPC UA server",
        json!({ "listen": "127.0.0.1:4840", "expose": topics, "security_policy": "none" }),
        None,
    );
    let view = peer_view(
        topology_of(vec![modbus, opcua], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let meter = &connection(&view, "Level meter").inspector.sections;
    assert_eq!(value(meter, "Timeout"), Some("750 ms"));
    let when_it_fails = value(meter, "When it fails").expect("a choice that is not as usual");
    assert_eq!(when_it_fails, "Warn and go on");
    let server = &connection(&view, "OPC UA server").inspector.sections;
    assert_eq!(
        value(server, "Variables"),
        Some("Tank1, Tank2, Tank3, Tank4, Tank5, Tank6 and 2 more")
    );
    assert_eq!(
        value(server, "Namespace"),
        None,
        "as usual, and kept under More settings"
    );
}

#[test]
fn an_opcua_server_without_patterns_publishes_every_variable() {
    // Specification 25 §5.8 and specification 11 ("OPC UA server surface, security, and cold
    // start"): with no pattern the server publishes every variable, at most `Max nodes`, whose
    // default is 128. Catches the empty list read as `None`, which says the server publishes
    // nothing while it publishes everything.
    let unset = server(
        "endpoint:runtime-a:opcua",
        "opcua",
        "OPC UA server",
        json!({ "listen": "127.0.0.1:4840", "expose": [] }),
        None,
    );
    let limited = server(
        "endpoint:runtime-b:opcua",
        "opcua",
        "Limited OPC UA server",
        json!({ "listen": "127.0.0.1:4841", "max_nodes": 500 }),
        None,
    );
    let view = peer_view(
        topology_of(vec![unset, limited], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    assert_eq!(
        value(
            &connection(&view, "OPC UA server").inspector.sections,
            "Variables"
        ),
        Some("Every variable, at most 128")
    );
    assert_eq!(
        value(
            &connection(&view, "Limited OPC UA server")
                .inspector
                .sections,
            "Variables"
        ),
        Some("Every variable, at most 500")
    );
}

/// Specification 25 §5.8: an ADS server answers only the clients that its settings name. One that is on
/// and names nobody says so and leads to its clients, on a running and on a stopped runtime. Catches a
/// green server that refuses everybody, and a hint on a server that is off or names a client.
#[test]
fn an_ads_server_that_lets_nobody_in_says_so() {
    let drawn = |enabled: bool, clients: Value, health: &str, state: &str| {
        let mut ads = server(
            "endpoint:runtime-a:ads_server",
            "ads_server",
            "ADS server",
            json!({ "enabled": enabled, "listen": "127.0.0.1:48898", "clients_summary": clients }),
            None,
        );
        ads["health"] = json!(health);
        let topology = topology_of(vec![ads], Vec::new(), Vec::new());
        view_of(
            vec![peer(PEER, state, topology, None)],
            host(RunMode::Simulate, ""),
            plain(),
        )
    };
    let nobody = drawn(true, json!([]), "connected", "running");
    let shown = connection(&nobody, "ADS server");
    assert_eq!(
        (shown.state.word.as_str(), shown.state.tone, shown.live),
        ("Nobody may connect yet", Tone::Warning, false)
    );
    let problem = shown.inspector.problem.as_ref().expect("what is wrong");
    assert_eq!(problem.title, "Nobody may connect yet");
    assert_eq!(
        problem.text.as_deref(),
        Some("It answers only the clients that its settings name. Add one there.")
    );
    let Op::Ui {
        ui: UiOp::Settings { item, find },
    } = &problem.fix[0].op
    else {
        panic!("it leads to its settings: {:?}", problem.fix);
    };
    assert_eq!(
        (item.as_str(), find.as_deref()),
        (shown.id.as_str(), Some("clients"))
    );

    let stopped = drawn(true, json!([]), "configured_policy", "stopped");
    let shown = connection(&stopped, "ADS server");
    assert_eq!(shown.state.word, "Off");
    assert!(shown.inspector.problem.is_some(), "also before it starts");

    let named = json!(["127.0.0.1.1.100 (from 127.0.0.1)"]);
    for (enabled, clients, health) in [
        (true, named, "connected"),
        (false, json!([]), "not_configured"),
    ] {
        let view = drawn(enabled, clients, health, "running");
        let shown = connection(&view, "ADS server");
        assert_eq!(shown.inspector.problem, None, "{health}");
    }
}

#[test]
fn an_ads_server_tells_who_is_connected_and_who_may() {
    let live = |proof: &str| {
        json!({
            "value": {
                "connected_clients": 3, "proof_status": proof, "external_client_verified": true,
                "external_client_kind": "loopback-ads-client",
                "external_client_name": "trust-runtime-doctor",
            },
            "last_seen_ms": 99,
        })
    };
    let params = json!({
        "listen": "127.0.0.1:48898", "ams_net_id": "127.0.0.1.1.1", "ads_port": 851,
        "expose": ["global.TankLevel"],
        "clients_summary": ["127.0.0.1.1.100 (from 127.0.0.1)", "5.23.91.12.1.1 (from 127.0.0.0/8)"],
    });
    let view_with = |live: Value| {
        let ads = server(
            "endpoint:runtime-a:ads_server",
            "ads_server",
            "ADS server",
            params.clone(),
            Some(live),
        );
        peer_view(
            topology_of(vec![ads], Vec::new(), Vec::new()),
            None,
            plain(),
        )
    };
    let verified = view_with(live("external_client_verified"));
    let rows = &connection(&verified, "ADS server").inspector.sections;
    assert_eq!(value(rows, "Clients"), Some("3 clients connected"));
    assert_eq!(
        value(rows, "Who may connect"),
        Some("127.0.0.1.1.100 (from 127.0.0.1); 5.23.91.12.1.1 (from 127.0.0.0/8)"),
        "the runtime's humanized summary, never raw client pins"
    );
    assert_eq!(value(rows, "Variables"), Some("TankLevel"));

    let text = view_with(json!({ "value": "{\"connected_clients\": 1}" }));
    assert_eq!(
        value(
            &connection(&text, "ADS server").inspector.sections,
            "Clients"
        ),
        Some("1 client connected"),
        "evidence sent as JSON text is read too"
    );
}

#[test]
fn a_rust_service_is_a_client_connection_with_the_age_of_its_heartbeat() {
    // Specification 25 §5.5 and §5.13 with specification 11 §6.8.1a: a service that holds a service token
    // of the runtime is a client connection named after the service, of the kind `Service`, with
    // the role word CLIENT; its panel shows its state and the age of its last heartbeat. Before its
    // first heartbeat it is Configured and no draft, since a service is no advanced integration.
    // Catches a service shown under the raw word `service`, as a draft, or without its heartbeat's
    // age.
    let service = |name: &str, health: &str, detail: &str| {
        let mut endpoint = endpoint_of(
            &format!("endpoint:runtime-a:service:{name}"),
            "service",
            name,
            health,
            detail,
        );
        endpoint["kind"] = json!("client");
        endpoint["role"] = json!("client");
        endpoint["owned"] = json!(false);
        endpoint
    };
    let topology = topology_of(
        vec![
            service(
                "recipe",
                "connected",
                "last heartbeat 0.4 s ago, every 0.5 s",
            ),
            service(
                "alarm",
                "configured_policy",
                "no heartbeat since the runtime started",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    let view = peer_view(topology, None, plain());
    assert_eq!(protocol_name("service"), "Service");
    let recipe = connection(&view, "recipe");
    assert_eq!(recipe.protocol_name, "Service",);
    let said = &recipe.inspector;
    assert_eq!(
        said.health.as_ref().map(|state| state.word.as_str()),
        Some("Connected")
    );
    let values: Vec<&str> = said
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .map(|row| row.value.as_str())
        .chain(said.about.as_deref())
        .collect();
    assert!(values.contains(&"0.4 s ago, every 0.5 s"), "{values:?}");
    assert_eq!(recipe.marks, Vec::new());
    let alarm = connection(&view, "alarm");
    assert_eq!(
        alarm.marks,
        Vec::new(),
        "a service before its first heartbeat is no draft"
    );
    assert_eq!(alarm.state.word, "Not active yet");
}

#[test]
fn local_io_titles_are_simulated_and_loopback() {
    assert_eq!(protocol_name("simulated"), "Simulated I/O");
    assert_eq!(protocol_name("loopback"), "Loopback I/O");
    assert_eq!(protocol_name("ads"), "ADS");
    assert_eq!(protocol_name("ads_server"), "ADS server");
    let topology = topology_of(
        vec![
            endpoint_of(
                "endpoint:runtime-a:simulated",
                "simulated",
                "simulated",
                "connected",
                "Driver is healthy.",
            ),
            endpoint_of(
                "endpoint:runtime-a:loopback",
                "loopback",
                "lb",
                "connected",
                "Driver is healthy.",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    let view = peer_view(topology, None, plain());
    for (name, protocol) in [("Simulated I/O", "simulated"), ("Loopback I/O", "loopback")] {
        let local = connection(&view, name);
        assert_eq!(local.protocol, protocol);
    }
}

/// The Modbus meter of `Line runtime`, about which its driver reports `detail` in the state
/// `health`.
fn meter(health: &str, detail: &str) -> DevicesView {
    let mut meter = endpoint_of(
        "endpoint:runtime-a:modbus_tcp",
        "modbus_tcp",
        "Modbus meter",
        health,
        detail,
    );
    meter["address"] = json!("10.0.0.5:502");
    meter["params"] = json!({ "address": "10.0.0.5:502", "unit_id": 1 });
    peer_view(
        topology_of(vec![meter], Vec::new(), Vec::new()),
        None,
        plain(),
    )
}

/// What the panel of the connection `name` says about its problem: the state, the title, what to
/// check, and the runtime's own words where it shows them.
fn told(view: &DevicesView, name: &str) -> (String, Tone, String, String, Option<String>) {
    let shown = connection(view, name);
    let problem = shown.inspector.problem.as_ref().expect("what is wrong");
    (
        shown.state.word.clone(),
        shown.dot,
        problem.title.clone(),
        problem.text.clone().unwrap_or_default(),
        value(&shown.inspector.sections, "Error message").map(str::to_owned),
    )
}

/// Specification 25 §5.5, a lost device: a device that its driver lost reads `No connection`, also
/// while the program goes on without it, with the sentence of what happened, one line on what to
/// check, and the exact words of the runtime below. Catches the bare `Warning` of a pulled cable,
/// and the name of a driver's step offered as an explanation.
#[test]
fn a_lost_device_says_what_happened() {
    assert_eq!(
        told(
            &meter("degraded", "Driver is degraded: modbus input refresh pending"),
            "Modbus meter"
        ),
        (
            "No connection".to_owned(),
            Tone::Warning,
            "The device does not answer".to_owned(),
            "Check that it is on, that 10.0.0.5:502 is its address, and that its unit ID is right. \
             truST tries again by itself."
                .to_owned(),
            None,
        )
    );
    assert_eq!(
        told(
            &meter(
                "error",
                "Driver faulted: modbus tcp connect 10.0.0.5:502: Connection refused (os error 111)"
            ),
            "Modbus meter"
        ),
        (
            "No connection".to_owned(),
            Tone::Error,
            "The device refuses the connection".to_owned(),
            "The address exists, but nothing listens on port 502 there. Check that the address is \
             right and the device serves Modbus TCP. truST tries again by itself."
                .to_owned(),
            Some("modbus tcp connect 10.0.0.5:502: Connection refused".to_owned()),
        )
    );
}

/// Specification 25 §5.8: a mesh that could not start "says so at its own place, with what helps there and
/// not at a partner". Catches the words of a library in the title, and a user who is sent to check the other
/// runtime while a port on this computer is taken.
#[test]
fn a_mesh_that_does_not_run_says_what_helps_here() {
    let mesh = |why: &str| {
        let mesh = endpoint_of(
            "endpoint:runtime-a:mesh",
            "mesh",
            "Mesh / Zenoh",
            "degraded",
            &format!("The mesh does not run: {why}"),
        );
        let topology = topology_of(vec![mesh], Vec::new(), Vec::new());
        let view = peer_view(topology, None, plain());
        let shown = connection(&view, "Mesh / Zenoh");
        assert_eq!(shown.inspector.title, "truST mesh");
        let problem = shown.inspector.problem.as_ref().expect("what is wrong");
        let first = problem.fix.first().map(|action| action.label.clone());
        (problem.title.clone(), problem.text.clone(), first)
    };
    let says = |text: &str| {
        (
            "The mesh does not run".to_owned(),
            Some(text.to_owned()),
            Some("Settings".to_owned()),
        )
    };
    assert_eq!(
        mesh(
            "zenoh session unavailable: Can not create a new TCP listener bound to 0.0.0.0:5200: \
             [Address already in use (os error 98)]"
        ),
        says("Another program uses its port. Choose another one in Settings, then restart the runtime.")
    );
    assert_eq!(
        mesh("the certificate has expired"),
        says("The certificate has expired. Check its settings, then restart the runtime.")
    );
}

/// Specification 25 §5.5: a device that answers is not lost, and §5.10: a problem that the device itself
/// reports is told in its words, with where to go on. Catches `No connection` on a device that refuses a
/// register, which sends the user to the cable, and a check of the address and the unit ID, which both
/// are right when the device answers.
#[test]
fn a_device_that_answers_is_not_lost() {
    let view = meter(
        "degraded",
        "Driver is degraded: 10.0.0.5:502 unit 1, exception 02 illegal data address",
    );
    let (state, tone, title, check, words) = told(&view, "Modbus meter");
    assert_eq!((state.as_str(), tone), ("Warning", Tone::Warning));
    assert!(title.contains("illegal data address"), "{title}");
    assert_eq!(
        check,
        "The device reports this itself. Its manual says what to do."
    );
    assert_eq!(words, None, "the title has the runtime's words already");

    // No other protocol names what it refuses in this way: there the usual check helps.
    let mut broker = endpoint_of(
        "endpoint:runtime-a:mqtt",
        "mqtt",
        "Plant broker",
        "degraded",
        "Driver is degraded: publish refused, exception 05 not authorized",
    );
    broker["address"] = json!("10.0.0.6:1883");
    let view = peer_view(
        topology_of(vec![broker], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let (_, _, _, check, _) = told(&view, "Plant broker");
    assert_eq!(
        check,
        "Check that the broker runs, that 10.0.0.6:1883 is its address, and that it accepts this user and \
         password."
    );
}

/// Specification 25 §5.5: a PLC and a program's socket say the same event in the same sentence. The
/// PLC's runtime names the cause (specification 51 §7). Catches an own wording of one protocol, and
/// a cause that is no loss, such as a protected data block, told as one.
#[test]
fn a_plc_tells_its_loss_as_every_device_does() {
    let press = |cause: &str, error: &str| {
        let mut press = endpoint_of("endpoint:runtime-a:s7:press", "s7", "press", "error", "");
        press["kind"] = json!("peer");
        press["role"] = json!("client");
        press["address"] = json!("10.0.0.7:102");
        press["params"] = json!({ "name": "press", "host": "10.0.0.7", "slot": 1, "points": [] });
        press["live"] = json!({ "last_error": error, "cause": cause, "check": "its power supply" });
        let view = peer_view(
            topology_of(vec![press], Vec::new(), Vec::new()),
            None,
            plain(),
        );
        told(&view, "press")
    };
    let (state, _, title, text, words) = press(
        "PeerSilent",
        "10.0.0.7:102 (S7 communication) has not answered for 5 s",
    );
    assert_eq!(state, "No connection");
    assert_eq!(title, "The PLC does not answer");
    assert_eq!(
        text,
        "Check that it is on, that 10.0.0.7:102 is its address, and that no firewall is in between. \
         truST tries again by itself."
    );
    assert_eq!(
        words.as_deref(),
        Some("10.0.0.7:102 (S7 communication) has not answered for 5 s")
    );

    let (_, _, title, text, _) = press("AccessDenied", "the PLC denies access to DB1");
    assert_eq!(title, "The PLC denies access to DB1");
    assert_eq!(text, "What to check: its power supply.");
}

/// Specification 25 §5.4: the card of a server shows where it is without the name of the protocol,
/// which stands beside its wire; its panel shows the whole address. Catches a card whose room is
/// taken by `opc.tcp://`, so that the address itself is cut off.
#[test]
fn a_card_shows_an_address_without_its_scheme() {
    let mut boiler = endpoint_of(
        "endpoint:runtime-a:opcua_client",
        "opcua_client",
        "boiler",
        "connected",
        "Connected.",
    );
    boiler["kind"] = json!("client");
    boiler["role"] = json!("client");
    boiler["address"] = json!("opc.tcp://10.0.0.9:4840/");
    let view = peer_view(
        topology_of(vec![boiler], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let card = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.branches)
        .flat_map(|branch| &branch.cards)
        .find(|card| card.name == "boiler")
        .expect("the server's card");
    assert_eq!(card.address.as_deref(), Some("10.0.0.9:4840"));
    let boiler = connection(&view, "boiler");
    assert_eq!(
        value(&boiler.inspector.sections, "Address"),
        Some("opc.tcp://10.0.0.9:4840/")
    );
}
