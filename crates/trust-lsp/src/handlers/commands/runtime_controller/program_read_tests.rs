//! How the controller bar handles `program.active` (specification 25 §6.1, "Checking the
//! installed program"): a failed lookup blocks Start, Download and Online Change, preserves Stop
//! without bypassing its checks, an unsupported lookup keeps the existing controls, and recovery
//! restores them.

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::super::run_targets::fake_runtime::FakeRuntime;
use super::{act, answer, connect};
use crate::state::ServerState;

const FULL_SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const CANNOT_VERIFY: &str =
    "Cannot verify the installed program. Check the connection and try again.";
const CHANGED: &str =
    "The target or its program changed since this was shown. Check it and try again.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Program,
    Empty,
    NoAnswer,
    Malformed,
    Refused,
    Unsupported,
    IncompleteDigest,
    NonHexDigest,
    MissingDigest,
    BadSequence,
    MissingField,
}

struct RuntimeState {
    state: &'static str,
    role: &'static str,
    runtime_id: &'static str,
    hold: Option<&'static str>,
    active: Active,
}

fn running(active: Active) -> RuntimeState {
    RuntimeState {
        state: "running",
        role: "admin",
        runtime_id: "runtime-1",
        hold: None,
        active,
    }
}

fn stopped(active: Active) -> RuntimeState {
    RuntimeState {
        state: "stopped",
        ..running(active)
    }
}

fn answered(request: &Value, result: Value) -> Option<String> {
    Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
}

/// A runtime whose `status` and `program.active` answers a test changes through the returned
/// state.
fn fake_controller(initial: RuntimeState) -> (FakeRuntime, Arc<Mutex<RuntimeState>>) {
    let state = Arc::new(Mutex::new(initial));
    let shared = Arc::clone(&state);
    let runtime = FakeRuntime::start(move |request| {
        let kind = request["type"].as_str().unwrap_or_default();
        if kind == "program.active" {
            let active = shared.lock().expect("the runtime state").active;
            return match active {
                Active::Program => answered(
                    request,
                    json!({
                        "active": { "sequence": 3, "program_sha256": FULL_SHA256 }
                    }),
                ),
                Active::Empty => answered(request, json!({ "active": null })),
                Active::NoAnswer => None,
                Active::Malformed => Some("not a control response".to_owned()),
                Active::Refused => Some(
                    json!({
                        "id": request["id"],
                        "ok": false,
                        "error": "the program store cannot be read",
                        "error_code": "internal_error",
                    })
                    .to_string(),
                ),
                Active::Unsupported => Some(
                    json!({
                        "id": request["id"],
                        "ok": false,
                        "error": "unsupported request",
                    })
                    .to_string(),
                ),
                Active::IncompleteDigest => answered(
                    request,
                    json!({
                        "active": { "sequence": 3, "program_sha256": "0123456789abcdef0123" }
                    }),
                ),
                Active::NonHexDigest => answered(
                    request,
                    json!({
                        "active": { "sequence": 3, "program_sha256": "z".repeat(64) }
                    }),
                ),
                Active::MissingDigest => answered(request, json!({ "active": { "sequence": 3 } })),
                Active::BadSequence => answered(
                    request,
                    json!({
                        "active": { "sequence": "3", "program_sha256": FULL_SHA256 }
                    }),
                ),
                Active::MissingField => answered(request, json!({})),
            };
        }
        let (program_state, role, runtime_id, hold) = {
            let state = shared.lock().expect("the runtime state");
            (state.state, state.role, state.runtime_id, state.hold)
        };
        let result = match kind {
            "status" => json!({
                "state": program_state,
                "runtime_id": runtime_id,
                "access": { "role": role },
                "program_control": "keeps_control",
                "debug_enabled": true,
                "debug_hold": hold.map_or(Value::Null, |reason| json!({ "reason": reason })),
                "fault": null,
                "simulation_enabled": false,
            }),
            _ => json!({}),
        };
        answered(request, result)
    });
    (runtime, state)
}

fn target(endpoint: &str) -> Value {
    json!({ "owner": "session", "name": "Line 3", "endpoint": endpoint })
}

fn connected(state: &ServerState, runtime: &FakeRuntime) {
    let reply = connect(state, json!({ "endpoint": runtime.endpoint })).expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
}

fn kinds(runtime: &FakeRuntime) -> Vec<String> {
    runtime
        .requests()
        .iter()
        .map(|request| request["type"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn action(target: Value, control: &str, expected: &Value) -> Value {
    let mut request = target;
    request["control"] = json!(control);
    request["expected"] = expected.clone();
    request["confirmed"] = json!(true);
    request
}

#[test]
fn failed_program_read_blocks_writes_but_preserves_stop() {
    // Specification 25 §6.1: a failed `program.active` lookup disables Start, Download and Online
    // Change and refuses those writes, while Stop keeps working. An available lookup that fails
    // when Stop reads the target again must not take Stop away, and Stop still asks its question.
    let state = ServerState::new();
    let (runtime, _) = fake_controller(stopped(Active::NoAnswer));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "Stopped", "{shown}");
    assert_eq!(shown["bar"]["start"]["enabled"], false, "{shown}");
    assert_eq!(shown["bar"]["start"]["reason"], CANNOT_VERIFY);
    assert_eq!(shown["bar"]["download"]["enabled"], false, "{shown}");
    assert_eq!(shown["bar"]["download"]["reason"], CANNOT_VERIFY);
    for control in ["start", "download"] {
        let request = action(target(&runtime.endpoint), control, &shown["expected"]);
        let refused = act(&state, request).expect_err("the program cannot be verified");
        assert_eq!(refused, CANNOT_VERIFY, "{control}");
    }
    let sent = kinds(&runtime);
    assert!(!sent.contains(&"restart".to_owned()), "{sent:?}");
    assert!(!sent.contains(&"program.install".to_owned()), "{sent:?}");

    // Available -> failed at Stop: the bar was drawn from a valid program, then the lookup fails
    // before the action reads the target again.
    let state = ServerState::new();
    let (runtime, runtime_state) = fake_controller(running(Active::Program));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["stop"]["enabled"], true, "{shown}");
    assert_eq!(shown["bar"]["onlineChange"]["enabled"], true, "{shown}");
    runtime_state.lock().expect("the runtime state").active = Active::NoAnswer;
    let failed = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(failed["bar"]["onlineChange"]["enabled"], false, "{failed}");
    assert_eq!(failed["bar"]["onlineChange"]["reason"], CANNOT_VERIFY);
    assert_eq!(failed["bar"]["stop"]["enabled"], true, "{failed}");
    let mut request = action(target(&runtime.endpoint), "stop", &shown["expected"]);
    request["confirmed"] = json!(false);
    let refused = act(&state, request.clone()).expect_err("not confirmed");
    assert_eq!(refused, "Confirm this action first.");
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));
    request["confirmed"] = json!(true);
    act(&state, request).expect("Stop is not blocked by the failed lookup");
    let sent = kinds(&runtime);
    assert_eq!(
        sent.iter().filter(|kind| *kind == "shutdown").count(),
        1,
        "{sent:?}"
    );
    assert!(!sent.contains(&"restart".to_owned()), "{sent:?}");
    assert!(!sent.contains(&"program.install".to_owned()), "{sent:?}");

    // A running managed target reads `program.active` as well: a failed lookup blocks its Online
    // Change and keeps Stop available for the extension's launcher.
    let state = ServerState::new();
    let (runtime, _) = fake_controller(running(Active::NoAnswer));
    let managed = json!({
        "owner": "managed",
        "name": "Line 3",
        "endpoint": runtime.endpoint,
        "process": "running",
    });
    let shown = answer(&state, managed.clone()).expect("the bar");
    assert_eq!(shown["bar"]["onlineChange"]["enabled"], false, "{shown}");
    assert_eq!(shown["bar"]["onlineChange"]["reason"], CANNOT_VERIFY);
    assert_eq!(shown["bar"]["stop"]["enabled"], true, "{shown}");
    let request = action(managed, "stop", &shown["expected"]);
    let refused = act(&state, request).expect_err("the launcher owns a managed Stop");
    assert_eq!(refused, "This control has a command of its own.");
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));
}

#[test]
fn stop_recheck_allows_recovered_program_lookup() {
    // Specification 25 §6.1: the reverse change, unavailable -> available, also does not block
    // Stop when the action reads the target again.
    let state = ServerState::new();
    let (runtime, runtime_state) = fake_controller(running(Active::NoAnswer));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["stop"]["enabled"], true, "{shown}");
    assert_eq!(shown["bar"]["onlineChange"]["enabled"], false, "{shown}");
    runtime_state.lock().expect("the runtime state").active = Active::Program;
    let request = action(target(&runtime.endpoint), "stop", &shown["expected"]);
    act(&state, request).expect("Stop is not blocked by the recovered lookup");
    let sent = kinds(&runtime);
    assert_eq!(
        sent.iter().filter(|kind| *kind == "shutdown").count(),
        1,
        "{sent:?}"
    );
}

#[test]
fn recovered_program_lookup_restores_writes() {
    // Specification 25 §6.1: Start and Download stay available again after a successful read.
    let state = ServerState::new();
    let (runtime, runtime_state) = fake_controller(stopped(Active::NoAnswer));
    connected(&state, &runtime);
    let failed = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(failed["bar"]["start"]["enabled"], false, "{failed}");
    assert_eq!(failed["bar"]["download"]["enabled"], false, "{failed}");
    runtime_state.lock().expect("the runtime state").active = Active::Program;
    let recovered = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(recovered["bar"]["start"]["enabled"], true, "{recovered}");
    assert_eq!(recovered["bar"]["download"]["enabled"], true, "{recovered}");
    let request = action(target(&runtime.endpoint), "start", &recovered["expected"]);
    act(&state, request).expect("Start works after the lookup recovers");
    assert_eq!(
        kinds(&runtime)
            .iter()
            .filter(|kind| *kind == "restart")
            .count(),
        1
    );
}

#[test]
fn unreadable_program_lookups_are_fail_closed() {
    // Specification 25 §6.1: every failed or malformed lookup blocks Start and Download. Only a
    // sequence and a full 64-hex SHA-256 identify an installed program.
    for active in [
        Active::NoAnswer,
        Active::Malformed,
        Active::Refused,
        Active::IncompleteDigest,
        Active::NonHexDigest,
        Active::MissingDigest,
        Active::BadSequence,
        Active::MissingField,
    ] {
        let state = ServerState::new();
        let (runtime, _) = fake_controller(stopped(active));
        connected(&state, &runtime);
        let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
        assert_eq!(
            shown["bar"]["start"]["enabled"], false,
            "{active:?}: {shown}"
        );
        assert_eq!(
            shown["bar"]["start"]["reason"], CANNOT_VERIFY,
            "{active:?}: {shown}"
        );
        assert_eq!(
            shown["bar"]["download"]["enabled"], false,
            "{active:?}: {shown}"
        );
        assert_eq!(
            shown["bar"]["download"]["reason"], CANNOT_VERIFY,
            "{active:?}: {shown}"
        );
        let request = action(target(&runtime.endpoint), "start", &shown["expected"]);
        let refused = act(&state, request).expect_err("the program cannot be verified");
        assert_eq!(refused, CANNOT_VERIFY, "{active:?}");
        assert!(
            !kinds(&runtime).contains(&"restart".to_owned()),
            "{active:?}: {:?}",
            kinds(&runtime)
        );
    }
}

#[test]
fn an_unsupported_program_lookup_keeps_the_existing_controls() {
    // Specification 25 §6.1: a runtime that reports the lookup unsupported keeps the controls its
    // status and permissions allow, and an unsupported lookup is distinct from an empty store.
    let state = ServerState::new();
    let (runtime, _) = fake_controller(stopped(Active::Unsupported));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "Stopped", "{shown}");
    assert_eq!(shown["bar"]["start"]["enabled"], true, "{shown}");
    assert_eq!(shown["bar"]["download"]["enabled"], true, "{shown}");
    assert_eq!(shown["bar"]["start"]["reason"], Value::Null, "{shown}");
    let request = action(target(&runtime.endpoint), "start", &shown["expected"]);
    act(&state, request).expect("Start works without a lookup");
    assert_eq!(
        kinds(&runtime)
            .iter()
            .filter(|kind| *kind == "restart")
            .count(),
        1
    );

    // An empty store still disables Start with the Download guidance.
    let state = ServerState::new();
    let (runtime, _) = fake_controller(stopped(Active::Empty));
    connected(&state, &runtime);
    let empty = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(empty["bar"]["state"], "No program", "{empty}");
    assert_eq!(
        empty["bar"]["start"]["reason"],
        "No program is installed. Download one first."
    );

    // Permissions still apply to an unsupported lookup.
    let state = ServerState::new();
    let (runtime, _) = fake_controller(RuntimeState {
        role: "viewer",
        ..stopped(Active::Unsupported)
    });
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["start"]["enabled"], false, "{shown}");
    assert_eq!(
        shown["bar"]["start"]["reason"],
        "Starting the program needs the Operator role; this connection has the Viewer role."
    );
}

#[test]
fn stop_recheck_still_checks_identity_state_and_hold_when_program_read_fails() {
    // Specification 25 §6.1: the failed lookup does not bypass the target's runtime identity,
    // state or debugger hold before Stop.
    let state = ServerState::new();
    let (runtime, runtime_state) = fake_controller(running(Active::Program));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    {
        let mut current = runtime_state.lock().expect("the runtime state");
        current.runtime_id = "runtime-2";
        current.active = Active::NoAnswer;
    }
    let request = action(target(&runtime.endpoint), "stop", &shown["expected"]);
    let refused = act(&state, request).expect_err("the runtime identity changed");
    assert_eq!(refused, CHANGED);
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));

    let state = ServerState::new();
    let (runtime, runtime_state) = fake_controller(running(Active::Program));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    {
        let mut current = runtime_state.lock().expect("the runtime state");
        current.state = "stopped";
        current.active = Active::NoAnswer;
    }
    let request = action(target(&runtime.endpoint), "stop", &shown["expected"]);
    let refused = act(&state, request).expect_err("the state changed");
    assert_eq!(refused, CHANGED);
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));

    let state = ServerState::new();
    let (runtime, runtime_state) = fake_controller(running(Active::Program));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    {
        let mut current = runtime_state.lock().expect("the runtime state");
        current.state = "paused";
        current.hold = Some("breakpoint");
        current.active = Active::NoAnswer;
    }
    let request = action(target(&runtime.endpoint), "stop", &shown["expected"]);
    let refused = act(&state, request).expect_err("the debugger hold changed");
    assert_eq!(refused, CHANGED);
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));
}

#[test]
fn stop_recheck_keeps_permission_when_program_read_fails() {
    // Specification 25 §6.1: an unreadable program does not bypass Stop's role check.
    let state = ServerState::new();
    let (runtime, runtime_state) = fake_controller(running(Active::Program));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    {
        let mut current = runtime_state.lock().expect("the runtime state");
        current.role = "viewer";
        current.active = Active::NoAnswer;
    }
    let request = action(target(&runtime.endpoint), "stop", &shown["expected"]);
    let refused = act(&state, request).expect_err("viewer cannot stop");
    assert_eq!(
        refused,
        "Stopping the program needs the Admin role; this connection has the Viewer role."
    );
    assert!(!kinds(&runtime).contains(&"shutdown".to_owned()));
}
