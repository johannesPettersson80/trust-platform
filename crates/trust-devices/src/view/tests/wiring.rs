//! Which devices are one card, which stand together in a frame, and which lines lead there
//! (specification 25 §5.7). The runtimes answer what a runtime with such files really reports, so that a
//! rule which only fits invented reports is found here.

use serde_json::{json, Value};
use trust_runtime::control::{offline_comm_schema_json, offline_fleet_topology_json};
use trust_runtime_client::TargetProbe;

use super::fixtures::{
    answered, gathered, host, no_project, request, runtime_named, status, NOW_MS,
};
use super::peers::{searched, value};
use crate::gather::{ProjectInputs, Reach, TargetReport};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::test_project::{runtime_toml, TempFolder};
use crate::view::project as project_view;
use crate::view::types::{Card, DevicesView, Shared};

const LINE: &str = "192.168.10.20";
const HALL: &str = "192.168.10.30";

const DRIVE_1: &str = "192.168.50.21:502";
const DRIVE_2: &str = "192.168.50.22:502";
const METER: &str = "192.168.50.30:502";

/// One device of an `io.toml`.
pub(super) fn driver(name: &str, params: &str) -> String {
    format!("[[io.drivers]]\nname = \"{name}\"\n[io.drivers.params]\n{params}\n")
}

/// A Modbus device at `address` with the unit ID `unit`.
pub(super) fn modbus(address: &str, unit: u8) -> String {
    driver(
        "modbus-tcp",
        &format!("address = \"{address}\"\nunit_id = {unit}\n"),
    )
}

/// A broker at `address`, encrypted or not.
fn broker(address: &str, tls: bool) -> String {
    let settings = "topic_in = \"in\"\ntopic_out = \"out\"\nallow_insecure_remote = true\n";
    driver(
        "mqtt",
        &format!("broker = \"{address}\"\ntls = {tls}\n{settings}"),
    )
}

/// The runtime `name` at `port` of the computer `ip`, which runs with these `devices`.
pub(super) fn runs(name: &str, ip: &str, port: u16, devices: &[String]) -> TargetReport {
    runs_with(name, ip, port, "", &[("io.toml", &devices.concat())])
}

/// As [`runs`], with the text `more` at the end of its `runtime.toml` and the other `files`.
fn runs_with(name: &str, ip: &str, port: u16, more: &str, files: &[(&str, &str)]) -> TargetReport {
    let folder = TempFolder::new("wiring");
    let listens = format!("tcp://0.0.0.0:{port}");
    let settings = runtime_toml(name, &listens, Some("a-token-of-the-tests"));
    folder.write("runtime.toml", &format!("{settings}{more}"));
    folder.write("io.toml", "[io]\ndriver = \"simulated\"\n");
    for (file, text) in files {
        folder.write(file, text);
    }
    let mut report = offline_fleet_topology_json(&folder.path).expect("the report");
    let computer = &mut report["hosts"][0];
    computer["host_id"] = json!(format!("host:{ip}"));
    computer["hostname"] = json!(format!("pc-{}", &ip[ip.len() - 2..]));
    computer["ips"] = json!([ip]);
    let runtime = &mut computer["runtimes"][0];
    runtime["mode"] = json!("online");
    runtime["health"] = json!("connected");
    for endpoint in runtime["endpoints"].as_array_mut().expect("its devices") {
        endpoint["health"] = json!("connected");
        endpoint["detail"] = json!("");
        let terminals = endpoint.get_mut("children").and_then(Value::as_array_mut);
        for terminal in terminals.into_iter().flatten() {
            terminal["health"] = json!("connected");
        }
    }
    for link in report["links"].as_array_mut().expect("its lines") {
        link["status"] = json!("connected");
    }
    answered(
        TargetOrigin::Configured,
        &format!("tcp://{ip}:{port}"),
        None,
        status("running", "admin"),
        report,
    )
}

/// The same runtime when its program has stopped. It keeps the last word of its devices, as a real one does.
pub(super) fn stopped(report: TargetReport) -> TargetReport {
    in_state("stopped", report)
}

/// The same runtime when its program is in `state`.
fn in_state(state: &str, report: TargetReport) -> TargetReport {
    TargetReport {
        reach: Reach::Probe(TargetProbe::Reachable(status(state, "admin"))),
        ..report
    }
}

/// The same runtime when its connections of `protocol`, or all of them, report this health and detail.
pub(super) fn say(
    mut report: TargetReport,
    protocol: &str,
    (health, detail): (&str, &str),
) -> TargetReport {
    let Some(Ok(topology)) = &mut report.live.topology else {
        panic!("a runtime that answers");
    };
    let endpoints = &mut topology["hosts"][0]["runtimes"][0]["endpoints"];
    for endpoint in endpoints.as_array_mut().expect("its devices") {
        if protocol.is_empty() || endpoint["protocol"] == json!(protocol) {
            endpoint["health"] = json!(health);
            endpoint["detail"] = json!(detail);
        }
    }
    report
}

pub(super) fn canvas(runtimes: Vec<TargetReport>) -> DevicesView {
    searched_canvas(runtimes, "")
}

/// As [`canvas`], with `query` in the search field.
pub(super) fn searched_canvas(runtimes: Vec<TargetReport>, query: &str) -> DevicesView {
    let mut request = request(host(RunMode::Simulate, ""));
    request.view = searched(query);
    let inputs = ProjectInputs {
        catalog: offline_comm_schema_json(None),
        ..no_project()
    };
    project_view(&gathered(inputs, runtimes), &request, None, NOW_MS)
}

/// The addresses on `cards`, in their order.
fn addresses(cards: &[Card]) -> Vec<&str> {
    let cards = cards.iter();
    cards
        .map(|card| card.address.as_deref().expect("an address"))
        .collect()
}

/// The addresses of the runtime's own devices, for each of its lines.
fn own<'a>(view: &'a DevicesView, name: &str) -> Vec<Vec<&'a str>> {
    let branches = runtime_named(view, name).branches.iter();
    branches.map(|branch| addresses(&branch.cards)).collect()
}

/// The lines to what several runtimes use: the runtime's name, the word, and how many of its connections
/// the line stands for.
fn lines(view: &DevicesView, shared: &Shared) -> Vec<(String, String, usize)> {
    let runtimes = || {
        view.computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
    };
    let named = |id: &str| {
        let mut runtimes = runtimes();
        let runtime = runtimes.find(|runtime| runtime.id.as_str() == id);
        runtime.expect("the runtime of the line").name.clone()
    };
    let wires = shared.wires.iter();
    wires
        .map(|wire| {
            (
                named(wire.runtime.as_str()),
                wire.label.clone(),
                wire.connections.len(),
            )
        })
        .collect()
}

fn line(name: &str, word: &str, connections: usize) -> (String, String, usize) {
    (name.to_owned(), word.to_owned(), connections)
}

/// "Devices stand together in one frame when they have the same protocol and are used by the same
/// runtimes", and what a runtime shares stands apart from its own. Catches two frames with four lines for
/// two drives of the same two runtimes, and a drive of one runtime that seems to belong to both.
#[test]
fn what_the_same_runtimes_use_is_one_frame_with_one_line_from_each() {
    let view = canvas(vec![
        runs(
            "Filling",
            LINE,
            9901,
            &[modbus(DRIVE_1, 1), modbus(METER, 1), modbus(DRIVE_2, 1)],
        ),
        runs(
            "Capping",
            LINE,
            9902,
            &[modbus(DRIVE_1, 1), modbus(DRIVE_2, 1)],
        ),
    ]);
    let [frame] = view.shared.as_slice() else {
        panic!("one frame: {:?}", view.shared);
    };
    assert_eq!(addresses(&frame.branch.cards), [DRIVE_1, DRIVE_2]);
    assert_eq!(
        lines(&view, frame),
        [
            line("Filling", "Modbus TCP", 2),
            line("Capping", "Modbus TCP", 2)
        ]
    );
    assert_eq!(own(&view, "Filling"), [[METER]]);
    assert_eq!(own(&view, "Capping"), Vec::<Vec<&str>>::new());
}

/// A third runtime that uses only one of the drives makes that one a device of three, which stands alone.
/// Catches a frame whose line says that Packing uses both.
#[test]
fn a_device_of_other_runtimes_has_no_place_in_the_frame() {
    let both = [modbus(DRIVE_1, 1), modbus(DRIVE_2, 1)];
    let view = canvas(vec![
        runs("Filling", LINE, 9901, &both),
        runs("Capping", LINE, 9902, &both),
        runs("Packing", HALL, 9901, &[modbus(DRIVE_2, 1)]),
    ]);
    let mut shared: Vec<_> = view
        .shared
        .iter()
        .map(|shared| (addresses(&shared.branch.cards), lines(&view, shared)))
        .collect();
    shared.sort();
    assert_eq!(
        shared,
        [
            (
                vec![DRIVE_1],
                vec![
                    line("Filling", "Modbus TCP", 1),
                    line("Capping", "Modbus TCP", 1)
                ]
            ),
            (
                vec![DRIVE_2],
                vec![
                    line("Filling", "Modbus TCP", 1),
                    line("Capping", "Modbus TCP", 1),
                    line("Packing", "Modbus TCP", 1)
                ]
            ),
        ]
    );
}

/// "Two connections lead to one card when they reach the same device", and its panel lists each of them
/// with its own state and settings. Catches a meter that is there twice because one connection reads it and
/// another one writes it, and one whose second connection nobody can open.
#[test]
fn two_connections_of_a_runtime_to_one_device_are_one_card() {
    let view = canvas(vec![runs(
        "Filling",
        LINE,
        9901,
        &[modbus(METER, 1), modbus(METER, 1)],
    )]);
    assert_eq!(own(&view, "Filling"), [[METER]]);
    assert_eq!(view.shared, Vec::new());
    let card = &runtime_named(&view, "Filling").branches[0].cards[0];
    let device = view.devices.iter().find(|device| device.id == card.item);
    let panel = &device.expect("the panel of the card").inspector;
    let ways: Vec<&str> = panel
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .filter_map(|row| Some(row.link.as_ref()?.as_str()))
        .collect();
    let connections = &runtime_named(&view, "Filling").connections;
    let both: Vec<&str> = connections
        .iter()
        .filter(|connection| connection.protocol == "modbus_tcp")
        .map(|connection| connection.id.as_str())
        .collect();
    assert_eq!(both.len(), 2);
    assert_eq!(ways, both);
}

/// "Devices behind one address say which one they are", because a gateway has several. Catches two cards
/// that look alike, and a unit ID on every device, which means nothing to somebody without a gateway.
#[test]
fn devices_behind_a_gateway_are_told_apart() {
    const GATEWAY: &str = "192.168.50.40:502";
    let view = canvas(vec![runs(
        "Filling",
        LINE,
        9901,
        &[modbus(GATEWAY, 1), modbus(GATEWAY, 2), modbus(METER, 7)],
    )]);
    assert_eq!(
        own(&view, "Filling"),
        [[
            "192.168.50.40:502 · unit 1",
            "192.168.50.40:502 · unit 2",
            METER
        ]]
    );
}

/// "An address that only means something at the runtime's own computer … is the same device only for the
/// runtimes of that computer." Catches the simulation on one computer that seems to serve the runtime on
/// another one, and one simulation that is there twice for two runtimes beside it.
#[test]
fn an_address_of_the_own_computer_is_one_device_for_each_computer() {
    const HERE: &str = "127.0.0.1:502";
    let view = canvas(vec![
        runs("Filling", LINE, 9901, &[modbus(HERE, 1)]),
        runs("Capping", LINE, 9902, &[modbus(HERE, 1)]),
        runs("Packing", HALL, 9901, &[modbus(HERE, 1)]),
    ]);
    let [beside] = view.shared.as_slice() else {
        panic!("one device of two runtimes: {:?}", view.shared);
    };
    assert_eq!(
        lines(&view, beside),
        [
            line("Filling", "Modbus TCP", 1),
            line("Capping", "Modbus TCP", 1)
        ]
    );
    assert_eq!(own(&view, "Packing"), [[HERE]]);
}

/// The lock of the word above a broker means every line to it. Catches a lock for two runtimes of which one
/// sends in the open.
#[test]
fn each_line_to_a_shared_device_says_whether_it_is_encrypted() {
    const PLANT: &str = "192.168.10.5:8883";
    let view = canvas(vec![
        runs("Filling", LINE, 9901, &[broker(PLANT, true)]),
        runs("Capping", LINE, 9902, &[broker(PLANT, false)]),
    ]);
    let [shared] = view.shared.as_slice() else {
        panic!("one broker: {:?}", view.shared);
    };
    let secure: Vec<bool> = shared.wires.iter().map(|wire| wire.secure).collect();
    assert_eq!(secure, [true, false]);
}

/// "A device that is reached over two protocols has a card of its own, outside of any frame, with both
/// words above it." Catches a device that stands in the frame of one of its protocols, whose line then
/// says nothing of the other one. No two drivers of truST share an address and port today, so the report is
/// written by hand.
#[test]
fn a_device_over_two_protocols_stands_alone() {
    let gateway = "external:modbus:192.168.50.21:502";
    let filling = runs(
        "Filling",
        LINE,
        9901,
        &[modbus(DRIVE_1, 1), modbus(DRIVE_2, 1)],
    );
    let mut capping = runs(
        "Capping",
        LINE,
        9902,
        &[broker(DRIVE_1, false), modbus(DRIVE_2, 1)],
    );
    let Some(Ok(report)) = &mut capping.live.topology else {
        panic!("the runtime answers with its picture");
    };
    report["shared"] = json!([]);
    for link in report["links"].as_array_mut().expect("its lines") {
        if link["protocol"] == "mqtt" {
            link["to"] = json!(gateway);
        }
    }
    let external = report["external"].as_array_mut().expect("its far ends");
    external.push(json!({
        "id": gateway, "kind": "device", "name": "Modbus TCP 192.168.50.21:502",
        "via_protocol": ["modbus_tcp", "mqtt"], "direction": "outbound", "source": "config",
    }));
    let view = canvas(vec![filling, capping]);
    let mut shared: Vec<_> = view
        .shared
        .iter()
        .map(|shared| (addresses(&shared.branch.cards), lines(&view, shared)))
        .collect();
    shared.sort();
    assert_eq!(
        shared,
        [
            (
                vec![DRIVE_1],
                vec![line("Filling", "Modbus TCP", 1), line("Capping", "MQTT", 1)]
            ),
            (
                vec![DRIVE_2],
                vec![
                    line("Filling", "Modbus TCP", 1),
                    line("Capping", "Modbus TCP", 1)
                ]
            ),
        ]
    );
}

/// The terminals of a bus stand in their order on the cable, each with its place there, counted from 0, and
/// a bus without hardware says so in the head of its frame (§5.4 and §5.13). Catches terminals counted from
/// 1 on the card and from 0 in a message of the runtime, and a simulated bus that reads as a working one.
#[test]
fn the_terminals_of_a_bus_have_their_place_on_the_cable() {
    let bus = |adapter: &str| {
        driver(
            "ethercat",
            &format!(
                "adapter = \"{adapter}\"\nmodules = [\n  {{ model = \"EK1100\", slot = 0 }},\n  \
                 {{ model = \"EL1008\", slot = 1 }},\n  {{ model = \"EL2008\", slot = 2 }},\n]\n"
            ),
        )
    };
    let view = canvas(vec![runs("Filling", LINE, 9901, &[bus("mock")])]);
    let branch = &runtime_named(&view, "Filling").branches[0];
    let cards: Vec<(Option<u16>, &str)> = branch
        .cards
        .iter()
        .map(|card| (card.position, card.name.as_str()))
        .collect();
    assert_eq!(
        cards,
        [
            (Some(0), "EK1100"),
            (Some(1), "EL1008"),
            (Some(2), "EL2008")
        ]
    );
    assert_eq!(branch.summary.word, "Simulated, not real hardware");
    let place = |name: &str| {
        let device = view.devices.iter().find(|device| device.name == name);
        let panel = &device
            .unwrap_or_else(|| panic!("{name} has a panel"))
            .inspector;
        value(&panel.sections, "Place").map(str::to_owned)
    };
    assert_eq!(place("EL1008").as_deref(), Some("1"));
    // "The address of a terminal is its place on the bus, such as `Place 1`, and its detail is what it has"
    // (§5.14). Catches `8 digital inputs` as an address, and a simulated bus that the list shows as a real one.
    let row = view
        .list
        .rows
        .iter()
        .find(|row| row.cells["name"] == "EL1008");
    let cells = &row.expect("the list has the terminal").cells;
    let cell = |column: &str| cells.get(column).map(String::as_str);
    assert_eq!(cell("address"), Some("Place 1"));
    assert_eq!(
        cell("detail"),
        Some("8 digital inputs · Simulated, not real hardware")
    );
    assert_eq!(cell("identity"), None, "it only repeated the name");
    let real = canvas(vec![runs("Filling", LINE, 9901, &[bus("eth0")])]);
    let branch = &runtime_named(&real, "Filling").branches[0];
    assert_ne!(branch.summary.word, "Simulated, not real hardware");
}

/// "Two runtimes that exchange values have a line between their cards … The other runtime then has no second
/// card. Several connections of one protocol between the same two are one line." Filling and Packing are
/// partners in the mesh, each with the other's address; Filling also reads Packing's OPC UA server twice.
/// Catches a card for a runtime that stands there already, and two lines that say the same.
#[test]
fn two_runtimes_that_talk_have_one_line_for_each_protocol() {
    let mesh = |partner: &str| {
        format!(
            "\n[runtime.mesh]\nenabled = true\nrole = \"peer\"\nlisten = \"0.0.0.0:5200\"\n\
             connect = [\"{partner}:5200\"]\ntls = false\nauth_token = \"a-token-of-the-tests\"\n"
        )
    };
    let reads = |name: &str| {
        format!(
            "[[connections]]\nname = \"{name}\"\nendpoint_url = \"opc.tcp://{HALL}:4840\"\n\n\
             [[connections.points]]\nvar = \"{name}\"\nnode_id = \"ns=2;s={name}\"\ntype = \"real\"\n\n"
        )
    };
    let client = format!("{}\n[runtime.opcua_client]\nenabled = true\n", mesh(HALL));
    let server = format!(
        "{}\n[runtime.opcua]\nenabled = true\nlisten = \"0.0.0.0:4840\"\nallow_anonymous = true\n\
         security_policy = \"none\"\nsecurity_mode = \"none\"\nexpose = [\"Level\"]\n",
        mesh(LINE)
    );
    let connections = format!("{}{}", reads("level"), reads("speed"));
    let view = canvas(vec![
        runs_with(
            "Filling",
            LINE,
            9901,
            &client,
            &[("opcua_client.toml", &connections)],
        ),
        runs_with("Packing", HALL, 9901, &server, &[]),
    ]);

    let (filling, packing) = (
        runtime_named(&view, "Filling"),
        runtime_named(&view, "Packing"),
    );
    let mut lines: Vec<_> = view
        .peers
        .iter()
        .map(|line| {
            let mut ends = [line.from.as_str(), line.to.as_str()];
            ends.sort_unstable();
            (line.label.as_str(), ends)
        })
        .collect();
    lines.sort_unstable();
    let mut both = [filling.id.as_str(), packing.id.as_str()];
    both.sort_unstable();
    assert_eq!(lines, [("OPC UA", both), ("truST mesh", both)]);
    let devices: Vec<_> = view.devices.iter().map(|device| &device.name).collect();
    assert!(devices.is_empty(), "nobody else is there: {devices:?}");
    assert!(filling.branches.is_empty() && packing.branches.is_empty());
    assert_eq!(view.shared, Vec::new());
}

/// Specification 25 §5.5: a device is connected while its program runs. A runtime keeps the last word of each
/// device after a `Stop`, as the `BeagleBone` did on 24 December 2026. Wrong behaviour caught: a stopped runtime
/// with a green device, with a red one that nobody needs now, or with green terminals on its bus; a program in
/// fault or under a debugger that no longer shows how its devices are; and a web page that reads `Off` although
/// it is open.
#[test]
fn the_devices_of_a_program_that_has_ended_are_not_connected() {
    let web = format!("\n[runtime.web]\nenabled = true\nlisten = \"{LINE}:8080\"\n");
    let bus = driver(
        "ethercat",
        "adapter = \"eth0\"\nmodules = [{ model = \"EK1100\", slot = 0 }]\n",
    );
    let cloud = broker("192.168.50.40:1883", false);
    let files = [driver("simulated", ""), modbus(METER, 1), cloud, bus].concat();
    let filling = |state: &str, meter: (&str, &str)| {
        let report = runs_with("Filling", LINE, 9901, &web, &[("io.toml", &files)]);
        canvas(vec![in_state(state, say(report, "modbus_tcp", meter))])
    };
    let words = |view: &DevicesView| {
        let connections = &runtime_named(view, "Filling").connections;
        ["simulated", "modbus_tcp", "mqtt", "ethercat", "web"].map(|protocol| {
            let shown = connections.iter().find(|shown| shown.protocol == protocol);
            shown.expect(protocol).state.word.clone()
        })
    };
    let green =
        |part: &&crate::view::types::Device| part.status.as_ref().is_some_and(|status| status.live);
    let healthy = ("connected", "");
    let lost = ("error", "modbus input refresh pending");
    for state in ["running", "paused", "faulted"] {
        let connected = ["On", "Connected", "Connected", "Connected", "On"];
        let view = filling(state, healthy);
        assert_eq!(words(&view), connected, "{state}");
        assert!(view.devices.iter().any(|part| green(&part)), "{state}");
        let one_lost = ["On", "No connection", "Connected", "Connected", "On"];
        assert_eq!(words(&filling(state, lost)), one_lost, "{state}");
    }
    for state in ["stopped", "ready"] {
        for meter in [healthy, lost] {
            let view = filling(state, meter);
            let none = [
                "Off",
                "Not connected",
                "Not connected",
                "Not connected",
                "On",
            ];
            assert_eq!(words(&view), none, "{state}, {meter:?}");
            assert_eq!(view.summary.faults, 0, "{state}, {meter:?}");
            assert_eq!(view.devices.iter().find(green), None, "{state}, {meter:?}");
        }
    }
}
