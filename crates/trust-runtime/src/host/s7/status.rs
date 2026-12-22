//! What the runtime reports of an S7 connection (specification 51 §8 item 7 and §9): its link's
//! state and `Detail`, its latest error, its counters and its points' qualities.

use smol_str::SmolStr;
use trust_s7::Cause;

use super::config::S7Connection;
use super::failure::Failure;
use super::history::Counts;
use super::shared::{LinkKind, Quality, Shared};

/// A point's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7PointStatus {
    /// The point's global.
    pub var: SmolStr,
    /// The point's address as `s7.toml` wrote it.
    pub address: SmolStr,
    /// The point's quality now (§5 item 5).
    pub quality: Quality,
    /// Why the CPU refused the point, while its quality is `Error`.
    pub error: Option<String>,
}

/// An S7 connection's link (§9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7LinkStatus {
    /// The link's name, `s7:<connection>`.
    pub link: SmolStr,
    /// The link's state.
    pub state: LinkKind,
    /// The link summed up in words (§9).
    pub detail: String,
    /// The latest error of the connection or of a point, kept after the connection recovers (§7
    /// item 5).
    pub last_error: Option<String>,
    /// The cause of the latest error (§7).
    pub cause: Cause,
    /// The counters, from the program's start (§8 item 7).
    pub counts: Counts,
    /// The points, in the connection's order.
    pub points: Vec<S7PointStatus>,
}

impl S7LinkStatus {
    /// The link of `connection` whose worker has not started: before the program's first scan, and
    /// after its stop.
    #[must_use]
    pub(crate) fn idle(connection: &S7Connection) -> Self {
        Self {
            link: SmolStr::new(format!("s7:{}", connection.name)),
            state: LinkKind::Connecting,
            detail: format!("{}:{}", connection.host, connection.port),
            last_error: None,
            cause: Cause::None,
            counts: Counts::default(),
            points: connection
                .points
                .iter()
                .map(|point| S7PointStatus {
                    var: point.var.clone(),
                    address: point.address_text.clone(),
                    quality: Quality::Stale,
                    error: None,
                })
                .collect(),
        }
    }

    /// The link of `connection` as `shared`, its worker's state, stands now.
    #[must_use]
    pub(crate) fn of(connection: &S7Connection, shared: &Shared) -> Self {
        let now = shared.now_ms();
        let limit = connection.cycle() + connection.timeout();
        let state = shared.lock();
        Self {
            link: SmolStr::new(format!("s7:{}", connection.name)),
            state: state.link(),
            detail: state.detail(now),
            last_error: state
                .last_error
                .as_ref()
                .map(|error| error.text().to_string()),
            cause: state
                .last_error
                .as_ref()
                .map_or(Cause::None, Failure::cause),
            counts: state.counts(),
            points: connection
                .points
                .iter()
                .enumerate()
                .map(|(index, point)| S7PointStatus {
                    var: point.var.clone(),
                    address: point.address_text.clone(),
                    quality: state.reading(index, now, limit).quality,
                    error: state.points.get(index).and_then(|point| {
                        point
                            .failure
                            .as_ref()
                            .filter(|_| point.quality == Quality::Error)
                            .map(|failure| failure.text().to_string())
                    }),
                })
                .collect(),
        }
    }
}
