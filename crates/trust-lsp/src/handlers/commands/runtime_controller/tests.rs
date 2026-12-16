//! The controller bar's commands against a runtime's control endpoint (specification 25 §6.1).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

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
                "active": { "sequence": 3, "program_sha256": "0123456789abcdef0123" }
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
    assert_eq!(
        bar["bar"]["next"],
        "Start runs installed program #3 (0123456789ab)."
    );
    assert_eq!(
        bar["expected"],
        json!({
            "connected": true,
            "runtimeId": "runtime-1",
            "state": "stopped",
            "held": false,
            "installed": 3,
        })
    );
    disconnect(&state);
    let bar = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(bar["bar"]["state"], "Not connected");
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
    let reply = act(&state, request).expect("started");
    assert_eq!(reply["message"], "The program started.");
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
