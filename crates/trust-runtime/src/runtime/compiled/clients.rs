//! The protocol clients of a compiled program on a computer (specification 11's ADS and OPC UA
//! clients, the OpenOT telemetry; specification 44 §13.3): their points bind the program's globals
//! by name, and their samples and outputs cross at the boundaries of its scan, as they do for the
//! bytecode engine; the telemetry reads its producers by their full names after the scan. The
//! program's own socket blocks reach what `[runtime.sockets]` allows (specification 49).

use smol_str::SmolStr;
use trust_runtime_core::native::variables::CompiledVariables;

use super::super::client_link::ClientLink;
use super::super::opcua_client_subsystem::OpcUaClientSubsystem;
use super::named::{self, NamedVariable};
use super::CompiledRuntime;
use crate::config::OpenOtTelemetryConfig;
use crate::debug::RuntimeEvent;
use crate::error::RuntimeError;
use crate::value::{format_user_value, Value};

impl CompiledRuntime {
    /// Read the clients and message blocks directly, including when a program declares no
    /// `Comm.Link`. A status read never starts an exchange (specification 11 §6.8.1a).
    pub(crate) fn industrial_links(&self) -> Vec<ClientLink> {
        let value = |name: &str| {
            self.read_global(name)
                .ok()
                .map(|value| format_user_value(&value))
        };
        self.s7
            .fleet_links(&value)
            .chain(self.enip.fleet_links(&value))
            .chain(self.enip_messages.fleet_links())
            .collect()
    }

    /// The global `name` names, as a protocol client binds a point to it; none for a name that
    /// names no global.
    #[must_use]
    pub fn global(&self, name: &str) -> Option<NamedVariable> {
        named::global(&self.image.image(), name)
    }

    /// The program instance's variable `name`, `Instance.Variable`, names, as an MQTT tag binds
    /// to it; none for a name that names no program instance's own variable, and for a variable's
    /// name alone (specification 32 §5).
    #[must_use]
    pub fn program_variable(&self, name: &str) -> Option<NamedVariable> {
        named::program_variable(&self.image.image(), name)
    }

    /// The full name, `Main.Green`, of the program instance's variable that `name` names, also by
    /// its name alone, `Green`, where exactly one program instance declares it: what the refusal
    /// of a tag that is a variable's name alone tells the user to write.
    pub(crate) fn program_variable_full_name(&self, name: &str) -> Option<SmolStr> {
        named::program_variable_full_name(&self.image.image(), name)
    }

    /// The value of the global `name` names, as the last scan left it.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::UndefinedVariable`] for a name that names no global, and the error of a
    /// global that holds no value.
    pub fn read_global(&self, name: &str) -> Result<Value, RuntimeError> {
        let global = self
            .global(name)
            .ok_or_else(|| RuntimeError::UndefinedVariable(name.into()))?;
        self.cycle.program().read_named(global.name.as_str())
    }

    /// Records the hash of the ADS client configuration, which the status reports.
    pub fn set_ads_deployed_config_hash(&mut self, hash: Option<String>) {
        self.ads.set_deployed_ads_config_hash(hash);
    }

    /// Registers and starts the ADS client connection `connection`, whose points bind this
    /// program's globals.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] for a point the program does not hold or whose type does
    /// not fit it, and [`RuntimeError::IoTransport`] for a connection whose worker does not start.
    pub fn start_ads_connection<T>(
        &mut self,
        connection: &crate::ads::AdsConnectionConfig,
        transport: T,
        worker_tick_interval: std::time::Duration,
    ) -> Result<(), RuntimeError>
    where
        T: crate::ads::AdsTransport + Send + 'static,
    {
        let failed = |err: &dyn std::fmt::Display| {
            format!("ADS connection '{}': {err}", connection.route.name)
        };
        let bindings = crate::ads::resolve_compiled_bindings(self, connection)
            .map_err(|err| RuntimeError::InvalidConfig(failed(&err).into()))?;
        let (bridge, worker) = crate::ads::AdsConnectionBridge::with_transport(transport, bindings)
            .map_err(|err| RuntimeError::IoTransport(failed(&err).into()))?;
        let worker = worker
            .spawn(worker_tick_interval)
            .map_err(|err| RuntimeError::IoTransport(failed(&err).into()))?;
        self.ads
            .add_connection(connection.route.clone(), bridge, worker);
        Ok(())
    }

    /// Configures the OpenOT telemetry, whose producers' outputs are read by their full names
    /// after each scan.
    ///
    /// # Errors
    ///
    /// The refusal of a configuration the telemetry does not take.
    pub fn configure_openot_telemetry(
        &mut self,
        config: &OpenOtTelemetryConfig,
        bundle_root: Option<&std::path::Path>,
    ) -> Result<(), RuntimeError> {
        self.openot_telemetry.configure(config, bundle_root)
    }

    /// Stops and forgets every OPC UA client connection.
    ///
    /// # Errors
    ///
    /// The error of a worker that does not stop.
    pub fn reset_opcua_client_connections(&mut self) -> Result<(), RuntimeError> {
        self.opcua_client.shutdown()?;
        self.opcua_client = OpcUaClientSubsystem::new();
        Ok(())
    }

    /// Records the hash of the OPC UA client configuration, which the status reports.
    pub fn set_opcua_client_deployed_config_hash(&mut self, hash: Option<String>) {
        self.opcua_client.set_deployed_config_hash(hash);
    }

    /// Registers and starts the OPC UA client connection `connection`, whose points bind this
    /// program's globals.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] for a point the program does not hold or whose value does
    /// not fit it, and [`RuntimeError::IoTransport`] for a connection whose worker does not start.
    pub fn start_opcua_client_connection<T>(
        &mut self,
        connection: &crate::opcua::OpcUaClientConnectionConfig,
        transport: T,
        worker_tick_interval: std::time::Duration,
    ) -> Result<(), RuntimeError>
    where
        T: crate::opcua::OpcUaClientTransport + Send + 'static,
    {
        let bindings = crate::opcua::resolve_compiled_opcua_client_bindings(self, connection)?;
        let failed = |err: &dyn std::fmt::Display| {
            RuntimeError::IoTransport(
                format!("OPC UA client connection '{}': {err}", connection.name).into(),
            )
        };
        let (bridge, worker) = crate::opcua::OpcUaClientBridge::with_transport(
            connection.clone(),
            transport,
            bindings,
        )
        .map_err(|err| failed(&err))?;
        let worker = worker
            .spawn(worker_tick_interval)
            .map_err(|err| failed(&err))?;
        self.opcua_client
            .add_connection(connection.clone(), bridge, Some(worker));
        Ok(())
    }

    /// Takes `allow`, `[runtime.sockets]`, as what the program's socket blocks may reach from
    /// their next attempt on, those of the blocks already connecting included (specification 49
    /// §3). The program's S7 connections reach the same list (specification 51 §3), and so do its
    /// EtherNet/IP message blocks (specification 50 §3).
    pub fn set_socket_allow_list(&mut self, allow: trust_runtime_core::sockets::SocketAllowList) {
        self.s7.set_allow_list(allow.clone());
        self.enip_messages.set_allow_list(allow.clone());
        self.sockets.set_allow_list(allow);
    }

    /// Keeps the traffic of the program's socket blocks in `traffic`, which the control requests
    /// read, from now on (specification 49 §8 item 3).
    pub fn set_socket_traffic(&mut self, traffic: crate::runtime::SharedTraffic) {
        self.sockets.set_traffic(traffic);
    }

    /// Closes the connection of every socket block of the program and stops every port listening:
    /// the resource stops, and each block connects or listens anew once the program runs and calls
    /// it again (specification 49 §4 item 7 and §5 item 6).
    /// The bytes already handed to the network still go. The S7 connections close too, and open
    /// again with the next scan (specification 51 §5 item 7), and the sessions of the EtherNet/IP
    /// message blocks end (specification 50 §6 item 6): its cyclic connections go on.
    pub fn close_sockets(&mut self) {
        // The S7 workers learn of the stop first, so that a peer that the stop closes, a simulated
        // CPU on a socket block of the program, ends their connections as the stop, not as the
        // peer's close (specification 51 §5 item 7, §8 item 2).
        self.s7.begin_stop();
        self.sockets.reset();
        self.record_socket_events();
        self.close_s7();
        self.reset_enip_messages();
    }

    /// Registers the connections of `config`, an `s7.toml`, whose points bind this program's
    /// globals. Each connection's worker starts with the program's next scan (specification 51 §5
    /// item 7). Nothing is registered when a point does not bind.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] for a point whose global the program does not declare, or
    /// declares with another type (§4 item 6).
    pub fn start_s7_connections(
        &mut self,
        config: &crate::s7::S7Config,
    ) -> Result<(), RuntimeError> {
        let mut bound = Vec::with_capacity(config.connections.len());
        for connection in &config.connections {
            let bindings = crate::s7::resolve_bindings(self, connection)?;
            bound.push((connection, bindings));
        }
        for (connection, bindings) in bound {
            self.s7.add_connection(connection.clone(), bindings);
        }
        Ok(())
    }

    /// Each S7 connection's link: its state, latest error, counters and the qualities of its
    /// points (specification 51 §8 item 7 and §9).
    #[must_use]
    pub fn s7_status(&self) -> Vec<crate::s7::S7LinkStatus> {
        self.s7.status()
    }

    /// The program's S7 connections, for a test that stops their workers (specification 51 §7
    /// item 6).
    #[cfg(test)]
    pub(in crate::runtime) fn s7_connections(&self) -> &super::super::s7_subsystem::S7Subsystem {
        &self.s7
    }

    /// Closes the S7 connections and hands what their links recorded as they closed to the event
    /// store at the current logical time (specification 51 §8 item 2).
    pub(super) fn close_s7(&mut self) {
        let records = self.s7.reset();
        if let Some(debug) = &self.debug {
            for record in records {
                debug.push_runtime_event(RuntimeEvent::S7 {
                    record: Box::new(record),
                    time: self.current_time,
                });
            }
        }
    }

    /// Hands what the socket blocks' links recorded outside a scan, as their connections closed, to
    /// the event store at the current logical time (specification 49 §8 item 2).
    pub(super) fn record_socket_events(&mut self) {
        let records = self.sockets.take_records();
        if let Some(debug) = &self.debug {
            for record in records {
                debug.push_runtime_event(RuntimeEvent::Socket {
                    record: Box::new(record),
                    time: self.current_time,
                });
            }
        }
    }
}

impl Drop for CompiledRuntime {
    /// The runtime shuts down: each cyclic connection of the drivers ends its session or closes its
    /// connection, and what its link counted and the end of its session or connection reach the
    /// event store before the connection goes, so that nothing is lost (specification 50 §5 item 7
    /// and §8 item 2, specification 51 §5 item 7 and §8 item 2).
    fn drop(&mut self) {
        let records = self.enip.shutdown();
        self.push_enip_records(records);
        self.close_s7();
    }
}
