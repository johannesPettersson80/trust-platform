//! A Connect and the kind of a lifecycle failure (specification 25 §5.1, §5.10 and §6.4).

use std::cell::Cell;

use serde_json::{json, Value};
use trust_devices::texts::controller as texts;
use trust_runtime_client::AuthFailure;

use super::super::request::Outcome;
use super::{answer, connect, ConnectArgs, Contact, DEBUG_DISABLED};
use crate::state::controller::Pending;
use crate::state::ServerState;

/// A runtime that answers a Connect as it is told.
struct Told {
    reachable: bool,
    status: Outcome,
    asked: Cell<usize>,
}

impl Contact for Told {
    fn reachable(&self, _endpoint: &str) -> bool {
        self.reachable
    }

    fn status(&self, _endpoint: &str, _token: Option<&str>) -> Outcome {
        self.asked.set(self.asked.get() + 1);
        self.status.clone()
    }
}

fn told(reachable: bool, status: Outcome) -> Told {
    Told {
        reachable,
        status,
        asked: Cell::new(0),
    }
}

fn connect_to(arguments: Value, runtime: &Told) -> Value {
    connect_in(&ServerState::new(), arguments, runtime)
}

fn connect_in(state: &ServerState, arguments: Value, runtime: &Told) -> Value {
    let args: ConnectArgs = serde_json::from_value(arguments).expect("the arguments");
    connect(state, &args, runtime).expect("an answer")
}

/// The endpoint, `runtime_id` and token of the window's connection.
fn connection(state: &ServerState) -> Option<(String, String, Option<String>)> {
    state
        .controller
        .connection
        .read()
        .clone()
        .map(|kept| (kept.endpoint, kept.runtime_id, kept.auth_token))
}

/// Catches a Connect from Devices & Connections or Live Values after which the controller bar
/// still reads `Not connected`: a runtime that answered is the window's connection, with the
/// token it answered to, whether a session attaches or it keeps debugging disabled; a failed
/// Connect leaves the connection as it was (specification 25 §6.1).
#[test]
fn a_runtime_that_answered_connect_is_the_windows_connection() {
    let state = ServerState::new();
    let line = "tcp://10.0.0.2:9901";
    let disabled = connect_in(
        &state,
        json!({ "endpoint": line, "authToken": "line-token" }),
        &told(
            true,
            Outcome::Result(json!({ "debug_enabled": false, "runtime_id": "runtime-2" })),
        ),
    );
    assert_eq!(disabled["outcome"], "debugDisabled");
    let kept = Some((
        line.to_owned(),
        "runtime-2".to_owned(),
        Some("line-token".to_owned()),
    ));
    assert_eq!(connection(&state), kept);
    let failed = connect_in(
        &state,
        json!({ "endpoint": "tcp://10.0.0.3:9901" }),
        &told(false, Outcome::Result(json!({}))),
    );
    assert_eq!(failed["outcome"], "failed");
    assert_eq!(connection(&state), kept);
    let attach = connect_in(
        &state,
        json!({ "endpoint": "tcp://10.0.0.4:9901" }),
        &told(
            true,
            Outcome::Result(json!({ "debug_enabled": true, "runtime_id": "runtime-4" })),
        ),
    );
    assert_eq!(attach["outcome"], "attach");
    assert_eq!(
        connection(&state),
        Some((
            "tcp://10.0.0.4:9901".to_owned(),
            "runtime-4".to_owned(),
            None
        ))
    );
}

fn refused(auth: Option<AuthFailure>, code: Option<&str>) -> Outcome {
    Outcome::Refused {
        error: "refused".to_owned(),
        code: code.map(str::to_owned),
        auth,
        result: None,
    }
}

/// Without an endpoint nothing is contacted: a workspace runtime that trust-runtime reports as not
/// running is a stale runtime with trust-runtime's reason, any other target has no endpoint set.
#[test]
fn a_connect_without_an_endpoint() {
    let runtime = told(true, Outcome::Result(json!({})));
    let unset = connect_to(json!({ "endpoint": " " }), &runtime);
    assert_eq!(
        unset["failure"],
        json!({ "kind": "failed_spawn", "message": "Runtime endpoint not set." })
    );
    let stale = connect_to(json!({ "problem": "runtime is not running" }), &runtime);
    assert_eq!(
        stale["failure"],
        json!({ "kind": "stale_runtime", "message": "runtime is not running" })
    );
    assert_eq!(runtime.asked.get(), 0);
}

/// A runtime that accepts no connection is stale, its message naming the address, or the stopped
/// local runtime for a Unix socket; its failure belongs to its endpoint, so that its node shows it,
/// and its remedy is Devices & Connections (specification 25 §5.1). Catches a raw `unix://` path in
/// the message, a failure without its endpoint, and an unreachable runtime offered no remedy.
#[test]
fn a_runtime_that_accepts_no_connection() {
    let runtime = told(false, Outcome::Result(json!({})));
    let remote = connect_to(json!({ "endpoint": "tcp://10.0.0.2:9901" }), &runtime);
    assert_eq!(remote["outcome"], "failed");
    assert_eq!(
        remote["failure"],
        json!({
            "kind": "stale_runtime",
            "message": "Runtime is not reachable at 10.0.0.2:9901.",
            "detail": "tcp://10.0.0.2:9901",
            "endpoint": "tcp://10.0.0.2:9901",
            "remedy": "openDevices",
        })
    );
    let local = connect_to(json!({ "endpoint": "unix:///tmp/r.sock" }), &runtime);
    assert_eq!(
        local["failure"]["message"],
        "Local runtime is stopped. Start it to connect."
    );
    assert_eq!(local["failure"]["remedy"], "openDevices");
    assert_eq!(runtime.asked.get(), 0);
}

/// A credential refusal is a permission failure that says what to do: no token sent or a missing
/// one asks for a token, a rejected one asks to check it (specification 25 §6.4), and its remedy is
/// a token stored for the endpoint, told by the refusal's code (§5.1). Catches a rejected token
/// reported as missing, and a refused token offered no Set auth token.
#[test]
fn credential_refusals() {
    let endpoint = "tcp://10.0.0.2:9901";
    let missing = told(
        true,
        refused(Some(AuthFailure::Missing), Some("missing_auth_token")),
    );
    let answer = connect_to(json!({ "endpoint": endpoint, "authToken": "t" }), &missing);
    assert_eq!(answer["failure"]["kind"], "workspace_permission");
    assert_eq!(
        answer["failure"]["message"],
        "No auth token provided — this runtime requires one."
    );
    assert_eq!(answer["failure"]["remedy"], "setAuthToken");
    let rejected = told(
        true,
        refused(Some(AuthFailure::Rejected), Some("invalid_auth_token")),
    );
    let answer = connect_to(json!({ "endpoint": endpoint, "authToken": "t" }), &rejected);
    assert_eq!(
        answer["failure"]["message"],
        "Auth token rejected — check it and try again."
    );
    assert_eq!(answer["failure"]["remedy"], "setAuthToken");
    let tokenless = connect_to(json!({ "endpoint": endpoint }), &rejected);
    assert_eq!(
        tokenless["failure"]["message"],
        "No auth token provided — this runtime requires one."
    );
    assert_eq!(tokenless["failure"]["endpoint"], endpoint);
    assert_eq!(tokenless["failure"]["remedy"], "setAuthToken");
}

/// Any other failed `status` is a stale runtime that names the failure. A runtime that refuses the
/// request, or whose answer does not read, did answer, so it has no remedy; one that does not answer
/// is not reachable, so its remedy is Devices & Connections (specification 25 §5.1). Catches a
/// refusal without its code in the message, a refusal offered Devices & Connections as if the
/// runtime were not reachable, and a request that timed out offered nothing.
#[test]
fn a_failed_status() {
    let endpoint = "tcp://10.0.0.2:9901";
    let answer = connect_to(
        json!({ "endpoint": endpoint }),
        &told(true, refused(None, Some("busy"))),
    );
    assert_eq!(
        answer["failure"],
        json!({
            "kind": "stale_runtime",
            "message": "Runtime status check failed: busy: refused",
            "endpoint": endpoint,
        })
    );
    let broken = connect_to(
        json!({ "endpoint": endpoint }),
        &told(
            true,
            Outcome::Transport("control request timeout".to_owned()),
        ),
    );
    assert_eq!(
        broken["failure"]["message"],
        "Runtime status check failed: control request timeout"
    );
    assert_eq!(broken["failure"]["remedy"], "openDevices");
    let unreadable = connect_to(
        json!({ "endpoint": endpoint }),
        &told(true, Outcome::Malformed("expected value".to_owned())),
    );
    assert_eq!(
        unreadable["failure"],
        json!({
            "kind": "stale_runtime",
            "message": "Runtime status check failed: expected value",
            "endpoint": endpoint,
        })
    );
}

/// A runtime that answers but keeps debugging disabled, at the top of its status or in its
/// `control_status`, is the target without a session, with the name Connect was given; one that
/// allows debugging is attached under the target's label, else its address. Catches a
/// debug-disabled runtime reported as a failed Connect, which leaves the previous target selected,
/// and the name Connect was given lost without a session.
#[test]
fn debugging_disabled_and_attach() {
    let endpoint = "tcp://10.0.0.2:9901";
    for status in [
        json!({ "debug_enabled": false }),
        json!({ "control_status": { "debug_enabled": false } }),
    ] {
        let answer = connect_to(
            json!({ "endpoint": endpoint }),
            &told(true, Outcome::Result(status)),
        );
        assert_eq!(answer["outcome"], "debugDisabled");
        assert_eq!(
            answer["failure"],
            json!({ "kind": "debug_disabled", "message": DEBUG_DISABLED, "endpoint": endpoint })
        );
    }
    // The name Connect was given stays with the runtime that has no session (§6.9).
    let named = connect_to(
        json!({ "endpoint": endpoint, "targetLabel": " Cpu " }),
        &told(true, Outcome::Result(json!({ "debug_enabled": false }))),
    );
    assert_eq!(
        named["failure"],
        json!({
            "kind": "debug_disabled",
            "message": DEBUG_DISABLED,
            "endpoint": endpoint,
            "label": "Cpu",
        })
    );
    let attach = connect_to(
        json!({ "endpoint": endpoint, "targetLabel": "Line 1" }),
        &told(true, Outcome::Result(json!({ "debug_enabled": true }))),
    );
    assert_eq!(
        attach,
        json!({ "ok": true, "outcome": "attach", "sessionName": "truST Remote (Line 1)" })
    );
    let unnamed = connect_to(
        json!({ "endpoint": endpoint }),
        &told(true, Outcome::Result(json!({}))),
    );
    assert_eq!(unnamed["sessionName"], "truST Remote (10.0.0.2:9901)");
}

/// The kind of a lifecycle failure from its text, with the extension's message. Catches a missing
/// executable shown as the operating system's code, and a reason that is replaced by a guess because
/// one of its words also occurs in another failure.
#[test]
fn a_failure_keeps_its_reason() {
    for (detail, kind, message) in [
        (
            "spawn /opt/trust/bin/trust-debug ENOENT",
            "missing_binary",
            "trust-debug was not found.",
        ),
        (
            "EADDRINUSE: address already in use",
            "port_conflict",
            "The runtime port is already in use.",
        ),
        (
            "EACCES: permission denied, open '/plant/line/.trust-runtime/retain.bin'",
            "workspace_permission",
            "This computer refused the access: EACCES: permission denied, open \
             '/plant/line/.trust-runtime/retain.bin'",
        ),
        (
            "The PROGRAM type Main was not found in this workspace.",
            "failed_spawn",
            "The PROGRAM type Main was not found in this workspace.",
        ),
        (
            "The Simulator did not start in time.",
            "failed_spawn",
            "The Simulator did not start in time.",
        ),
        (
            "something else broke",
            "failed_spawn",
            "something else broke",
        ),
        ("", "failed_spawn", "Runtime failed to start."),
    ] {
        let failure = answer(&ServerState::new(), "failure", json!({ "detail": detail }))
            .expect("an answer")["failure"]
            .clone();
        assert_eq!(failure["kind"], kind, "{detail}");
        assert_eq!(failure["message"], message, "{detail}");
        assert_eq!(failure["detail"], detail);
    }
}

/// The failure of Live Values' I/O state request, `failure` with `request: "ioState"`.
fn io_state_failure(detail: Option<&str>) -> Value {
    let mut argument = json!({ "request": "ioState" });
    if let Some(detail) = detail {
        argument["detail"] = json!(detail);
    }
    answer(&ServerState::new(), "failure", argument).expect("an answer")["failure"].clone()
}

/// No session to ask, or a session that is gone, is `no_session` (specification 25 §4.4): VS
/// Code's `Canceled` (one `l`) for the requests of a session that ends, `No debugger available`,
/// `Can not send 'stIoState'` however quoted and spaced, the extension's own text, and the debug
/// adapter's answer without a runtime. Catches the request of a session that ended told as a lost
/// connection, and the adapter's raw no-session answer shown to the user.
#[test]
fn an_io_state_request_without_a_session() {
    assert_eq!(
        io_state_failure(None),
        json!({ "kind": "no_session", "message": "No active Structured Text debug session." })
    );
    for detail in [
        "Canceled",
        "canceled",
        "No debugger available found. Can not send 'stIoState'.",
        "can  not send \"stIoState\"",
        "No active Structured Text debug session.",
        "no program runs: launch or attach first",
    ] {
        assert_eq!(
            io_state_failure(Some(detail)),
            json!({
                "kind": "no_session",
                "message": "No active Structured Text debug session.",
                "detail": detail,
            }),
            "{detail}"
        );
    }
}

/// A connection that failed under the request is `connection_lost`, with what Live Values says
/// (specification 25 §4.4): a timeout, a socket, a reset, refused or broken connection, and a
/// connection `cancelled` (two `l`), closed, terminated or not connected. Catches a timed-out read
/// told as a start that a stale runtime blocked, which kept the old values on screen.
#[test]
fn an_io_state_request_whose_connection_failed() {
    for detail in [
        "I/O state request timed out.",
        "socket hang up",
        "read ECONNRESET",
        "connect ECONNREFUSED 127.0.0.1:18085",
        "write EPIPE",
        "Request cancelled",
        "runtime connection closed",
        "debug session terminated",
        "attach session is not connected",
        "runtime disconnected",
        "control request timeout",
    ] {
        assert_eq!(
            io_state_failure(Some(detail)),
            json!({
                "kind": "connection_lost",
                "message": "Live Values lost connection to the runtime. Restart or reconnect the runtime, then retry.",
                "detail": detail,
            }),
            "{detail}"
        );
    }
}

/// Any other failure is `request_failed` and names its own text (specification 25 §4.4); a request
/// other than the I/O state's is refused. Catches a refused read told that the workspace is not
/// writable, and a missing runtime binary named for a read that never starts one.
#[test]
fn an_io_state_request_that_failed_otherwise() {
    for (detail, message) in [
        (
            "permission denied",
            "I/O state request failed: permission denied",
        ),
        (
            "  trust-runtime answered an unknown I/O address  ",
            "I/O state request failed: trust-runtime answered an unknown I/O address",
        ),
        ("", "I/O state request failed."),
    ] {
        assert_eq!(
            io_state_failure(Some(detail)),
            json!({ "kind": "request_failed", "message": message, "detail": detail }),
            "{detail}"
        );
    }
    assert_eq!(
        answer(
            &ServerState::new(),
            "failure",
            json!({ "request": "stIoWrite", "detail": "x" })
        ),
        Err("A failure is read for a start or for the request ioState, not stIoWrite.".to_owned())
    );
}

// Catches a simulator Start whose debug session ended while it settled told as another failure,
// or its words kept in the extension (specification 25 §5.10).
#[test]
fn a_simulator_start_whose_session_ended() {
    assert_eq!(
        answer(
            &ServerState::new(),
            "failure",
            json!({ "sessionEnded": true })
        ),
        Ok(json!({
            "ok": true,
            "failure": {
                "kind": "failed_spawn",
                "message": "Simulator stopped during startup. Check the runtime port or target settings."
            }
        }))
    );
    // Without it, a start's failure is read from its text, as before.
    assert_eq!(
        answer(
            &ServerState::new(),
            "failure",
            json!({ "sessionEnded": false })
        ),
        Ok(json!({
            "ok": true,
            "failure": { "kind": "failed_spawn", "message": "Runtime failed to start.", "detail": "" }
        }))
    );
    assert_eq!(
        answer(
            &ServerState::new(),
            "failure",
            json!({ "sessionEnded": true, "request": "ioState" })
        ),
        Err(
            "A session that ended is a start's failure, not one of the request ioState.".to_owned()
        )
    );
}

#[test]
fn attach_requires_current_controller() {
    // Catches an explicit debug attach from a stale bar attaching to a replaced or changed
    // controller, or replacing the engineering connection and its pending state.
    let state = ServerState::new();
    let endpoint = "tcp://10.0.0.2:9901";
    let status = json!({
        "runtime_id": "runtime-2",
        "state": "running",
        "debug_enabled": true,
        "debug_hold": null,
    });
    let runtime = told(true, Outcome::Result(status.clone()));
    let first = connect_in(
        &state,
        json!({ "endpoint": endpoint, "authToken": "line-token" }),
        &runtime,
    );
    assert_eq!(first["outcome"], "attach");
    let kept = state
        .controller
        .connection
        .read()
        .clone()
        .expect("the connection");
    let pending_id = state
        .controller
        .transition(kept.id, Some(Pending::Starting))
        .expect("the same connection");
    let pending = state
        .controller
        .connection
        .read()
        .clone()
        .expect("the connection");
    assert_eq!(pending.id, pending_id);
    let expected = json!({
        "connected": true,
        "connectionId": pending.id,
        "runtimeId": "runtime-2",
        "state": "running",
        "held": false,
        "installed": null,
    });
    let attached = connect_in(
        &state,
        json!({ "endpoint": endpoint, "authToken": "line-token", "expected": expected.clone() }),
        &runtime,
    );
    assert_eq!(attached["outcome"], "attach");
    assert_eq!(
        state.controller.connection.read().clone(),
        Some(pending.clone())
    );
    let rejected = |arguments: Value, runtime: &Told| {
        let args: ConnectArgs = serde_json::from_value(arguments).expect("the arguments");
        connect(&state, &args, runtime)
    };
    let mut different_endpoint = expected.clone();
    different_endpoint["connectionId"] = json!(pending.id);
    assert_eq!(
        rejected(
            json!({
                "endpoint": "tcp://10.0.0.4:9901",
                "expected": different_endpoint,
            }),
            &runtime,
        )
        .unwrap_err(),
        texts::CHANGED
    );
    let mut wrong_id = expected.clone();
    wrong_id["connectionId"] = json!(pending.id + 1);
    assert_eq!(
        rejected(
            json!({ "endpoint": endpoint, "expected": wrong_id }),
            &runtime
        )
        .unwrap_err(),
        texts::CHANGED
    );
    let mut wrong_runtime = expected.clone();
    wrong_runtime["runtimeId"] = json!("runtime-9");
    assert_eq!(
        rejected(
            json!({ "endpoint": endpoint, "expected": wrong_runtime }),
            &runtime,
        )
        .unwrap_err(),
        texts::CHANGED
    );
    let mut wrong_hold = expected.clone();
    wrong_hold["held"] = json!(true);
    assert_eq!(
        rejected(
            json!({ "endpoint": endpoint, "expected": wrong_hold }),
            &runtime
        )
        .unwrap_err(),
        texts::CHANGED
    );
    let mut wrong_state = expected.clone();
    wrong_state["state"] = json!("stopped");
    assert_eq!(
        rejected(
            json!({ "endpoint": endpoint, "expected": wrong_state }),
            &runtime
        )
        .unwrap_err(),
        texts::CHANGED
    );
    let mut changed_status = status.clone();
    changed_status["runtime_id"] = json!("runtime-9");
    assert_eq!(
        rejected(
            json!({ "endpoint": endpoint, "expected": expected.clone() }),
            &told(true, Outcome::Result(changed_status)),
        )
        .unwrap_err(),
        texts::CHANGED
    );
    let mut changed_status = status.clone();
    changed_status["debug_hold"] = json!({ "reason": "breakpoint" });
    assert_eq!(
        rejected(
            json!({ "endpoint": endpoint, "expected": expected.clone() }),
            &told(true, Outcome::Result(changed_status)),
        )
        .unwrap_err(),
        texts::CHANGED
    );
    let mut changed_status = status;
    changed_status["state"] = json!("stopped");
    assert_eq!(
        rejected(
            json!({ "endpoint": endpoint, "expected": expected.clone() }),
            &told(true, Outcome::Result(changed_status)),
        )
        .unwrap_err(),
        texts::CHANGED
    );
    assert_eq!(
        state.controller.connection.read().clone(),
        Some(pending.clone())
    );
    let empty = ServerState::new();
    let args: ConnectArgs =
        serde_json::from_value(json!({ "endpoint": endpoint, "expected": expected }))
            .expect("the arguments");
    assert_eq!(
        connect(&empty, &args, &runtime).unwrap_err(),
        texts::CHANGED
    );
    assert!(empty.controller.connection.read().is_none());
}
