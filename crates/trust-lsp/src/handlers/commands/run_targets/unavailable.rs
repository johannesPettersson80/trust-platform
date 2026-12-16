//! What Live Values says when it has no session to read (specification 25 §4.4). A selected online
//! runtime that the lifecycle does not name connected is told to Connect, or, when that runtime
//! answered Connect but keeps debugging disabled, why it has no session, with the state `Debugging
//! disabled`. One that the controller bar is connected to needs no session: Live Values reads it
//! over the window's connection (§4.1), which needs no debugging either, so until its values
//! arrive it is waiting for them. Every other target, the Simulator among them, is told to Start.
//!
//! - `unavailable` `{ snapshot }`, the lifecycle snapshot of `selection`, or that of a debug session
//!   that just ended: `{ ok: true, message, debugDisabled }`.

use serde::Deserialize;
use serde_json::{json, Value};

use super::connect::DEBUG_DISABLED;
use super::selection::{debugging_disabled, Snapshot};
use super::{decode, non_blank};
use crate::state::ServerState;

/// What Live Values says of a target without a session that the user starts.
const START: &str = "Start the runtime to see live values.";
/// What Live Values says of an online runtime without a session.
const CONNECT: &str = "Connect to the selected runtime to see live values.";
/// What Live Values says of a runtime that the controller bar is connected to, until its values
/// arrive over the connection.
const WAITING: &str = "Waiting for the connected runtime's values.";

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    snapshot: Snapshot,
}

/// `{ ok: true, message, debugDisabled }` for `argument`.
pub(super) fn answer(state: &ServerState, argument: Value) -> Result<Value, String> {
    let args: Args = decode(argument)?;
    let snapshot = &args.snapshot;
    let online = snapshot.runtime_mode == "online" && snapshot.runtime_state != "connected";
    let debug_disabled = online && debugging_disabled(snapshot);
    // The settings name no endpoint while they follow the project's own runtime.
    let endpoint = non_blank(Some(snapshot.endpoint.as_str()))
        .or_else(|| non_blank(Some(snapshot.project_endpoint.as_str())));
    let bar_connected = state
        .controller
        .connection
        .read()
        .as_ref()
        .is_some_and(|connection| {
            online && endpoint.as_deref() == Some(connection.endpoint.as_str())
        });
    // Live Values reads the connected runtime without debugging, so its setting does not apply.
    let debug_disabled = debug_disabled && !bar_connected;
    let message = if bar_connected {
        WAITING
    } else if debug_disabled {
        DEBUG_DISABLED
    } else if online {
        CONNECT
    } else {
        START
    };
    Ok(json!({ "ok": true, "message": message, "debugDisabled": debug_disabled }))
}

#[cfg(test)]
#[path = "unavailable_tests.rs"]
mod tests;
