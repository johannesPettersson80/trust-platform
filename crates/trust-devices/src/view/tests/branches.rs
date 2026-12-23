//! What the canvas draws under and between the runtimes (specification 25 §5.4): no connection
//! and no device of a view may be missing from the picture, and the rules that give a card its
//! place, its name and its line.

use std::collections::BTreeSet;

use serde_json::json;

use super::fixtures::{
    answered, configured_project, endpoint, gathered, host, project, report, request, runtime,
    status, NOW_MS,
};
use super::scenarios;
use crate::request::{RunMode, ViewOptions, ViewRequest};
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::{Branch, Card, DevicesView, Tone};

const CONTROL: &str = "tcp://192.168.10.20:5680";

/// A running runtime with `endpoints`.
fn plant(endpoints: Vec<serde_json::Value>) -> DevicesView {
    view_of(report(
        "host:line-pc",
        "line-pc",
        &["192.168.10.20"],
        vec![runtime("line", "Line controller", "connected", endpoints)],
    ))
}

/// A running runtime with `endpoints`, searched for `query`.
pub(super) fn plant_with_search(endpoints: Vec<serde_json::Value>, query: &str) -> DevicesView {
    searched(
        report(
            "host:line-pc",
            "line-pc",
            &["192.168.10.20"],
            vec![runtime("line", "Line controller", "connected", endpoints)],
        ),
        query,
    )
}

/// The view of a project whose runtime answers `answer`.
fn view_of(answer: serde_json::Value) -> DevicesView {
    searched(answer, "")
}

fn searched(answer: serde_json::Value, query: &str) -> DevicesView {
    let mut configured = configured_project();
    let own = &mut configured["hosts"][0]["runtimes"][0];
    own["runtime_id"] = json!("line");
    own["name"] = json!("Line controller");
    own["control_endpoint"] = json!(CONTROL);
    own["endpoints"] = json!([]);
    project_view(
        &gathered(
            project(configured),
            vec![answered(
                TargetOrigin::Project,
                CONTROL,
                None,
                status("running", "admin"),
                answer,
            )],
        ),
        &ViewRequest {
            view: ViewOptions {
                search: query.to_owned(),
                ..ViewOptions::default()
            },
            ..request(host(RunMode::Online, CONTROL))
        },
        None,
        NOW_MS,
    )
}

fn branches(view: &DevicesView) -> Vec<&Branch> {
    view.computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.branches)
        .collect()
}

fn names(cards: &[Card]) -> Vec<&str> {
    cards.iter().map(|card| card.name.as_str()).collect()
}

/// What the picture shows: every card's item and connection, every service, every line.
fn drawn(view: &DevicesView) -> BTreeSet<String> {
    let mut drawn = BTreeSet::new();
    let runtimes = || {
        view.computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
    };
    for card in runtimes()
        .flat_map(|runtime| &runtime.branches)
        .flat_map(|branch| &branch.cards)
        .chain(view.shared.iter().map(|shared| &shared.card))
    {
        drawn.insert(card.item.as_str().to_owned());
        drawn.insert(card.connection.as_str().to_owned());
    }
    drawn.extend(
        runtimes()
            .flat_map(|runtime| &runtime.services)
            .map(|service| service.item.as_str().to_owned()),
    );
    drawn.extend(
        view.shared
            .iter()
            .flat_map(|shared| &shared.wires)
            .map(|wire| wire.connection.as_str().to_owned()),
    );
    drawn.extend(
        view.peers
            .iter()
            .map(|peer| peer.connection.as_str().to_owned()),
    );
    drawn
}

/// A canvas that leaves something out is the worst mistake it can make: the user looks for a
/// device that is configured and finds nothing. Only the protocol filter hides an item.
#[test]
fn every_connection_and_every_device_of_every_golden_view_is_drawn() {
    for (name, view) in scenarios::all() {
        let drawn = drawn(&view);
        for connection in view
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .flat_map(|runtime| &runtime.connections)
            .filter(|connection| !connection.hidden)
        {
            assert!(
                drawn.contains(connection.id.as_str()),
                "{name}: the connection {} is drawn",
                connection.name
            );
        }
        for device in view.devices.iter().filter(|device| !device.hidden) {
            // The one device of a client connection is drawn as that connection's card.
            let link = view
                .links
                .iter()
                .find(|link| link.from == device.id || link.to == device.id);
            let as_connection = link.is_some_and(|link| {
                drawn.contains(link.from.as_str()) || drawn.contains(link.to.as_str())
            });
            assert!(
                drawn.contains(device.id.as_str()) || as_connection,
                "{name}: the device {} is drawn",
                device.name
            );
        }
    }
}

/// Two devices of one protocol share one line; another protocol has its own.
#[test]
fn a_runtime_has_one_branch_for_each_protocol() {
    let view = plant(vec![
        endpoint("line", "modbus_tcp", "Energy meter", "connected"),
        endpoint("line", "mqtt", "Plant broker", "connected"),
        endpoint("line", "modbus_tcp", "Drive A", "connected"),
    ]);
    let branches = branches(&view);
    assert_eq!(
        branches
            .iter()
            .map(|branch| (branch.label.as_str(), names(&branch.cards)))
            .collect::<Vec<_>>(),
        [
            ("Modbus TCP", vec!["Energy meter", "Drive A"]),
            ("MQTT", vec!["Plant broker"]),
        ]
    );
    // Two connections share the first line, so a click on it cannot mean one of them.
    assert!(branches[0].connection.is_none());
    assert!(branches[1].connection.is_some());
}

/// The device with the problem comes first and gives the shared line its tone; the reason is on
/// its card and on no healthy card.
#[test]
fn a_device_with_a_problem_comes_first_with_its_reason() {
    let mut broken = endpoint("line", "modbus_tcp", "Drive B", "error");
    broken["detail"] = json!("No answer from 192.168.10.61:502.");
    let view = plant(vec![
        endpoint("line", "modbus_tcp", "Drive A", "connected"),
        broken,
    ]);
    let branch = branches(&view)[0].clone();
    assert_eq!(names(&branch.cards), ["Drive B", "Drive A"]);
    assert_eq!(
        branch.cards[0].note.as_deref(),
        Some("The device does not answer")
    );
    assert_eq!(branch.cards[1].note, None);
    assert_eq!(branch.summary.word, "1 connected, 1 problem");
    assert_eq!(branch.summary.tone, Tone::Error);
    assert_eq!(branch.wire.tone, Tone::Error);
    // One device still answers, so data moves on the shared line.
    assert!(branch.wire.live);
}

/// Thirteen devices of one protocol start folded, twelve do not, and the folded card says how
/// many of them have a problem.
#[test]
fn more_than_twelve_devices_start_folded() {
    let meters = |count: usize| {
        (1..=count)
            .map(|index| {
                let health = if index == 5 { "degraded" } else { "connected" };
                endpoint("line", "modbus_tcp", &format!("Meter {index}"), health)
            })
            .collect::<Vec<_>>()
    };
    let twelve = plant(meters(12));
    assert!(!branches(&twelve)[0].folded);
    let thirteen = plant(meters(13));
    let branch = branches(&thirteen)[0].clone();
    assert!(branch.folded);
    assert_eq!(branch.summary.word, "12 connected, 1 problem");
    assert_eq!(branch.cards[0].name, "Meter 5");
}

/// What the runtime offers is on its own card and hangs nowhere as a device.
#[test]
fn a_server_is_a_service_of_its_runtime() {
    let mut server = endpoint("line", "opcua", "OPC UA server", "connected");
    server["role"] = json!("server");
    let view = plant(vec![server]);
    assert_eq!(branches(&view).len(), 0);
    let runtime = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .find(|runtime| !runtime.services.is_empty())
        .expect("the runtime with the server");
    assert_eq!(runtime.name, "Line controller");
    assert_eq!(runtime.services[0].label, "OPC UA");
    assert_eq!(runtime.services[0].name, "OPC UA server");
}

/// The runtime invents a name from the protocol and the address when the user gave none. The
/// card says what the device is instead of repeating its line and its address.
#[test]
fn a_device_without_a_name_is_called_what_it_is() {
    let mut meter = endpoint(
        "line",
        "modbus_tcp",
        "Modbus TCP 192.168.10.60:502",
        "connected",
    );
    meter["address"] = json!("192.168.10.60:502");
    let mut named = endpoint("line", "modbus_tcp", "Energy meter", "connected");
    named["address"] = json!("192.168.10.61:502");
    let view = plant(vec![meter, named]);
    let cards = &branches(&view)[0].cards;
    assert_eq!(names(cards), ["Modbus device", "Energy meter"]);
    assert_eq!(cards[0].address.as_deref(), Some("192.168.10.60:502"));
}

/// The devices of a fieldbus hang on their bus in the order of their wiring, also when one of
/// them has a problem, and a click on the line shows the bus.
#[test]
fn a_fieldbus_keeps_the_order_of_its_devices() {
    let mut bus = endpoint("line", "ethercat", "EtherCAT bus", "connected");
    bus["children"] = json!([
        { "id": "slave:1", "kind": "field_slave", "name": "EK1100", "slot": 1, "model": "EK1100",
          "health": "connected", "detail": "Operational." },
        { "id": "slave:2", "kind": "field_slave", "name": "Servo drive", "slot": 2,
          "model": "A6-EC400", "health": "degraded", "detail": "Following error." },
        { "id": "slave:3", "kind": "field_slave", "name": "EL2008", "slot": 3, "model": "EL2008",
          "health": "connected", "detail": "Operational." },
    ]);
    let view = plant(vec![bus]);
    let branch = branches(&view)[0].clone();
    assert!(branch.chain);
    assert_eq!(names(&branch.cards), ["EK1100", "Servo drive", "EL2008"]);
    assert_eq!(branch.cards[1].address.as_deref(), Some("A6-EC400"));
    assert_eq!(branch.cards[1].note.as_deref(), Some("Following error"));
    assert_eq!(
        branch.connection.as_ref(),
        Some(&branch.cards[0].connection)
    );
}

/// One broker that two runtimes use is one card with a line from each. Drawn twice, it would
/// look like two brokers.
#[test]
fn a_system_that_two_runtimes_use_is_drawn_once() {
    let line = runtime(
        "line",
        "Line controller",
        "connected",
        vec![endpoint("line", "mqtt", "Plant broker", "connected")],
    );
    let packaging = runtime(
        "packaging",
        "Packaging",
        "connected",
        vec![endpoint("packaging", "mqtt", "Plant broker", "connected")],
    );
    let to_broker = |runtime: &str| {
        json!({
            "id": format!("link:{runtime}:mqtt"), "from": format!("endpoint:{runtime}:mqtt"),
            "to": "shared:mqtt:broker", "protocol": "mqtt", "role": "publish_subscribe",
            "direction": "publish_subscribe", "same_host": false, "status": "connected",
            "secure": false, "detail": "",
        })
    };
    let mut answer = report(
        "host:line-pc",
        "line-pc",
        &["192.168.10.20"],
        vec![line, packaging],
    );
    answer["shared"] = json!([{ "id": "shared:mqtt:broker", "kind": "broker",
        "name": "Plant broker", "address": "192.168.10.5:1883", "used_by": ["line", "packaging"] }]);
    answer["links"] = json!([to_broker("line"), to_broker("packaging")]);
    let view = view_of(answer);
    assert!(
        branches(&view).is_empty(),
        "no runtime draws a copy of its own"
    );
    assert_eq!(view.shared.len(), 1);
    let shared = &view.shared[0];
    assert_eq!(shared.card.name, "Plant broker");
    assert_eq!(shared.card.address.as_deref(), Some("192.168.10.5:1883"));
    let users: BTreeSet<&str> = shared
        .wires
        .iter()
        .map(|wire| wire.runtime.as_str())
        .collect();
    assert_eq!(users.len(), 2, "one line from each runtime");
    assert!(shared
        .wires
        .iter()
        .all(|wire| wire.wire.proven && wire.label == "MQTT"));
}

/// Two runtimes of the panel that talk to each other have a line between them, and neither is
/// drawn as an outside device of the other.
#[test]
fn two_runtimes_that_talk_have_a_line_between_them() {
    let line = runtime(
        "line",
        "Line controller",
        "connected",
        vec![endpoint(
            "line",
            "opcua_client",
            "Packaging values",
            "connected",
        )],
    );
    let mut server = endpoint("packaging", "opcua", "OPC UA server", "connected");
    server["role"] = json!("server");
    let packaging = runtime("packaging", "Packaging", "connected", vec![server]);
    let mut answer = report(
        "host:line-pc",
        "line-pc",
        &["192.168.10.20"],
        vec![line, packaging],
    );
    answer["links"] = json!([{
        "id": "link:line:packaging", "from": "endpoint:line:opcua_client",
        "to": "endpoint:packaging:opcua", "protocol": "opcua_client", "role": "client",
        "direction": "outbound", "same_host": true, "status": "connected", "secure": true,
        "detail": "",
    }]);
    let view = view_of(answer);
    assert_eq!(branches(&view).len(), 0);
    assert_eq!(view.peers.len(), 1);
    let peer = &view.peers[0];
    let name = |id: &str| {
        view.computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .find(|runtime| runtime.id.as_str() == id)
            .map(|runtime| runtime.name.clone())
            .expect("the runtime of the line")
    };
    assert_eq!(name(peer.from.as_str()), "Line controller");
    assert_eq!(name(peer.to.as_str()), "Packaging");
    assert!(peer.wire.secure && peer.wire.live);
}
