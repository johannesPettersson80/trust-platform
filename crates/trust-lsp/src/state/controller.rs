//! The controller session of the editor window (specification 25 §6.1): the runtime that
//! `Connect` authenticated to, which the controller bar's program controls act on. A connection
//! is not a debug session, and a probe or a debug session alone never makes one.

use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::{Mutex, RwLock};

/// The connection to one runtime that the extension does not launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Connection {
    /// A number of its own, so that a late answer cannot end a later connection.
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
}

/// The window's connection, and the lock that lets one control request run at a time.
#[derive(Debug, Default)]
pub(crate) struct Controller {
    pub(crate) connection: RwLock<Option<Connection>>,
    pub(crate) command: Mutex<()>,
    sequence: AtomicU64,
}

impl Controller {
    /// A new connection's number.
    pub(crate) fn next_id(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed) + 1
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
