//! What Live Values says when it has no session to read (specification 25 §4.4). A selected online
//! runtime that the lifecycle does not name connected is told to Connect, or, when that runtime
//! answered Connect but keeps debugging disabled, why it has no session, with the state `Debugging
//! disabled`; one that the controller bar is connected to is told to Debug, since a connection is
//! not a debug session (§6.1), unless it said at Connect that it keeps debugging disabled. Every
//! other target, the Simulator among them, is told to Start.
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
/// What Live Values says of a runtime that the controller bar is connected to, without a session.
const DEBUG: &str = "Debug the connected runtime to see live values.";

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
    let connection = state
        .controller
        .connection
        .read()
        .clone()
        .filter(|connection| online && endpoint.as_deref() == Some(connection.endpoint.as_str()));
    // A runtime that said at Connect that it keeps debugging disabled has no session to give.
    let debug_disabled = debug_disabled
        || connection
            .as_ref()
            .is_some_and(|connection| connection.debug_disabled);
    let bar_connected = connection.is_some();
    let message = if debug_disabled {
        DEBUG_DISABLED
    } else if bar_connected {
        DEBUG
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
