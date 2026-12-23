//! The choice of a device's variables as the webview gets it, in the files that its own tests draw.
//! A run with `TRUST_WRITE_DEVICES_BROWSE_FIXTURES` set writes them to
//! `crates/trust-devices/tests/fixtures/devices_browse/`; every other run compares them byte for
//! byte.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use crate::browse::tests::bench::channels_of;
use crate::browse::{Browsed, Resolved};
use crate::panes::browse::{self, Browse};
use crate::request::BrowseRequest;
use crate::session::KnownConnection;
use crate::view::types::{BrowseKind, ItemId};

const WRITE: &str = "TRUST_WRITE_DEVICES_BROWSE_FIXTURES";
const WRITE_COMMAND: &str =
    "TRUST_WRITE_DEVICES_BROWSE_FIXTURES=1 cargo test -p trust-devices --lib golden_browse";

fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/devices_browse")
}

fn text(value: &Value) -> String {
    let json = serde_json::to_string_pretty(value).expect("a view serializes to JSON");
    format!("{json}\n")
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().expect("an object")
}

/// What the program calls the channels of the bus: one that truST declared, and one that the program has itself.
fn names_of(protocol: &str) -> BTreeMap<String, String> {
    let names = [
        ("ethercat.slot1.channel0", "EL2008_1_Channel_1"),
        ("ethercat.slot1.channel1", "Lamp"),
    ];
    let names = names.map(|(path, name)| (path.to_owned(), name.to_owned()));
    names
        .into_iter()
        .filter(|_| protocol == "ethercat")
        .collect()
}

/// The device `name` that the runtime `line` reaches with `params`, which its project has when
/// `saved`.
fn device(protocol: &str, name: &str, params: &Value, saved: bool) -> Resolved {
    let capability = browse::capability(protocol).expect("a protocol with a choice");
    Resolved {
        runtime: Some(ItemId("runtime:line".to_owned())),
        runtime_name: "Line".to_owned(),
        connections: saved
            .then(|| KnownConnection {
                id: ItemId(format!("endpoint:line:{protocol}")),
                name: name.to_owned(),
                instance_id: Some(format!("{protocol}:0")),
                protocol: protocol.to_owned(),
                params: object(params),
                params_known: true,
                disabled: false,
                still_runs: false,
                link: None,
            })
            .into_iter()
            .collect(),
        protocol: protocol.to_owned(),
        kind: capability.kind,
        name: name.to_owned(),
        params: object(params),
        names: names_of(protocol),
        port: if capability.kind == BrowseKind::AdsTags {
            851
        } else {
            0
        },
        device: "device".to_owned(),
        signed_in: false,
        refusal: None,
    }
}

/// The pane of `device` with what each port `answers`; `None` is still being read.
fn pane(device: &Resolved, answers: &[(u16, Option<Value>)]) -> Value {
    let source = match device.connections.first() {
        Some(connection) => json!({ "connection": connection.id, "connection_name": device.name }),
        None => json!({
            "found": "found:1", "connection_name": device.name, "protocol": device.protocol,
            "target": device.params, "runtime": device.runtime,
        }),
    };
    let request: BrowseRequest = serde_json::from_value(json!({
        "session": "dc-golden", "seq": 3, "source": source,
    }))
    .expect("a browse request");
    let answers: Vec<_> = answers
        .iter()
        .map(|(port, answer)| (*port, answer.as_ref().map(Browsed::of)))
        .collect();
    let view = browse::view(&Browse {
        resolved: device,
        request: &request,
        answers: &answers,
    });
    serde_json::to_value(view).expect("a view serializes to JSON")
}

fn node(path: &str, data_type: &str, writable: bool) -> Value {
    json!({
        "id": path, "name": path.rsplit('/').next(), "path": path,
        "node_id": format!("ns=2;s={path}"), "data_type": data_type, "writable": writable,
    })
}

/// A plant's server: two groups, a variable that the program uses, one that truST cannot read, a
/// closed group, and one variable in use that the server does not show.
fn server() -> Value {
    let params = json!({
        "name": "Boiler house", "endpoint_url": "opc.tcp://192.168.10.5:4840",
        "points": [
            { "var": "Boiler_Temperature", "node_id": "ns=2;s=Boiler/Temperature", "type": "REAL" },
            { "var": "old_value", "node_id": "ns=2;s=Boiler/Old", "type": "BOOL" },
        ],
    });
    let answer = json!({ "tree": [
        {
            "id": "Boiler", "name": "Boiler", "path": "Boiler", "node_id": "ns=2;s=Boiler",
            "data_type": "object",
            "children": [
                node("Boiler/Temperature", "float", false),
                node("Boiler/Running", "bool", true),
                node("Boiler/Mode", "byte", true),
                node("Boiler/History", "unknown", false),
            ],
        },
        {
            "id": "Archive", "name": "Archive", "path": "Archive", "node_id": "ns=2;s=Archive",
            "data_type": "object", "unread": true,
        },
    ] });
    pane(
        &device("opcua_client", "Boiler house", &params, true),
        &[(0, Some(answer))],
    )
}

fn failed(code: &str, saved: bool) -> Value {
    let params = json!({
        "endpoint_url": "opc.tcp://192.168.10.5:4840", "certificate_sha256": "0123456789abcdef",
    });
    let answer = json!({
        "tree": [], "error": { "code": code, "message": "The server refused." },
    });
    pane(
        &device("opcua_client", "Boiler house", &params, saved),
        &[(0, Some(answer))],
    )
}

fn channels() -> Value {
    let params = json!({
        "modules": [{ "model": "EK1100" }, { "model": "EL2008", "channels": 8 }],
        "selected_channels": ["ethercat.slot1.channel0"],
    });
    pane(
        &device("ethercat", "EtherCAT bus", &params, true),
        &[(0, Some(channels_of(&[("EL2008", 8)])))],
    )
}

fn globals() -> Value {
    let params = json!({ "expose": ["Tank*", "Mode"] });
    let global = |name: &str, data_type: &str| json!({ "id": name, "name": name, "path": format!("global.{name}"), "type": data_type });
    let answer = json!({ "tree": [
        global("Mode", "INT"), global("Speed", "REAL"), global("TankLevel", "REAL"),
    ] });
    pane(
        &device("opcua", "OPC UA server", &params, true),
        &[(0, Some(answer))],
    )
}

/// Specification 25 §5.4: "Without a tick an ADS server publishes nothing, and an OPC UA server every variable, up
/// to its limit. The window says which of them holds." Catches one sentence for both, by which a user publishes
/// the whole program and does not know it.
#[test]
fn a_server_says_what_others_read_without_a_tick() {
    let hint = |protocol: &str| {
        let mode = json!({ "id": "Mode", "name": "Mode", "path": "global.Mode", "type": "INT" });
        let answer =
            json!({ "tree": [{ "name": "global", "path": "global", "children": [mode] }] });
        let server = device(protocol, "Server", &json!({}), true);
        pane(&server, &[(0, Some(answer))])["hint"].clone()
    };
    let tick = "Tick the variables of the program that others may read. Without a tick, they read";
    assert_eq!(hint("ads_server"), format!("{tick} none."));
    assert_eq!(
        hint("opcua"),
        format!("{tick} every one, up to the limit of the server.")
    );
}

/// Specification 25 §5.4: "The text beside `Save` says what it will do, such as `Adds 7 variables, removes 1.`"
/// Catches a text with numbers of nothing, and `1 variables`.
#[test]
fn a_save_says_what_it_adds_and_what_it_removes() {
    let both = |of: Value| of["save"]["both"].clone();
    assert_eq!(
        both(server()),
        json!([
            "Adds 1 variable, removes {remove}.",
            "Adds {add} variables, removes {remove}."
        ])
    );
    assert_eq!(
        both(globals()),
        json!([
            "Publishes 1 variable, stops publishing {remove}.",
            "Publishes {add} variables, stops publishing {remove}."
        ])
    );
    assert_eq!(
        both(channels())[1],
        "Adds {add} channels, removes {remove}."
    );
}

fn press() -> Value {
    json!({ "host": "192.168.10.9", "target_net_id": "5.23.91.12.1.1" })
}

/// Two ports of a controller: the first with its tags, the second still being read.
fn controller() -> Value {
    let answer = json!({ "tree": [
        { "id": "a", "name": "MAIN.Speed", "path": "MAIN.Speed", "type": "REAL", "writable": true },
        { "id": "b", "name": "MAIN.Count", "path": "MAIN.Count", "type": "DINT", "writable": false },
    ] });
    let params = press();
    pane(
        &device("ads", "Press", &params, false),
        &[(851, Some(answer)), (852, None)],
    )
}

fn no_route() -> Value {
    no_route_to("Line")
}

/// The pane of a controller that has no route to the computer of `runtime`.
fn no_route_to(runtime: &str) -> Value {
    let answer = json!({
        "tree": [],
        "route": { "status": "missing", "route_plan": {
            "route_name": "trust-line",
            "target": { "ip": "192.168.10.9", "ams_net_id": "5.23.91.12.1.1", "ams_port": 851 },
            "local": { "ams_net_id": "192.168.10.20.1.1", "chosen_ip": "192.168.10.20" },
            "artifacts": [
                { "kind": "powershell", "label": "PowerShell script", "content": "# generated" },
                { "kind": "static_routes", "label": "StaticRoutes.xml entry", "content": "<Route/>" },
            ],
        } },
    });
    let mut device = device("ads", "Press", &press(), false);
    device.runtime_name = runtime.to_owned();
    pane(&device, &[(851, Some(answer))])
}

/// Specification 25 §5.4: the route leads to the computer that runs the program, which is this computer
/// only for the Simulator, and the window names both ends. Catches a user who creates the route to their
/// own computer for a PLC in the cabinet.
#[test]
fn a_missing_route_names_the_computer_that_runs_the_program() {
    let route = |runtime: &str| no_route_to(runtime)["parts"][0]["route"].clone();
    let plc = route("Filling");
    assert_eq!(
        plc["title"],
        "The controller does not know the computer of the runtime Filling yet"
    );
    let ends = |route: &Value| -> Vec<(String, String)> {
        let text = |row: &Value, key: &str| row[key].as_str().expect("a text").to_owned();
        let rows = route["ends"].as_array().expect("both ends");
        rows.iter()
            .map(|row| (text(row, "label"), text(row, "value")))
            .collect()
    };
    let controller = (
        "The controller".to_owned(),
        "192.168.10.9 · 5.23.91.12.1.1".to_owned(),
    );
    let address = "192.168.10.20 · 192.168.10.20.1.1".to_owned();
    assert_eq!(
        ends(&plc),
        [
            controller.clone(),
            (
                "The computer of the runtime Filling".to_owned(),
                address.clone()
            )
        ]
    );
    let simulator = route("Simulator");
    assert_eq!(
        simulator["title"],
        "The controller does not know this computer yet"
    );
    assert_eq!(
        ends(&simulator),
        [controller, ("This computer".to_owned(), address)]
    );
}

fn reading() -> Value {
    let params = json!({ "endpoint_url": "opc.tcp://192.168.10.5:4840" });
    pane(
        &device("opcua_client", "Boiler house", &params, false),
        &[(0, None)],
    )
}

fn all() -> Vec<(&'static str, Value)> {
    vec![
        ("server", server()),
        ("server_reading", reading()),
        ("server_certificate", failed("cert_untrusted", false)),
        ("server_login", failed("auth_required", false)),
        ("server_saved_login_refused", failed("auth_required", true)),
        ("server_unreachable", failed("endpoint_unreachable", true)),
        (
            "server_security",
            failed("unsupported_security_profile", true),
        ),
        ("channels", channels()),
        ("globals", globals()),
        ("controller", controller()),
        ("controller_without_route", no_route()),
    ]
}

#[test]
fn golden_browse_matches_the_fixtures() {
    let directory = directory();
    let scenarios = all();
    if std::env::var_os(WRITE).is_some() {
        fs::create_dir_all(&directory).expect("create the fixture folder");
        for (name, value) in &scenarios {
            fs::write(directory.join(format!("{name}.json")), text(value))
                .expect("write a fixture");
        }
        return;
    }
    let mut problems = Vec::new();
    for (name, value) in &scenarios {
        match fs::read_to_string(directory.join(format!("{name}.json"))) {
            Ok(fixture) if fixture == text(value) => {}
            Ok(_) => problems.push(format!("{name}.json differs from the view")),
            Err(error) => problems.push(format!("{name}.json cannot be read: {error}")),
        }
    }
    let names: BTreeSet<String> = scenarios
        .iter()
        .map(|(name, _)| format!("{name}.json"))
        .collect();
    for entry in fs::read_dir(&directory).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if !names.contains(&file) {
            problems.push(format!("{file} belongs to no scenario"));
        }
    }
    assert!(
        problems.is_empty(),
        "the golden browse views in {} do not match:\n  {}\nWrite them with `{WRITE_COMMAND}` and review the diff.",
        directory.display(),
        problems.join("\n  ")
    );
}
