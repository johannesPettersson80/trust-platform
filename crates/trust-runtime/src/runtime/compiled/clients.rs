//! The protocol clients of a compiled program on a computer (specification 11's ADS and OPC UA
//! clients, the OpenOT telemetry; specification 44 §13.3): their points bind the program's globals
//! by name, and their samples and outputs cross at the boundaries of its scan, as they do for the
//! bytecode engine; the telemetry reads its producers by their full names after the scan. The
//! program's own socket blocks reach what `[runtime.sockets]` allows (specification 49).

use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::ports::MonotonicInstant;

use super::super::ads_subsystem::AdsSubsystem;
use super::super::bound_global::GlobalPort;
use super::super::client_link::ClientLink;
use super::super::enip_subsystem::EnipSubsystem;
use super::super::opcua_client_subsystem::OpcUaClientSubsystem;
use super::named::NamedVariable;
use super::{CompiledRuntime, StepOutcome, StepRefusal, StepRequest};
use crate::config::OpenOtTelemetryConfig;
use crate::debug::RuntimeEvent;
use crate::error::RuntimeError;
use crate::value::{format_user_value, Duration, Value};

/// Begins the points of the clients' connections, which go on, anew with what their globals hold in
/// `program`: it has started, its retained values restored, and no tool has written one yet
/// (specification 11, "Points that are read and written" items 1 and 4).
fn begin_anew(
    enip: &mut EnipSubsystem,
    ads: &mut AdsSubsystem,
    opcua: &mut OpcUaClientSubsystem,
    program: &mut impl GlobalPort,
) {
    enip.program_started(program);
    ads.program_started(program);
    opcua.program_started(program);
}

impl CompiledRuntime {
    /// One stepped scan of the cycle, whose restart begins the clients' points anew before the scan runs:
    /// a device that connects while it runs takes no command of the run before.
    pub(super) fn step_clients_anew(
        &mut self,
        request: &StepRequest,
        restart_at: Duration,
        deadline: Option<MonotonicInstant>,
    ) -> Result<StepOutcome, StepRefusal> {
        let (enip, ads) = (&mut self.enip, &mut self.ads);
        let opcua = &mut self.opcua_client;
        self.cycle
            .step_from(request, restart_at, deadline, &mut |program| {
                begin_anew(enip, ads, opcua, program);
            })
    }

    /// The program stopped or faulted: a device that connects from now on gets nothing that the program wrote
    /// before (specification 11, "Points that are read and written").
    pub(super) fn clients_stopped(&self) {
        self.ads.program_stopped();
        self.opcua_client.program_stopped();
        self.enip.program_stopped();
        self.s7.program_stopped();
    }

    /// The program has started ([`begin_anew`]).
    pub(super) fn clients_started(&mut self) {
        begin_anew(
            &mut self.enip,
            &mut self.ads,
            &mut self.opcua_client,
            self.cycle.program_mut(),
        );
    }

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
        self.names().global(name)
    }

    /// The program instance's variable `name`, `Instance.Variable`, names, as an MQTT tag binds
    /// to it; none for a name that names no program instance's own variable, and for a variable's
    /// name alone (specification 32 §5).
    #[must_use]
    pub fn program_variable(&self, name: &str) -> Option<NamedVariable> {
        self.names().program_variable(name)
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
        let bindings = crate::ads::resolve_compiled_bindings(&self.names(), &connection.points)
            .map_err(|err| RuntimeError::InvalidConfig(failed(&err).into()))?;
        let (bridge, worker) = crate::ads::AdsConnectionBridge::with_transport(transport, bindings)
            .map_err(|err| RuntimeError::IoTransport(failed(&err).into()))?;
        let worker = worker
            .spawn(worker_tick_interval)
            .map_err(|err| RuntimeError::IoTransport(failed(&err).into()))?;
        self.ads.add_connection(
            connection.route.clone(),
            bridge,
            worker,
            self.cycle.program_mut(),
        );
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
        let bindings =
            crate::opcua::resolve_compiled_opcua_client_bindings(&self.names(), connection)?;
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
        self.opcua_client.add_connection(
            connection.clone(),
            bridge,
            Some(worker),
            self.cycle.program_mut(),
        );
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
        self.clients_stopped();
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
            let bindings = crate::s7::resolve_bindings(&self.names(), connection)?;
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

#[cfg(test)]
mod tests {
    use trust_runtime_services::cycle_step::{StepRefusal, StepRequest};

    use crate::debug::DebugControl;
    use crate::harness::TestHarness;
    use crate::opcua::{
        parse_opcua_client_toml, resolve_compiled_opcua_client_bindings, OpcUaClientBridge,
    };
    use crate::value::{Duration, Value};
    use crate::{CompiledRuntime, RestartMode};

    const PROGRAM: &str = "VAR_GLOBAL command : INT := 5; END_VAR
        PROGRAM Main
        VAR seen : INT; END_VAR
        seen := command;
        END_PROGRAM";

    /// Leave the worker stopped so every waiting command can be inspected before it goes out.
    fn connected(source: &str) -> (TestHarness, OpcUaClientBridge) {
        let mut harness = TestHarness::from_source(source).expect("the program builds");
        let runtime = harness.runtime_mut();
        let config = parse_opcua_client_toml(
            r#"[[connections]]
            name = "line"
            endpoint_url = "opc.tcp://127.0.0.1:4840"
            [[connections.points]]
            var = "command"
            node_id = "ns=2;i=3"
            type = "int"
            access = "read_write""#,
        )
        .expect("a shared point");
        let connection = &config.connections[0];
        let bindings = resolve_compiled_opcua_client_bindings(&runtime.names(), connection)
            .expect("the point binds");
        let bridge = OpcUaClientBridge::new(bindings).expect("the bridge");
        runtime.opcua_client.add_connection(
            connection.clone(),
            bridge.clone(),
            None,
            runtime.cycle.program_mut(),
        );
        (harness, bridge)
    }

    /// Only a step that actually restarts the program drops its waiting command. Looking at the
    /// request alone drops it on a bad name, and checking success alone keeps it on a bad input.
    #[test]
    fn a_stepped_restart_drops_the_previous_runs_command() {
        let (mut harness, bridge) = connected(PROGRAM);
        let runtime = harness.runtime_mut();
        let mut request = StepRequest {
            time: Duration::from_millis(10),
            restart: Some(RestartMode::Cold),
            inputs: Vec::new(),
            direct_inputs: Vec::new(),
            watch: vec!["absent".into()],
            watch_direct: Vec::new(),
            run: None,
            io: false,
        };
        runtime.execute_cycle().expect("the first scan");
        for invalid in [false, true] {
            runtime
                .write_variable("command", &Value::Int(1))
                .expect("1");
            runtime.execute_cycle().expect("queue 1");
            assert!(matches!(
                runtime.step(&request, Duration::ZERO),
                Err(StepRefusal::Name { .. })
            ));
            assert_eq!(bridge.pending_write("command"), Some(Value::Int(1)));
            request.watch.clear();
            if invalid {
                request
                    .inputs
                    .push(("command".into(), Value::String("bad".into())));
                assert!(matches!(
                    runtime.step(&request, Duration::ZERO),
                    Err(StepRefusal::Write { .. })
                ));
            } else {
                runtime.step(&request, Duration::ZERO).expect("the restart");
            }
            assert_eq!(bridge.pending_write("command"), None);
            request.watch.push("absent".into());
        }
    }

    /// Specification 11, "Points that are read and written": a server that connects while the program is
    /// stopped or faulted gets nothing that the program wrote before, until the program runs a scan. Catches
    /// a runtime that does not tell its clients of a fault or of a stop, which would send the 1 to a device
    /// that was just switched on, and one that keeps the program's values back for good.
    #[test]
    fn a_server_that_connects_while_the_program_stands_still_waits_for_a_scan() {
        let source = PROGRAM.replace(
            "seen := command;",
            "seen := command; IF command = 3 THEN seen := seen / zero; END_IF",
        );
        let (mut harness, bridge) = connected(&source.replace("seen : INT", "seen, zero : INT"));
        let runtime = harness.runtime_mut();
        runtime.execute_cycle().expect("the first scan");
        let gives = |runtime: &mut CompiledRuntime, value| {
            runtime
                .write_variable("command", &Value::Int(value))
                .expect("a value");
            runtime.execute_cycle()
        };
        gives(runtime, 1).expect("1 waits");
        bridge.connects();
        assert!(bridge.sends(), "the program runs");

        gives(runtime, 3).expect_err("a division by zero");
        assert_eq!(bridge.pending_write("command"), Some(Value::Int(1)));
        bridge.connects();
        assert!(!bridge.sends(), "the program is faulted");
        runtime.restart(RestartMode::Cold).expect("a restart");
        gives(runtime, 2).expect("2 waits");
        assert!(bridge.sends(), "the program runs again");

        runtime.close_sockets();
        bridge.connects();
        assert!(!bridge.sends(), "the program is stopped");
        gives(runtime, 4).expect("4 waits");
        assert!(bridge.sends(), "the program runs again");
    }

    /// The starting value is 5, before the first scan applies the tool's 7. Sampling the start
    /// during the input phase loses that command, also after a restart.
    #[test]
    fn a_tool_can_write_before_the_first_scan_of_each_run() {
        let (mut harness, bridge) = connected(PROGRAM);
        let runtime = harness.runtime_mut();
        let tools = DebugControl::new();
        runtime.set_debug_control(tools.clone());
        for restart in [None, Some(RestartMode::Cold), Some(RestartMode::Warm)] {
            if let Some(mode) = restart {
                runtime.restart(mode).expect("the program restarts");
            }
            assert_eq!(runtime.read_global("command"), Ok(Value::Int(5)));
            tools
                .try_enqueue_global_write("command", Value::Int(7))
                .expect("the tool's write");
            runtime.execute_cycle().expect("the first scan");
            assert_eq!(bridge.pending_write("command"), Some(Value::Int(7)));
        }
    }

    /// An online change keeps a waiting command until the point's type changes. Reusing the old
    /// bounds would keep 300, and sampling the new start in the first scan would miss the tool's 7.
    #[test]
    fn a_tool_can_write_before_the_first_scan_of_a_changed_subrange() {
        let source = |upper| {
            let body = PROGRAM.replace("command : INT", "command : Level");
            format!("TYPE Level : INT (0..{upper}); END_TYPE\n{body}")
        };
        let (mut harness, bridge) = connected(&source(500));
        harness
            .runtime_mut()
            .execute_cycle()
            .expect("the first scan");
        harness
            .runtime_mut()
            .write_variable("command", &Value::Int(300))
            .expect("300 fits");
        harness.runtime_mut().execute_cycle().expect("queue 300");
        harness.reload_source(&source(500)).expect("same bounds");
        assert_eq!(bridge.pending_write("command"), Some(Value::Int(300)));
        harness.reload_source(&source(100)).expect("new bounds");
        assert_eq!(bridge.pending_write("command"), None);
        let runtime = harness.runtime_mut();
        runtime
            .write_variable("command", &Value::Int(7))
            .expect("7");
        runtime.execute_cycle().expect("the first changed scan");
        assert_eq!(bridge.pending_write("command"), Some(Value::Int(7)));
    }

    /// A warm start takes its baseline from retained memory. Recording the declared 5 or the first
    /// scan's value would miss a tool's change from the restored 9 back to 5.
    #[test]
    fn a_warm_start_notes_the_retained_value() {
        let (mut harness, bridge) = connected(&PROGRAM.replace("VAR_GLOBAL", "VAR_GLOBAL RETAIN"));
        let runtime = harness.runtime_mut();
        runtime
            .write_variable("command", &Value::Int(9))
            .expect("9");
        runtime.restart(RestartMode::Warm).expect("a warm restart");
        assert_eq!(runtime.read_global("command"), Ok(Value::Int(9)));
        runtime
            .write_variable("command", &Value::Int(5))
            .expect("5");
        runtime.execute_cycle().expect("the first scan");
        assert_eq!(bridge.pending_write("command"), Some(Value::Int(5)));
    }
}
