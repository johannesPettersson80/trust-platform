//! Live Values over the window's connection (specification 25 §4.1): the runtime the window is
//! connected to is read and written without a debug session, with the token Connect
//! authenticated with, and no other runtime is.

use serde_json::{json, Value};

use super::super::run_targets::fake_runtime::{closed_endpoint, FakeRuntime};
use super::{act, read};
use crate::state::controller::Connection;
use crate::state::ServerState;

/// The token that Connect authenticated with in these tests.
const TOKEN: &str = "engineer-token";

/// A window connected to `endpoint` with [`TOKEN`]. The runtime keeps debugging disabled, which
/// Live Values' I/O requests do not need (specification 11 §6.9.5).
fn connected_to(endpoint: &str) -> ServerState {
    let state = ServerState::new();
    *state.controller.connection.write() = Some(Connection {
        id: 1,
        endpoint: endpoint.to_owned(),
        runtime_id: "line-3".to_owned(),
        auth_token: Some(TOKEN.to_owned()),
        pending: None,
        debug_disabled: true,
    });
    state
}

fn online(endpoint: &str) -> Value {
    json!({ "runtimeMode": "online", "endpoint": endpoint, "projectEndpoint": "" })
}

/// A runtime whose `io.read` answers one scan: a pressed start button at `%IX0.0` and a speed
/// global that an ADS tag binds.
fn runtime_with_io() -> FakeRuntime {
    FakeRuntime::answering(json!({
        "snapshot": {
            "scan": 41,
            "inputs": [
                { "name": "Start", "address": "%IX0.0", "value": "Bool(true)", "forced": false,
                  "writable": true },
            ],
            "outputs": [{ "name": "Motor", "address": "%QW2", "value": "Int(-3)", "forced": true }],
            "memory": [{ "name": "Speed", "address": "global:Speed", "value": "Real(1.5)",
                         "source": "ADS line1.speed" }],
        }
    }))
}

/// The window reads its connected runtime's I/O with the connection's token and shows it as Live
/// Values does in a session: IEC text, the address's type, ADS globals apart. Catches a read that
/// needs a debug session, a read without the token (the runtime would answer as to a stranger),
/// and rows shown in the runtime's debug form.
#[test]
fn the_window_reads_the_runtime_it_is_connected_to() {
    let runtime = runtime_with_io();
    let state = connected_to(&runtime.endpoint);
    let answer = read(&state, online(&runtime.endpoint)).expect("an answer");
    assert_eq!(answer["connected"], true, "{answer}");
    let shown = &answer["state"];
    assert_eq!(shown["scan"], 41);
    assert_eq!(shown["inputs"][0]["value"], "TRUE");
    assert_eq!(shown["inputs"][0]["valueType"], "BOOL");
    assert_eq!(shown["outputs"][0]["value"], "-3");
    assert_eq!(shown["outputs"][0]["valueType"], "WORD");
    assert_eq!(shown["outputs"][0]["forced"], true);
    assert_eq!(shown["memory"], json!([]));
    assert_eq!(shown["ads"][0]["address"], "global:Speed");
    let requests = runtime.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["type"], "io.read");
    assert_eq!(requests[0]["auth"], TOKEN);
}

/// Live Values reads only the runtime the settings name, and only over the window's own
/// connection: another endpoint, simulate mode and a window without a connection read nothing.
/// When the settings name no endpoint, the project's own runtime is the target (§4.4). Catches a
/// window that shows another runtime's values as the selected one's, and the Simulator's settings
/// read over a connection.
#[test]
fn only_the_selected_runtime_over_the_window_connection_is_read() {
    let runtime = runtime_with_io();
    let (_held, other) = closed_endpoint();
    let state = connected_to(&runtime.endpoint);
    let not_connected = json!({ "ok": true, "connected": false });
    assert_eq!(
        read(&state, online(&other)).expect("an answer"),
        not_connected
    );
    let simulate = json!({ "runtimeMode": "simulate", "endpoint": runtime.endpoint });
    assert_eq!(read(&state, simulate).expect("an answer"), not_connected);
    let unconnected = ServerState::new();
    assert_eq!(
        read(&unconnected, online(&runtime.endpoint)).expect("an answer"),
        not_connected
    );
    assert_eq!(runtime.connections(), 0);
    let project =
        json!({ "runtimeMode": "online", "endpoint": " ", "projectEndpoint": runtime.endpoint });
    assert_eq!(read(&state, project).expect("an answer")["connected"], true);
}

/// §4.4: a read without an answer is `connection_lost`, with the message that sends Live Values
/// down the unavailable route; a refusal, or an answer that is no control response, is
/// `request_failed` with the runtime's words or the reason, and the rows stay. Catches a lost
/// runtime shown as a refusal, a refusal's reason dropped, and an unreadable answer taken for a
/// lost connection.
#[test]
fn a_failed_read_is_a_lost_connection_or_the_runtimes_refusal() {
    let (_held, gone) = closed_endpoint();
    let state = connected_to(&gone);
    let answer = read(&state, online(&gone)).expect("an answer");
    assert_eq!(answer["connected"], true);
    assert_eq!(answer["failure"]["kind"], "connection_lost");
    assert_eq!(
        answer["failure"]["message"],
        "Live Values lost connection to the runtime. Restart or reconnect the runtime, then retry."
    );
    let refusing = FakeRuntime::start(|request| {
        Some(
            json!({ "id": request["id"], "ok": false, "error": "forbidden: viewer role required" })
                .to_string(),
        )
    });
    let state = connected_to(&refusing.endpoint);
    let answer = read(&state, online(&refusing.endpoint)).expect("an answer");
    assert_eq!(answer["failure"]["kind"], "request_failed");
    assert_eq!(
        answer["failure"]["message"],
        "I/O state request failed: forbidden: viewer role required"
    );
    let garbled = FakeRuntime::start(|_| Some("no control response".to_owned()));
    let state = connected_to(&garbled.endpoint);
    let answer = read(&state, online(&garbled.endpoint)).expect("an answer");
    assert_eq!(answer["failure"]["kind"], "request_failed");
    let message = answer["failure"]["message"].as_str().expect("a message");
    assert!(
        message.starts_with("I/O state request failed: ") && message.len() > 26,
        "{message}"
    );
}

/// Specification 11 §6.8.1: a direct address is written with `io.write`, forced with `io.force` and
/// released with `io.unforce`; a global's row with `set`, `var.force` and `var.unforce` on its
/// name; each sent once, with the connection's token. Catches a global sent as an I/O address
/// (the runtime refuses `global:Speed` as an address), a release that sends a value, and an
/// operation sent without the token.
#[test]
fn each_operation_sends_the_request_of_its_row() {
    let runtime = FakeRuntime::answering(json!({}));
    let state = connected_to(&runtime.endpoint);
    let operations = [
        ("write", "%IX0.1", Some("TRUE")),
        ("force", "%IW4", Some("12")),
        ("release", " %IW4 ", None),
        ("write", "global:Speed", Some("1.5")),
        ("force", "global:Speed", Some("2.5")),
        ("release", "global:Speed", None),
    ];
    for (operation, address, value) in operations {
        let mut argument = online(&runtime.endpoint);
        argument["act"] = json!(operation);
        argument["address"] = json!(address);
        if let Some(value) = value {
            argument["value"] = json!(value);
        }
        let answer = act(&state, argument).expect("an answer");
        assert_eq!(answer, json!({ "ok": true }), "{operation} {address}");
    }
    let sent: Vec<(Value, Value)> = runtime
        .requests()
        .into_iter()
        .map(|request| {
            assert_eq!(request["auth"], TOKEN);
            (request["type"].clone(), request["params"].clone())
        })
        .collect();
    assert_eq!(
        sent,
        [
            (
                json!("io.write"),
                json!({ "address": "%IX0.1", "value": "TRUE" })
            ),
            (
                json!("io.force"),
                json!({ "address": "%IW4", "value": "12" })
            ),
            (json!("io.unforce"), json!({ "address": "%IW4" })),
            (json!("set"), json!({ "target": "Speed", "value": "1.5" })),
            (
                json!("var.force"),
                json!({ "target": "Speed", "value": "2.5" })
            ),
            (json!("var.unforce"), json!({ "target": "Speed" })),
        ]
    );
}

/// An operation is sent only over the window's connection to the selected runtime, with an
/// address, a value to write or force, and a known name; the runtime's refusal is the operation's
/// error. Catches a write sent to a runtime the window did not Connect to, a force of no value,
/// and a refusal reported as done.
#[test]
fn an_operation_needs_the_connection_and_reports_the_refusal() {
    let runtime = FakeRuntime::answering(json!({}));
    let unconnected = ServerState::new();
    let mut write = online(&runtime.endpoint);
    write["act"] = json!("write");
    write["address"] = json!("%IX0.0");
    write["value"] = json!("TRUE");
    assert_eq!(
        act(&unconnected, write.clone()).expect("an answer"),
        json!({ "ok": false, "error": "Connect to the selected runtime to write or force." })
    );
    let state = connected_to(&runtime.endpoint);
    let mut force = write.clone();
    force["act"] = json!("force");
    force.as_object_mut().expect("an object").remove("value");
    assert_eq!(
        act(&state, force),
        Err("Live Values needs a value to force.".to_owned())
    );
    let mut toggle = write.clone();
    toggle["act"] = json!("toggle");
    assert_eq!(
        act(&state, toggle),
        Err("Live Values has no operation toggle.".to_owned())
    );
    let mut blank = write;
    blank["address"] = json!("  ");
    assert_eq!(act(&state, blank), Err("Missing I/O address.".to_owned()));
    assert_eq!(runtime.connections(), 0);

    let refusing = FakeRuntime::start(|request| {
        Some(
            json!({ "id": request["id"], "ok": false, "error": "forbidden: engineer role required" })
                .to_string(),
        )
    });
    let state = connected_to(&refusing.endpoint);
    let mut write = online(&refusing.endpoint);
    write["act"] = json!("write");
    write["address"] = json!("%IX0.0");
    write["value"] = json!("TRUE");
    assert_eq!(
        act(&state, write).expect("an answer"),
        json!({ "ok": false, "error": "forbidden: engineer role required" })
    );
}
