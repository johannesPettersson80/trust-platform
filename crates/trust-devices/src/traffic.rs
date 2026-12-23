//! What the connection of a socket block carries (specification 25 §5.13; specification 49 §8): the
//! pieces that its runtime keeps, a capture of them in a file that the user named, and the test of
//! the connection step by step.
//!
//! The item is resolved from what the panel last showed, like that of every other request. A capture
//! is written here, so its bytes never cross the language server's channel.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use trust_runtime_client::diagnose::{self, Diagnosis};
use trust_runtime_client::traffic::{self, Held, Part};
use trust_runtime_client::ControlClient;

use crate::actions::write;
use crate::engine::ReplyError;
use crate::request::{HostFacts, Token};
use crate::session::Session;
use crate::texts::connections as texts;
use crate::texts::traffic::{happened, Socket};

/// The wait for each answer of the runtime but that of a test, which takes as long as its steps.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);

/// A question about the traffic of one item, the argument of `trust-lsp.devicesTraffic`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrafficRequest {
    /// The panel's session.
    pub session: String,
    /// The connection.
    pub item: String,
    /// The last piece that the panel has; without it, the oldest that the runtime keeps comes first.
    #[serde(default)]
    pub after: Option<u64>,
    /// The file for a capture, an absolute path; without it, the pieces are answered.
    #[serde(default)]
    pub file: Option<PathBuf>,
    /// The facts that only VS Code knows.
    #[serde(default)]
    pub host: HostFacts,
}

/// The answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum TrafficReply {
    /// The pieces after the last one that the panel has.
    Pieces {
        /// The pieces, the oldest first.
        #[serde(flatten)]
        part: Part,
        /// The name that a capture's file gets by default.
        capture_name: String,
    },
    /// A capture was written.
    Saved {
        /// Where it is, in words.
        saved: String,
    },
}

/// Where a socket block's connection is asked: the control endpoint of its runtime, and its link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    endpoint: String,
    link: String,
}

impl Place {
    /// What the block opens.
    pub(crate) fn socket(&self) -> Socket {
        Socket::of(&self.link)
    }
}

/// The place of the connection `item` that the panel shows.
///
/// # Errors
///
/// The panel shows no such connection any more, its runtime does not answer, or it is no socket
/// block, which alone keeps its traffic.
pub(crate) fn place(session: &Session, item: &str) -> Result<Place, String> {
    let (runtime, connection) = session
        .runtimes()
        .iter()
        .find_map(|runtime| Some((runtime, runtime.connection(item)?)))
        .ok_or(texts::CONNECTION_NOT_SHOWN)?;
    match (&runtime.control_endpoint, &connection.link) {
        (Some(endpoint), Some(link)) => Ok(Place {
            endpoint: endpoint.clone(),
            link: link.clone(),
        }),
        _ => Err(texts::LINK_NEEDS_RUNTIME.to_owned()),
    }
}

/// Answers `request` about the connection at `place`, whose runtime `host` has the token of.
///
/// # Errors
///
/// The runtime cannot be reached or refuses the request, or the capture cannot be written.
pub(crate) fn answer(
    place: &Place,
    request: &TrafficRequest,
    host: &HostFacts,
) -> Result<TrafficReply, ReplyError> {
    let refused = |error: trust_runtime_client::ControlError| {
        ReplyError::new("traffic_refused", write::error_text(error))
    };
    let mut client = connect(place, host, REQUEST_TIMEOUT)
        .map_err(|text| ReplyError::new("runtime_unavailable", text))?;
    let Some(file) = &request.file else {
        let mut part =
            traffic::read_kept(&mut client, &place.link, request.after).map_err(refused)?;
        say_events(&mut part, place.socket());
        return Ok(TrafficReply::Pieces {
            part,
            capture_name: capture_name(now()),
        });
    };
    if !file.is_absolute() {
        return Err(ReplyError::new("invalid_file", texts::CAPTURE_NEEDS_A_FILE));
    }
    let capture = traffic::capture(&mut client, &place.link).map_err(refused)?;
    save(file, &capture.file)
}

/// Puts words in the place of the members of each event in `part`.
fn say_events(part: &mut Part, socket: Socket) {
    for row in &mut part.rows {
        if let Held::Event { event } = &mut row.held {
            if let Ok(members) = serde_json::from_str(event) {
                *event = happened(socket, &members);
            }
        }
    }
}

/// Tests the connection at `place` step by step.
///
/// # Errors
///
/// The runtime cannot be reached or refuses the test.
pub(crate) fn test(place: &Place, host: &HostFacts) -> Result<Diagnosis, String> {
    let mut client = connect(place, host, REQUEST_TIMEOUT)?;
    client
        .set_timeout(diagnose::REPLY_TIMEOUT)
        .map_err(|error| error.to_string())?;
    diagnose::run(&mut client, &place.link).map_err(write::error_text)
}

fn connect(place: &Place, host: &HostFacts, timeout: Duration) -> Result<ControlClient, String> {
    let token = host.token(&place.endpoint).map(Token::secret);
    write::connect_with_token(&place.endpoint, token, timeout)
}

fn save(file: &Path, bytes: &[u8]) -> Result<TrafficReply, ReplyError> {
    std::fs::write(file, bytes).map_err(|error| {
        ReplyError::new(
            "capture_not_written",
            texts::capture_not_written(file, &error.to_string()),
        )
    })?;
    Ok(TrafficReply::Saved {
        saved: texts::capture_saved(file, bytes.len()),
    })
}

/// `traffic-<UTC date and time>.pcapng`, as `trust-runtime ctl traffic --pcapng` names a capture.
fn capture_name(utc_seconds: i64) -> String {
    trust_runtime::control::utc_file_name("traffic", "pcapng", utc_seconds)
}

/// Seconds since 1970 (UTC) by this computer's clock.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
mod tests;
