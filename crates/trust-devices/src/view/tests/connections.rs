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

/// Specification 25 §5.12: a connection's tile tells how many of its variables have a good value.
/// One of the MQTT broker's three has. Catches one degraded and one unavailable variable that count
/// as one, and a word about how truST verified the connection, which helps nobody.
#[test]
fn a_connections_tile_tells_how_many_variables_are_good() {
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
        [("1 of 3 good".to_owned(), None, Some(Tone::Warning))]
    );
    assert_eq!(tiles("Modbus meter"), [("4 good".to_owned(), None, None)]);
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
    assert_eq!(value(broker, "Password"), Some("••• (set)"));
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
        Some("••• (set)")
    );
    assert_eq!(
        value(&connection(&view, "line-a").inspector.sections, "Level"),
        Some("REAL"),
        "the variables stay, their secrets do not"
    );
}

#[test]
fn server_summaries_say_where_and_what() {
    // Specification 25 §5.8: the OPC UA server publishes the globals and program variables its
    // patterns match, so its summary counts patterns under `Published variables`; the ADS server
    // exposes globals. Catches the OPC UA patterns called globals, as `Main.Speed` is none.
    let opcua = server(
        "endpoint:runtime-a:opcua",
        "opcua",
        "OPC UA server",
        json!({
            "listen": "127.0.0.1:4840", "endpoint_path": "/trust",
            "expose": ["TankLevel", "Main.Speed"],
        }),
        None,
    );
    let ads = server(
        "endpoint:runtime-a:ads_server",
        "ads_server",
        "ADS server",
        json!({ "listen": "127.0.0.1:48898", "ams_net_id": "127.0.0.1.1.1", "ads_port": 851 }),
        Some(json!({ "value": { "connected_clients": 2 }, "last_seen_ms": 12 })),
    );
    let view = peer_view(
        topology_of(vec![opcua, ads], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let opcua = &connection(&view, "OPC UA server").inspector.sections;
    assert_eq!(
        value(opcua, "Server endpoint"),
        Some("opc.tcp://127.0.0.1:4840/trust")
    );
    assert_eq!(
        value(opcua, "Published variables"),
        Some("2 patterns: TankLevel, Main.Speed")
    );
    assert_eq!(value(opcua, "Published globals"), None);
    let ads = &connection(&view, "ADS server").inspector.sections;
    assert_eq!(
        value(ads, "Server endpoint"),
        Some("127.0.0.1:48898 · AMS Net ID 127.0.0.1.1.1 · ADS port 851")
    );
    assert_eq!(value(ads, "Connected clients"), Some("2 clients connected"));
    assert_eq!(
        value(ads, "Verification"),
        Some("Self-test available; no external client verified")
    );
    assert_eq!(value(ads, "Allow writes"), Some("Off"));
    assert_eq!(value(ads, "On"), None, "its state says whether it is on");
    assert!(
        !ads.iter()
            .flat_map(|section| &section.rows)
            .any(|row| row.label.starts_with("Most ") || row.label.starts_with("Largest ")),
        "the ADS server's summary keeps its allowlist: no transport limits"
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
            "Published variables"
        ),
        Some("Every variable, at most 128 nodes")
    );
    assert_eq!(
        value(
            &connection(&view, "Limited OPC UA server")
                .inspector
                .sections,
            "Published variables"
        ),
        Some("Every variable, at most 500 nodes")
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
fn ads_server_client_count_and_verification_survive() {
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
    assert_eq!(
        value(rows, "Connected clients"),
        Some("3 clients connected")
    );
    assert_eq!(
        value(rows, "Verification"),
        Some("Verified by loopback-ads-client trust-runtime-doctor")
    );
    assert_eq!(
        value(rows, "Who may connect"),
        Some("127.0.0.1.1.100 (from 127.0.0.1); 5.23.91.12.1.1 (from 127.0.0.0/8)"),
        "the runtime's humanized summary, never raw client pins"
    );
    assert_eq!(
        value(rows, "Published globals"),
        Some("1 global: global.TankLevel")
    );

    let production = view_with(live("production_ready"));
    assert_eq!(
        value(
            &connection(&production, "ADS server").inspector.sections,
            "Verification"
        ),
        Some("Production verified by loopback-ads-client trust-runtime-doctor")
    );
    let text = view_with(json!({ "value": "{\"connected_clients\": 1}" }));
    assert_eq!(
        value(
            &connection(&text, "ADS server").inspector.sections,
            "Connected clients"
        ),
        Some("1 client connected"),
        "evidence sent as JSON text is read too"
    );
}

#[test]
fn a_rust_service_is_a_client_connection_with_the_age_of_its_heartbeat() {
    // Specification 25 §5.13 with specification 11 §6.8.1a: a service that holds a service token of
    // the runtime is a client connection named after the service, of the type `Rust service`, with
    // the role word CLIENT; its hover card shows its state and, as its detail, the age of its last
    // heartbeat. Before its first heartbeat it is Configured and no draft, since a service is no
    // advanced integration. Catches a service shown under the raw word `service`, as a draft, or
    // without its heartbeat's age.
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
    assert_eq!(protocol_name("service"), "Rust service");
    let recipe = connection(&view, "recipe");
    assert_eq!(
        (recipe.protocol_name.as_str(), recipe.role_word.as_str()),
        ("Rust service", "CLIENT")
    );
    let hover: Vec<(&str, &str)> = recipe
        .hover
        .rows
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect();
    assert_eq!(
        hover,
        [
            ("Protocol", "Rust service"),
            ("Role", "CLIENT"),
            ("State", "Connected"),
            ("Detail", "last heartbeat 0.4 s ago, every 0.5 s"),
        ]
    );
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
    assert_eq!(protocol_name("ads"), "ADS client");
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
        assert_eq!(local.role_word, "I/O", "{name}: the band says I/O");
        assert!(!local.wire_port, "{name}: no wire leaves local I/O");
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
        value(&shown.inspector.sections, "Last error").map(str::to_owned),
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
             Line runtime tries it again by itself."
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
             right and the device serves Modbus TCP. Line runtime tries it again by itself."
                .to_owned(),
            Some("modbus tcp connect 10.0.0.5:502: Connection refused".to_owned()),
        )
    );
}

/// Specification 25 §5.5: a device that answers is not lost. Catches `No connection` on a device
/// that refuses a register, which sends the user to the cable.
#[test]
fn a_device_that_answers_is_not_lost() {
    let view = meter(
        "degraded",
        "Driver is degraded: 10.0.0.5:502 unit 1, exception 02 illegal data address",
    );
    let (state, tone, title, _, words) = told(&view, "Modbus meter");
    assert_eq!((state.as_str(), tone), ("Warning", Tone::Warning));
    assert!(title.contains("illegal data address"), "{title}");
    assert_eq!(words, None, "the title has the runtime's words already");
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
         Line runtime tries it again by itself."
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
