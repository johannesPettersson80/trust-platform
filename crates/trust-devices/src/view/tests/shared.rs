//! A device that several runtimes use (specification 25 §5.13): one card that is called what the user
//! knows it by, and a panel that leads to the connection of each runtime.

use serde_json::{json, Value};

use super::branches::view_of_each;
use super::fixtures::{endpoint, report, runtime, runtime_named};
use crate::view::types::{Card, DevicesView, Tone};

const DRIVE: &str = "192.168.50.21:502";

/// The Modbus connection of `runtime` to the drive, which has no name of its own in the project.
fn drive_of(runtime: &str, health: &str) -> Value {
    let mut drive = endpoint(
        runtime,
        "modbus_tcp",
        &format!("Modbus TCP {DRIVE}"),
        health,
    );
    drive["address"] = json!(DRIVE);
    drive["params"] = json!({ "address": DRIVE, "unit_id": 1 });
    drive
}

/// A line with two runtimes that both read the drive, each in its own state. The runtimes report the
/// drive itself without an address, as `fleet.topology` does.
fn line(filling: &str, capping: &str) -> DevicesView {
    let link = |runtime: &str, health: &str| {
        json!({
            "id": format!("link:{runtime}:modbus"), "from": format!("endpoint:{runtime}:modbus_tcp"),
            "to": "external:modbus:drive", "protocol": "modbus_tcp", "role": "client",
            "direction": "outbound", "same_host": false, "status": health, "secure": false,
            "detail": "",
        })
    };
    let mut answer = report(
        "host:line-pc",
        "line-pc",
        &["192.168.10.20"],
        vec![
            runtime(
                "line",
                "Filling",
                "connected",
                vec![drive_of("line", filling)],
            ),
            runtime(
                "capping",
                "Capping",
                "connected",
                vec![drive_of("capping", capping)],
            ),
        ],
    );
    answer["external"] = json!([{
        "id": "external:modbus:drive", "kind": "device", "name": format!("Modbus TCP {DRIVE}"),
        "via_protocol": ["modbus_tcp"], "direction": "outbound", "source": "config",
    }]);
    // The second runtime's line is reported first.
    answer["links"] = json!([link("capping", capping), link("line", filling)]);
    view_of_each(&answer)
}

/// A computer with three runtimes: all of them use one broker, two of them the same drive, two have a
/// device of their own, and one reads the values of another. One has a name as long as users write them.
pub(super) fn runtimes_that_share_and_talk() -> DevicesView {
    let link = |runtime: &str, protocol: &str, to: &str, secure: bool| {
        json!({
            "id": format!("link:{runtime}:{protocol}"),
            "from": format!("endpoint:{runtime}:{protocol}"), "to": to, "protocol": protocol,
            "role": "client", "direction": "outbound", "same_host": false, "status": "connected",
            "secure": secure, "detail": "",
        })
    };
    let broker = |runtime: &str| endpoint(runtime, "mqtt", "Plant broker", "connected");
    let mut server = endpoint("packing", "opcua", "OPC UA server", "connected");
    server["role"] = json!("server");
    server["address"] = json!("0.0.0.0:4840");
    let packing = "opc.tcp://192.168.10.20:4840";
    let mut values = endpoint("line", "opcua_client", "OPC UA client", "connected");
    values["params"] = json!({ "connections": [
        { "name": "Values of Packing", "endpoint_url": packing },
    ] });
    let mut answer = report(
        "host:line-pc",
        "line-pc",
        &["192.168.10.20"],
        vec![
            runtime(
                "line",
                "Filling and capping of the small glass bottles",
                "connected",
                vec![
                    drive_of("line", "connected"),
                    broker("line"),
                    endpoint("line", "enip", "Recipe computer", "degraded"),
                    values,
                ],
            ),
            runtime(
                "capping",
                "Capping",
                "connected",
                vec![drive_of("capping", "connected"), broker("capping")],
            ),
            runtime(
                "packing",
                "Packing",
                "connected",
                vec![
                    broker("packing"),
                    endpoint("packing", "s7", "Oven", "connected"),
                    server,
                ],
            ),
        ],
    );
    let drive = "external:modbus:drive";
    answer["external"] = json!([{
        "id": drive, "kind": "device", "name": format!("Modbus TCP {DRIVE}"),
        "via_protocol": ["modbus_tcp"], "direction": "outbound", "source": "config",
    }, {
        "id": format!("external:opcua:{packing}"), "kind": "opcua_server",
        "name": "OPC UA server Values of Packing", "via_protocol": ["opcua_client"],
        "direction": "outbound", "source": "config",
    }]);
    let shared = "shared:mqtt:broker";
    answer["shared"] = json!([{ "id": shared, "kind": "broker", "name": "Plant broker",
        "address": "192.168.10.5:8883", "used_by": ["line", "capping", "packing"] }]);
    let mut to_packing = link(
        "line",
        "opcua_client",
        &format!("external:opcua:{packing}"),
        true,
    );
    to_packing["detail"] = json!(packing);
    answer["links"] = json!([
        link("line", "modbus_tcp", drive, false),
        link("capping", "modbus_tcp", drive, false),
        link("line", "mqtt", shared, true),
        link("capping", "mqtt", shared, true),
        link("packing", "mqtt", shared, true),
        to_packing,
    ]);
    view_of_each(&answer)
}

/// Specification 25 §5.10: a mesh that did not start is one problem of its runtime, although it is a service on
/// the card and the end of a line to another runtime too. Catches the same mesh named twice in one box.
#[test]
fn a_mesh_that_did_not_start_is_one_problem() {
    let mesh = |runtime: &str, health: &str| {
        let mut mesh = endpoint(runtime, "mesh", "Mesh / Zenoh", health);
        mesh["kind"] = json!("service");
        mesh["role"] = json!("peer");
        mesh["address"] = json!("0.0.0.0:5200");
        mesh["detail"] =
            json!("The mesh does not run: zenoh session unavailable: Address already in use");
        mesh
    };
    let mut answer = report(
        "host:line-pc",
        "line-pc",
        &["192.168.10.20"],
        vec![
            runtime(
                "line",
                "Filling",
                "connected",
                vec![mesh("line", "connected")],
            ),
            runtime(
                "capping",
                "Capping",
                "connected",
                vec![mesh("capping", "degraded")],
            ),
        ],
    );
    answer["links"] = json!([{
        "id": "link:capping:mesh", "from": "endpoint:capping:mesh", "to": "external:mesh:0",
        "protocol": "mesh", "role": "peer", "direction": "outbound", "same_host": false,
        "status": "degraded", "secure": false, "detail": "192.168.10.20:5200",
    }]);
    answer["external"] = json!([{
        "id": "external:mesh:0", "kind": "mesh_peer", "name": "192.168.10.20:5200",
        "via_protocol": ["mesh"], "direction": "outbound", "source": "config",
    }]);
    let view = view_of_each(&answer);
    assert_eq!(view.peers.len(), 1, "the line between them");
    let problem = |name: &str| runtime_named(&view, name).inspector.problem.as_ref();
    assert_eq!(problem("Filling"), None);
    let capping = problem("Capping").expect("its mesh does not run");
    assert_eq!(capping.title, "truST mesh needs attention");
    assert_eq!(capping.text.as_deref(), Some("The mesh does not run"));
}

fn only(view: &DevicesView) -> &Card {
    let cards: Vec<&Card> = view
        .shared
        .iter()
        .flat_map(|shared| &shared.branch.cards)
        .collect();
    let [card] = cards.as_slice() else {
        panic!("one device, one card: {cards:?}");
    };
    card
}

/// Its name and address are those that it has with one runtime. Catches `Modbus TCP 192.168.50.21:502`
/// in the place of the name, which is cut off on the card and says the address where nobody looks.
#[test]
fn it_has_the_name_and_the_address_that_it_has_with_one_runtime() {
    let view = line("connected", "connected");
    let card = only(&view);
    assert_eq!(card.name, "Modbus device");
    assert_eq!(card.address.as_deref(), Some(DRIVE));
}

/// One runtime that reaches it proves that it works; one that has a fault with it comes first, whichever
/// of them reported first. Catches a working drive that reads `Not connected` because the other runtime
/// was stopped, and a fault that the card hides.
#[test]
fn it_shows_the_state_that_says_most() {
    for (filling, capping, tone) in [
        ("connected", "idle", Tone::Ok),
        ("idle", "connected", Tone::Ok),
        ("connected", "error", Tone::Error),
        ("error", "connected", Tone::Error),
        ("disabled", "idle", Tone::Neutral),
    ] {
        let view = line(filling, capping);
        let state = &only(&view).state;
        assert_eq!(state.tone, tone, "{filling} and {capping}: {}", state.word);
    }
    let view = line("disabled", "idle");
    assert_ne!(
        only(&view).state.word,
        "Turned off",
        "Capping still uses it"
    );
}

/// The panel names both runtimes and leads to the connection of each, in their order on the canvas.
/// Catches a panel without a way to the settings, the test and the removal of the device.
#[test]
fn its_panel_leads_to_the_connection_of_each_runtime() {
    let view = line("connected", "connected");
    let shared = only(&view);
    let device = view
        .devices
        .iter()
        .find(|device| device.id == shared.item)
        .expect("the item of the card");
    let panel = &device.inspector;
    assert_eq!(
        (panel.title.as_str(), panel.kind.as_str()),
        ("Modbus device", "Modbus TCP")
    );
    assert_eq!(panel.health.as_ref(), Some(&shared.state));
    assert_eq!(
        panel.about.as_deref(),
        Some("Several runtimes use it. Each has its own settings for it.")
    );
    let facts: Vec<(&str, &str, Option<&str>)> = panel.sections[0]
        .rows
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str(), row.copy.as_deref()))
        .collect();
    assert_eq!(facts, [("Address", DRIVE, Some(DRIVE))]);
    let ways: Vec<(&str, &str, &str)> = panel.sections[1]
        .rows
        .iter()
        .map(|row| {
            let leads_to = row.link.as_ref().expect("a way to the connection");
            (row.label.as_str(), row.value.as_str(), leads_to.as_str())
        })
        .collect();
    let connection_of = |name: &str| runtime_named(&view, name).connections[0].id.as_str();
    assert_eq!(
        ways,
        [
            ("Filling", "Connected", connection_of("Filling")),
            ("Capping", "Connected", connection_of("Capping")),
        ]
    );
    let row = view
        .list
        .rows
        .iter()
        .find(|row| row.item == shared.item)
        .expect("its row of the list");
    assert_eq!(row.cells["belongs_to"], "Filling, Capping");
}
