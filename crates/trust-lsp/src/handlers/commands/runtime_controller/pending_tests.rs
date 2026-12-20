//! Queued Start and Stop acknowledgement and pending transitions (specification 25 §6.1,
//! "Command acknowledgement"; specification 34 STATE-08): a queued acknowledgement is not
//! success, the bar shows `Starting…` or `Stopping…` until `status` confirms the transition, and
//! a stale or replaced controller cannot inherit or clear the pending state.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::super::run_targets::fake_runtime::FakeRuntime;
use super::{act, answer, connect, disconnect};
use crate::state::controller::Connection;
use crate::state::ServerState;

const FULL_SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[derive(Clone, Copy)]
struct Program {
    state: &'static str,
    fault: Option<&'static str>,
    refuse: bool,
}

#[derive(Default)]
struct Gate {
    block: bool,
    entered: bool,
    release: bool,
}

fn status_json(program: Program) -> Value {
    json!({
        "state": program.state,
        "runtime_id": "runtime-1",
        "access": { "role": "admin" },
        "program_control": "keeps_control",
        "debug_enabled": true,
        "debug_hold": null,
        "fault": program.fault,
        "simulation_enabled": false,
    })
}

fn test_controller() -> (FakeRuntime, Arc<Mutex<Program>>) {
    let program = Arc::new(Mutex::new(Program {
        state: "stopped",
        fault: None,
        refuse: false,
    }));
    let shared = Arc::clone(&program);
    let runtime = FakeRuntime::start(move |request| {
        let kind = request["type"].as_str().unwrap_or_default();
        let current = *shared.lock().expect("runtime state");
        if current.refuse && matches!(kind, "restart" | "shutdown") {
            return Some(
                json!({
                    "id": request["id"],
                    "ok": false,
                    "error": "controller busy",
                    "error_code": "refused",
                })
                .to_string(),
            );
        }
        let result = match kind {
            "status" => status_json(current),
            "program.active" => json!({
                "active": { "sequence": 3, "program_sha256": FULL_SHA256 }
            }),
            "restart" => json!({ "status": "restart queued" }),
            "shutdown" => json!({ "status": "stopping" }),
            _ => json!({}),
        };
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    });
    (runtime, program)
}

fn gated_runtime(gate: Arc<(Mutex<Gate>, Condvar)>) -> (FakeRuntime, Arc<Mutex<Program>>) {
    let program = Arc::new(Mutex::new(Program {
        state: "stopped",
        fault: None,
        refuse: false,
    }));
    let shared = Arc::clone(&program);
    let runtime = FakeRuntime::start(move |request| {
        let kind = request["type"].as_str().unwrap_or_default();
        if kind == "status" {
            let (lock, cv) = &*gate;
            let blocked = {
                let mut gate = lock.lock().expect("gate");
                if gate.block {
                    gate.block = false;
                    gate.entered = true;
                    cv.notify_all();
                    true
                } else {
                    false
                }
            };
            // Capture the pre-command state before waiting, so the late answer is genuinely stale.
            let current = *shared.lock().expect("runtime state");
            if blocked {
                let mut gate = lock.lock().expect("gate");
                while !gate.release {
                    gate = cv.wait(gate).expect("gate");
                }
            }
            let result = status_json(current);
            return Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string());
        }
        let result = match kind {
            "program.active" => json!({
                "active": { "sequence": 3, "program_sha256": FULL_SHA256 }
            }),
            "restart" => json!({ "status": "restart queued" }),
            "shutdown" => json!({ "status": "stopping" }),
            _ => json!({}),
        };
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    });
    (runtime, program)
}

fn target(endpoint: &str) -> Value {
    json!({ "owner": "session", "name": "Line 3", "endpoint": endpoint })
}

fn connected(state: &ServerState, runtime: &FakeRuntime) {
    let reply = connect(state, json!({ "endpoint": runtime.endpoint })).expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
}

fn action(target: Value, control: &str, expected: &Value) -> Value {
    let mut request = target;
    request["control"] = json!(control);
    request["expected"] = expected.clone();
    request["confirmed"] = json!(true);
    request
}

fn count(runtime: &FakeRuntime, kind: &str) -> usize {
    runtime
        .requests()
        .iter()
        .filter(|request| request["type"] == kind)
        .count()
}

#[test]
fn queued_start_and_stop_wait_for_status() {
    // Specification 25 §6.1 "Command acknowledgement", specification 34 STATE-08: a runtime
    // answers `restart queued` or `stopping` before the program has changed state. Catches the
    // obsolete success notice from the acknowledgement alone, a bar that keeps showing the old
    // state instead of Starting…/Stopping…, a pending state that never clears after the delay,
    // and a refusal that leaves the bar busy or sends the request again.
    let state = ServerState::new();
    let (runtime, program) = test_controller();
    connected(&state, &runtime);

    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "Stopped", "{shown}");
    let reply = act(
        &state,
        action(target(&runtime.endpoint), "start", &shown["expected"]),
    )
    .expect("Start accepted");
    assert_eq!(reply["message"], "Starting…", "{reply}");

    // Delayed confirmation: status remains stopped across refreshes; the bar stays Starting… and
    // the request is not sent again.
    for _ in 0..2 {
        let starting = answer(&state, target(&runtime.endpoint)).expect("the bar");
        assert_eq!(starting["bar"]["state"], "Starting…", "{starting}");
        assert_eq!(
            starting["bar"]["line"], "Connected · Starting…",
            "{starting}"
        );
        assert_eq!(starting["bar"]["run"], "stop", "{starting}");
        for control in ["start", "stop"] {
            assert_eq!(starting["bar"][control]["enabled"], false, "{starting}");
            assert_eq!(
                starting["bar"][control]["reason"], "The program is starting.",
                "{starting}"
            );
        }
    }
    assert_eq!(count(&runtime, "restart"), 1, "no retry of Start");

    // Already confirmed by status: pending clears on the next read without another action.
    program.lock().expect("runtime state").state = "running";
    let running = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(running["bar"]["state"], "Running", "{running}");
    assert_eq!(running["bar"]["start"]["enabled"], false, "{running}");
    assert_eq!(running["bar"]["stop"]["enabled"], true, "{running}");
    assert_eq!(count(&runtime, "restart"), 1);

    let reply = act(
        &state,
        action(target(&runtime.endpoint), "stop", &running["expected"]),
    )
    .expect("Stop accepted");
    assert_eq!(reply["message"], "Stopping…", "{reply}");
    let stopping = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(stopping["bar"]["state"], "Stopping…", "{stopping}");
    assert_eq!(
        stopping["bar"]["line"], "Connected · Stopping…",
        "{stopping}"
    );
    for control in ["start", "stop"] {
        assert_eq!(stopping["bar"][control]["enabled"], false, "{stopping}");
        assert_eq!(
            stopping["bar"][control]["reason"], "The program is stopping.",
            "{stopping}"
        );
    }
    assert_eq!(count(&runtime, "shutdown"), 1, "no retry of Stop");

    program.lock().expect("runtime state").state = "stopped";
    let stopped = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(stopped["bar"]["state"], "Stopped", "{stopped}");
    assert_eq!(stopped["bar"]["start"]["enabled"], true, "{stopped}");
    assert_eq!(
        stopped["bar"]["stop"]["reason"], "The program is stopped.",
        "{stopped}"
    );
    let again = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(again["bar"]["state"], "Stopped", "{again}");
    assert_eq!(count(&runtime, "shutdown"), 1);
}

#[test]
fn lost_start_and_stop_replies_keep_the_controls_pending() {
    // Specification 25 §6.1 "Command acknowledgement": a lost or malformed reply to Start or
    // Stop keeps the transition pending; the last state does not re-enable the action, no
    // request is sent again, and a changed status confirms it. Catches a failed send that
    // clears the pending state or a stale status that releases the controls early.
    for (command, message, initial, eventual, bar_state, enabled) in [
        (
            "start",
            "Starting…",
            "stopped",
            "running",
            "Running",
            "stop",
        ),
        (
            "stop",
            "Stopping…",
            "running",
            "stopped",
            "Stopped",
            "start",
        ),
    ] {
        let kind = if command == "start" {
            "restart"
        } else {
            "shutdown"
        };
        for malformed in [false, true] {
            let state = ServerState::new();
            let program = Arc::new(Mutex::new(Program {
                state: initial,
                fault: None,
                refuse: false,
            }));
            let shared = Arc::clone(&program);
            let runtime = FakeRuntime::start(move |request| {
                let request_kind = request["type"].as_str().unwrap_or_default();
                if request_kind == kind {
                    return if malformed {
                        Some("not a reply".to_owned())
                    } else {
                        None
                    };
                }
                let current = *shared.lock().expect("runtime state");
                let result = match request_kind {
                    "status" => status_json(current),
                    "program.active" => json!({
                        "active": { "sequence": 3, "program_sha256": FULL_SHA256 }
                    }),
                    _ => json!({}),
                };
                Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
            });
            connected(&state, &runtime);
            let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
            let failed = act(
                &state,
                action(target(&runtime.endpoint), command, &shown["expected"]),
            )
            .expect_err("no answer");
            assert_eq!(
                failed,
                "The runtime did not answer. Its state is read again; the request is not sent twice.",
                "{command}, malformed={malformed}"
            );

            // The old status must not release the controls or authorize another send.
            let pending = answer(&state, target(&runtime.endpoint)).expect("the bar");
            assert_eq!(
                pending["bar"]["state"], message,
                "{command}, malformed={malformed}: {pending}"
            );
            for control in ["start", "stop"] {
                assert_eq!(
                    pending["bar"][control]["enabled"], false,
                    "{command}, malformed={malformed}: {pending}"
                );
            }
            assert_eq!(
                count(&runtime, kind),
                1,
                "{command}, malformed={malformed}: no resend"
            );

            // Only a status from that controller showing the changed state clears it.
            program.lock().expect("runtime state").state = eventual;
            let changed = answer(&state, target(&runtime.endpoint)).expect("the bar");
            assert_eq!(
                changed["bar"]["state"], bar_state,
                "{command}, malformed={malformed}: {changed}"
            );
            assert_eq!(
                changed["bar"][enabled]["enabled"], true,
                "{command}, malformed={malformed}: {changed}"
            );
            assert_eq!(
                count(&runtime, kind),
                1,
                "{command}, malformed={malformed}: no resend after status"
            );
        }
    }
}

#[test]
fn refused_transition_leaves_program_controls_available() {
    let state = ServerState::new();
    let (runtime, program) = test_controller();
    connected(&state, &runtime);
    let again = answer(&state, target(&runtime.endpoint)).expect("the bar");
    // Refusal clears the pending state and leaves the bar usable, never Starting… or Stopping….
    program.lock().expect("runtime state").refuse = true;
    let refused = act(
        &state,
        action(target(&runtime.endpoint), "start", &again["expected"]),
    )
    .expect_err("Start refused");
    assert_eq!(refused, "The runtime refused: controller busy", "{refused}");
    let after = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(after["bar"]["state"], "Stopped", "{after}");
    assert_eq!(after["bar"]["start"]["enabled"], true, "{after}");

    program.lock().expect("runtime state").state = "running";
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "Running", "{shown}");
    let refused = act(
        &state,
        action(target(&runtime.endpoint), "stop", &shown["expected"]),
    )
    .expect_err("Stop refused");
    assert_eq!(refused, "The runtime refused: controller busy", "{refused}");
    let after = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(after["bar"]["state"], "Running", "{after}");
    assert_eq!(after["bar"]["stop"]["enabled"], true, "{after}");
}

#[test]
fn warm_and_cold_restarts_keep_their_queued_acknowledgement() {
    // Specification 25 §6.1: the two explicit restarts are separate controls with their own
    // queued answer, not a pending Start that shows Starting….
    let state = ServerState::new();
    let (runtime, program) = test_controller();
    program.lock().expect("runtime state").state = "running";
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    for (control, message, mode) in [
        ("warmRestart", "Warm restart queued.", "warm"),
        ("coldRestart", "Cold restart queued.", "cold"),
    ] {
        let reply = act(
            &state,
            action(target(&runtime.endpoint), control, &shown["expected"]),
        )
        .expect("restart queued");
        assert_eq!(reply["message"], message, "{control}: {reply}");
        let after = answer(&state, target(&runtime.endpoint)).expect("the bar");
        assert_eq!(after["bar"]["state"], "Running", "{control}: {after}");
        let sent = runtime.requests();
        assert!(
            sent.iter().any(|request| {
                request["type"] == "restart" && request["params"]["mode"] == mode
            }),
            "{control}: {sent:?}"
        );
    }
}

#[test]
fn stale_and_replaced_controller_cannot_inherit_pending() {
    // Specification 25 §6.1 "Command acknowledgement": a stale refresh cannot clear pending or
    // apply it to another target; a replaced connection, a different endpoint, a fault and
    // Disconnect all drop it; and nothing retries the request.
    // A pre-command status read that completes late is ignored.
    let state = Arc::new(ServerState::new());
    let gate = Arc::new((Mutex::new(Gate::default()), Condvar::new()));
    let (runtime, program) = gated_runtime(Arc::clone(&gate));
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "Stopped", "{shown}");
    {
        gate.0.lock().expect("gate").block = true;
    }
    let late = std::thread::scope(|scope| {
        let read_state = Arc::clone(&state);
        let endpoint = runtime.endpoint.clone();
        let read = scope.spawn(move || answer(&read_state, target(&endpoint)));
        {
            let (lock, cv) = &*gate;
            let gate = lock.lock().expect("gate");
            let (gate, wait) = cv
                .wait_timeout_while(gate, Duration::from_secs(5), |gate| !gate.entered)
                .expect("gate wait");
            assert!(
                gate.entered && !wait.timed_out(),
                "the status read did not start"
            );
        }
        let reply = act(
            &state,
            action(target(&runtime.endpoint), "start", &shown["expected"]),
        )
        .expect("Start accepted");
        assert_eq!(reply["message"], "Starting…", "{reply}");
        program.lock().expect("runtime state").state = "running";
        let confirmed = answer(&state, target(&runtime.endpoint)).expect("the bar");
        assert_eq!(confirmed["bar"]["state"], "Running", "{confirmed}");
        {
            let (lock, cv) = &*gate;
            let mut gate = lock.lock().expect("gate");
            gate.release = true;
            cv.notify_all();
        }
        read.join().expect("the late read").expect("its answer")
    });
    assert_eq!(
        late["bar"]["state"], "Running",
        "a pre-command read completing late must not restore the old state: {late}"
    );
}

#[test]
fn a_replacement_does_not_inherit_pending_start() {
    // A replacement connection at the same endpoint does not inherit the old pending Start.
    let state = ServerState::new();
    let (runtime, _) = test_controller();
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    act(
        &state,
        action(target(&runtime.endpoint), "start", &shown["expected"]),
    )
    .expect("Start accepted");
    let starting = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(starting["bar"]["state"], "Starting…", "{starting}");
    connected(&state, &runtime);
    let replaced = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        replaced["bar"]["state"], "Stopped",
        "a new connection does not inherit pending Start: {replaced}"
    );

    // Replacing the connection ID directly, without a fresh Connect, also drops the old pending.
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    act(
        &state,
        action(target(&runtime.endpoint), "start", &shown["expected"]),
    )
    .expect("Start accepted");
    let replacement = Connection {
        id: state.controller.next_id(),
        endpoint: runtime.endpoint.clone(),
        runtime_id: "runtime-1".to_owned(),
        auth_token: None,
        pending: None,
        debug_disabled: false,
    };
    *state.controller.connection.write() = Some(replacement);
    let fresh = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        fresh["bar"]["state"], "Stopped",
        "a replacement connection does not inherit pending Start: {fresh}"
    );

    // Another endpoint is not given the pending transition of the connected runtime.
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    act(
        &state,
        action(target(&runtime.endpoint), "start", &shown["expected"]),
    )
    .expect("Start accepted");
    let other = test_controller();
    let other_bar = answer(&state, target(&other.0.endpoint)).expect("the other bar");
    assert_eq!(
        other_bar["bar"]["state"], "Not connected",
        "pending Start is not applied to another endpoint: {other_bar}"
    );
    let still_starting = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        still_starting["bar"]["state"], "Starting…",
        "{still_starting}"
    );
    assert_eq!(count(&runtime, "restart"), 3, "no request is retried");
}

#[test]
fn fault_and_disconnect_clear_pending_transitions() {
    let state = ServerState::new();
    let (runtime, program) = test_controller();
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    act(
        &state,
        action(target(&runtime.endpoint), "start", &shown["expected"]),
    )
    .expect("Start accepted");
    // A fault clears the pending Start and shows the observed fault.
    {
        let mut current = program.lock().expect("runtime state");
        current.state = "faulted";
        current.fault = Some("division by zero");
    }
    let faulted = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(faulted["bar"]["state"], "Faulted", "{faulted}");
    assert_eq!(
        faulted["bar"]["next"],
        "The program faulted: division by zero. Stop it, or restart it."
    );
    {
        let mut current = program.lock().expect("runtime state");
        current.state = "stopped";
        current.fault = None;
    }
    let stopped = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        stopped["bar"]["state"], "Stopped",
        "the fault cleared pending Start: {stopped}"
    );

    // Disconnect clears pending too, so a later Connect starts without Starting….
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    act(
        &state,
        action(target(&runtime.endpoint), "start", &shown["expected"]),
    )
    .expect("Start accepted");
    disconnect(&state, &json!({}));
    let gone = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(gone["bar"]["state"], "Not connected", "{gone}");
    connected(&state, &runtime);
    let fresh = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        fresh["bar"]["state"], "Stopped",
        "Disconnect cleared pending Start: {fresh}"
    );

    // A fault clears a pending Stop and shows the fault; the Stop is never sent twice.
    program.lock().expect("runtime state").state = "running";
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    act(
        &state,
        action(target(&runtime.endpoint), "stop", &shown["expected"]),
    )
    .expect("Stop accepted");
    let stopping = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(stopping["bar"]["state"], "Stopping…", "{stopping}");
    {
        let mut current = program.lock().expect("runtime state");
        current.state = "faulted";
        current.fault = Some("stop failed");
    }
    let faulted = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(faulted["bar"]["state"], "Faulted", "{faulted}");
    {
        let mut current = program.lock().expect("runtime state");
        current.state = "stopped";
        current.fault = None;
    }
    let stopped = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(stopped["bar"]["state"], "Stopped", "{stopped}");
    assert_eq!(count(&runtime, "shutdown"), 1, "no retry of Stop");
    assert_eq!(
        count(&runtime, "restart"),
        2,
        "each of the two Start commands is sent once"
    );
}

#[test]
fn stop_from_running_clears_on_a_fault_without_fault_text_but_not_an_already_faulted_stop() {
    // Specification 25 §6.1 "Command acknowledgement" and specification 34 STATE-08: a fault
    // during Stop clears the pending transition even when `status` names no fault text. A Stop
    // requested while the program was already faulted is not confirmed by that same faulted
    // state and stays Stopping… until status confirms the stop.
    let state = ServerState::new();
    let (runtime, program) = test_controller();
    program.lock().expect("runtime state").state = "running";
    connected(&state, &runtime);
    let shown = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(shown["bar"]["state"], "Running", "{shown}");
    let reply = act(
        &state,
        action(target(&runtime.endpoint), "stop", &shown["expected"]),
    )
    .expect("Stop accepted");
    assert_eq!(reply["message"], "Stopping…", "{reply}");
    let stopping = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(stopping["bar"]["state"], "Stopping…", "{stopping}");
    program.lock().expect("runtime state").state = "faulted";
    let faulted = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        faulted["bar"]["state"], "Faulted",
        "a fault without fault text clears the pending Stop: {faulted}"
    );
    assert_eq!(faulted["bar"]["stop"]["enabled"], true, "{faulted}");

    let reply = act(
        &state,
        action(target(&runtime.endpoint), "stop", &faulted["expected"]),
    )
    .expect("Stop accepted while already faulted");
    assert_eq!(reply["message"], "Stopping…", "{reply}");
    let stopping = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(
        stopping["bar"]["state"], "Stopping…",
        "the same faulted state does not confirm a Stop of an already faulted program: {stopping}"
    );
    program.lock().expect("runtime state").state = "stopped";
    let stopped = answer(&state, target(&runtime.endpoint)).expect("the bar");
    assert_eq!(stopped["bar"]["state"], "Stopped", "{stopped}");
    assert_eq!(
        count(&runtime, "shutdown"),
        2,
        "each Stop is sent once and no Stop is retried"
    );
}

#[test]
fn refreshed_connection_uses_current_credential() {
    // Catches a refresh that retries after reconnection with the credential of the connection it
    // started with instead of the connection that now owns the endpoint.
    let state = Arc::new(ServerState::new());
    let gate = Arc::new((Mutex::new(Gate::default()), Condvar::new()));
    let (runtime, _) = gated_runtime(Arc::clone(&gate));
    let reply = connect(
        &state,
        json!({ "endpoint": runtime.endpoint, "authToken": "old-token" }),
    )
    .expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
    let new_id = state.controller.next_id();
    gate.0.lock().expect("gate").block = true;
    let refreshed = std::thread::scope(|scope| {
        let read_state = Arc::clone(&state);
        let endpoint = runtime.endpoint.clone();
        let read = scope.spawn(move || answer(&read_state, target(&endpoint)));
        {
            let (lock, cv) = &*gate;
            let gate = lock.lock().expect("gate");
            let (gate, wait) = cv
                .wait_timeout_while(gate, Duration::from_secs(5), |gate| !gate.entered)
                .expect("gate wait");
            assert!(
                gate.entered && !wait.timed_out(),
                "the status read did not start"
            );
        }
        {
            let mut slot = state.controller.connection.write();
            let kept = slot.as_ref().expect("the connection");
            *slot = Some(Connection {
                id: new_id,
                endpoint: kept.endpoint.clone(),
                runtime_id: kept.runtime_id.clone(),
                auth_token: Some("new-token".to_owned()),
                pending: kept.pending.clone(),
                debug_disabled: kept.debug_disabled,
            });
        }
        {
            let (lock, cv) = &*gate;
            let mut gate = lock.lock().expect("gate");
            gate.release = true;
            cv.notify_all();
        }
        read.join().expect("the read").expect("its answer")
    });
    assert_eq!(refreshed["bar"]["state"], "Stopped", "{refreshed}");
    assert_eq!(refreshed["expected"]["connectionId"], new_id);
    let sent = runtime.requests();
    let last_status = sent
        .iter()
        .rev()
        .find(|request| request["type"] == "status")
        .expect("a status read");
    let last_program = sent
        .iter()
        .rev()
        .find(|request| request["type"] == "program.active")
        .expect("a program read");
    assert_eq!(last_status["auth"], "new-token", "{sent:?}");
    assert_eq!(last_program["auth"], "new-token", "{sent:?}");
}
