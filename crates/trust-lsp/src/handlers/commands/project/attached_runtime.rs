//! The runtime that a debug session attached to (specification 25 §6.8): the extension names the
//! session, its workspace folder and the endpoint it attached to, and the session with `endpoint:
//! null` when it ends. The server keeps it for the inline values of the folder's
//! documents ([`crate::state::simulator_controls::attached_runtimes`]). No token crosses: the server
//! finds the token of the folder's own runtime itself (specification 14 §7.1.2).

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{json, Value};
use trust_runtime_client::ControlEndpoint;

use super::decode;
use crate::state::ServerState;

#[derive(Deserialize)]
struct Args {
    /// The session's workspace folder, `None` for a session without one.
    #[serde(default)]
    folder: Option<PathBuf>,
    /// The session's identity, which keeps two sessions of one folder apart.
    session: String,
    /// The endpoint the session attached to, `None` when it ended.
    #[serde(default)]
    endpoint: Option<String>,
}

/// `{ ok: true }` once the endpoint that the session `session` of `folder` attached to, or the
/// session's end, is kept. An endpoint that is not a control endpoint is refused, and so is a
/// blank session.
pub(super) fn answer(state: &ServerState, argument: Value) -> Result<Value, String> {
    let Args {
        folder,
        session,
        endpoint,
    } = decode(argument)?;
    if session.trim().is_empty() {
        return Err("trust-lsp.attachedRuntime names no session.".to_owned());
    }
    let endpoint = endpoint
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    if let Some(text) = &endpoint
        && !is_control_endpoint(text)
    {
        return Err(format!(
            "{text} is not a control endpoint (tcp:// or tls:// with a host and a port, serial:// \
             with a port, or unix:// with a path)"
        ));
    }
    state
        .simulator_controls()
        .attached()
        .record(folder, session.trim(), endpoint);
    Ok(json!({ "ok": true }))
}

/// Whether `text` names an endpoint that the one control client reaches (specification 11, 6.8.0a
/// and 6.8.0b): an endpoint that the runtime reads, a relative `unix://` path included; a `tcp://`
/// or `tls://` endpoint with a host and a port, a host name included; or a `serial://` port.
fn is_control_endpoint(text: &str) -> bool {
    if trust_runtime::control::ControlEndpoint::parse(text).is_ok() {
        return true;
    }
    match ControlEndpoint::parse(text) {
        Some(endpoint @ (ControlEndpoint::Tcp(_) | ControlEndpoint::Tls(_))) => {
            endpoint.host_and_port().is_some()
        }
        Some(ControlEndpoint::Serial(port)) => !port.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "attached_runtime_tests.rs"]
mod tests;
