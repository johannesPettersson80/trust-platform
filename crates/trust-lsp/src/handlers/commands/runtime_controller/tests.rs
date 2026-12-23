//! The controller bar's commands against a runtime's control endpoint (specification 25 §6.1).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};
use trust_devices::texts::controller as texts;

use super::super::run_targets::fake_runtime::FakeRuntime;
use super::{act, answer, connect, disconnect};
use crate::state::ServerState;

/// A runtime whose `status` reports `state` (`running` once `ran` is set) and whose store holds
/// program #3; it answers every other request `ok`, and closes the connection without an answer
/// for a request kind in `silent`.
fn runtime(
    state: &'static str,
    ran: Arc<AtomicBool>,
    silent: &'static [&'static str],
) -> FakeRuntime {
    FakeRuntime::start(move |request| {
        let kind = request["type"].as_str().unwrap_or_default();
        if silent.contains(&kind) {
            return None;
        }
        let result = match kind {
            "status" => json!({
                "state": if ran.load(Ordering::SeqCst) { "running" } else { state },
                "runtime_id": "runtime-1",
                "access": { "role": "admin" },
                "program_control": "keeps_control",
                "debug_enabled": true,
                "debug_hold": null,
                "fault": null,
                "simulation_enabled": false,
            }),
            "program.active" => json!({
                "active": {
                    "sequence": 3,
                    "program_sha256":
                        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                }
            }),
            _ => json!({}),
        };
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    })
}

fn target(endpoint: &str) -> Value {
    json!({ "owner": "session", "name": "Line 3", "endpoint": endpoint })
}

fn kinds(runtime: &FakeRuntime) -> Vec<String> {
    runtime
        .requests()
        .iter()
        .map(|request| request["type"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn connected(state: &ServerState, runtime: &FakeRuntime) {
    let reply = connect(state, json!({ "endpoint": runtime.endpoint })).expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
}

#[test]
fn connect_reads_status_and_changes_nothing() {
    // Catches a Connect that starts, stops or attaches anything: a connection is not a debug
    // session, and it sends no control request but `status`.
    let state = ServerState::new();
    let runtime = runtime("stopped", Arc::default(), &[]);
    connected(&state, &runtime);
    assert_eq!(kinds(&runtime), ["status"]);
    let bar = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Stopped");
    assert_eq!(bar["bar"]["location"], "on this computer");
    assert_eq!(bar["bar"]["session"]["id"], "disconnect");
    assert_eq!(bar["bar"]["line"], "Connected · Stopped");
    assert_eq!(
        bar["bar"]["dot"], "running",
        "a connected runtime's dot is green"
    );
    assert_eq!(bar["bar"]["next"], Value::Null);
    let connection_id = state
        .controller
        .connection
        .read()
        .as_ref()
        .expect("the connection")
        .id;
    assert_eq!(
        bar["expected"],
        json!({
            "connected": true,
            "connectionId": connection_id,
            "runtimeId": "runtime-1",
            "state": "stopped",
            "held": false,
            "installed": {
                "sequence": 3,
                "program_sha256":
                    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            },
            "devicesThere": false,
            "openPasswords": [],
        })
    );
    // Devices & Connections' Disconnect of another runtime leaves this connection as it was.
    disconnect(&state, &json!({ "endpoint": "tcp://10.0.0.9:9000" }));
    let bar = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Stopped");
    disconnect(&state, &json!({ "endpoint": runtime.endpoint }));
    let bar = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Not connected");
    connected(&state, &runtime);
    disconnect(&state, &json!({}));
    let bar = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Not connected");
}

#[test]
fn the_connection_keeps_the_token_it_was_made_with() {
    // Catches a bar whose reads and requests after Connect go without the token that Connect
    // authenticated with, which a runtime that requires one refuses, and a token kept for one
    // endpoint and sent to another.
    let state = ServerState::new();
    let runtime = runtime("stopped", Arc::default(), &[]);
    let reply = connect(
        &state,
        json!({ "endpoint": runtime.endpoint, "authToken": "line-3-token" }),
    )
    .expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
    let bar = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Stopped");
    let reply = act(
        &state,
        json!({
            "owner": "session",
            "name": "Line 3",
            "endpoint": runtime.endpoint,
            "control": "start",
            "expected": bar["expected"],
        }),
    )
    .expect("Start is sent");
    assert_eq!(reply["ok"], true, "{reply}");
    let sent = runtime.requests();
    assert_eq!(sent.len(), 6, "{sent:?}");
    assert!(
        sent.iter().all(|request| request["auth"] == "line-3-token"),
        "{sent:?}"
    );
    let kept = |target: Value| {
        let target: super::Target = serde_json::from_value(target).expect("a target");
        super::reach(&state, &target).token
    };
    assert_eq!(
        kept(json!({ "owner": "session", "endpoint": "tcp://10.0.0.9:9000" })),
        None
    );
    assert_eq!(
        kept(json!({ "owner": "managed", "endpoint": runtime.endpoint })),
        None
    );
    assert_eq!(
        kept(json!({ "owner": "session", "endpoint": runtime.endpoint, "authToken": "given" }))
            .as_deref(),
        Some("given")
    );
}

#[test]
fn a_runtime_this_window_debugs_is_connected_with_the_sessions_credential() {
    // Catches a bar that reads "Not connected" and offers Connect while a debug session of this
    // window, attached from Devices & Connections or Live Values, debugs the runtime; a bar whose
    // reads leave out the session's credential; and a connection that ends with the session.
    let state = ServerState::new();
    let line = runtime("running", Arc::default(), &[]);
    let debugged = json!({
        "owner": "session",
        "name": "Line 3",
        "endpoint": line.endpoint,
        "authToken": "session-token",
        "debugging": true,
    });
    let bar = answer(&state, debugged).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Running · Debugging", "{bar}");
    assert_eq!(bar["bar"]["session"]["id"], "disconnect");
    let ended = answer(&state, target(&line.endpoint)).expect("the bar");
    assert_eq!(ended["bar"]["state"], "Running", "{ended}");
    let sent = line.requests();
    assert!(!sent.is_empty());
    assert!(
        sent.iter()
            .all(|request| request["auth"] == "session-token"),
        "{sent:?}"
    );
    // A runtime that no Connect and no debug session of this window reached stays not connected
    // and is not read.
    let other = runtime("running", Arc::default(), &[]);
    let bar = answer(&state, target(&other.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Not connected", "{bar}");
    assert!(kinds(&other).is_empty(), "{:?}", kinds(&other));
}

#[test]
fn the_simulator_is_reached_at_the_control_named_for_its_folder() {
    // Catches a running Simulator whose bar reads nothing and whose Restart goes nowhere: the
    // extension names no endpoint for it, and the language server named its control endpoint
    // and token for the project folder (specification 25 §6.8). Another folder's Simulator is not
    // that one.
    let state = ServerState::new();
    let runtime = runtime("running", Arc::default(), &[]);
    state.simulator_controls().name_and_record(
        Some(std::path::PathBuf::from("/projects/bottling")),
        |_| crate::state::simulator_controls::SimulatorControl {
            endpoint: runtime.endpoint.clone(),
            auth_token: "simulator-token".to_owned(),
        },
    );
    let simulator = |folder: &str| json!({ "owner": "simulator", "name": "Simulator", "process": "running", "folder": folder });
    let bar = answer(&state, simulator("/projects/bottling")).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Running", "{bar}");
    assert_eq!(kinds(&runtime), ["status"]);
    assert_eq!(runtime.requests()[0]["auth"], "simulator-token");
    answer(&state, simulator("/projects/mixing")).expect("the other folder's bar");
    assert_eq!(
        kinds(&runtime),
        ["status"],
        "another folder's Simulator is not read here"
    );
}

#[test]
fn an_unanswered_status_reports_the_error_and_keeps_simulator_stop() {
    // Specification 25 §6.1: a failed read must neither hide Stop nor send a shutdown.
    let state = ServerState::new();
    let runtime = runtime("running", Arc::default(), &["status"]);
    let view = answer(
        &state,
        json!({
            "owner": "simulator", "name": "Simulator", "process": "running",
            "endpoint": runtime.endpoint,
        }),
    )
    .expect("the bar");
    assert_eq!(view["bar"]["next"], "Status unavailable");
    assert_eq!(view["bar"]["run"], "stop");
    assert_eq!(view["bar"]["stop"]["enabled"], true);
    assert!(view["bar"]["stop"]["request"].is_null());
    assert_eq!(kinds(&runtime), ["status"]);
}

#[test]
fn a_runtime_that_answers_with_another_identity_loses_the_connection() {
    // Catches a bar that keeps controlling a runtime replaced at the same endpoint.
    let state = ServerState::new();
    let swapped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&swapped);
    let runtime = FakeRuntime::start(move |request| {
        let id = if flag.load(Ordering::SeqCst) {
            "runtime-2"
        } else {
            "runtime-1"
        };
        let result =
            json!({ "state": "running", "runtime_id": id, "program_control": "keeps_control" });
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    });
    connected(&state, &runtime);
    swapped.store(true, Ordering::SeqCst);
    let bar = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Not connected");
    assert!(state.controller.connection.read().is_none());
}

#[test]
fn start_is_sent_once_as_a_warm_restart_after_the_target_is_read_again() {
    // Catches a cold Start (decision D1) and a request sent twice.
    let state = ServerState::new();
    let runtime = runtime("stopped", Arc::default(), &[]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("start");
    request["expected"] = shown["expected"].clone();
    let reply = act(&state, request).expect("start accepted");
    assert_eq!(reply["message"], "Starting…");
    let restarts: Vec<_> = runtime
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "restart")
        .collect();
    assert_eq!(restarts.len(), 1);
    assert_eq!(restarts[0]["params"], json!({ "mode": "warm" }));
}

#[test]
fn a_target_that_changed_since_it_was_shown_gets_no_request() {
    // Catches a Start sent to a program that someone else started after the bar was drawn.
    let state = ServerState::new();
    let ran = Arc::new(AtomicBool::new(false));
    let runtime = runtime("stopped", Arc::clone(&ran), &[]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    ran.store(true, Ordering::SeqCst);
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("start");
    request["expected"] = shown["expected"].clone();
    let refused = act(&state, request).expect_err("refused");
    assert_eq!(
        refused,
        "The target or its program changed since this was shown. Check it and try again."
    );
    assert!(!kinds(&runtime).contains(&"restart".to_owned()));
}

#[test]
fn stop_needs_its_confirmation() {
    // Catches a Stop of a machine's program without the question that names it.
    let state = ServerState::new();
    let runtime = runtime("running", Arc::default(), &[]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        shown["bar"]["stop"]["confirm"],
        "Stop the program on Line 3? Its outputs take their stop state."
    );
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("stop");
    request["expected"] = shown["expected"].clone();
    let refused = act(&state, request.clone()).expect_err("not confirmed");
    assert_eq!(refused, "Confirm this action first.");
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));
    request["confirmed"] = json!(true);
    act(&state, request).expect("stopped");
    let shutdowns = kinds(&runtime)
        .iter()
        .filter(|kind| *kind == "shutdown")
        .count();
    assert_eq!(shutdowns, 1);
}

#[test]
fn a_lost_answer_is_never_followed_by_the_same_request() {
    // Catches a retry that would start or restart a program twice.
    let state = ServerState::new();
    let runtime = runtime("stopped", Arc::default(), &["restart"]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("start");
    request["expected"] = shown["expected"].clone();
    let refused = act(&state, request).expect_err("no answer");
    assert_eq!(
        refused,
        "The runtime did not answer. Its state is read again; the request is not sent twice."
    );
    let restarts = kinds(&runtime)
        .iter()
        .filter(|kind| *kind == "restart")
        .count();
    assert_eq!(restarts, 1);
}

#[test]
fn download_is_not_sent_from_the_bar() {
    // Catches a `program.install` sent without a program: Download builds and confirms its program
    // in a command of its own.
    let state = ServerState::new();
    let runtime = runtime("stopped", Arc::default(), &[]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["download"]["enabled"], true);
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("download");
    request["expected"] = shown["expected"].clone();
    request["confirmed"] = json!(true);
    let refused = act(&state, request).expect_err("not sent");
    assert_eq!(refused, "This control has a command of its own.");
    assert!(!kinds(&runtime).contains(&"program.install".to_owned()));
}

#[test]
fn a_failed_connect_names_the_target_and_the_next_step() {
    // Catches a bar whose message after a failed Connect does not say which target it was for, a
    // runtime that does not answer shown without the way to start or diagnose it, and that step
    // offered for a refused token, which only a stored token fixes (§5.1, §6.1).
    let state = ServerState::new();
    let held = trust_test_support::held_loopback_port();
    let address = format!("127.0.0.1:{}", held.port());
    let reply = connect(
        &state,
        json!({ "endpoint": format!("tcp://{address}"), "targetLabel": "Line 3" }),
    )
    .expect("an answer");
    assert_eq!(reply["outcome"], "failed", "{reply}");
    assert_eq!(
        reply["failure"]["message"],
        format!(
            "Could not connect to Line 3: Runtime is not reachable at {address}. \
             Open Devices & Connections to start or diagnose this runtime."
        )
    );
    assert_eq!(reply["failure"]["remedy"], "openDevices");
    drop(held);

    let refusing = FakeRuntime::start(|request| {
        let refusal = json!({
            "id": request["id"],
            "ok": false,
            "error": "missing auth token",
            "error_code": "missing_auth_token",
        });
        Some(refusal.to_string())
    });
    let reply = connect(
        &state,
        json!({ "endpoint": refusing.endpoint, "targetLabel": "Line 3" }),
    )
    .expect("an answer");
    assert_eq!(
        reply["failure"]["message"],
        "Could not connect to Line 3: No auth token provided — this runtime requires one."
    );
    assert_eq!(reply["failure"]["remedy"], "setAuthToken");
    assert!(state.controller.connection.read().is_none());
}

#[test]
fn a_request_to_a_runtime_that_devices_and_connections_sends_to_is_refused() {
    // Specification 25 §6.1: one request to a runtime runs at a time, from the bar or from Devices
    // & Connections. Catches a Start from the bar sent while the panel's Stop to the same runtime
    // is still out, and a right that the bar never gives back.
    let state = ServerState::new();
    let runtime = runtime("stopped", Arc::default(), &[]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("start");
    request["expected"] = shown["expected"].clone();
    let panel = trust_devices::controller::Sending::take(&runtime.endpoint)
        .expect("no request to the runtime runs yet");
    let refused = act(&state, request.clone()).expect_err("busy");
    assert_eq!(refused, "Another request to this runtime is still running.");
    assert!(!kinds(&runtime).contains(&"restart".to_owned()));
    drop(panel);
    act(&state, request).expect("the bar's Start once the panel's request ended");
    assert_eq!(
        kinds(&runtime)
            .iter()
            .filter(|kind| *kind == "restart")
            .count(),
        1
    );
    assert!(
        trust_devices::controller::Sending::take(&runtime.endpoint).is_some(),
        "the bar gave the right back"
    );
}

#[test]
fn an_explicitly_empty_stopped_session_has_no_program_and_refuses_a_restart() {
    // Catches a Session runtime whose `program.active` reports an empty store shown as stopped
    // with Start enabled, and a toolbar action that sends a restart without an installed program.
    let state = ServerState::new();
    let runtime = FakeRuntime::start(|request| {
        let result = match request["type"].as_str().unwrap_or_default() {
            "status" => json!({
                "state": "stopped",
                "runtime_id": "runtime-1",
                "access": { "role": "admin" },
                "program_control": "keeps_control",
                "debug_enabled": true,
                "debug_hold": null,
                "fault": null,
                "simulation_enabled": false,
            }),
            "program.active" => json!({ "active": null }),
            _ => json!({}),
        };
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    });
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "No program", "{shown}");
    assert_eq!(shown["bar"]["line"], "Connected · Empty", "{shown}");
    assert_eq!(shown["bar"]["start"]["enabled"], false, "{shown}");
    assert_eq!(
        shown["bar"]["start"]["reason"],
        "No program is installed. Download one first."
    );
    assert_eq!(shown["bar"]["restart"]["enabled"], false, "{shown}");
    assert_eq!(
        shown["bar"]["restart"]["reason"],
        "No program is installed. Download one first."
    );
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("start");
    request["expected"] = shown["expected"].clone();
    let refused = act(&state, request).expect_err("no program to start");
    assert_eq!(refused, "No program is installed. Download one first.");
    assert!(
        !kinds(&runtime).contains(&"restart".to_owned()),
        "{:?}",
        kinds(&runtime)
    );
}

#[test]
fn a_second_request_is_refused_while_one_runs() {
    // Catches two control requests sent at once from one window.
    let state = ServerState::new();
    let runtime = runtime("stopped", Arc::default(), &[]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    let running = state.controller.command.lock();
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("start");
    request["expected"] = shown["expected"].clone();
    let refused = act(&state, request).expect_err("busy");
    assert_eq!(refused, "Another controller request is still running.");
    drop(running);
    assert!(!kinds(&runtime).contains(&"restart".to_owned()));
}

#[test]
fn reconnecting_to_the_same_runtime_invalidates_confirmations() {
    // Specification 25 §§5.1 and 6.1: Disconnect and Connect to the same runtime id make a new
    // connection. A confirmed Stop prepared from the old connection is refused after the
    // reconnect, while the new connection still acts.
    let state = ServerState::new();
    let runtime = runtime("running", Arc::default(), &[]);
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "Running", "{shown}");
    let stale = shown["expected"].clone();
    disconnect(&state, &json!({}));
    connected(&state, &runtime);
    let fresh = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(fresh["bar"]["state"], "Running", "{fresh}");
    assert_ne!(
        stale["connectionId"], fresh["expected"]["connectionId"],
        "a new connection has a new opaque identity: {stale} / {fresh}"
    );
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("stop");
    request["expected"] = stale;
    request["confirmed"] = json!(true);
    let refused = act(&state, request).expect_err("the old confirmation is stale");
    assert_eq!(refused, texts::CHANGED);
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));
    let mut request = target(&runtime.endpoint);
    request["control"] = json!("stop");
    request["expected"] = fresh["expected"].clone();
    request["confirmed"] = json!(true);
    act(&state, request).expect("the new connection's Stop");
    assert_eq!(
        kinds(&runtime)
            .iter()
            .filter(|kind| *kind == "shutdown")
            .count(),
        1
    );
}

#[test]
fn stale_disconnect_preserves_reconnection() {
    // Catches Disconnect from a stale view or a blank/stale endpoint ending a newer connection.
    let state = ServerState::new();
    let runtime = runtime("running", Arc::default(), &[]);
    connected(&state, &runtime);
    let old = answer(&state, target(&runtime.endpoint)).expect("the bar");
    let old_id = old["expected"]["connectionId"].clone();
    disconnect(&state, &json!({}));
    connected(&state, &runtime);
    let fresh = answer(&state, target(&runtime.endpoint)).expect("the bar");
    let fresh_id = fresh["expected"]["connectionId"].clone();
    assert_ne!(old_id, fresh_id);
    disconnect(
        &state,
        &json!({ "endpoint": runtime.endpoint, "expected": { "connectionId": old_id } }),
    );
    disconnect(
        &state,
        &json!({ "endpoint": " ", "expected": { "connectionId": fresh_id.clone() } }),
    );
    disconnect(
        &state,
        &json!({ "endpoint": "tcp://10.0.0.9:9000", "expected": { "connectionId": fresh_id.clone() } }),
    );
    disconnect(
        &state,
        &json!({ "expected": { "connectionId": fresh_id.clone() } }),
    );
    let preserved = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(preserved["bar"]["state"], "Running", "{preserved}");
    assert_eq!(
        preserved["expected"]["connectionId"], fresh_id,
        "{preserved}"
    );
    disconnect(
        &state,
        &json!({ "endpoint": runtime.endpoint, "expected": { "connectionId": fresh_id.clone() } }),
    );
    let gone = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(gone["bar"]["state"], "Not connected", "{gone}");
    // The older internal explicit reset still ends the connection.
    connected(&state, &runtime);
    disconnect(&state, &json!({}));
    let reset = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(reset["bar"]["state"], "Not connected", "{reset}");
}

#[test]
fn debug_notice_follows_the_current_connection() {
    // Specification 25 §5.1. Both entry points show the capability notice while connected;
    // Disconnect clears it, and a runtime with debugging enabled has no notice.
    let state = ServerState::new();
    let runtime = FakeRuntime::start(|request| {
        let result = if request["type"] == "status" {
            json!({
                "runtime_id": "line-1",
                "state": "running",
                "program_control": "keeps_control",
                "access": {"role": "admin"},
                "debug_enabled": false
            })
        } else {
            json!({"active": {"sequence": 0, "program_sha256": "a".repeat(64)}})
        };
        Some(json!({"id": request["id"], "ok": true, "result": result}).to_string())
    });
    let arg = json!({"endpoint": runtime.endpoint, "owner": "session", "name": "Line"});
    connect(&state, arg.clone()).expect("Connect");
    let shown = answer(&state, arg.clone()).expect("bar");
    assert_eq!(shown["notice"]["kind"], "debug_disabled");
    assert_eq!(shown["notice"]["endpoint"], runtime.endpoint.as_str());
    disconnect(&state, &json!({"endpoint": runtime.endpoint}));
    let disconnected = answer(&state, arg).expect("bar after Disconnect");
    assert!(disconnected.get("notice").is_none());

    let enabled = FakeRuntime::start(|request| {
        let result = if request["type"] == "status" {
            json!({
                "runtime_id": "line-2",
                "state": "running",
                "program_control": "keeps_control",
                "access": {"role": "admin"},
                "debug_enabled": true
            })
        } else {
            json!({"active": {"sequence": 0, "program_sha256": "a".repeat(64)}})
        };
        Some(json!({"id": request["id"], "ok": true, "result": result}).to_string())
    });
    let enabled_arg = json!({"endpoint": enabled.endpoint, "owner": "session", "name": "Line"});
    connect(&state, enabled_arg.clone()).expect("Connect");
    let shown = answer(&state, enabled_arg).expect("bar");
    assert!(shown.get("notice").is_none());
}

#[test]
fn only_a_matching_project_can_supply_the_controller_credential() {
    // Specification 25 §5.1. A graph reconnect to the project can use its credential.
    // Another endpoint must receive only its own credential.
    let runtime = FakeRuntime::start(|request| {
        Some(
            json!({
                "id": request["id"], "ok":true, "result":{"runtime_id":"cpu","state":"running"}
            })
            .to_string(),
        )
    });
    let state = ServerState::new();
    for (project, expected) in [
        (runtime.endpoint.as_str(), "project"),
        ("tcp://127.0.0.1:99", "other"),
    ] {
        let reply = connect(
            &state,
            json!({
                "endpoint":runtime.endpoint, "authToken":"other",
                "projectEndpoint":project,"projectAuthToken":"project"
            }),
        )
        .expect("Connect");
        assert_eq!(reply["outcome"], "connected");
        assert_eq!(runtime.requests().last().expect("status")["auth"], expected);
        assert!(reply.get("authToken").is_none());
    }
}

/// Specification 25 §6.1: a control chosen in Devices & Connections acts on the runtime that the user
/// pointed at. The selection names a managed runtime by its name alone, which another project may use
/// as well. Catches a Stop that reaches the runtime of that name in another project.
#[test]
fn a_control_reaches_no_other_runtime_than_the_one_pointed_at() {
    let state = ServerState::new();
    let runtime = runtime("running", Arc::default(), &[]);
    connected(&state, &runtime);
    let mut request = target(&runtime.endpoint);
    request["pointedAt"] = json!(runtime.endpoint);
    let shown = answer(&state, request.clone()).expect("the runtime pointed at");
    request["control"] = json!("stop");
    request["confirmed"] = json!(true);
    request["expected"] = shown["expected"].clone();
    let mut elsewhere = request.clone();
    elsewhere["pointedAt"] = json!("tcp://127.0.0.1:99");
    let asked = runtime.requests().len();
    assert_eq!(
        act(&state, elsewhere.clone()).expect_err("another runtime"),
        "The target or its program changed since this was shown. Check it and try again."
    );
    answer(&state, elsewhere).expect_err("nor does it get a bar");
    assert_eq!(runtime.requests().len(), asked, "it is not even asked");
    act(&state, request).expect("the runtime pointed at stops");
    assert!(kinds(&runtime).contains(&"shutdown".to_owned()));
}
