//! OPC UA client subsystem owned by the runtime scan cycle.

use crate::error::RuntimeError;
use crate::opcua::{
    resolve_compiled_opcua_client_bindings, OpcUaClientBinding, OpcUaClientBridge,
    OpcUaClientConnectionConfig, OpcUaClientConnectionState, OpcUaClientConnectionStatus,
    OpcUaClientStatusReport, OpcUaClientWorkerThread,
};

use super::bound_global::NotingPort;
use super::socket_subsystem::Written;
use super::{ProgramNames, UnfitVariable};

pub(super) struct OpcUaClientSubsystem {
    connections: Vec<OpcUaRuntimeClientConnection>,
    deployed_config_hash: Option<String>,
}

struct OpcUaRuntimeClientConnection {
    config: OpcUaClientConnectionConfig,
    bridge: OpcUaClientBridge,
    worker: Option<OpcUaClientWorkerThread>,
}

impl OpcUaClientSubsystem {
    pub(super) fn new() -> Self {
        Self {
            connections: Vec::new(),
            deployed_config_hash: None,
        }
    }

    pub(super) fn add_connection(
        &mut self,
        config: OpcUaClientConnectionConfig,
        bridge: OpcUaClientBridge,
        worker: Option<OpcUaClientWorkerThread>,
        port: &mut (impl super::GlobalPort + ?Sized),
    ) {
        self.connections.push(OpcUaRuntimeClientConnection {
            config,
            bridge,
            worker,
        });
        self.note_starting_values(port);
    }

    /// The configured client connections, each a link to a device that is not simulated
    /// (specification 35 A2.4).
    pub(super) fn connection_count(&self) -> usize {
        self.connections.len()
    }

    pub(super) fn set_deployed_config_hash(&mut self, hash: Option<String>) {
        self.deployed_config_hash = hash;
    }

    /// Gives the program the values of its points, after its drivers read the inputs (specification
    /// 44 §13.3). With `record`, the globals whose value it changed, for a cycle trace
    /// (specification 48 RU-59).
    pub(super) fn apply_inputs_compiled(
        &mut self,
        variables: &mut dyn trust_runtime_core::native::variables::CompiledVariables,
        now_ms: u64,
        record: bool,
    ) -> Result<Vec<Written>, RuntimeError> {
        let mut changed = Vec::new();
        let mut port = NotingPort {
            variables,
            changed: record.then_some(&mut changed),
        };
        for connection in &mut self.connections {
            connection
                .bridge
                .apply_inputs_compiled(&mut port, now_ms)
                .map_err(|err| opcua_runtime_error(&connection.config.name, err))?;
        }
        Ok(changed.into_iter().map(Written::Output).collect())
    }

    /// Each connection's bindings to `changed`, the program of an online change (specification 11
    /// §6.7.1).
    ///
    /// # Errors
    ///
    /// The refusal of the first connection whose points do not fit, as the start words it.
    pub(super) fn bindings_in(
        &self,
        changed: &ProgramNames<'_>,
    ) -> Result<Vec<Vec<OpcUaClientBinding>>, RuntimeError> {
        self.connections
            .iter()
            .map(|connection| resolve_compiled_opcua_client_bindings(changed, &connection.config))
            .collect()
    }

    /// The points that [`Self::bindings_in`] refuses, each bound alone.
    pub(super) fn unfit_in(&self, changed: &ProgramNames<'_>) -> Vec<UnfitVariable> {
        let mut unfit = Vec::new();
        for connection in self.connections.iter().map(|connection| &connection.config) {
            for point in &connection.points {
                let mut alone = connection.clone();
                alone.points = vec![point.clone()];
                if resolve_compiled_opcua_client_bindings(changed, &alone).is_err() {
                    unfit.push(UnfitVariable {
                        connection: connection.name.clone(),
                        variable: point.var.clone(),
                    });
                }
            }
        }
        unfit
    }

    /// Goes on with `bindings`, each connection's to the changed program.
    pub(super) fn rebind(&mut self, bindings: Vec<Vec<OpcUaClientBinding>>) {
        for (connection, bindings) in self.connections.iter_mut().zip(bindings) {
            connection.bridge.rebind(bindings);
        }
    }

    /// The program has started, including any restore of retained values.
    pub(super) fn program_started(&mut self, port: &mut (impl super::GlobalPort + ?Sized)) {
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

    /// Only newly bound globals start here. Other points keep their commands.
    pub(super) fn note_starting_values(&mut self, port: &mut (impl super::GlobalPort + ?Sized)) {
        for connection in &mut self.connections {
            connection.bridge.note_starting_values(port);
        }
    }

    /// Takes what the program wrote into the globals of the writing points, after its scan.
    pub(super) fn capture_outputs_compiled(
        &mut self,
        variables: &mut dyn trust_runtime_core::native::variables::CompiledVariables,
        now_ms: u64,
    ) -> Result<(), RuntimeError> {
        for connection in &mut self.connections {
            connection
                .bridge
                .capture_outputs_compiled(variables, now_ms)
                .map_err(|err| opcua_runtime_error(&connection.config.name, err))?;
        }
        Ok(())
    }

    pub(super) fn status_report(&self) -> OpcUaClientStatusReport {
        OpcUaClientStatusReport {
            enabled: !self.connections.is_empty(),
            deployed_config_hash: self.deployed_config_hash.clone(),
            connections: self.connections.iter().map(connection_status).collect(),
        }
    }

    pub(super) fn shutdown(&mut self) -> Result<(), RuntimeError> {
        let mut first_error = None;
        for connection in &mut self.connections {
            if let Some(worker) = connection.worker.take()
                && let Err(err) = worker.shutdown()
            {
                first_error
                    .get_or_insert_with(|| opcua_runtime_error(&connection.config.name, err));
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }
        Ok(())
    }
}

impl Drop for OpcUaClientSubsystem {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn connection_status(connection: &OpcUaRuntimeClientConnection) -> OpcUaClientConnectionStatus {
    let snapshot = connection.bridge.snapshot();
    let degraded_points = snapshot
        .point_statuses
        .iter()
        .filter(|status| status.state != OpcUaClientConnectionState::Connected)
        .count();
    OpcUaClientConnectionStatus {
        name: connection.config.name.clone(),
        endpoint_url: connection.config.endpoint_url.clone(),
        state: snapshot.state,
        point_count: snapshot.point_statuses.len(),
        degraded_points,
        last_seen_ms: snapshot.last_seen_ms,
        detail: snapshot.detail,
        points: snapshot.point_statuses,
    }
}

fn opcua_runtime_error(
    connection: &smol_str::SmolStr,
    err: crate::opcua::OpcUaClientBridgeError,
) -> RuntimeError {
    if let Some(error) = err.execution_cause() {
        return error.clone();
    }
    RuntimeError::IoTransport(format!("OPC UA client connection '{connection}': {err}").into())
}
