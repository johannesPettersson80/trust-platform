//! The EtherNet/IP client connections of the configuration, owned by the runtime's scan
//! (specification 50 §5): each connection's points bind the program's globals, its worker
//! exchanges them with the controller beside the scan, and the scan takes what the workers hold
//! after the inputs are read and hands them what the program wrote before the outputs are.

use smol_str::SmolStr;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_services::events::EnipRecord;

use super::link_subsystem::{LinkReading, LinkState};
use super::socket_subsystem::Written;
use crate::enip::{Bridge, Link, Standing, Worker};
use crate::error::RuntimeError;

/// A configured connection: the scan's side and the worker.
struct Connection {
    bridge: Bridge,
    worker: Worker,
}

/// The configured EtherNet/IP connections.
#[derive(Default)]
pub(super) struct EnipSubsystem {
    connections: Vec<Connection>,
}

impl EnipSubsystem {
    /// The configured connections, each a link to a device that is not simulated.
    pub(super) fn connection_count(&self) -> usize {
        self.connections.len()
    }

    /// Takes a connection whose worker runs.
    pub(super) fn add_connection(&mut self, bridge: Bridge, worker: Worker) {
        self.connections.push(Connection { bridge, worker });
    }

    /// Puts what each connection's worker holds into the program's globals, after the scan's
    /// inputs are read (§5 item 4). With `record`, the globals whose value it changed, for a
    /// cycle trace (§10).
    pub(super) fn apply_inputs_compiled(
        &mut self,
        variables: &mut dyn CompiledVariables,
        record: bool,
    ) -> Result<Vec<Written>, RuntimeError> {
        let mut changed = Vec::new();
        for connection in &mut self.connections {
            connection
                .bridge
                .apply_inputs(variables, record.then_some(&mut changed))?;
        }
        Ok(changed.into_iter().map(Written::Output).collect())
    }

    /// Takes what the program wrote into the globals of the writing points, after its scan and
    /// before the outputs are written (§5 item 4).
    pub(super) fn capture_outputs_compiled(
        &mut self,
        variables: &mut dyn CompiledVariables,
    ) -> Result<(), RuntimeError> {
        for connection in &mut self.connections {
            connection.bridge.capture_outputs(variables)?;
        }
        Ok(())
    }

    /// What the connections' links recorded since the last call, oldest first, for the event
    /// store (§8 item 2).
    pub(super) fn take_records(&self) -> Vec<EnipRecord> {
        self.connections
            .iter()
            .flat_map(|connection| connection.bridge.take_records())
            .collect()
    }

    /// The connections' links as `Comm.Link` shows them (§9).
    pub(super) fn readings(&self) -> Vec<LinkReading> {
        self.connections
            .iter()
            .map(|connection| reading(&connection.bridge.link()))
            .collect()
    }

    /// Ends every session and closes every connection (§5 item 7).
    pub(super) fn shutdown(&mut self) {
        for connection in &mut self.connections {
            connection.worker.shutdown();
        }
        self.connections.clear();
    }
}

impl Drop for EnipSubsystem {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// A connection's link as its reading (§9).
fn reading(link: &Link) -> LinkReading {
    let state = match link.standing {
        Standing::Connecting => LinkState::Connecting,
        Standing::Connected => LinkState::Connected,
        Standing::Degraded => LinkState::Degraded,
        Standing::Failed => LinkState::Failed,
    };
    LinkReading {
        name: SmolStr::new(&link.name),
        state,
        error: Some(link.last_error.clone()).filter(|text| !text.is_empty()),
        response_ms: 0,
        detail: Some(link.detail.clone()).filter(|text| !text.is_empty()),
    }
}
