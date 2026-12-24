//! The search and the protocol filter (specification 25 §5.5 and §5.11).

use serde_json::json;

use super::fixtures::{computer_headed, runtime_named};
use super::peers::{
    connection, connections, device, endpoint_of, filtered, peer_view, plain, searched, topology_of,
};
use crate::request::ViewOptions;
use crate::topology::tests::fixtures::fleet_topology;
use crate::view::types::{Severity, Tone};

#[test]
fn search_dims_without_hiding_problems_from_the_rollup() {
    let view = peer_view(fleet_topology(), None, searched("modbus"));
    let runtime = runtime_named(&view, "Line runtime");
    assert_eq!(
        (runtime.state.word.as_str(), runtime.state.tone),
        ("Running", Tone::Ok),
        "the runtime's own state"
    );
    assert!(!runtime.dimmed, "the runtime holds a match");
    let computer = computer_headed(&view, "Computer 192.168.77.10");
    assert_eq!(computer.reachability.word, "Reachable");
    assert!(!computer.dimmed);
    assert!(!connection(&view, "Modbus meter").dimmed);
    let mqtt = connection(&view, "MQTT broker");
    assert!(mqtt.dimmed, "a connection that does not match is dimmed");
    assert_eq!(mqtt.dot, Tone::Warning, "its raw health stays");
    assert!(device(&view, "MQTT broker").dimmed, "so is its counterpart");
    let warnings: Vec<_> = view
        .issues
        .groups
        .iter()
        .flat_map(|group| &group.issues)
        .filter(|issue| issue.severity == Severity::Warning)
        .map(|issue| issue.text.as_str())
        .collect();
    assert_eq!(
        warnings,
        ["The broker refuses the connection", "The mesh does not run"],
        "the search hides no warning"
    );
    assert_eq!(view.search.query, "modbus");
}

#[test]
fn search_covers_signals_and_issues() {
    let mut opcua = endpoint_of(
        "endpoint:runtime-a:opcua_client",
        "opcua_client",
        "OPC UA client",
        "connected",
        "Reading.",
    );
    opcua["params"] = json!({ "connections": [{
        "name": "line-a", "endpoint_url": "opc.tcp://10.0.0.5:4840",
        "points": [{ "var": "TankLevel", "node_id": "ns=2;s=Tank", "type": "REAL", "access": "read" }],
    }] });
    let modbus = endpoint_of(
        "endpoint:runtime-a:modbus_tcp",
        "modbus_tcp",
        "Modbus meter",
        "connected",
        "Driver is healthy.",
    );
    let topology = topology_of(vec![opcua, modbus], Vec::new(), Vec::new());
    let signal = peer_view(topology, None, searched("tanklevel"));
    assert!(
        !connection(&signal, "line-a").dimmed,
        "a mapped signal matches its connection, ignoring case"
    );
    assert!(connection(&signal, "Modbus meter").dimmed);

    let invalid = json!({ "connectors": [{
        "connector_id": "io:mqtt", "protocol": "mqtt", "kind": "process_image", "state": "ready",
        "health": "certainly_healthy", "confidence": "confirmed",
    }] });
    let issue = peer_view(
        fleet_topology(),
        Some(invalid),
        searched("certainly_healthy"),
    );
    assert!(
        !connection(&issue, "MQTT broker").dimmed,
        "the text of an issue matches its item"
    );
    assert!(connection(&issue, "Modbus meter").dimmed);

    let link = peer_view(fleet_topology(), None, searched("io.toml"));
    assert!(
        !connection(&link, "MQTT broker").dimmed,
        "what the runtime says of a link lights the connection it leaves"
    );
    assert!(
        !device(&link, "MQTT broker").dimmed,
        "and the system it reaches"
    );
    assert!(connection(&link, "Modbus meter").dimmed);

    let empty = peer_view(fleet_topology(), None, searched("  "));
    assert!(
        connections(&empty)
            .iter()
            .all(|connection| !connection.dimmed)
            && empty.devices.iter().all(|device| !device.dimmed),
        "an empty search dims nothing"
    );
}

#[test]
fn protocol_filter_reports_hidden_problems() {
    let view = peer_view(fleet_topology(), None, filtered(&["mqtt"]));
    assert!(connection(&view, "MQTT broker").hidden);
    assert!(!connection(&view, "Modbus meter").hidden);
    assert!(
        device(&view, "MQTT broker").hidden,
        "a system that only hidden connections reach is hidden"
    );
    assert!(!device(&view, "truST runtime").hidden);
    let filter = &view.filter;
    let lines: Vec<_> = filter
        .lines
        .iter()
        .map(|line| (line.text.as_str(), line.tone))
        .collect();
    assert_eq!(
        lines,
        [
            ("1 connection hidden.", Tone::Neutral),
            ("1 hidden item needs attention.", Tone::Warning),
        ]
    );
    // By their names, as the list shows them: their IDs would put `truST mesh` before `Modbus TCP`.
    let protocols: Vec<_> = filter
        .protocols
        .iter()
        .map(|protocol| {
            (
                protocol.id.as_str(),
                protocol.label.as_str(),
                protocol.count,
                protocol.hidden,
            )
        })
        .collect();
    assert_eq!(
        protocols,
        [
            ("modbus_tcp", "Modbus TCP", 1, false),
            ("mqtt", "MQTT", 1, true),
            ("mesh", "truST mesh", 1, false),
        ]
    );
    assert_eq!(view.summary.text, "1 of 2 runtimes running");
    assert_eq!(
        (view.summary.connections, view.summary.warnings),
        (2, 2),
        "the summary counts the connections that the filter shows, and every issue"
    );

    let shown = peer_view(fleet_topology(), None, plain());
    let lines: Vec<_> = shown
        .filter
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(lines, ["Nothing is hidden."]);

    let mesh = peer_view(fleet_topology(), None, filtered(&["mesh"]));
    assert!(
        device(&mesh, "truST runtime").hidden,
        "a peer is hidden with the mesh that reaches it"
    );
}

/// Specification 25 §5.11: the filter never hides what the user has chosen, nor the way to it. Catches a panel
/// whose card has disappeared from the canvas.
#[test]
fn the_filter_keeps_what_is_chosen() {
    let all = peer_view(fleet_topology(), None, plain());
    let broker = connection(&all, "MQTT broker").id.0.clone();
    let options = ViewOptions {
        selected: Some(broker),
        ..filtered(&["mqtt", "modbus_tcp"])
    };
    let view = peer_view(fleet_topology(), None, options);
    assert!(!connection(&view, "MQTT broker").hidden, "it is chosen");
    assert!(!device(&view, "MQTT broker").hidden, "and it stands here");
    assert!(connection(&view, "Modbus meter").hidden);
}
