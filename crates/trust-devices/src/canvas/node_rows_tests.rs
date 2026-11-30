//! The canvas's computers, containers and systems (specification 25 §5.15): a computer's band word
//! and inspector rows, a container's rows, and a shared or external system's label, what it
//! presents and its rows are those of the panel's own projection of the same topology, worded by
//! the panel's rules (§5.2, §5.7 and §5.12). Every expected value is worked out by hand.

use serde_json::{json, Value};

use super::tests::{answered, connection, endpoint, fleet_of, runtime};
use super::{CanvasFleet, ExternalView, FleetHostView};
use crate::view::types::ArrowAt;
use crate::view::types::Row;

/// A `fleet.topology` report of the Linux `x86_64` computer `plc-01` at 10.0.0.5, running the
/// runtime `line` with `endpoints`, and the links and external systems `links` and `external`.
fn report(endpoints: &[Value], links: &Value, external: &Value) -> Value {
    json!({
        "schema_version": 3,
        "hosts": [{
            "host_id": "host:plc-01", "hostname": "plc-01", "arch": "x86_64", "os": "linux",
            "ips": ["10.0.0.5"], "containers": [],
            "runtimes": [{
                "runtime_id": "RESOURCE", "name": "line", "mode": "online", "cycle_ms": 10,
                "health": "connected", "detail": "Running.", "source": "self", "endpoints": endpoints,
            }],
        }],
        "links": links, "shared": [], "external": external,
    })
}

/// The fleet of the runtime at 10.0.0.5 that answered with `report`.
fn fleet(report: Value) -> CanvasFleet {
    fleet_of(json!({
        "primary": answered("tcp://10.0.0.5:9901", "Line 1", report),
        "run_mode": "online",
    }))
}

/// Each row's label and value.
fn pairs(rows: &[Row]) -> Vec<(&str, &str)> {
    rows.iter()
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect()
}

fn host<'a>(fleet: &'a CanvasFleet, id: &str) -> &'a FleetHostView {
    fleet
        .hosts
        .iter()
        .find(|host| host.id == id)
        .unwrap_or_else(|| panic!("a host {id} in {fleet:?}"))
}

fn external<'a>(fleet: &'a CanvasFleet, id: &str) -> &'a ExternalView {
    fleet
        .external
        .iter()
        .find(|external| external.id == id)
        .unwrap_or_else(|| panic!("a system {id} in {fleet:?}"))
}

#[test]
fn a_computer_node_words_its_band_and_rows_as_the_panel_does() {
    // Specification 25 §5.12: a computer whose runtime runs is `Reachable`; its inspector shows
    // the addresses it reports, its state, its runtimes and connections counted, its host name and
    // its operating system and architecture in product words (`Linux x86_64`). A computer that a
    // configured peer stands for and that nothing answered is `Unreachable`. A wrong
    // implementation keeps the canvas's own rows (`Endpoints`, no host name or system), or words
    // the band from the raw health `runtime_unreachable`.
    let reached = fleet(report(
        &[
            endpoint(
                "endpoint:RESOURCE:modbus_tcp:0",
                "modbus_tcp",
                "Drive",
                "connected",
                "Polling.",
            ),
            endpoint(
                "endpoint:RESOURCE:mqtt:0",
                "mqtt",
                "Broker",
                "connected",
                "Up.",
            ),
        ],
        &json!([]),
        &json!([]),
    ));
    let plc = host(&reached, "host:plc-01");
    assert_eq!(plc.reachability_word, "Reachable");
    assert_eq!(
        pairs(&plc.summary),
        vec![
            ("Address", "10.0.0.5"),
            ("State", "Reachable"),
            ("Runtimes", "1"),
            ("Connections", "2"),
            ("Host name", "plc-01"),
            ("System", "Linux x86_64"),
        ]
    );

    let unreached = fleet_of(json!({
        "peers": [{ "endpoint": "tcp://10.0.0.9:9901", "label": "Line 2", "status": "online_unreachable" }],
    }));
    let peer = unreached
        .hosts
        .iter()
        .find(|host| host.hostname == "Line 2")
        .expect("the peer's computer");
    assert_eq!(peer.reachability_word, "Unreachable");
    assert!(pairs(&peer.summary).contains(&("State", "Unreachable")));
}

#[test]
fn a_container_shows_its_image_state_and_runtimes() {
    // Specification 25 §5.12: a container's inspector shows its image, its state as reported, and
    // how many runtimes it runs. A wrong implementation drops the count or the container's rows.
    let mut boxed = report(&[], &json!([]), &json!([]));
    let line = boxed["hosts"][0]["runtimes"][0].take();
    boxed["hosts"][0]["runtimes"] = json!([]);
    boxed["hosts"][0]["containers"] = json!([{
        "container_id": "c1", "name": "plc-box", "image": "trust/runtime:0.44", "status": "running",
        "runtimes": [line],
    }]);
    let fleet = fleet(boxed);
    let container = &host(&fleet, "host:plc-01").containers[0];
    assert_eq!(
        pairs(&container.hover),
        vec![("Image", "trust/runtime:0.44"), ("State", "running")]
    );
    assert_eq!(
        pairs(&container.summary),
        vec![
            ("Image", "trust/runtime:0.44"),
            ("State", "running"),
            ("Runtimes", "1"),
        ]
    );
}

#[test]
fn an_external_system_is_named_and_described_from_its_link_as_the_panel_does() {
    // Specification 25 §5.7: a system that an OPC UA client link reaches presents an `OPC UA
    // server`; it keeps its own name `PLC A`; its inspector shows what it presents, the protocol
    // that reaches it, its link's state in product words and its scope. A wrong implementation
    // shows `opcua_client server`, the raw health word, or the canvas's own two rows.
    let fleet = fleet(report(
        &[endpoint(
            "endpoint:RESOURCE:opcua_client:0",
            "opcua_client",
            "PLC A link",
            "connected",
            "Session.",
        )],
        &json!([{
            "id": "link:plc-a", "from": "endpoint:RESOURCE:opcua_client:0", "to": "external:plc-a",
            "protocol": "opcua_client", "role": "client", "direction": "outbound", "same_host": false,
            "status": "connected", "detail": "Session established.", "secure": false,
        }]),
        &json!([{
            "id": "external:plc-a", "name": "PLC A", "kind": "server",
            "via_protocol": ["opcua_client"], "direction": "outbound",
        }]),
    ));
    let plc_a = external(&fleet, "external:plc-a");
    assert_eq!(
        (plc_a.label.as_str(), plc_a.presents.as_str()),
        ("PLC A", "OPC UA server")
    );
    assert_eq!(
        pairs(&plc_a.summary),
        vec![
            ("Presents", "OPC UA server"),
            ("Protocols", "OPC UA client"),
            ("State", "Connected"),
            ("Scope", "external · configured on our side"),
        ]
    );
}

#[test]
fn an_endpoint_and_a_link_carry_the_panels_words() {
    // Specification 25 §5.3 and §5.5: a connection's band says its state in product words
    // (`Disabled`), and `DRAFT` while nothing has applied it (a mesh connection that reports no
    // evidence); a link to it, or one it has, says its status and detail on hover, as `Degraded —
    // Broker is slow.`. A wrong implementation shows the raw health word, calls the draft by its
    // health, or joins the hover text differently from the panel.
    let fleet = fleet(report(
        &[
            endpoint(
                "endpoint:RESOURCE:opcua:0",
                "opcua",
                "Server",
                "disabled",
                "This endpoint is disabled.",
            ),
            endpoint(
                "endpoint:RESOURCE:mesh:0",
                "mesh",
                "Mesh",
                "pending",
                "Two configured peers.",
            ),
            endpoint(
                "endpoint:RESOURCE:mqtt:0",
                "mqtt",
                "Broker link",
                "degraded",
                "Broker is slow.",
            ),
        ],
        &json!([{
            "id": "link:broker", "from": "endpoint:RESOURCE:mqtt:0", "to": "external:broker",
            "protocol": "mqtt", "role": "client", "direction": "outbound", "same_host": false,
            "status": "degraded", "detail": "Broker is slow.", "secure": false,
        }]),
        &json!([{ "id": "external:broker", "name": "Broker", "kind": "broker", "direction": "outbound" }]),
    ));
    let line = runtime(&fleet, "line");
    let words = |name: &str| {
        let endpoint = connection(line, name);
        (
            endpoint.draft,
            endpoint.state_word.as_str(),
            endpoint.hover_text.as_str(),
        )
    };
    assert_eq!(
        words("Server"),
        (false, "Disabled", "Disabled — This endpoint is disabled.")
    );
    assert_eq!(
        words("Mesh"),
        (true, "DRAFT", "Pending — Two configured peers.")
    );
    let broker = fleet
        .links
        .iter()
        .find(|link| link.to == "external:broker")
        .unwrap_or_else(|| panic!("the broker link in {:?}", fleet.links));
    assert_eq!(
        (broker.status_word.as_str(), broker.hover_text.as_str()),
        ("Degraded", "Degraded — Broker is slow.")
    );
}

#[test]
fn every_node_carries_the_panels_hover_rows_and_role_words() {
    // Specification 25 §5.12, §5.13 and §5.15: each node's hover card says what the panel's hover
    // card of the item says: a computer's host name, system, state and counts; a runtime's state,
    // address, connections and detail; a connection's protocol, role and state and its detail; a
    // system's presents, state and scope. A connection's band shows its role word (`PUB/SUB` for
    // MQTT, `DRAFT` for a draft) and its inspector's kind the caption (`Pub/Sub`, `Peer`). A wrong
    // implementation keeps the canvas's raw rows (`health: connected`) or its own role words.
    let fleet = fleet(report(
        &[
            endpoint(
                "endpoint:RESOURCE:mqtt:0",
                "mqtt",
                "Broker link",
                "connected",
                "Up.",
            ),
            endpoint(
                "endpoint:RESOURCE:mesh:0",
                "mesh",
                "Mesh",
                "pending",
                "Two configured peers.",
            ),
        ],
        &json!([{
            "id": "link:broker", "from": "endpoint:RESOURCE:mqtt:0", "to": "external:broker",
            "protocol": "mqtt", "role": "client", "direction": "outbound", "same_host": false,
            "status": "connected", "secure": false,
        }]),
        &json!([{ "id": "external:broker", "name": "Broker", "kind": "broker", "direction": "outbound" }]),
    ));
    assert_eq!(
        pairs(&host(&fleet, "host:plc-01").hover),
        vec![
            ("Host name", "plc-01"),
            ("System", "Linux x86_64"),
            ("State", "Reachable"),
            ("Runtimes", "1"),
            ("Connections", "2"),
        ]
    );
    let line = runtime(&fleet, "line");
    assert_eq!(
        pairs(&line.hover),
        vec![
            ("State", "Running"),
            ("Address", "10.0.0.5:9901"),
            ("Connections", "2"),
            ("Detail", "Running."),
        ]
    );
    let broker_link = connection(line, "Broker link");
    assert_eq!(
        (
            broker_link.role_word.as_str(),
            broker_link.role_caption.as_str()
        ),
        ("PUB/SUB", "Pub/Sub")
    );
    assert_eq!(
        pairs(&broker_link.hover),
        vec![
            ("Protocol", "MQTT"),
            ("Role", "PUB/SUB"),
            ("State", "Connected"),
            ("Detail", "Up."),
        ]
    );
    let mesh = connection(line, "Mesh");
    assert_eq!(
        (mesh.role_word.as_str(), mesh.role_caption.as_str()),
        ("DRAFT", "Peer")
    );
    assert_eq!(
        pairs(&external(&fleet, "external:broker").hover),
        vec![
            ("Presents", "MQTT broker"),
            ("State", "Connected"),
            ("Scope", "external system"),
        ]
    );
}

#[test]
fn a_link_points_its_arrow_by_its_direction() {
    // Specification 25 §5.7: the arrow points at the counterpart for `outbound` traffic, at the
    // runtime's end for `inbound` traffic, and a link of another direction, such as
    // `publish_subscribe`, has none. A wrong implementation guesses it from the runtime's role (an
    // MQTT client's publish/subscribe link would point outward) or draws every link outward.
    let link = |id: &str, from: &str, to: &str, protocol: &str, role: &str, direction: &str| {
        json!({
            "id": id, "from": from, "to": to, "protocol": protocol, "role": role,
            "direction": direction, "same_host": false, "status": "connected", "secure": false,
        })
    };
    let system = |id: &str, name: &str| json!({ "id": id, "name": name, "kind": "server", "direction": "outbound" });
    let fleet = fleet(report(
        &[
            endpoint(
                "endpoint:RESOURCE:opcua_client:0",
                "opcua_client",
                "PLC A link",
                "connected",
                "Up.",
            ),
            endpoint(
                "endpoint:RESOURCE:opcua:0",
                "opcua",
                "Server",
                "connected",
                "Up.",
            ),
            endpoint(
                "endpoint:RESOURCE:mqtt:0",
                "mqtt",
                "Broker link",
                "connected",
                "Up.",
            ),
        ],
        &json!([
            link(
                "link:plc-a",
                "endpoint:RESOURCE:opcua_client:0",
                "external:plc-a",
                "opcua_client",
                "client",
                "outbound"
            ),
            link(
                "link:scada",
                "endpoint:RESOURCE:opcua:0",
                "external:scada",
                "opcua",
                "server",
                "inbound"
            ),
            link(
                "link:broker",
                "endpoint:RESOURCE:mqtt:0",
                "external:broker",
                "mqtt",
                "client",
                "publish_subscribe"
            ),
        ]),
        &json!([
            system("external:plc-a", "PLC A"),
            system("external:scada", "SCADA"),
            system("external:broker", "Broker")
        ]),
    ));
    let arrow = |to: &str| {
        fleet
            .links
            .iter()
            .find(|link| link.to == to)
            .unwrap_or_else(|| panic!("a link to {to} in {:?}", fleet.links))
            .arrow
    };
    assert_eq!(
        [
            arrow("external:plc-a"),
            arrow("external:scada"),
            arrow("external:broker")
        ],
        [ArrowAt::To, ArrowAt::From, ArrowAt::None]
    );
}
