//! The EtherNet/IP client connections of the configuration, owned by the runtime's scan
//! (specification 50 §5): each connection's points bind the program's globals, its worker
//! exchanges them with the controller beside the scan, and the scan takes what the workers hold
//! after the inputs are read and hands them what the program wrote before the outputs are.

use smol_str::SmolStr;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_services::events::EnipRecord;

use super::client_link::{self, ClientLink};
use super::link_subsystem::{LinkReading, LinkState};
use super::socket_subsystem::Written;
use super::{GlobalPort, ProgramNames, UnfitVariable};
use crate::enip::{Binding, Bridge, Link, Quality, Standing, Worker};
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

    /// Each connection's bindings to `changed`, the program of an online change (specification 11
    /// §6.7.1).
    ///
    /// # Errors
    ///
    /// The refusal of the first connection whose points do not fit, as the start words it, or
    /// whose worker exchanges a tag as another type lays it out.
    pub(super) fn bindings_in(
        &self,
        changed: &ProgramNames<'_>,
    ) -> Result<Vec<Vec<Binding>>, String> {
        self.connections
            .iter()
            .map(|connection| {
                let bridge = &connection.bridge;
                bridge
                    .bindings_in(changed)
                    .map_err(|why| format!("EtherNet/IP connection '{}': {why}", bridge.name()))
            })
            .collect()
    }

    /// The points that [`Self::bindings_in`] refuses, each bound alone.
    pub(super) fn unfit_in(&self, changed: &ProgramNames<'_>) -> Vec<UnfitVariable> {
        let bridges = self.connections.iter().map(|connection| &connection.bridge);
        bridges
            .flat_map(|bridge| {
                let unfit = bridge.unfit_in(changed);
                unfit.into_iter().map(|variable| UnfitVariable {
                    connection: bridge.name().into(),
                    variable,
                })
            })
            .collect()
    }

    /// Goes on with `bindings`, each connection's to the changed program.
    pub(super) fn rebind(&mut self, bindings: Vec<Vec<Binding>>) {
        for (connection, bindings) in self.connections.iter_mut().zip(bindings) {
            connection.bridge.rebind(bindings);
        }
    }

    /// The program has started, before the first scan takes any writes from a tool.
    pub(super) fn program_started(&mut self, port: &mut (impl GlobalPort + ?Sized)) {
        for connection in &mut self.connections {
            connection.bridge.program_started(port);
        }
    }

    /// The program stopped or faulted.
    pub(super) fn program_stopped(&self) {
        for connection in &self.connections {
            connection.bridge.program_stopped();
        }
    }

    /// The changed program's starting values for the shared globals that begin anew.
    pub(super) fn program_changed(&mut self, port: &mut (impl GlobalPort + ?Sized)) {
        for connection in &mut self.connections {
            connection.bridge.program_changed(port);
        }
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

    /// Each connection as the fleet topology reports it. `value` reads a variable of the program,
    /// which holds the value of each point that is good.
    pub(super) fn fleet_links<'a>(
        &'a self,
        value: &'a dyn Fn(&str) -> Option<String>,
    ) -> impl Iterator<Item = ClientLink> + 'a {
        self.connections.iter().map(|connection| {
            let bridge = &connection.bridge;
            let points = bridge
                .points()
                .into_iter()
                .map(|(var, quality, problem)| (var, quality == Quality::Good, problem))
                .collect();
            let link = bridge.link();
            ClientLink {
                address: Some(bridge.address()),
                reading: reading(&link),
                cause: Some((link.cause.name(), link.cause.check())),
                settings: Some(bridge.config().settings()),
                points: client_link::points(points, value),
            }
        })
    }

    /// Ends every session and closes every connection (§5 item 7), and gives what each link
    /// recorded to the end, for the event store: what it counted with its `repeats`, and then
    /// `closed` for the session that was open (§8 item 2). A connection's records are taken
    /// after its worker has ended, which is when its link has recorded the last of them.
    pub(super) fn shutdown(&mut self) -> Vec<EnipRecord> {
        let mut records = Vec::new();
        for connection in &mut self.connections {
            connection.worker.shutdown();
            records.extend(connection.bridge.take_records());
        }
        self.connections.clear();
        records
    }
}

impl Drop for EnipSubsystem {
    /// The connections that are still there end without a store to tell: the runtime that owns
    /// them took their records in its own `Drop`.
    fn drop(&mut self) {
        let _ = self.shutdown();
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
