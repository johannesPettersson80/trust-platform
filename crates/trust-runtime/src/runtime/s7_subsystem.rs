//! The S7 connections of a compiled program (specification 51 §5, §8 and §9): each connection's
//! worker thread starts with the program's first scan and ends with its stop, its restart or the
//! runtime's end; the values cross to and from the program at the boundaries of its scan, and
//! what the connections recorded goes to the event store.

use std::sync::Arc;
use std::thread::JoinHandle;

use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_services::events::S7Record;

use super::client_link::{self, ClientLink};
use super::link_subsystem::{s7_state, LinkReading, LinkState};
use super::program_access::ProgramWrite;
use super::s7_blocks::S7Blocks;
use super::socket_subsystem::Written;
use super::{ProgramNames, UnfitVariable};
use crate::error::RuntimeError;
use crate::s7::{self, AllowList, Binding, Bridge, S7Connection, S7LinkStatus, Shared};

/// The program's S7 connections, as `s7.toml` names them.
#[derive(Default)]
pub(super) struct S7Subsystem {
    connections: Vec<Configured>,
    /// What the connections may reach: `[runtime.sockets]` (§3).
    allow: Arc<AllowList>,
    /// The program's `Comm.S7Get` and `Comm.S7Put` blocks (§6).
    blocks: S7Blocks,
}

/// A connection of `s7.toml` with the globals its points bind, and its worker while the program
/// runs.
struct Configured {
    config: Arc<S7Connection>,
    bindings: Vec<Binding>,
    running: Option<Running>,
}

/// A started connection: what the scan reaches, and the worker that talks to the CPU.
struct Running {
    bridge: Bridge,
    worker: JoinHandle<()>,
}

impl S7Subsystem {
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// The connections of `s7.toml`, each a link `s7:<name>` (§9).
    pub(super) fn connection_count(&self) -> usize {
        self.connections.len()
    }

    /// Registers `connection`, whose points bind the globals `bindings` name. Its worker starts
    /// with the program's next scan.
    pub(super) fn add_connection(&mut self, connection: S7Connection, bindings: Vec<Binding>) {
        self.connections.push(Configured {
            config: Arc::new(connection),
            bindings,
            running: None,
        });
    }

    /// Each connection's bindings to `changed`, the program of an online change (specification 11
    /// §6.7.1).
    ///
    /// # Errors
    ///
    /// The refusal of the first connection whose points do not fit, as the start words it (§4 item
    /// 6).
    pub(super) fn bindings_in(
        &self,
        changed: &ProgramNames<'_>,
    ) -> Result<Vec<Vec<Binding>>, RuntimeError> {
        self.connections
            .iter()
            .map(|connection| s7::resolve_bindings(changed, &connection.config))
            .collect()
    }

    /// The points that [`Self::bindings_in`] refuses, each bound alone.
    pub(super) fn unfit_in(&self, changed: &ProgramNames<'_>) -> Vec<UnfitVariable> {
        let mut unfit = Vec::new();
        for connection in self.connections.iter().map(|connection| &connection.config) {
            for point in &connection.points {
                let alone = S7Connection {
                    points: vec![point.clone()],
                    ..S7Connection::clone(connection)
                };
                if s7::resolve_bindings(changed, &alone).is_err() {
                    unfit.push(UnfitVariable {
                        connection: connection.name.clone(),
                        variable: point.var.clone(),
                    });
                }
            }
        }
        unfit
    }

    /// Goes on with `bindings`, each connection's to the changed program; the connections stay.
    pub(super) fn rebind(&mut self, bindings: Vec<Vec<Binding>>) {
        for (connection, bindings) in self.connections.iter_mut().zip(bindings) {
            if let Some(running) = &mut connection.running {
                running.bridge.rebind(bindings.clone());
            }
            connection.bindings = bindings;
        }
    }

    /// Takes `allow`, `[runtime.sockets]`, as what the connections may reach from their next
    /// attempt on; an open connection stays open (§3 item 2).
    pub(super) fn set_allow_list(&self, allow: SocketAllowList) {
        self.allow.set(allow);
    }

    /// Before a scan, after the inputs: starts the workers of connections that do not run,
    /// replaces a worker that stopped (§7 item 6), and gives the program the points' qualities and
    /// the read points' values (§5 items 3 and 5). With `record`, the globals whose value it
    /// changed, a point's quality before its value, for a cycle trace (§12 item 3).
    ///
    /// # Errors
    ///
    /// The operating system's refusal of a thread for a worker.
    pub(super) fn apply_inputs(
        &mut self,
        variables: &mut dyn CompiledVariables,
        record: bool,
    ) -> Result<Vec<Written>, RuntimeError> {
        let mut changed = Vec::new();
        for connection in &mut self.connections {
            if connection.running.is_none() {
                connection.running = Some(Running::start(connection, &self.allow)?);
            }
            if let Some(running) = &mut connection.running {
                running.replace_a_stopped_worker(&connection.config, &self.allow)?;
                running
                    .bridge
                    .apply_inputs(variables, record.then_some(&mut changed));
            }
        }
        Ok(changed.into_iter().map(Written::Output).collect())
    }

    /// Before a scan, after the connections' workers started: takes the requests that the program's
    /// blocks noted, hands them to their connections, and shows the answers that came (§6). With
    /// `record`, what it writes into the blocks is kept for [`Self::take_written`] (§12).
    pub(super) fn apply_blocks(&mut self, program: &mut dyn ProgramWrite, record: bool) {
        let connections: Vec<(&str, &Arc<Shared>)> = self
            .connections
            .iter()
            .filter_map(|connection| {
                let running = connection.running.as_ref()?;
                Some((connection.config.name.as_str(), running.bridge.shared()))
            })
            .collect();
        self.blocks.apply(program, &connections, record);
    }

    /// What the runtime wrote into the blocks since the last call, oldest first: for each block,
    /// the bytes it put into `Data`, then each output whose value it changed (§12 items 1 and 2).
    pub(super) fn take_written(&mut self) -> Vec<Written> {
        self.blocks.take_written()
    }

    /// After a scan, before the outputs: hands the worker the write points' new values (§5 item 4).
    pub(super) fn capture_outputs(&mut self, variables: &dyn CompiledVariables) {
        for running in self
            .connections
            .iter_mut()
            .filter_map(|connection| connection.running.as_mut())
        {
            running.bridge.capture_outputs(variables);
        }
    }

    /// What the connections recorded since the last call, oldest first, for the event store (§8
    /// item 2).
    pub(super) fn take_records(&mut self) -> Vec<S7Record> {
        let mut records = Vec::new();
        for running in self
            .connections
            .iter()
            .filter_map(|connection| connection.running.as_ref())
        {
            let shared = running.bridge.shared();
            records.extend(shared.lock().take_records(shared.now_ms()));
        }
        records
    }

    /// Makes the worker of every running connection panic when it next takes a request, which it
    /// then holds, for a test of §7 item 6.
    #[cfg(test)]
    pub(super) fn panic_on_next_request(&self) {
        for running in self
            .connections
            .iter()
            .filter_map(|connection| connection.running.as_ref())
        {
            running.bridge.shared().panic_on_next_request();
        }
    }

    /// Whether the worker of every running connection has ended, which a test of §7 item 6 waits
    /// for.
    #[cfg(test)]
    pub(super) fn workers_ended(&self) -> bool {
        self.connections
            .iter()
            .filter_map(|connection| connection.running.as_ref())
            .all(|running| running.worker.is_finished())
    }

    /// Each connection's link, a connection whose worker has not started included (§9).
    pub(super) fn status(&self) -> Vec<S7LinkStatus> {
        self.connections
            .iter()
            .map(|connection| match &connection.running {
                Some(running) => S7LinkStatus::of(&connection.config, running.bridge.shared()),
                None => S7LinkStatus::idle(&connection.config),
            })
            .collect()
    }

    /// Each connection as the fleet topology reports it, without starting its worker. Before the
    /// first scan and after a stop there is no live reading. `value` reads a variable of the
    /// program, which holds the value of each point that is good.
    pub(super) fn fleet_links<'a>(
        &'a self,
        value: &'a dyn Fn(&str) -> Option<String>,
    ) -> impl Iterator<Item = ClientLink> + 'a {
        self.connections.iter().map(|connection| {
            let config = &connection.config;
            let address = format!("{}:{}", config.host, config.port);
            let mut link = LinkReading {
                name: format!("s7:{}", config.name).into(),
                state: LinkState::Unknown,
                detail: None,
                error: None,
                response_ms: 0,
            };
            let mut points = Vec::new();
            let mut cause = None;
            if let Some(running) = &connection.running {
                let status = S7LinkStatus::of(config, running.bridge.shared());
                link.state = s7_state(status.state);
                link.detail = Some(status.detail);
                link.error = status.last_error;
                cause = Some((status.cause.name(), status.cause.check()));
                points = status
                    .points
                    .into_iter()
                    .map(|point| {
                        (
                            point.var.into(),
                            point.quality == s7::Quality::Good,
                            point.error,
                        )
                    })
                    .collect();
            }
            ClientLink {
                address: Some(address),
                reading: link,
                cause,
                settings: Some(config.settings()),
                points: client_link::points(points, value),
            }
        })
    }

    /// The program faulted: a CPU that connects from now on gets nothing before the next scan (§5 item 4).
    pub(super) fn program_stopped(&self) {
        let running = self
            .connections
            .iter()
            .filter_map(|connection| connection.running.as_ref());
        for running in running {
            running.bridge.shared().lock().standstill.begins();
        }
    }

    /// Tells each worker that the program stops, before the rest of the stop closes anything: an end
    /// that its connection meets from then on is the stop's, which [`Self::reset`] records as
    /// `closed` with no cause (§5 item 7, §8 item 2). A peer that the stop itself closes, a
    /// simulated CPU on a socket block of the same program, would otherwise end it first.
    pub(super) fn begin_stop(&self) {
        for running in self
            .connections
            .iter()
            .filter_map(|connection| connection.running.as_ref())
        {
            running.bridge.shared().close();
        }
    }

    /// Closes every connection, as a stop, a restart or the runtime's end does (§5 item 7): each
    /// worker ends, within a fraction of a second, and its link's last records are returned, a
    /// `closed` event with the cause `None` among them for an open connection. The counters start
    /// again with the program (§8 item 7); the connections start again with its next scan.
    pub(super) fn reset(&mut self) -> Vec<S7Record> {
        self.blocks.forget();
        let ended: Vec<Running> = self
            .connections
            .iter_mut()
            .filter_map(|connection| connection.running.take())
            .collect();
        // Every worker is told before the first is waited for, so that they end together.
        for running in &ended {
            running.bridge.shared().close();
        }
        let mut records = Vec::new();
        for running in ended {
            let _ = running.worker.join();
            let shared = running.bridge.shared();
            records.extend(shared.lock().finish(shared.now_ms()));
        }
        records
    }
}

impl Drop for S7Subsystem {
    fn drop(&mut self) {
        let _ = self.reset();
    }
}

impl Running {
    /// Replaces the worker when it ended while the program runs, as a thread that panicked does
    /// (§7 item 6): the requests that it held fail and the connection fails with the words that its
    /// worker stopped, and a new worker starts, which waits the retry before its first attempt.
    ///
    /// # Errors
    ///
    /// The operating system's refusal of a thread for the new worker.
    fn replace_a_stopped_worker(
        &mut self,
        connection: &Arc<S7Connection>,
        allow: &Arc<AllowList>,
    ) -> Result<(), RuntimeError> {
        let shared = self.bridge.shared();
        if !self.worker.is_finished() || shared.stopping() {
            return Ok(());
        }
        let now = shared.now_ms();
        shared.lock().worker_stopped(now, connection.retry());
        let worker = s7::respawn(
            Arc::clone(connection),
            Arc::clone(shared),
            Arc::clone(allow),
        )
        .map_err(|error| {
            RuntimeError::IoTransport(
                format!("S7 connection '{}': {error}", connection.name).into(),
            )
        })?;
        let _ = std::mem::replace(&mut self.worker, worker).join();
        Ok(())
    }

    /// Starts `connection`'s worker, which reaches what `allow` lists.
    fn start(connection: &Configured, allow: &Arc<AllowList>) -> Result<Self, RuntimeError> {
        let shared = Arc::new(Shared::new(&connection.config));
        let worker = s7::spawn(
            Arc::clone(&connection.config),
            Arc::clone(&shared),
            Arc::clone(allow),
        )
        .map_err(|error| {
            RuntimeError::IoTransport(
                format!("S7 connection '{}': {error}", connection.config.name).into(),
            )
        })?;
        Ok(Self {
            bridge: Bridge::new(&connection.config, connection.bindings.clone(), shared),
            worker,
        })
    }
}

#[cfg(test)]
mod replay_tests;
#[cfg(test)]
mod tests;
