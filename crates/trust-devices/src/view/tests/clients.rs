//! The servers and controllers that a program reads variables of: each one is a device of its own
//! with its own state, settings and variables (specification 25 §5.6 and §5.13).

use serde_json::{json, Value};

use super::fixtures::{
    answered, endpoint, host, keeps_control, report, runtime, runtime_named, status,
};
use super::peers::{
    connection, endpoint_of, pairs, peer_view, plain, topology_of, value, view_of, PEER,
};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::story;
use crate::view::types::{Connection, DevicesView, Op, Tone};

fn point(name: &str, data_type: &str) -> Value {
    json!({ "var": name, "node_id": format!("ns=2;s={name}"), "type": data_type })
}

fn point_of(name: &str) -> Value {
    point(name, "REAL")
}

fn server(name: &str, points: &[Value]) -> Value {
    json!({
        "name": name, "endpoint_url": format!("opc.tcp://{name}:4840"),
        "security_policy": "none", "security_mode": "none", "auth": "anonymous",
        "points": points,
    })
}

/// The view of a runtime whose OPC UA client has `params` and reports `live` with `health`.
fn view(params: Value, health: &str, live: Option<Value>) -> DevicesView {
    view_of_target(TargetOrigin::Configured, params, health, live)
}

/// The same for a runtime that the panel knows from `origin`: the project's own one has its files here.
fn view_of_target(
    origin: TargetOrigin,
    params: Value,
    health: &str,
    live: Option<Value>,
) -> DevicesView {
    let mut client = endpoint_of(
        "endpoint:runtime-a:opcua_client",
        "opcua_client",
        "OPC UA client",
        health,
        "One or more OPC UA client connections are faulted.",
    );
    client["kind"] = json!("peer");
    client["role"] = json!("client");
    client["supports_test"] = json!(true);
    client["params"] = params;
    if let Some(live) = live {
        client["live"] = live;
    }
    let topology = topology_of(vec![client], Vec::new(), Vec::new());
    let target = answered(origin, PEER, None, status("running", "admin"), topology);
    view_of(vec![target], host(RunMode::Simulate, ""), plain())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "every caller hands it on as the answer that a panel may lack"
)]
fn live(connections: &Value) -> Option<Value> {
    Some(json!({
        "value": { "connected": 1, "total": 2, "connections": connections },
        "last_seen_ms": 1_000,
    }))
}

fn rows(connection: &Connection) -> Vec<(&str, &str)> {
    connection
        .inspector
        .sections
        .iter()
        .find(|section| section.heading.as_deref() == Some("Variables"))
        .map(pairs)
        .unwrap_or_default()
}

/// A report says that the program signs in at a server, and never as whom (specification 11). Catches a
/// panel that calls the login of the project "none", because the name is not in the report.
#[test]
fn a_server_says_whether_the_program_signs_in() {
    let mut guarded = server("boiler", &[point_of("temperature")]);
    guarded["auth"] = json!("username");
    guarded["username_set"] = json!(true);
    let open = server("press", &[point_of("force")]);
    let view = view(
        json!({ "enabled": true, "connections": [guarded, open] }),
        "configured_policy",
        None,
    );
    for (name, login) in [("boiler", "User name and password"), ("press", "None")] {
        let sections = &connection(&view, name).inspector.sections;
        assert_eq!(value(sections, "Login"), Some(login), "{name}");
    }
}

/// Specification 25 §5.6: a runtime reports its client as a whole. A server that works is told
/// apart from its neighbour that fails, and each is the one that its settings and its removal are
/// about. One card for both would call the boiler faulted because the press is switched off.
#[test]
fn each_server_is_a_device_with_its_own_state() {
    let view = view(
        json!({ "enabled": true, "connections": [
            server("boiler", &[point("temperature", "REAL")]),
            server("press", &[point("force", "REAL")]),
        ] }),
        "error",
        live(&json!([
            { "name": "boiler", "health": "connected", "detail": "Connected.", "points": [] },
            { "name": "press", "health": "error", "detail": "No answer from the server.",
              "points": [] },
        ])),
    );
    let boiler = connection(&view, "boiler");
    let press = connection(&view, "press");
    assert_eq!(
        (boiler.state.word.as_str(), boiler.dot),
        ("Connected", Tone::Ok)
    );
    assert_eq!(
        (press.state.word.as_str(), press.dot),
        ("No connection", Tone::Error)
    );
    assert_eq!(press.detail.as_deref(), Some("The server does not answer"));
    assert_eq!(boiler.address.as_deref(), Some("opc.tcp://boiler:4840"));
    assert_ne!(boiler.id, press.id);
}

/// Specification 11, §6.8.1a: a server that the runtime refuses stands at its place in the file.
/// Counted without it, the settings of the last server would be opened and saved for its
/// neighbour.
#[test]
fn a_refused_server_keeps_its_place() {
    let view = view(
        json!({
            "enabled": true,
            "connections": [server("boiler", &[]), server("press", &[])],
            "refused_connections": [
                { "index": 1, "name": "tank", "reason": "points[0].node_id is not a node" },
            ],
        }),
        "configured_policy",
        None,
    );
    let runtime = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .find(|runtime| !runtime.connections.is_empty())
        .expect("the runtime of the servers");
    let place = |name: &str| {
        crate::topology::connection_id(runtime.id.as_str(), &format!("opcua_client:{name}"))
            .unwrap_or_default()
    };
    assert_eq!(connection(&view, "boiler").id.as_str(), place("0"));
    assert_eq!(connection(&view, "tank").id.as_str(), place("1"));
    assert_eq!(connection(&view, "press").id.as_str(), place("2"));
    let tank = connection(&view, "tank");
    assert_eq!(tank.state.word, "Check settings");
    // The reason is a sentence: the panel has it, and the card would cut it off.
    let problem = tank.inspector.problem.as_ref().expect("the reason");
    assert!(problem.title.contains("not a node"), "{}", problem.title);
    let card = runtime
        .branches
        .iter()
        .flat_map(|branch| &branch.cards)
        .find(|card| card.connection == tank.id)
        .expect("its card");
    assert_eq!(
        (card.state.word.as_str(), card.note.as_deref()),
        ("Check settings", None)
    );
}

/// Specification 25 §5.13: the panel lists the variables with their values, and the one that has
/// no current value first, with the reason. Hidden behind twelve good ones, nobody would find it.
#[test]
fn the_variables_stand_with_their_values_and_troubles_first() {
    let mut points: Vec<Value> = (1..=14)
        .map(|number| point(&format!("v{number}"), "DINT"))
        .collect();
    points.push(point("global.alarm", "BOOL"));
    let view = view(
        json!({ "enabled": true, "connections": [server("boiler", &points)] }),
        "degraded",
        live(&json!([{
            "name": "boiler", "health": "degraded", "detail": "1 variable has no value.",
            "points": [
                { "var": "v1", "state": "connected", "value": "42", "problem": null },
                { "var": "global.alarm", "state": "error", "value": null,
                  "problem": "The server does not know this node." },
            ],
        }])),
    );
    let boiler = connection(&view, "boiler");
    let rows = rows(boiler);
    assert_eq!(rows[0], ("alarm", "The server does not know this node."));
    assert_eq!(rows[1], ("v1", "42"));
    assert_eq!(rows[2], ("v2", "DINT"), "no value yet, so its type");
    assert_eq!(rows.len(), 13);
    assert_eq!(rows[12], ("More", "3 variables"));
}

/// Specification 25 §5.5 and §5.13: a server that the program has lost says so in one word and gives
/// the reason once. Catches a lost server that is only a warning, and a panel that repeats the
/// reason on every variable, so that none of them can be read.
#[test]
fn a_lost_server_gives_its_reason_once() {
    let lost = "The server closed the connection";
    let of = |state: &str, detail: &str| {
        let point =
            |name: &str| json!({ "var": name, "state": state, "value": "20.0", "problem": detail });
        view(
            json!({ "enabled": true, "connections": [
                server("boiler", &[point_of("temperature"), point_of("level")]),
            ] }),
            "degraded",
            live(&json!([{
                "name": "boiler", "health": "degraded", "state": state, "detail": detail,
                "points": [point("temperature"), point("level")],
            }])),
        )
    };
    let view = of("stale", lost);
    let boiler = connection(&view, "boiler");
    assert_eq!(
        (boiler.state.word.as_str(), boiler.dot),
        ("No connection", Tone::Error)
    );
    let problem = boiler.inspector.problem.as_ref().expect("the reason");
    assert_eq!(problem.title, lost);
    assert_eq!(
        problem.text.as_deref(),
        Some(
            "It may have restarted, or it serves no more connections at once. truST tries again by \
             itself."
        )
    );
    assert_eq!(
        rows(boiler),
        [("temperature", "No value"), ("level", "No value")]
    );

    // The first attempt is no loss: a program that starts shows no red card for a moment.
    let view = of("connecting", "Connecting to the server.");
    let boiler = connection(&view, "boiler");
    assert_eq!(
        (boiler.state.word.as_str(), boiler.dot),
        ("Connecting", Tone::Neutral)
    );
}

/// Specification 25 §5.5: an OPC UA server that answers and still gives nothing says why in the words
/// of the choice of its variables, on its card and in its panel, with the one step that helps. Catches a
/// card that sends the user to the cable and the address, or shows the library's own status code.
#[test]
fn a_server_that_turns_the_program_away_says_why_and_what_helps() {
    for (detail, title, text, button) in [
        (
            "control error 'the server does not accept truST's certificate yet (BadTimeout)'",
            "The server does not accept truST yet",
            "Accept truST's certificate in the server's settings. Most servers list it under \
             rejected certificates, some want it as a file.",
            "browse",
        ),
        (
            "control error 'the server's certificate is not trusted yet (BadSecurityChecksFailed)'",
            "The server is not trusted yet",
            "Choose variables shows its certificate, and Trust this server accepts it.",
            "browse",
        ),
        (
            "control error 'OPC UA status: BadUserAccessDenied'",
            "The server does not take the login",
            "Check the user name and the password in the settings.",
            "settings",
        ),
        (
            "control error 'no matching OPC UA endpoint for none / none'",
            "The server does not offer this security",
            "The settings ask for a connection without encryption. Choose a security that the server \
             offers in the settings.",
            "settings",
        ),
    ] {
        let view = view_of_target(
            TargetOrigin::Project,
            json!({ "enabled": true, "connections": [server("boiler", &[point_of("temperature")])] }),
            "degraded",
            live(&json!([{
                "name": "boiler", "health": "degraded", "state": "reconnecting", "points": [],
                "detail": detail,
            }])),
        );
        let boiler = connection(&view, "boiler");
        assert_eq!(boiler.state.word, "No connection", "{detail}");
        assert_eq!(boiler.detail.as_deref(), Some(title), "{detail}");
        let problem = boiler.inspector.problem.as_ref().expect("what is wrong");
        assert_eq!(problem.title, title);
        assert_eq!(problem.text.as_deref(), Some(text));
        let buttons: Vec<_> = problem.fix.iter().map(|fix| fix.id.as_str()).collect();
        assert_eq!(buttons, [button], "{detail}");
    }
}

/// Specification 25 §5.12 and specification 49 §3: a PLC or a block whose address the project does
/// not allow says so in plain words and offers the one step that helps. Catches the runtime's text
/// with the name of a file section, and a button that would allow another address.
#[test]
fn an_address_that_is_not_allowed_is_one_click_away() {
    let refused =
        "not allowed: 192.0.2.20:102 (S7 communication) is not in [runtime.sockets] connect";
    let mut press = endpoint_of("endpoint:runtime-a:s7:press", "s7", "press", "error", "");
    press["kind"] = json!("peer");
    press["role"] = json!("client");
    press["address"] = json!("192.0.2.20:102");
    press["params"] = json!({ "name": "press", "host": "192.0.2.20", "slot": 1, "points": [] });
    press["live"] = json!({
        "last_error": refused, "cause": "NotAllowed",
        "check": "the entry to add to runtime.toml, which the text names",
    });
    let view = peer_view(
        topology_of(vec![press], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let press = connection(&view, "press");
    assert_eq!(press.state.word, "No connection");
    let problem = press.inspector.problem.as_ref().expect("what is wrong");
    assert_eq!(problem.title, "192.0.2.20:102 is not allowed yet");
    // Its project is on another computer, so it is allowed there.
    assert_eq!(
        problem.text.as_deref(),
        Some(
            "A program reaches only the addresses that its project allows. Add it under \
             [runtime.sockets] in the runtime.toml of its project."
        )
    );
    assert_eq!(problem.fix, []);

    let here = story::not_allowed("listen", "2000", &press.id, &press.id, true);
    assert_eq!(here.title, "Port 2000 is not open yet");
    let [allow] = here.fix.as_slice() else {
        panic!("one button: {here:?}");
    };
    assert_eq!(allow.label, "Allow");
    let Op::Rust { action, payload } = &allow.op else {
        panic!("an action of truST: {allow:?}");
    };
    assert_eq!(action, "runtime.allow");
    assert_eq!(
        (&payload["list"], &payload["address"]),
        (&json!("listen"), &json!("2000"))
    );
}

/// Specification 25 §5.4: a client that is turned off keeps its servers on the canvas, where the
/// user turns it on again.
#[test]
fn a_client_that_is_off_keeps_its_servers() {
    let view = view(
        json!({ "enabled": false, "connections": [server("boiler", &[]), server("press", &[])] }),
        "disabled",
        None,
    );
    for name in ["boiler", "press"] {
        assert_eq!(connection(&view, name).state.word, "Turned off", "{name}");
    }
}

/// The report of a runtime from before each connection had a state of its own.
#[test]
fn an_older_runtimes_client_is_read_too() {
    let view = view(
        json!({ "enabled": true, "connections": [server("boiler", &[])] }),
        "connected",
        live(&json!([{ "name": "boiler", "state": "connected", "points": [] }])),
    );
    assert_eq!(connection(&view, "boiler").state.word, "Connected");
}

/// Specification 25 §5.13 and specification 11 §6.8.1a: a Siemens PLC says where it stands, how
/// often it is asked, and what each variable of the program holds. Catches a card with an address
/// and nothing else, and a panel that hides which address the PLC refused.
#[test]
fn a_siemens_plc_lists_its_variables_with_their_values() {
    let mut press = endpoint_of(
        "endpoint:runtime-a:s7:press",
        "s7",
        "press",
        "degraded",
        "DB9.DBD0: the data block does not exist in the PLC",
    );
    press["kind"] = json!("peer");
    press["role"] = json!("client");
    press["address"] = json!("192.0.2.20:102");
    press["params"] = json!({
        "name": "press", "host": "192.0.2.20", "port": 102, "slot": 1, "rack": 0,
        "connection_type": "pg", "cycle_ms": 250, "timeout_ms": 5000, "retry_ms": 5000,
        "pdu_size": 960,
        "points": [
            { "var": "Force", "address": "DB1.DBD4", "type": "REAL", "access": "read" },
            { "var": "Count", "address": "DB9.DBD0", "type": "DINT", "access": "read" },
        ],
    });
    press["live"] = json!({
        "value": { "connections": [{ "points": [
            { "var": "Force", "value": "81.5", "problem": null },
            { "var": "Count", "value": null, "problem": "the data block does not exist in the PLC" },
        ] }] },
        "last_seen_ms": 1_000,
    });
    let view = peer_view(
        topology_of(vec![press], Vec::new(), Vec::new()),
        None,
        plain(),
    );
    let press = connection(&view, "press");
    assert_eq!(press.dot, Tone::Warning);
    assert_eq!(
        rows(press),
        [
            ("Count", "the data block does not exist in the PLC"),
            ("Force", "81.5"),
        ]
    );
    let facts: Vec<(&str, &str)> = press.inspector.sections.iter().flat_map(pairs).collect();
    for fact in [("Slot", "1"), ("Reads every", "250 ms")] {
        assert!(facts.contains(&fact), "{fact:?} in {facts:?}");
    }
}

/// Specification 25 §5.6: a PLC of the S7 or the EtherNet/IP client is found by its name, so a
/// rename gives it another identity, which the panel follows. Catches a panel that closes on the
/// user who renames the PLC that it shows.
#[test]
fn a_renamed_plc_is_followed() {
    use crate::topology::{connection_id, encode, renamed};
    let runtime = encode(&[Some("runtime"), Some("panel"), None, Some("simulator")]);
    let press = connection_id(&runtime, "s7:press").expect("the PLC of the simulator");
    let kiln = connection_id(&runtime, "s7:kiln").expect("the PLC of the simulator");
    assert_eq!(renamed(&press, "kiln"), Some(kiln));
    let server = connection_id(&runtime, "opcua_client:0").expect("a server");
    assert_eq!(
        renamed(&server, "boiler"),
        None,
        "a server is found by its place"
    );
    assert_eq!(renamed(&runtime, "line"), None);
}

/// Specification 25 §5.9: "What only the project holds cannot be changed from here", and the variables of a
/// client are declared there. This computer has not the project of `Line runtime`. Catches a button that
/// opens a form whose `Save` is refused, and one that is missing without a word.
#[test]
fn without_its_project_a_client_says_where_it_is_set_up() {
    let servers = [server("boiler", &[point_of("temperature")])];
    let view = view(
        json!({ "enabled": true, "connections": servers }),
        "connected",
        None,
    );
    let panel = &connection(&view, "boiler").inspector;
    let mut grey = Vec::new();
    for action in panel.primary.iter().chain(&panel.secondary) {
        if action.id == "test" {
            assert!(action.enabled, "a test changes nothing: {action:?}");
            continue;
        }
        assert!(!action.enabled, "{action:?}");
        assert_eq!(
            action.reason.as_deref(),
            Some(
                "The project of the runtime Line runtime is not on this computer. Open its project to change \
                 its settings."
            )
        );
        grey.push(action.label.as_str());
    }
    grey.sort_unstable();
    assert_eq!(
        grey,
        [
            "Choose variables",
            "Remove from the project",
            "Settings",
            "Turn off"
        ]
    );
}

/// Specification 25 §5.2: "A chip gets its devices with its program", so everything that a chip has is set up in
/// its project, its pins too. Catches a button that opens a form whose `Save` the chip cannot take.
#[test]
fn a_chip_without_its_project_says_where_its_devices_are_set_up() {
    let mut pins = endpoint("chip", "gpio", "GPIO", "connected");
    pins["params"] = json!({ "inputs": [{ "address": "%IX0.0", "line": 9 }], "outputs": [] });
    // Only a Modbus device and an MQTT broker can be tested there (specification 11, fleet topology).
    pins["supports_test"] = json!(false);
    let mut chip = status("running", "admin");
    chip["platform"] = json!("esp32c6");
    let node = runtime("chip", "Conveyor node", "connected", vec![pins]);
    let chip = answered(
        TargetOrigin::Configured,
        "tcp://192.168.10.50:5680",
        None,
        keeps_control(chip),
        report("host:chip", "conveyor", &["192.168.10.50"], vec![node]),
    );
    let view = view_of(vec![chip], host(RunMode::Online, ""), plain());
    let panel = &shown_on(&view, "Conveyor node", "gpio").inspector;
    let mut grey: Vec<&str> = panel
        .primary
        .iter()
        .chain(&panel.secondary)
        .map(|action| {
            assert!(!action.enabled, "{action:?}");
            assert_eq!(
                action.reason.as_deref(),
                Some(
                    "The project of the runtime Conveyor node is not on this computer. Open its project to \
                     change its settings."
                )
            );
            action.label.as_str()
        })
        .collect();
    grey.sort_unstable();
    assert_eq!(grey, ["Remove from the project", "Settings", "Turn off"]);
}

/// The connection of `protocol` on the runtime called `runtime`.
fn shown_on<'a>(view: &'a DevicesView, runtime: &str, protocol: &str) -> &'a Connection {
    let mut connections = runtime_named(view, runtime).connections.iter();
    connections
        .find(|connection| connection.protocol == protocol)
        .unwrap_or_else(|| panic!("a {protocol} connection on {runtime}"))
}
