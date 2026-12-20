//! The controller session of the editor window (specification 25 §6.1): the runtime that
//! `Connect` authenticated to, which the controller bar's program controls act on. A connection
//! is not a debug session, and a probe or a debug session alone never makes one.

use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::{Mutex, RwLock};
use serde::Deserialize;

/// The surface that started a Connect attempt, which decides the effects returned when it is
/// accepted (specification 25 §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Origin {
    Sidebar,
    Inspector,
    Online,
}

/// The previous target's attachment, or its Simulator launch when endpoint is absent.
#[derive(Debug, Clone)]
pub(crate) struct PreviousSession {
    pub(crate) endpoint: Option<String>,
    pub(crate) id: Option<String>,
    pub(crate) ending: bool,
}

/// One authenticated Connect candidate, staged without changing the active connection.
#[derive(Debug, Clone)]
pub(crate) struct Attempt {
    /// The window selection when authentication started.
    pub(crate) selection_id: String,
    /// The surface that started the Connect.
    pub(crate) origin: Origin,
    /// Whether the candidate authenticated to the project's own runtime at its exact endpoint.
    pub(crate) project: bool,
    /// The active connection's generation when authentication started.
    pub(crate) previous_id: Option<u64>,
    pub(crate) previous_session: Option<PreviousSession>,
    /// The authenticated controller. It is not visible to any operator action until accepted.
    pub(crate) connection: Connection,
    pub(crate) label: Option<String>,
}

/// The connection to one runtime that the extension does not launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Connection {
    /// Changes on reconnect and on each transition so a late read cannot overwrite either.
    pub(crate) id: u64,
    /// The control endpoint, as Connect was given it.
    pub(crate) endpoint: String,
    /// The `runtime_id` that its `status` reported at Connect: a runtime that answers with
    /// another one is another runtime, and the connection is lost.
    pub(crate) runtime_id: String,
    /// The token that Connect authenticated with, for the connection's later requests; it is
    /// never sent back to the extension.
    pub(crate) auth_token: Option<String>,
    /// Whether the runtime said at Connect that it keeps debugging disabled, which its
    /// `runtime.toml` sets for the run (specification 25 §4.4).
    pub(crate) debug_disabled: bool,
    /// A command awaiting confirmation from this specific controller.
    pub(crate) pending: Option<Pending>,
}

/// A queued transition belongs to the connection that requested it (specification 25 §6.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pending {
    Starting,
    /// Stop may have been requested while the controller already reported a fault.
    Stopping {
        /// The fault text at Stop, when the controller reported one.
        previous_fault: Option<String>,
        /// Whether the controller already reported a fault at Stop, so that the same faulted
        /// state does not confirm the Stop.
        previously_faulted: bool,
    },
}

impl Pending {
    /// A new fault supersedes progress. An existing fault may still be clearing on Stop.
    pub(crate) fn finished(&self, status: &serde_json::Value) -> bool {
        let state = status["state"].as_str().unwrap_or_default();
        let fault = status["fault"].as_str().filter(|s| !s.is_empty());
        match self {
            Self::Starting => matches!(state, "running" | "paused" | "faulted") || fault.is_some(),
            Self::Stopping {
                previous_fault,
                previously_faulted,
            } => {
                state == "stopped"
                    || ((state == "faulted" || fault.is_some())
                        && (fault != previous_fault.as_deref()
                            || (state == "faulted" && !previously_faulted)))
            }
        }
    }
}

/// The window's connection, and the lock that lets one control request run at a time.
#[derive(Debug, Default)]
pub(crate) struct Controller {
    pub(crate) connection: RwLock<Option<Connection>>,
    /// Latest attempt number and its authenticated candidate. Reserve the number before
    /// starting network I/O so that a late response cannot displace a newer attempt.
    pub(crate) candidate: Mutex<(u64, Option<Attempt>)>,
    pub(crate) command: Mutex<()>,
    sequence: AtomicU64,
}

impl Controller {
    /// A new connection's number.
    pub(crate) fn next_id(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Update the same connection only. A concurrent change invalidates the read.
    pub(crate) fn transition(&self, id: u64, pending: Option<Pending>) -> Option<u64> {
        let mut slot = self.connection.write();
        let connection = slot.as_mut().filter(|c| c.id == id)?;
        connection.id = self.next_id();
        connection.pending = pending;
        Some(connection.id)
    }

    /// Ends the connection numbered `id`, and no later one.
    pub(crate) fn lose(&self, id: u64) {
        let mut connection = self.connection.write();
        if connection
            .as_ref()
            .is_some_and(|connection| connection.id == id)
        {
            connection.take();
        }
    }
}
