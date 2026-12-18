//! Live Values over the window's connection (specification 25 §4.1). Without a debug session,
//! Live Values reads the I/O of the runtime that the window is connected to (§6.1), and writes,
//! forces and releases its values, with the token that Connect authenticated with, as CODESYS and
//! TwinCAT offer Write Values and Force Values after Login without a debugger. The runtime decides
//! by the token's role (specification 11 §6.9.5): `io.read` is the Viewer's, and `io.write`,
//! `io.force` and `io.unforce` the Engineer's, none of them a debug operation; a global's row
//! (`global:<name>`) is written with `set`, forced with `var.force` and released with
//! `var.unforce`, which need the debug surface as well.
//!
//! Live Values' target is the runtime that the runtime settings name online: at their endpoint,
//! or at the project's own runtime's when they name none (§4.4). The window reads it over its
//! connection when the connection has that endpoint.
//!
//! - `liveIo` `{ runtimeMode, endpoint, projectEndpoint }`: `{ ok: true, connected: false }` when
//!   the window is not connected to the target; else `{ ok: true, connected: true, state }`, the
//!   I/O state as Live Values shows it (`trust_runtime::io::live_rows`), or `{ ok: true, connected:
//!   true, failure }`, the failed read's kind and message: `connection_lost` when no answer came,
//!   `request_failed` with the runtime's refusal or with why its answer could not be read.
//! - `liveIoAct` `{ …the same, act, address, value? }`: `write`, `force` or `release` of the row at
//!   `address`, sent once: `{ ok: true }`, or `{ ok: false, error }`, the runtime's refusal or why
//!   nothing was sent.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use trust_runtime::io::live_rows::IoSnapshot;

use super::run_targets::connect::{failure_json, CONNECTION_LOST};
use super::run_targets::request::{send, Outcome};
use super::run_targets::{decode, non_blank};
use crate::state::ServerState;

/// How long a read or a write of Live Values waits for the runtime.
const TIMEOUT: Duration = Duration::from_secs(2);
/// The address prefix of a global's row.
const GLOBAL: &str = "global:";
/// Why a Live Values operation without a debug session sends nothing.
const NOT_CONNECTED: &str = "Connect to the selected runtime to write or force.";

/// Live Values' target, as the runtime settings name it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Target {
    #[serde(default)]
    runtime_mode: Option<String>,
    #[serde(default)]
    endpoint: Option<String>,
    #[serde(default)]
    project_endpoint: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActArgs {
    #[serde(flatten)]
    target: Target,
    act: String,
    address: String,
    #[serde(default)]
    value: Option<String>,
}

/// The endpoint and token of the window's connection when it is the connection to the runtime
/// that the settings name online (`mode`, `endpoint`, else `project_endpoint`); `None` in simulate
/// mode, whose Simulator runs under a debug session.
pub(super) fn window_connection(
    state: &ServerState,
    mode: Option<&str>,
    endpoint: Option<&str>,
    project_endpoint: Option<&str>,
) -> Option<(String, Option<String>)> {
    window_link(state, mode, endpoint, project_endpoint)
        .map(|connection| (connection.endpoint, connection.auth_token))
}

/// The same connection with its generation, for discarding late running-value replies.
pub(super) fn window_link(
    state: &ServerState,
    mode: Option<&str>,
    endpoint: Option<&str>,
    project_endpoint: Option<&str>,
) -> Option<crate::state::controller::Connection> {
    if mode != Some("online") {
        return None;
    }
    let target = non_blank(endpoint).or_else(|| non_blank(project_endpoint))?;
    let connection = state.controller.connection.read().clone()?;
    (connection.endpoint == target).then_some(connection)
}

/// The window's connection to `target`, if it has one.
fn connection_to(state: &ServerState, target: &Target) -> Option<(String, Option<String>)> {
    window_connection(
        state,
        target.runtime_mode.as_deref(),
        target.endpoint.as_deref(),
        target.project_endpoint.as_deref(),
    )
}

/// `liveIo`: the I/O state of the runtime the window is connected to.
pub(super) fn read(state: &ServerState, argument: Value) -> Result<Value, String> {
    let target: Target = decode(argument)?;
    let Some((endpoint, token)) = connection_to(state, &target) else {
        return Ok(json!({ "ok": true, "connected": false }));
    };
    Ok(read_at(&endpoint, token.as_deref()))
}

/// The `liveIo` answer of the runtime at `endpoint`, asked with `token`.
fn read_at(endpoint: &str, token: Option<&str>) -> Value {
    let failure = match send(endpoint, token, "io.read", None, TIMEOUT) {
        Outcome::Result(answer) => {
            return json!({
                "ok": true,
                "connected": true,
                "state": IoSnapshot::from_read(&answer).shown(),
            });
        }
        Outcome::Refused { error, .. } | Outcome::Malformed(error) => {
            let message = format!("I/O state request failed: {}", error.trim());
            failure_json("request_failed", &message, Some(&error), None)
        }
        Outcome::Transport(detail) => {
            failure_json("connection_lost", CONNECTION_LOST, Some(&detail), None)
        }
    };
    json!({ "ok": true, "connected": true, "failure": failure })
}

/// `liveIoAct`: a write, force or release on the runtime the window is connected to.
pub(super) fn act(state: &ServerState, argument: Value) -> Result<Value, String> {
    let args: ActArgs = decode(argument)?;
    let (kind, params) = request(&args.act, &args.address, args.value.as_deref())?;
    let Some((endpoint, token)) = connection_to(state, &args.target) else {
        return Ok(json!({ "ok": false, "error": NOT_CONNECTED }));
    };
    Ok(
        match send(&endpoint, token.as_deref(), kind, Some(params), TIMEOUT) {
            Outcome::Result(_) => json!({ "ok": true }),
            Outcome::Refused { error, .. }
            | Outcome::Transport(error)
            | Outcome::Malformed(error) => {
                json!({ "ok": false, "error": error.trim() })
            }
        },
    )
}

/// The control request of `act` on the row at `address` (specification 11 §6.8.1): the process
/// image's own request for a direct address, the variable's for a global. A write or a force
/// needs a value, as the debug adapter's requests do.
fn request(act: &str, address: &str, value: Option<&str>) -> Result<(&'static str, Value), String> {
    let address = address.trim();
    if address.is_empty() {
        return Err("Missing I/O address.".to_owned());
    }
    let global = address.strip_prefix(GLOBAL).filter(|name| !name.is_empty());
    let value = || value.ok_or_else(|| format!("Live Values needs a value to {act}."));
    Ok(match (act, global) {
        ("write", None) => ("io.write", json!({ "address": address, "value": value()? })),
        ("force", None) => ("io.force", json!({ "address": address, "value": value()? })),
        ("release", None) => ("io.unforce", json!({ "address": address })),
        ("write", Some(name)) => ("set", json!({ "target": name, "value": value()? })),
        ("force", Some(name)) => ("var.force", json!({ "target": name, "value": value()? })),
        ("release", Some(name)) => ("var.unforce", json!({ "target": name })),
        _ => return Err(format!("Live Values has no operation {act}.")),
    })
}

#[cfg(test)]
#[path = "live_io_tests.rs"]
mod tests;
