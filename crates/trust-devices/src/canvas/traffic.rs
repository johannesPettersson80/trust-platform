//! A socket block's traffic for Devices & Connections (`trust-lsp.devicesTraffic`, specification 25
//! §5.15; specification 49 §8 item 3): the rows of a part of `comm.traffic`, a capture saved to
//! the file the user chose, and the name such a file has by default. The server writes the capture
//! itself, so its bytes never cross the language server's channel.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};
use trust_runtime_client::{traffic, ControlClient};

use super::act::LiveRuntime;
use crate::actions::write;
use crate::engine::ReplyError;
use crate::texts::graph as texts;

/// The wait for each of the runtime's answers.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);

/// The request of `trust-lsp.devicesTraffic`.
#[derive(Debug, Clone, Deserialize)]
pub struct CanvasTrafficRequest {
    /// What to do.
    pub action: TrafficAction,
    /// The block's link, as `comm.traffic` names it (`tcp:Main.Scale`).
    #[serde(default)]
    pub link: String,
    /// For `read`, the piece to follow on from; none to start from the oldest piece.
    #[serde(default)]
    pub after: Option<u64>,
    /// For `capture`, the file to write, an absolute path.
    #[serde(default)]
    pub file: Option<PathBuf>,
    /// The runtime whose program has the block.
    #[serde(default)]
    pub runtime: Option<LiveRuntime>,
}

/// The actions of `trust-lsp.devicesTraffic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrafficAction {
    /// The traffic after a piece, as rows, as much as the runtime keeps of one block.
    Read,
    /// A capture of the traffic, saved to a file.
    Capture,
    /// The name a capture's file has by default.
    Name,
}

/// Performs `request` and answers its result (specification 25 §5.15).
///
/// # Errors
///
/// No runtime to ask, a runtime that cannot be reached or that refuses the request, an answer that
/// is no part of the traffic, a capture that does not check, and a file that is not an absolute
/// path or cannot be written.
pub fn traffic(request: &CanvasTrafficRequest) -> Result<Value, ReplyError> {
    match request.action {
        TrafficAction::Name => Ok(json!({ "file": default_name(now_utc_secs()) })),
        TrafficAction::Read => {
            let part = traffic::read_kept(&mut connect(request)?, &request.link, request.after)
                .map_err(refused)?;
            serde_json::to_value(part)
                .map_err(|error| ReplyError::new("traffic_failed", error.to_string()))
        }
        TrafficAction::Capture => {
            let Some(file) = request.file.as_deref().filter(|file| file.is_absolute()) else {
                return Err(ReplyError::new(
                    "invalid_arguments",
                    "A capture is saved to a file named by its absolute path.",
                ));
            };
            let taken = traffic::capture(&mut connect(request)?, &request.link).map_err(refused)?;
            std::fs::write(file, &taken.file).map_err(|error| {
                ReplyError::new(
                    "capture_not_written",
                    format!("Cannot write {}: {error}", file.display()),
                )
            })?;
            let bytes = taken.file.len();
            let notice = texts::capture_saved(&request.link, &file.display().to_string(), bytes);
            Ok(json!({ "file": file, "bytes": bytes, "sha256": taken.sha256, "notice": notice }))
        }
    }
}

/// A client of the runtime that `request` names, through its control endpoint with its token.
fn connect(request: &CanvasTrafficRequest) -> Result<ControlClient, ReplyError> {
    let Some(runtime) = request
        .runtime
        .as_ref()
        .filter(|runtime| !runtime.endpoint.trim().is_empty())
    else {
        return Err(ReplyError::new(
            "runtime_unavailable",
            "No runtime to read the traffic from: start or connect the block's runtime.",
        ));
    };
    write::connect_with_token(&runtime.endpoint, runtime.token.as_deref(), REQUEST_TIMEOUT)
        .map_err(|text| ReplyError::new("runtime_unavailable", text))
}

/// The runtime's refusal, or the client's failure, as the answer's error.
fn refused(error: trust_runtime_client::ControlError) -> ReplyError {
    ReplyError::new("traffic_refused", write::error_text(error))
}

/// `traffic-<UTC date and time>.pcapng` for the UTC time `utc_secs`, as `trust-runtime ctl traffic
/// --pcapng` names a capture.
fn default_name(utc_secs: i64) -> String {
    trust_runtime::control::utc_file_name("traffic", "pcapng", utc_secs)
}

/// Seconds since 1970 (UTC) by this computer's clock.
fn now_utc_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
#[path = "traffic_tests.rs"]
mod tests;
