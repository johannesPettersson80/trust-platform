//! The canvas's computers, containers and systems (specification 25 §5.15): a computer's band word
//! and inspector rows, a container's rows, and a shared or external system's label, what it
//! presents and its rows are those of the panel's own projection of the same topology, worded by
//! the panel's rules (§5.2, §5.12 and §5.13). Every expected value is worked out by hand from
//! those sections.

use serde_json::{json, Value};

use super::tests::{answered, connection, endpoint, fleet_of, report as host_report, runtime};
use super::{CanvasFleet, ExternalView, FleetHostView, TrafficTarget};
use crate::view::types::{ArrowAt, Look, Row, Tone};

/// The canvas's clock in these tests, in milliseconds since the Unix epoch.
const NOW_MS: u64 = 1_800_000_000_000;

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
        "now_ms": NOW_MS,
    }))
}

/// `runtime`, a canvas runtime as `answered` gives it, with the `status` answer `status`.
fn with_status(mut runtime: Value, status: &Value) -> Value {
    runtime["control_status"] = json!({ "ok": status });
    runtime
}

/// The fleet of the runtime at 10.0.0.5 that answered with `report`, and whose `status` answer
/// says that its program runs: a runtime is running only from that evidence (specification 25
/// §5.5).
fn running_fleet(report: Value) -> CanvasFleet {
    fleet_of(json!({
        "primary": with_status(
            answered("tcp://10.0.0.5:9901", "Line 1", report),
            &json!({ "state": "running" }),
        ),
        "run_mode": "online",
        "now_ms": NOW_MS,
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
    // Specification 25 §5.13: a system that an OPC UA client link reaches presents an `OPC UA
    // server`; it keeps its own name `PLC A`, which starts with no protocol word; its inspector shows what it presents, the protocol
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
    // Specification 25 §5.13 and §5.15: a connection's status pill says its state in product words
    // (`Disabled`), and `DRAFT` while nothing has applied it (a mesh connection that reports no
    // evidence); its hover text and a link's are the state's word and the detail joined by ` — `.
    // The broker link reports another status and detail than its connection, so a link worded from
    // its connection fails. A wrong implementation shows the raw health word, calls the draft by its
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
            "status": "error", "detail": "Broker refused the session.", "secure": false,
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
    assert_eq!(broker.hover_text, "Error — Broker refused the session.");
    assert_eq!(
        words("Broker link"),
        (false, "Degraded", "Degraded — Broker is slow."),
        "the connection keeps its own words"
    );
}

#[test]
fn the_add_flows_draft_is_worded_as_a_draft() {
    // Specification 25 §5.13: a connection is marked `DRAFT` while it is a draft of the add flow.
    // The canvas's answer words the connection that the add flow places before Apply: `New device`,
    // the runtime's role `draft`, the health `pending`, the detail `Draft: configure and Apply`, the
    // mark `DRAFT`, and on hover `Pending — Draft: configure and Apply`. Catches an answer whose
    // draft the canvas would draw in the protocol's colour, without its mark (#944's review).
    let fleet = fleet(report(&[], &json!([]), &json!([])));
    let draft = &fleet.add_draft;
    assert_eq!(
        (
            draft.name.as_str(),
            draft.role.as_str(),
            draft.health.as_str(),
            draft.detail.as_str(),
        ),
        (
            "New device",
            "draft",
            "pending",
            "Draft: configure and Apply"
        )
    );
    assert_eq!(
        (
            draft.draft,
            draft.state_word.as_str(),
            draft.hover_text.as_str()
        ),
        (true, "DRAFT", "Pending — Draft: configure and Apply")
    );
    // Its band reads `DRAFT`, its inspector's kind `Draft`, and its hover card shows its role,
    // state and detail; its protocol is the one the user drops, which the tile's title names.
    assert_eq!(
        (draft.role_word.as_str(), draft.role_caption.as_str()),
        ("DRAFT", "Draft")
    );
    let hover: Vec<(&str, &str)> = draft
        .hover
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect();
    assert_eq!(
        hover,
        [
            ("Role", "DRAFT"),
            ("State", "Pending"),
            ("Detail", "Draft: configure and Apply")
        ]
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
    let fleet = running_fleet(report(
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
fn each_connection_is_titled_with_its_protocols_product_name() {
    // Specification 25 §5.13 and §5.15: a connection's node is titled with its protocol's product
    // name, as the panel words it: a socket block of the program is a `TCP client` or a `TCP
    // server`, a Rust service a `Rust service`, a Modbus TCP connection `Modbus TCP`, and a
    // protocol without a product name reads with spaces for its underscores. A wrong
    // implementation leaves the title to the canvas, whose own table names neither socket blocks
    // nor services (`tcp`, `tcp server`, `service`).
    let fleet = running_fleet(report(
        &[
            endpoint(
                "endpoint:RESOURCE:tcp:Main.Scale",
                "tcp",
                "Main.Scale",
                "connected",
                "10.0.0.9:4001, open 3 s, 12 B in, 4 B out",
            ),
            endpoint(
                "endpoint:RESOURCE:tcp_server:Main.Hmi",
                "tcp_server",
                "Main.Hmi",
                "connecting",
                "every interface, port 2000",
            ),
            endpoint(
                "endpoint:RESOURCE:service:recipes",
                "service",
                "recipes",
                "connected",
                "last heartbeat 0.4 s ago, every 0.5 s",
            ),
            endpoint(
                "endpoint:RESOURCE:modbus_tcp:0",
                "modbus_tcp",
                "Press line",
                "connected",
                "Up.",
            ),
            endpoint(
                "endpoint:RESOURCE:field_bus:0",
                "field_bus",
                "Line bus",
                "connected",
                "Up.",
            ),
        ],
        &json!([]),
        &json!([]),
    ));
    let line = runtime(&fleet, "line");
    let titles: Vec<(&str, &str)> = [
        "Main.Scale",
        "Main.Hmi",
        "recipes",
        "Press line",
        "Line bus",
    ]
    .into_iter()
    .map(|name| (name, connection(line, name).protocol_name.as_str()))
    .collect();
    assert_eq!(
        titles,
        [
            ("Main.Scale", "TCP client"),
            ("Main.Hmi", "TCP server"),
            ("recipes", "Rust service"),
            ("Press line", "Modbus TCP"),
            ("Line bus", "field bus"),
        ]
    );
}

#[test]
fn a_socket_blocks_connection_opens_its_traffic_at_its_runtime() {
    // Specification 25 §5.13: a socket block's inspector offers `Traffic`, which reads the block's
    // traffic by its link from the control endpoint of the block's runtime, here the endpoint the
    // runtime answered at, and for the extension's simulator, whose node names no endpoint, from
    // the simulator's own target (§5.12). A connection of another protocol offers none, even one
    // whose settings hold a `link`. A wrong implementation offers it for every connection, reads
    // another runtime, or leaves the link to the canvas.
    let with_link = |mut endpoint: Value, link: &str| {
        endpoint["params"] = json!({ "link": link });
        endpoint
    };
    let fleet = running_fleet(report(
        &[
            with_link(
                endpoint(
                    "endpoint:RESOURCE:tcp:Main.Scale",
                    "tcp",
                    "Main.Scale",
                    "connected",
                    "Up.",
                ),
                "tcp:Main.Scale",
            ),
            with_link(
                endpoint(
                    "endpoint:RESOURCE:tcp_server:Main.Hmi",
                    "tcp_server",
                    "Main.Hmi",
                    "connecting",
                    "every interface, port 2000",
                ),
                "tcp_server:Main.Hmi",
            ),
            with_link(
                endpoint(
                    "endpoint:RESOURCE:modbus_tcp:0",
                    "modbus_tcp",
                    "Press line",
                    "connected",
                    "Up.",
                ),
                "modbus:press",
            ),
        ],
        &json!([]),
        &json!([]),
    ));
    let line = runtime(&fleet, "line");
    let at_line = |link: &str| {
        Some(TrafficTarget {
            link: link.to_string(),
            control_endpoint: Some("tcp://10.0.0.5:9901".to_string()),
        })
    };
    assert_eq!(
        connection(line, "Main.Scale").traffic,
        at_line("tcp:Main.Scale")
    );
    assert_eq!(
        connection(line, "Main.Hmi").traffic,
        at_line("tcp_server:Main.Hmi")
    );
    assert_eq!(connection(line, "Press line").traffic, None);
    assert_eq!(
        serde_json::to_value(&connection(line, "Main.Scale").traffic).expect("its JSON"),
        json!({ "link": "tcp:Main.Scale", "controlEndpoint": "tcp://10.0.0.5:9901" })
    );

    let simulated = fleet_of(json!({
        "primary": answered("unix:///tmp/trust-sim.sock", "Simulator", host_report(
            "host:pc", "10.0.0.2", "line", "connected",
            &[with_link(
                endpoint("endpoint:RESOURCE:tcp:Main.Scale", "tcp", "Main.Scale", "connected", "Up."),
                "tcp:Main.Scale",
            )],
        )),
        "simulator_endpoint": "unix:///tmp/trust-sim.sock",
    }));
    assert_eq!(
        connection(runtime(&simulated, "Simulator"), "Main.Scale").traffic,
        Some(TrafficTarget {
            link: "tcp:Main.Scale".to_string(),
            control_endpoint: None
        })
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

#[test]
fn a_computer_node_takes_its_tone_kind_and_chip_heading_from_the_panel() {
    // Specification 25 §5.12: a computer whose runtime runs is `Reachable` in the ok tone, drawn
    // solid, and its inspector calls it `Computer`; one that nothing answered is `Unreachable`, a
    // warning. A host whose runtime reports a chip as its platform is that chip, headed with the
    // chip's model and address and called `Chip` (chips/stm32u5a9.toml: model `STM32U5A9`). A
    // wrong implementation leaves the tone to the canvas, or heads a chip `Computer 10.0.0.5`.
    let reached = fleet(report(&[], &json!([]), &json!([])));
    let plc = host(&reached, "host:plc-01");
    assert_eq!(
        (
            plc.reachability_word.as_str(),
            plc.reachability_tone,
            plc.look,
            plc.kind_label.as_str()
        ),
        ("Reachable", Tone::Ok, Look::Normal, "Computer")
    );

    let unreached = fleet_of(json!({
        "peers": [{ "endpoint": "tcp://10.0.0.9:9901", "label": "Line 2", "status": "online_unreachable" }],
    }));
    let peer = unreached
        .hosts
        .iter()
        .find(|host| host.hostname == "Line 2")
        .expect("the peer's computer");
    assert_eq!(
        (peer.reachability_word.as_str(), peer.reachability_tone),
        ("Unreachable", Tone::Warning)
    );

    let mut board = report(&[], &json!([]), &json!([]));
    board["hosts"][0]["arch"] = json!("arm");
    board["hosts"][0]["os"] = json!("none");
    let chip = fleet_of(json!({
        "primary": with_status(
            answered("tcp://10.0.0.5:9901", "Line 1", board),
            &json!({ "state": "running", "platform": "stm32u5a9" }),
        ),
        "run_mode": "online",
    }));
    let node = host(&chip, "host:plc-01");
    assert_eq!(
        (node.hostname.as_str(), node.kind_label.as_str()),
        ("STM32U5A9 10.0.0.5", "Chip")
    );
}

#[test]
fn a_runtime_node_draws_its_state_in_the_tone_the_panel_gives() {
    // Specification 25 §5.12: only a running runtime is green and pulses. A runtime whose program
    // is stopped reads `Stopped` in the neutral tone, without the pulse, though it answers with
    // the health `connected`. A wrong implementation colours the word by the health and draws a
    // stopped PLC green and pulsing.
    let line = |state: &str| {
        let fleet = fleet_of(json!({
            "primary": with_status(
                answered("tcp://10.0.0.5:9901", "Line 1", report(&[], &json!([]), &json!([]))),
                &json!({ "state": state }),
            ),
            "run_mode": "online",
        }));
        let view = runtime(&fleet, "line");
        (
            view.state_word.clone(),
            view.state_pill.tone,
            view.state_pill.live,
            view.look,
        )
    };
    assert_eq!(
        line("running"),
        ("Running".to_owned(), Tone::Ok, true, Look::Normal)
    );
    assert_eq!(
        line("stopped"),
        ("Stopped".to_owned(), Tone::Neutral, false, Look::Normal)
    );
}

#[test]
fn an_external_system_takes_the_protocols_product_name_and_its_far_ends_timing() {
    // Specification 25 §5.13: a system's label puts the product name of its link's protocol in
    // place of the protocol word its reported name starts with, `modbus_tcp 127.0.0.1:502`
    // reading `Modbus TCP 127.0.0.1:502`; a Modbus TCP client link presents a `Modbus TCP
    // server`. Its far connection last saw it 5 s before the canvas's clock, so `Last seen` reads
    // `5 s ago`, and its response time of 12.5 ms reads `12.5 ms`. Its kind is `External system`.
    // A wrong implementation keeps the raw name, words the age against another clock, or drops
    // the timing rows.
    let mut drive = endpoint(
        "endpoint:RESOURCE:modbus_tcp:0",
        "modbus_tcp",
        "Drive",
        "connected",
        "Polling.",
    );
    drive["live"] = json!({ "last_seen_ms": NOW_MS - 5_000, "rtt_ms": 12.5 });
    let fleet = fleet(report(
        &[drive],
        &json!([{
            "id": "link:drive", "from": "endpoint:RESOURCE:modbus_tcp:0", "to": "external:drive",
            "protocol": "modbus_tcp", "role": "client", "direction": "outbound", "same_host": false,
            "status": "connected", "detail": "Polling.", "secure": false,
        }]),
        &json!([{
            "id": "external:drive", "name": "modbus_tcp 127.0.0.1:502", "kind": "server",
            "via_protocol": ["modbus_tcp"], "direction": "outbound",
        }]),
    ));
    let drive = external(&fleet, "external:drive");
    assert_eq!(
        (
            drive.label.as_str(),
            drive.presents.as_str(),
            drive.kind_label.as_str()
        ),
        (
            "Modbus TCP 127.0.0.1:502",
            "Modbus TCP server",
            "External system"
        )
    );
    assert_eq!(
        pairs(&drive.summary),
        vec![
            ("Presents", "Modbus TCP server"),
            ("Protocols", "Modbus TCP"),
            ("State", "Connected"),
            ("Last seen", "5 s ago"),
            ("Response time", "12.5 ms"),
            ("Scope", "external · configured on our side"),
        ]
    );
}

#[test]
fn a_shared_system_names_its_address_and_the_runtimes_that_use_it() {
    // Specification 25 §5.13: a shared system without a name is named by its address; an MQTT
    // link's counterpart is a broker, so it presents an `MQTT broker`; its rows give its address
    // and the names of the runtimes that use it, and its kind is `Shared system`. A wrong
    // implementation takes the external-system path and drops `Address` and `Used by`.
    let mut seen = report(
        &[endpoint(
            "endpoint:RESOURCE:mqtt:0",
            "mqtt",
            "Broker",
            "connected",
            "Up.",
        )],
        &json!([{
            "id": "link:broker", "from": "endpoint:RESOURCE:mqtt:0", "to": "shared:broker",
            "protocol": "mqtt", "role": "client", "direction": "publish_subscribe",
            "same_host": false, "status": "connected", "detail": "Subscribed.", "secure": false,
        }]),
        &json!([]),
    );
    seen["shared"] = json!([{
        "id": "shared:broker", "kind": "broker", "name": "", "address": "10.0.0.9:1883",
        "used_by": ["RESOURCE"],
    }]);
    let fleet = fleet(seen);
    let broker = external(&fleet, "shared:broker");
    assert_eq!(
        (
            broker.label.as_str(),
            broker.presents.as_str(),
            broker.kind_label.as_str()
        ),
        ("10.0.0.9:1883", "MQTT broker", "Shared system")
    );
    assert_eq!(
        pairs(&broker.summary),
        vec![
            ("Presents", "MQTT broker"),
            ("Address", "10.0.0.9:1883"),
            ("Used by", "line"),
            ("State", "Connected"),
            ("Scope", "external · configured on our side"),
        ]
    );
}

#[test]
fn each_computer_node_takes_the_rows_of_its_own_computer() {
    // Specification 25 §5.12 and §5.15: with two computers, each node shows its own computer's
    // address and host name. A wrong implementation pairs the canvas's hosts with the panel's
    // computers in another order and shows one computer's rows on the other.
    let other = json!({
        "schema_version": 3,
        "hosts": [{
            "host_id": "host:plc-02", "hostname": "plc-02", "arch": "x86_64", "os": "linux",
            "ips": ["10.0.0.7"], "containers": [],
            "runtimes": [{
                "runtime_id": "RESOURCE", "name": "press", "mode": "online", "cycle_ms": 10,
                "health": "connected", "detail": "Running.", "source": "self", "endpoints": [],
            }],
        }],
        "links": [], "shared": [], "external": [],
    });
    let fleet = fleet_of(json!({
        "primary": answered("tcp://10.0.0.5:9901", "Line 1", report(&[], &json!([]), &json!([]))),
        "peers": [answered("tcp://10.0.0.7:9901", "Line 2", other)],
        "run_mode": "online",
    }));
    let row = |id: &str, label: &str| {
        pairs(&host(&fleet, id).summary)
            .into_iter()
            .find(|(row, _)| *row == label)
            .map(|(_, value)| value.to_owned())
    };
    assert_eq!(row("host:plc-01", "Address").as_deref(), Some("10.0.0.5"));
    assert_eq!(row("host:plc-01", "Host name").as_deref(), Some("plc-01"));
    assert_eq!(row("host:plc-02", "Address").as_deref(), Some("10.0.0.7"));
    assert_eq!(row("host:plc-02", "Host name").as_deref(), Some("plc-02"));
}

#[test]
fn a_container_shows_its_restart_policy_limits_and_mounts_when_reported() {
    // Specification 25 §5.12: a container's rows add, each when reported, its restart policy, CPU
    // limit, memory limit and mounts joined with commas, before the count of its runtimes; its
    // kind is `Container`. A wrong implementation drops the optional rows or reorders them.
    let mut boxed = report(&[], &json!([]), &json!([]));
    let line = boxed["hosts"][0]["runtimes"][0].take();
    boxed["hosts"][0]["runtimes"] = json!([]);
    boxed["hosts"][0]["containers"] = json!([{
        "container_id": "c1", "name": "plc-box", "image": "trust/runtime:0.44", "status": "running",
        "restart_policy": "unless-stopped", "cpu_limit": "1.5", "mem_limit": "512m",
        "mounts": ["/srv/trust:/project", "/dev/ttyUSB0"],
        "runtimes": [line],
    }]);
    let fleet = fleet(boxed);
    let container = &host(&fleet, "host:plc-01").containers[0];
    assert_eq!(container.kind_label, "Container");
    assert_eq!(
        pairs(&container.summary),
        vec![
            ("Image", "trust/runtime:0.44"),
            ("State", "running"),
            ("Restart policy", "unless-stopped"),
            ("CPU limit", "1.5"),
            ("Memory limit", "512m"),
            ("Mounts", "/srv/trust:/project, /dev/ttyUSB0"),
            ("Runtimes", "1"),
        ]
    );
}
