//! A Connect, and the kind of a lifecycle failure (specification 25 §4.4, §5.1, §5.10 and §6.4).
//!
//! - `connect` `{ endpoint, authToken?, problem?, targetLabel? }`: Connect changes nothing until it
//!   succeeds. The runtime must accept a connection at its endpoint and answer `status` with the
//!   endpoint's token; then the extension attaches, or, when the runtime keeps debugging disabled,
//!   selects it without a session. The answer is `{ ok: true, outcome: "attach", sessionName }`,
//!   `{ ok: true, outcome: "debugDisabled", failure }` or `{ ok: true, outcome: "failed", failure }`,
//!   a failure naming its kind, its message, the endpoint it belongs to and, when the extension
//!   offers one, its `remedy`: `openDevices` when the runtime accepts no connection or its `status`
//!   request gets no answer, `setAuthToken` when it refuses a missing or rejected token by its code.
//!   The failure of a runtime that keeps debugging disabled also carries the name Connect was given
//!   (`label`), which names that runtime while it has no session (§6.9).
//!   `problem` is trust-runtime's reason why the workspace's own runtime has no endpoint now
//!   (specification 11 §6.8.0a).
//! - `failure` `{ detail }`: the failure that the text `detail` of a start, a stop or an attach
//!   tells, with the message the extension shows: that text, or a sentence for an error code of the
//!   operating system.
//! - `failure` `{ request: "ioState", detail? }`: the kind of a failed I/O state request of Live
//!   Values (§4.4), `detail` its text, none when there is no session to ask: no session, a lost
//!   connection, else a failed request.
//! - `failure` `{ sessionEnded: true }`: a simulator Start whose debug session ended while the
//!   extension watched it settle, a failed start (§5.10).

use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Map, Value};
use trust_devices::texts::controller as texts;
use trust_runtime_client::AuthFailure;

use super::super::runtime_controller::keep;
use super::endpoint::sentence_label;
use super::request::{reachable, send, Outcome};
use super::{decode, non_blank};
use crate::state::ServerState;

/// The wait of Connect's `status` request.
const STATUS_TIMEOUT: Duration = Duration::from_millis(1000);
/// The wait of Connect's probe.
const PROBE_TIMEOUT: Duration = Duration::from_millis(400);
/// A start whose port another program holds.
pub(in crate::handlers::commands) const PORT_IN_USE: &str = "The runtime port is already in use.";
/// The remedy of a runtime that does not answer: Devices & Connections, to start or diagnose it.
pub(in crate::handlers::commands) const OPEN_DEVICES: &str = "openDevices";
/// The remedy of a runtime that refuses the token: a token stored for its endpoint.
const SET_AUTH_TOKEN: &str = "setAuthToken";
/// What Live Values and the graph say of a runtime that keeps debugging disabled.
pub(super) const DEBUG_DISABLED: &str = "Remote debugging is disabled for this runtime. Set debug_enabled = true under [runtime.control] in its runtime.toml, restart the runtime, then connect again.";
/// The request whose failure `failure` reads as Live Values' I/O state request.
const IO_STATE: &str = "ioState";
/// The message of an I/O state request with no session to ask, or whose session is gone.
const NO_SESSION: &str = "No active Structured Text debug session.";
/// What Live Values says when the connection under its I/O state request failed.
pub(in crate::handlers::commands) const CONNECTION_LOST: &str =
    "Live Values lost connection to the runtime. Restart or reconnect the runtime, then retry.";
/// What a simulator Start says when its debug session ends while it settles.
pub(super) const SIMULATOR_STOPPED: &str =
    "Simulator stopped during startup. Check the runtime port or target settings.";
/// The words of a connection that failed under an I/O state request, in lower case.
const TRANSPORT_WORDS: [&str; 14] = [
    "cancelled",
    "connection",
    "socket",
    "econnreset",
    "econnrefused",
    "epipe",
    "closed",
    "terminated",
    "timeout",
    "time out",
    "timed out",
    "timedout",
    "not connected",
    "disconnected",
];

/// What a Connect is given: the endpoint and its token, trust-runtime's reason why the
/// workspace's own runtime has no endpoint, and the name to give the runtime.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::handlers::commands) struct ConnectArgs {
    #[serde(default)]
    pub(in crate::handlers::commands) endpoint: Option<String>,
    #[serde(default)]
    pub(in crate::handlers::commands) project_endpoint: Option<String>,
    #[serde(default)]
    pub(in crate::handlers::commands) project_auth_token: Option<String>,
    #[serde(default)]
    pub(in crate::handlers::commands) auth_token: Option<String>,
    #[serde(default)]
    problem: Option<String>,
    #[serde(default)]
    pub(in crate::handlers::commands) target_label: Option<String>,
    #[serde(default)]
    pub(in crate::handlers::commands) expected: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FailureArgs {
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    request: Option<String>,
    #[serde(default)]
    session_ended: bool,
}

/// The answer of the action `action`.
pub(super) fn answer(state: &ServerState, action: &str, argument: Value) -> Result<Value, String> {
    if action == "failure" {
        let args: FailureArgs = decode(argument)?;
        if args.session_ended {
            if let Some(request) = args.request {
                return Err(format!(
                    "A session that ended is a start's failure, not one of the request {request}."
                ));
            }
            let failure = failure_json("failed_spawn", SIMULATOR_STOPPED, None, None);
            return Ok(json!({ "ok": true, "failure": failure }));
        }
        let failure = match args.request.as_deref() {
            None => classify(args.detail.as_deref().unwrap_or_default()),
            Some(IO_STATE) => io_state_failure(args.detail.as_deref()),
            Some(other) => {
                return Err(format!(
                    "A failure is read for a start or for the request {IO_STATE}, not {other}."
                ))
            }
        };
        return Ok(json!({ "ok": true, "failure": failure }));
    }
    let args: ConnectArgs = decode(argument)?;
    connect(state, &args, &Network)
}

/// The runtime a Connect asks: the network, or a test's stand-in.
pub(in crate::handlers::commands) trait Contact {
    /// Whether `endpoint` accepts a connection.
    fn reachable(&self, endpoint: &str) -> bool;
    /// The `status` request at `endpoint` with `token`.
    fn status(&self, endpoint: &str, token: Option<&str>) -> Outcome;
}

/// The network, which a Connect asks outside the tests.
pub(in crate::handlers::commands) struct Network;

impl Contact for Network {
    fn reachable(&self, endpoint: &str) -> bool {
        let answer = reachable(endpoint, PROBE_TIMEOUT);
        super::live_values::remember_probe(endpoint, answer);
        answer
    }

    fn status(&self, endpoint: &str, token: Option<&str>) -> Outcome {
        send(endpoint, token, "status", None, STATUS_TIMEOUT)
    }
}

/// Report the runtime's debug capability separately from a successful connection.
pub(in crate::handlers::commands) fn debug_notice(endpoint: &str, label: Option<&str>) -> Value {
    let mut notice = failure_json("debug_disabled", DEBUG_DISABLED, None, Some(endpoint));
    if let Some(label) = non_blank(label) {
        notice["label"] = json!(label);
    }
    notice
}

fn connect(
    state: &ServerState,
    args: &ConnectArgs,
    contact: &dyn Contact,
) -> Result<Value, String> {
    let (endpoint, status) = match authenticate(args, contact) {
        Ok(answered) => answered,
        Err(failed) => return Ok(failed),
    };
    let expected_id = args
        .expected
        .get("connectionId")
        .filter(|value| !value.is_null());
    if let Some(expected_id) = expected_id {
        let current = state.controller.connection.read().clone();
        let Some(connection) = current else {
            return Err(texts::CHANGED.to_owned());
        };
        let runtime_id = status["runtime_id"]
            .as_str()
            .map(str::trim)
            .unwrap_or_default();
        let expected_runtime = args
            .expected
            .get("runtimeId")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let held = !status["debug_hold"].is_null();
        let matches = expected_id.as_u64() == Some(connection.id)
            && connection.endpoint == endpoint
            && runtime_id == connection.runtime_id
            && runtime_id == expected_runtime
            && args.expected.get("state") == Some(&status["state"])
            && args.expected.get("held").and_then(Value::as_bool) == Some(held);
        if !matches {
            return Err(texts::CHANGED.to_owned());
        }
        // A validated attach keeps the engineering connection and its pending state.
    } else {
        // A runtime that answered is the window's connection, as the controller bar's Connect makes
        // it, whether or not a debug session attaches (§6.1).
        keep(state, &endpoint, &status, args.auth_token.as_deref());
    }
    let target_label = non_blank(args.target_label.as_deref());
    if debug_disabled(&status) {
        // The runtime answered, so it is the target; Live Values says why it has no session. The
        // name Connect was given names it while it has no session (§6.9).
        let failure = debug_notice(&endpoint, target_label.as_deref());
        return Ok(json!({ "ok": true, "outcome": "debugDisabled", "failure": failure }));
    }
    let label = target_label.unwrap_or_else(|| sentence_label(&endpoint));
    Ok(json!({
        "ok": true,
        "outcome": "attach",
        "sessionName": format!("truST Remote ({label})"),
    }))
}

/// Checks that the runtime at the Connect's endpoint accepts a connection and answers `status`
/// with the endpoint's token: the endpoint and that `status`, or the answer of the failed Connect,
/// with its kind, message and remedy. It changes nothing on the runtime.
pub(in crate::handlers::commands) fn authenticate(
    args: &ConnectArgs,
    contact: &dyn Contact,
) -> Result<(String, Value), Value> {
    let endpoint = args
        .endpoint
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_owned();
    if endpoint.is_empty() {
        // The workspace's runtime that trust-runtime reports as not running is stale, not unset.
        let failure = match non_blank(args.problem.as_deref()) {
            Some(problem) => failure_json("stale_runtime", &problem, None, None),
            None => failure_json("failed_spawn", "Runtime endpoint not set.", None, None),
        };
        return Err(json!({ "ok": true, "outcome": "failed", "failure": failure }));
    }
    let failed = |kind: &str, message: String, detail: Option<&str>, remedy: Option<&str>| {
        let mut failure = failure_json(kind, &message, detail, Some(&endpoint));
        if let Some(remedy) = remedy {
            failure["remedy"] = json!(remedy);
        }
        json!({ "ok": true, "outcome": "failed", "failure": failure })
    };
    if !contact.reachable(&endpoint) {
        return Err(failed(
            "stale_runtime",
            not_reachable(&endpoint),
            Some(&endpoint),
            Some(OPEN_DEVICES),
        ));
    }
    let token = non_blank(args.auth_token.as_deref());
    let status = match contact.status(&endpoint, token.as_deref()) {
        Outcome::Result(status) => status,
        Outcome::Refused {
            auth: Some(auth), ..
        } => {
            let message = if auth == AuthFailure::Missing || token.is_none() {
                "No auth token provided — this runtime requires one."
            } else {
                "Auth token rejected — check it and try again."
            };
            return Err(failed(
                "workspace_permission",
                message.to_owned(),
                None,
                Some(SET_AUTH_TOKEN),
            ));
        }
        Outcome::Refused { error, code, .. } => {
            let text = code.map_or(error.clone(), |code| format!("{code}: {error}"));
            return Err(failed(
                "stale_runtime",
                format!("Runtime status check failed: {text}"),
                None,
                None,
            ));
        }
        // A runtime that does not answer is not reachable; one whose answer does not read did answer.
        Outcome::Transport(error) => {
            return Err(failed(
                "stale_runtime",
                format!("Runtime status check failed: {error}"),
                None,
                Some(OPEN_DEVICES),
            ));
        }
        Outcome::Malformed(error) => {
            return Err(failed(
                "stale_runtime",
                format!("Runtime status check failed: {error}"),
                None,
                None,
            ));
        }
    };
    Ok((endpoint, status))
}

/// A failure: its kind and message, and the text it was read from and the endpoint it belongs to
/// when there are such.
pub(in crate::handlers::commands) fn failure_json(
    kind: &str,
    message: &str,
    detail: Option<&str>,
    endpoint: Option<&str>,
) -> Value {
    let mut failure = Map::new();
    failure.insert("kind".into(), json!(kind));
    failure.insert("message".into(), json!(message));
    if let Some(detail) = detail {
        failure.insert("detail".into(), json!(detail));
    }
    if let Some(endpoint) = endpoint {
        failure.insert("endpoint".into(), json!(endpoint));
    }
    Value::Object(failure)
}

/// Whether the `status` answer says that the runtime keeps debugging disabled: `debug_enabled`
/// false at its top or in its `control_status`.
pub(in crate::handlers::commands) fn debug_disabled(status: &Value) -> bool {
    status.get("debug_enabled").and_then(Value::as_bool) == Some(false)
        || status
            .get("control_status")
            .and_then(|control| control.get("debug_enabled"))
            .and_then(Value::as_bool)
            == Some(false)
}

/// The message of a runtime that accepts no connection: a stopped local runtime for a Unix socket,
/// else the runtime not reachable at its address.
fn not_reachable(endpoint: &str) -> String {
    if endpoint.trim().starts_with("unix://") {
        return "Local runtime is stopped. Start it to connect.".to_owned();
    }
    format!("Runtime is not reachable at {}.", sentence_label(endpoint))
}

/// The failure of a start that `detail` tells. Its words are what the user reads: only the codes of
/// the operating system, which no user knows, become a sentence. Nothing is read into the other
/// words, as a guess from them would hide the reason (specification 25 §5.10).
pub(super) fn classify(detail: &str) -> Value {
    let detail = detail.trim();
    let names = |code: &str| {
        detail
            .split(|letter: char| !letter.is_ascii_alphanumeric())
            .any(|word| word == code)
    };
    let (kind, message) = if names("ENOENT") {
        let program = detail
            .strip_prefix("spawn ")
            .and_then(|rest| rest.strip_suffix(" ENOENT"))
            .map_or("truST's runtime", |program| {
                program.rsplit(['/', '\\']).next().unwrap_or(program)
            });
        ("missing_binary", format!("{program} was not found."))
    } else if names("EADDRINUSE") || detail == PORT_IN_USE {
        ("port_conflict", PORT_IN_USE.to_owned())
    } else if names("EACCES") || names("EPERM") || names("EROFS") {
        (
            "workspace_permission",
            format!("This computer refused the access: {detail}"),
        )
    } else if detail.is_empty() {
        ("failed_spawn", "Runtime failed to start.".to_owned())
    } else {
        ("failed_spawn", detail.to_owned())
    };
    failure_json(kind, &message, Some(detail), None)
}

/// The kind of a failed I/O state request of Live Values from its text `detail`, none when there
/// was no session to ask (specification 25 §4.4). `no_session`: no session, or one that is gone,
/// which VS Code says as `No debugger available`, `Can not send 'stIoState'`, or `Canceled` (one
/// `l`) for the requests of a session that ends, and the debug adapter as `no program runs: launch
/// or attach first` (trust-debug's `NOT_CONNECTED`). `connection_lost`: the connection under the
/// request failed. `request_failed`: any other failure, with its text.
fn io_state_failure(detail: Option<&str>) -> Value {
    let Some(detail) = detail else {
        return failure_json("no_session", NO_SESSION, None, None);
    };
    // Lower case, without quotes and with single spaces, so that every quoting and spacing of the
    // request's name reads the same.
    let text = detail
        .to_lowercase()
        .replace(['\'', '"'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let (kind, message) = if text.starts_with("canceled")
        || text.contains("no active structured text debug session")
        || text.contains("no debugger available")
        || text.contains("can not send stiostate")
        || text.contains("no program runs")
    {
        ("no_session", NO_SESSION.to_owned())
    } else if TRANSPORT_WORDS.iter().any(|word| text.contains(word)) {
        ("connection_lost", CONNECTION_LOST.to_owned())
    } else if text.is_empty() {
        ("request_failed", "I/O state request failed.".to_owned())
    } else {
        (
            "request_failed",
            format!("I/O state request failed: {}", detail.trim()),
        )
    };
    failure_json(kind, &message, Some(detail), None)
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;
