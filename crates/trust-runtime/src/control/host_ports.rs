//! The ports of the shared control services over the host's `ControlState` (spec 34 ARCH-11).
//!
//! Each method reads or locks the same field, with the same poison handling, as the host code it
//! replaced: a poisoned value is reported unavailable, a poisoned control mode counts as
//! production, a poisoned restart slot or event store is left untouched, and the resource state
//! accessors keep their own poison panics.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;

use smol_str::SmolStr;
use trust_runtime_core::deployment::DeviceDescriptor;
use trust_runtime_core::fault::FaultSite;
use trust_runtime_core::memory::{Generation, InstanceId};
use trust_runtime_core::native::fault_place::fault_place;
use trust_runtime_core::ports::{MonotonicInstant, WallClock};
use trust_runtime_services::access::{AccessRole, AuthFailure, PairingService};
use trust_runtime_services::capabilities::LastReset;
use trust_runtime_services::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use trust_runtime_services::events::{store_event, NamedPlace, RuntimeEvent};
use trust_runtime_services::identify::IdentifyState;
use trust_runtime_services::installation::{self, Admitted};
use trust_runtime_services::live_values::io_requests::{IoQueuePort, IoSnapshotRead};
use trust_runtime_services::live_values::io_snapshot::IoSnapshot as PortableIoSnapshot;
use trust_runtime_services::live_values::queues::{
    ForcedSnapshot, ForcedVarTarget, PendingVarTarget,
};
use trust_runtime_services::live_values::var_requests::VariableQueuePort;
use trust_runtime_services::live_values::RequestQueueFull;
use trust_runtime_services::loading::deployment_hold::DeploymentHold;
use trust_runtime_services::loading::project_clients::{ProjectClient, ProjectClients};
use trust_runtime_services::method_call::{MethodCall, MethodCallRefusal};
use trust_runtime_services::metrics::RuntimeMetricsSnapshot;
use trust_runtime_services::ports::{
    AccessPort, AuditRecord, AuditSink, BrokenBinding, EventSink, ExtensionDispatch,
    ProgramControl, ProgramIdentities, ProgramIdentity, RecordsPort, ResourcePort, StatusPort,
    TransferSessionError, SCAN_THREAD,
};
use trust_runtime_services::resource::commands::CommandSendError;
use trust_runtime_services::simulator_advance::{runs_cycles, Advance, AdvanceRefusal, Advanced};
use trust_runtime_services::simulator_replay::{ReplayRefusal, ReplayReport};
use trust_runtime_services::status::{IoDriverStatus, StatusSettings};
use trust_runtime_services::transfer::TransferSession;
use trust_runtime_services::variables::{ReadRefusal, ReadSet};

use crate::config::ControlMode;
use crate::deployment::program_store::{self, Payload, StoreError};
use crate::deployment::{clients, configuration_apply};
use crate::error::RuntimeError;
use crate::io::IoAddress;
use crate::scheduler::{Clock, ResourceCommand, ResourceState, TraceStart, TraceStop};
use crate::value::Value;
use crate::RestartMode;

use super::{
    audit, auth, comm_handlers, control_event_time_now, handlers, status_handlers, ControlRequest,
    ControlResponse, ControlState,
};
use crate::runtime::lock_traces;
use trust_runtime_services::trace::requests::{
    RecordRequest, TraceName, TraceRefusal, TraceStarted, TraceState,
};

impl ControlState {
    /// Whether a `restart` request is queued whose restart has not yet run (specification 11
    /// §6.8.1, "Simulator for machine tests").
    fn restart_queued(&self) -> bool {
        self.pending_restart
            .lock()
            .is_ok_and(|queued| queued.is_some())
    }
}

impl AccessPort for ControlState {
    fn request_role(
        &self,
        request: &ControlRequest,
        client: Option<&str>,
    ) -> Result<AccessRole, AuthFailure> {
        auth::resolve_request_role(request, self, client)
    }

    fn debug_enabled(&self) -> bool {
        self.debug_enabled.load(Ordering::Relaxed)
    }

    /// The runtime's pairing store, `pairings.json` in the folder of its runtime files
    /// ([`crate::security::pairing::PAIRING_FILE`]), which the shared `pair.*`
    /// requests use; a runtime without a bundle has none and answers `pairing unavailable`.
    fn pairing(&self) -> Option<&dyn PairingService> {
        self.pairing
            .as_deref()
            .map(|store| store as &dyn PairingService)
    }

    /// Keeps the service's accepted heartbeat beside its service token, for the fleet topology's
    /// service clients (specification 11 §6.8.1a).
    fn note_service_heartbeat(&self, service: &str, period_ms: Option<u64>) {
        if let Some(store) = &self.pairing {
            store.note_heartbeat(service, period_ms);
        }
    }
}

impl AuditSink for ControlState {
    fn record_audit(&self, record: AuditRecord<'_>) -> Option<SmolStr> {
        audit::record_audit(self, record)
    }
}

impl EventSink for ControlState {
    /// Stores `event` in the project's event store, which keeps the newest
    /// `runtime.events.capacity` events (specification 11, the event store). A settings or event
    /// store that cannot be read drops the event, as the store being unwritable does.
    fn record_event(&self, event: RuntimeEvent) {
        let capacity = self
            .settings
            .lock()
            .ok()
            .map(|settings| settings.event_capacity);
        if let Some(capacity) = capacity
            && let Ok(mut events) = self.events.lock()
        {
            store_event(&mut events, event, capacity);
        }
    }
}

impl WallClock for ControlState {
    /// The host's clock is always set, so control events always carry their time; a clock before
    /// the epoch reads as the epoch, as before.
    fn utc_ms(&self) -> Option<u64> {
        Some(u64::try_from(control_event_time_now().as_millis()).unwrap_or(0))
    }
}

impl ResourcePort for ControlState {
    fn resource_state(&self) -> ResourceState {
        self.resource.state()
    }

    /// Read on the scan thread between scans; a scan a debugger holds is inside its scan, and the
    /// scan thread answers no command until it goes on (specification 11 §6.8.1).
    fn read_variables(&self, paths: &[String]) -> Result<ReadSet, ReadRefusal> {
        if self.debug.hold_label().is_some() {
            return Err(ReadRefusal::Unavailable(
                "a debugger holds the scan".to_string(),
            ));
        }
        self.resource.read_variables(paths)
    }

    fn last_error(&self) -> Option<RuntimeError> {
        self.resource.last_error()
    }

    fn is_hung(&self) -> bool {
        self.resource.is_hung()
    }

    /// Only a call of the scan thread can have returned since the request found the resource hung: an
    /// operation's hang stays (specification 44 NX-33).
    fn hung_call(&self) -> SmolStr {
        self.resource.hung_call().unwrap_or(SCAN_THREAD)
    }

    fn pause_resource(&self) -> Result<(), CommandSendError> {
        self.resource.pause()
    }

    fn pause_waits(&self) -> bool {
        self.resource.pause_waits()
    }

    fn resume_resource(&self) -> Result<(), CommandSendError> {
        self.resource.resume()
    }

    fn debug_control_mode(&self) -> bool {
        let mode = self
            .control_mode
            .lock()
            .map(|value| *value)
            .unwrap_or(ControlMode::Production);
        matches!(mode, ControlMode::Debug)
    }

    fn debugger_pause(&self) {
        if let Some(compiled) = self.debug.compiled() {
            compiled.pause();
        }
    }

    fn debugger_continue(&self) {
        if let Some(compiled) = self.debug.compiled() {
            compiled.resume();
        }
    }

    fn update_pending_restart(&self, update: impl FnOnce(&mut Option<RestartMode>)) {
        if let Ok(mut guard) = self.pending_restart.lock() {
            let pending: &mut Option<RestartMode> = &mut guard;
            update(pending);
        }
    }

    /// `shutdown` stops the program and leaves the process and its scan thread running, so a
    /// stopped resource takes a restart and starts the installed program again (spec 34 STATE-08).
    fn starts_when_stopped(&self) -> bool {
        true
    }

    /// Why the resource started without a program, until the project folder holds one installed
    /// since: a program that `program.install` writes as `program.tpi` lets the next `restart` load
    /// and start it, as it starts the installed program after a `shutdown` (specification 11 §6.8,
    /// the first bullet; specification 34, STATE-08). When the launch refused the folder's program,
    /// which stays there, only program files other than those it refused are a program installed
    /// since. The folder is looked at on each call, so an install needs no word to the resource.
    fn missing_program(&self) -> Option<&str> {
        let reason = self.resource.missing_program()?;
        let installed = self.project_root.as_deref().is_some_and(|root| {
            match self.resource.refused_program() {
                None => root.join(crate::native::PROGRAM_IMAGE_FILE).is_file(),
                Some(refused) => crate::deployment::program_files_identity(root)
                    .is_some_and(|files| files != *refused),
            }
        });
        (!installed).then_some(reason)
    }

    /// The scan thread runs the step in its stopped wait (specification 11 section 6.8.1); the
    /// request waits for its answer as long as a reload waits for its commit.
    fn step_cycle(&self, request: &StepRequest) -> Result<StepOutcome, StepRefusal> {
        let (reply, replies) = std::sync::mpsc::channel();
        let command = ResourceCommand::StepCycle {
            request: Box::new(request.clone()),
            respond_to: reply,
        };
        match self.resource.send_command(command) {
            Ok(()) => {}
            Err(CommandSendError::Full) => return Err(StepRefusal::Busy),
            Err(CommandSendError::Closed) => {
                return Err(StepRefusal::NotStopped(self.resource.state()));
            }
        }
        replies.recv_timeout(STEP_WAIT).unwrap_or_else(|_| {
            Err(StepRefusal::Unavailable(format!(
                "the scan thread did not answer the step within {} s",
                STEP_WAIT.as_secs()
            )))
        })
    }

    fn advance_simulator(
        &self,
        advance: Advance,
        faulted: &dyn Fn() -> bool,
    ) -> Result<Advanced, AdvanceRefusal> {
        // Only a simulator's resource runs on a clock that its test moves (specification 11
        // §6.8.1, "Simulator for machine tests"); every other runs on the computer's clock.
        let Some(clock) = self.resource.clock().stepped_clock() else {
            return Err(AdvanceRefusal::ClockNotManual);
        };
        let resource = &self.resource;
        // A restart that a `restart` request queued takes effect before the advance's cycles: the
        // loop runs it when it next looks, at once when woken, and empties the slot once the restart
        // and the state it leaves are done, so the cycles are the restarted program's.
        if self.restart_queued() {
            resource.clock().wake();
            clock.wait_until(&|| !self.restart_queued())?;
        }
        let runs = || runs_cycles(resource.state()) && !resource.is_hung() && !faulted();
        // A resource that runs no cycles from the start, as one a halting fault left faulted, has
        // no fault of this advance to wait for: its advance answers at once.
        let running = runs();
        let advanced = clock.advance(advance, &runs)?;
        let halted = || resource.state() == ResourceState::Faulted;
        if running && (faulted() || halted()) {
            // The loop applies the fault policy after it records the fault, and the fault reaches
            // the events through their own thread: the answer waits for both, so that it gives the
            // state the policy left, a halt's faulted resource or a restart's running one, and the
            // fault that ended the advance.
            let active = || runs_cycles(resource.state()) && !resource.is_hung();
            clock.settle(&active)?;
            if halted() {
                clock.wait_until(faulted)?;
            }
        }
        Ok(advanced)
    }

    /// The scan thread makes the call between two scans (specification 44 section 13.3); the
    /// request waits for its answer as long as a step waits for its own.
    fn call_method(&self, call: &MethodCall) -> Result<Value, MethodCallRefusal> {
        let (reply, replies) = std::sync::mpsc::channel();
        let command = ResourceCommand::CallMethod {
            call: Box::new(call.clone()),
            respond_to: reply,
        };
        match self.resource.send_command(command) {
            Ok(()) => {}
            Err(CommandSendError::Full) => return Err(MethodCallRefusal::Busy),
            Err(CommandSendError::Closed) => {
                return Err(MethodCallRefusal::NotRunning(self.resource.state()));
            }
        }
        replies.recv_timeout(STEP_WAIT).unwrap_or_else(|_| {
            Err(MethodCallRefusal::Refused(format!(
                "the scan thread did not answer the call within {} s",
                STEP_WAIT.as_secs()
            )))
        })
    }

    /// The scan thread replays the trace between two scans, before the simulator's first
    /// (specification 48 RU-60); only a simulator, whose test moves its clock, replays one.
    fn replay_trace(&self, trace: Vec<u8>) -> Result<ReplayReport, ReplayRefusal> {
        if self.resource.clock().stepped_clock().is_none() {
            return Err(ReplayRefusal::ClockNotManual);
        }
        let (reply, replies) = std::sync::mpsc::channel();
        let command = ResourceCommand::ReplayTrace {
            trace,
            respond_to: reply,
        };
        match self.resource.send_command(command) {
            Ok(()) => {}
            Err(CommandSendError::Full) => {
                return Err(ReplayRefusal::Unavailable(
                    "the scan thread's queue is full: ask again".to_string(),
                ));
            }
            Err(CommandSendError::Closed) => {
                return Err(ReplayRefusal::Unavailable(format!(
                    "the resource does not run ({:?})",
                    self.resource.state()
                )));
            }
        }
        replies.recv_timeout(REPLAY_WAIT).unwrap_or_else(|_| {
            Err(ReplayRefusal::Unavailable(format!(
                "the scan thread did not finish the replay within {} s",
                REPLAY_WAIT.as_secs()
            )))
        })
    }

    /// The scan thread arms the recording between two scans, with the memory it reserves
    /// (specification 48 RU-59); a resource that does not run records nothing.
    fn trace_record(&self, request: &RecordRequest) -> Result<TraceStarted, TraceRefusal> {
        let state = self.resource.state();
        if state != ResourceState::Running {
            return Err(TraceRefusal::NotRunning(state));
        }
        let (reply, replies) = std::sync::mpsc::channel();
        let command = ResourceCommand::StartTrace(Box::new(TraceStart {
            request: request.clone(),
            runtime_id: self.runtime_id.clone(),
            platform: crate::runtime_id::platform(),
            traces: std::sync::Arc::clone(&self.traces),
            respond_to: reply,
        }));
        self.resource
            .send_command(command)
            .map_err(|_| TraceRefusal::NotRunning(self.resource.state()))?;
        replies.recv_timeout(STEP_WAIT).unwrap_or_else(|_| {
            Err(TraceRefusal::Unavailable(format!(
                "the scan thread did not arm the recording within {} s",
                STEP_WAIT.as_secs()
            )))
        })
    }

    fn trace_state(&self, name: TraceName) -> TraceState {
        lock_traces(&self.traces).state(name)
    }

    fn trace_part(&self, name: TraceName, offset: usize, out: &mut [u8]) -> Option<usize> {
        lock_traces(&self.traces).part(name, offset, out)
    }

    fn traffic_part(
        &self,
        link: &str,
        after: Option<u64>,
    ) -> Option<trust_runtime_core::sockets::traffic::Part> {
        self.traffic.part(link, after)
    }

    fn traffic_pieces(
        &self,
        link: &str,
    ) -> Option<Vec<trust_runtime_core::sockets::traffic::Piece>> {
        self.traffic.pieces(link)
    }

    /// The block as the scans last showed it, tested against the `[runtime.sockets]` lists the
    /// blocks have now. The steps run on this client's thread, which they hold up to the block's
    /// `Timeout`, after the block's attempt that runs, if one does (specification 49 §8 item 4).
    fn diagnose_link(&self, link: &str) -> Option<trust_runtime_core::sockets::diagnose::Report> {
        let allow = self.settings.lock().ok()?.sockets.clone();
        crate::runtime::diagnose_link(&self.traffic, link, &allow)
    }

    fn keep_capture(&self, file: Vec<u8>) -> Option<u64> {
        Some(self.traffic.keep_capture(file))
    }

    fn capture_bytes(&self, capture: u64) -> Option<usize> {
        self.traffic.capture_bytes(capture)
    }

    fn capture_part(&self, capture: u64, offset: usize, out: &mut [u8]) -> Option<usize> {
        self.traffic.capture_part(capture, offset, out)
    }

    /// The scan thread ends the recording between two scans; without one, the slot answers.
    fn trace_stop(&self, trace: u64) -> TraceState {
        let (reply, replies) = std::sync::mpsc::channel();
        let command = ResourceCommand::StopTrace(TraceStop {
            trace,
            traces: std::sync::Arc::clone(&self.traces),
            respond_to: reply,
        });
        if self.resource.send_command(command).is_ok()
            && let Ok(state) = replies.recv_timeout(STEP_WAIT)
        {
            return state;
        }
        lock_traces(&self.traces).state(TraceName::Id(trace))
    }
}

/// How long `cycle.step` waits for the scan thread's answer, the commit bound of a reload.
const STEP_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// How long `simulator.replay` waits for the scan thread to run a trace's cycles, which a long trace
/// takes minutes for.
const REPLAY_WAIT: std::time::Duration = std::time::Duration::from_secs(600);

impl StatusPort for ControlState {
    fn resource_name(&self) -> &str {
        self.resource_name.as_str()
    }

    /// The operating system and CPU architecture this binary is built for, for example
    /// `linux-x86_64`.
    fn platform(&self) -> &str {
        crate::runtime_id::platform()
    }

    /// The runtime's stable runtime ID (specification 11, `status` and runtime discovery): the
    /// same value the runtime announces by mDNS. It is resolved once, where the state is built: a
    /// project's `.trust-runtime/runtime_id`, or the resource name for a state without an
    /// installed project, which never creates a file.
    fn runtime_id(&self) -> &str {
        self.runtime_id.as_str()
    }

    /// `shutdown` stops the program and keeps trust-runtime running, so a stopped runtime still
    /// answers and takes a `restart` (spec 34 STATE-08). Only the explicit exit, a signal or a
    /// stopped service ends the process.
    fn program_control(&self) -> ProgramControl {
        ProgramControl::KeepsControl
    }

    /// `trusted` while the computer's `device.toml` names keys to trust, or cannot be read, when the
    /// runtime admits no image at all (specification 44 §5.11).
    fn signature(&self) -> &'static str {
        match crate::native::computer_trusted_keys() {
            Ok([]) => "none",
            _ => "trusted",
        }
    }

    fn status_settings(&self) -> Option<StatusSettings> {
        let settings = self.settings.lock().ok()?;
        Some(StatusSettings {
            execution_backend: crate::execution_backend::EXECUTION_BACKEND,
            execution_backend_source: settings.execution_backend_source.as_str(),
            simulation_enabled: settings.simulation.enabled,
            simulation_time_scale: settings.simulation.time_scale,
            simulation_mode: settings.simulation.mode_label.clone(),
            simulation_warning: settings.simulation.warning.clone(),
        })
    }

    fn io_drivers(&self) -> Option<Vec<IoDriverStatus>> {
        self.io_health.lock().ok().map(|drivers| drivers.clone())
    }

    fn realtime_status(&self) -> Option<serde_json::Value> {
        let realtime = self.realtime_status.lock().ok()?;
        Some(status_handlers::realtime_status_json(&realtime))
    }

    fn realtime_has_errors(&self) -> Option<bool> {
        let realtime = self.realtime_status.lock().ok()?;
        Some(!realtime.errors.is_empty())
    }

    fn openot_persistence(&self) -> Option<serde_json::Value> {
        status_handlers::openot_persistence_status_json(self).ok()
    }

    /// A computer's descriptor (specification 34, HOST-02); the `capabilities` operation reports
    /// it (specification 11, the runtime device capabilities contract).
    /// A computer, with the keys of its `device.toml` that an install checks a program's signature
    /// against (specification 44 §5.11). A file that cannot be read names no key here; the runtime
    /// then admits no image at the load and names the file's error.
    fn device_descriptor(&self) -> DeviceDescriptor {
        DeviceDescriptor {
            trusted_keys: crate::native::computer_trusted_keys().unwrap_or(&[]),
            ..DeviceDescriptor::hosted(crate::components::COMPONENTS)
        }
    }

    /// A computer starts as a new process and has no last reset (specification 11, the runtime
    /// device capabilities contract).
    fn last_reset(&self) -> Option<LastReset> {
        None
    }
}

impl RecordsPort for ControlState {
    fn debug_hold(&self) -> Option<&'static str> {
        self.debug.hold_label()
    }

    /// The place of a fault of the program that runs now, from its image's tables (specification
    /// 11, the fault entry); a fault of a program that a restart or an online change replaced names
    /// none.
    fn fault_place(&self, site: FaultSite) -> Option<NamedPlace> {
        if site.generation() != Some(self.debug.generation()) {
            return None;
        }
        let admitted = self.debug.program_image()?;
        let image = admitted.image();
        fault_place(&image, site).map(NamedPlace::from)
    }

    fn control_mode_label(&self) -> Option<String> {
        let mode = self.control_mode.lock().ok()?;
        Some(format!("{:?}", *mode).to_ascii_lowercase())
    }

    fn metrics_snapshot(&self) -> Option<RuntimeMetricsSnapshot> {
        self.metrics.lock().ok().map(|metrics| metrics.snapshot())
    }

    fn event_capacity(&self) -> Option<usize> {
        let settings = self.settings.lock().ok()?;
        Some(settings.event_capacity)
    }

    fn read_events<R>(&self, read: impl FnOnce(&VecDeque<RuntimeEvent>) -> R) -> Option<R> {
        let events = self.events.lock().ok()?;
        let store: &VecDeque<RuntimeEvent> = &events;
        Some(read(store))
    }

    /// The process's transfer session. A session whose lock is poisoned cannot be used, so the
    /// transfer operations answer `transfer session unavailable`, as the other values do.
    fn with_transfers<R>(
        &self,
        use_session: impl FnOnce(&mut TransferSession) -> R,
    ) -> Result<R, TransferSessionError> {
        match self.transfers.lock() {
            Ok(mut session) => Ok(use_session(&mut session)),
            Err(_) => Err(TransferSessionError::Unavailable),
        }
    }

    /// The program of the project (specification 34 §11.2): the bundle `current` names and the one
    /// before it when the project is a store's `current` link, and otherwise the project's own program,
    /// with no previous one (see `program_store::identities`). A resource that started without the
    /// program that its launch refused has no active program while that program stays in its folder
    /// (specification 34, STATE-08).
    fn program_identities(&self) -> Option<ProgramIdentities> {
        let mut identities =
            crate::deployment::program_store::identities(self.project_root.as_deref()?)?;
        if self.resource.refused_program().is_some() && self.missing_program().is_some() {
            identities.active = None;
        }
        Some(identities)
    }

    /// The identify state of the project's `[runtime.identify] output` (specification 11,
    /// "Identify"). It is held by the handle that the runtime shares with this state, so `identify`
    /// and the blink of the scan and of the scheduler's waits use one state; a project without the
    /// setting has none.
    fn with_identify<R>(
        &self,
        use_identify: impl FnOnce(&mut dyn IdentifyState) -> R,
    ) -> Option<R> {
        self.identify.with_identify(use_identify)
    }

    /// The runtime's one deployment hold, which the web interface's deployment and rollback check
    /// too (specification 34 §11.2, "The deployment hold").
    fn with_deployment_hold<R>(
        &self,
        use_hold: impl FnOnce(&mut DeploymentHold, MonotonicInstant) -> R,
    ) -> Option<R> {
        Some(self.deployment_hold.with(use_hold))
    }

    /// The project folder is the program store `program.install` commits to (specification 34
    /// §11.2). A state with no project folder is an IDE shell with nothing to install into.
    fn has_program_store(&self) -> bool {
        self.project_root.is_some()
    }

    /// The retained-value check of specification 11 §6.7.1 (decision G13): the warm start of `admitted`
    /// with the project's retain file, which is only read.
    fn check_retained_values(&self, admitted: &Admitted<'_>) -> Result<(), RuntimeError> {
        let root = self
            .project_root
            .as_deref()
            .ok_or_else(|| RuntimeError::InvalidBundle("no project folder".into()))?;
        crate::deployment::program_store::check_retained(root, admitted.program)
    }

    /// The bindings of the HMI that this runtime's web server serves which the program image
    /// `program` would break, those that the program the HMI's checks read takes and it does not:
    /// the running program, and while the resource is Stopped the installed one (specification 39
    /// §16.2 item 2, §16.4 item 6), read from the program's image as the web server reads the
    /// running program's. The image is an installation's, which it admitted, or an online change's
    /// before it is queued. None while no HMI is served or no program runs.
    fn broken_hmi_bindings(&self, program: &[u8]) -> Result<Vec<BrokenBinding>, String> {
        // An image that cannot be read breaks no binding here: an installation admitted its image
        // before this check, and the scan refuses an online change's image that it cannot read,
        // with its own reason (specification 11 §6.7.1).
        let Ok(image) = trust_runtime_core::native::image::Image::parse(program) else {
            return Ok(Vec::new());
        };
        let program = crate::hmi::binding_checks::RunningProgram::new(image);
        // While the resource is Stopped, an installation that waits for its start is the program
        // that the new one replaces (specification 39 §16.2 item 2).
        let current = crate::control::hmi_ports::checked_image(self)?;
        let current = current
            .as_ref()
            .map(crate::control::hmi_ports::CheckedImage::program)
            .transpose()?;
        let broken = crate::control::hmi_ports::hmi_exchange(self)
            .program_change
            .broken(
                &program,
                current
                    .as_ref()
                    .map(|current| current as &dyn crate::hmi::binding_checks::CheckedProgram),
            )?;
        Ok(broken
            .into_iter()
            .map(|problem| BrokenBinding {
                file: problem.file,
                line: problem.line,
                message: problem.message,
            })
            .collect())
    }

    /// Commits the checked container as the project's program through the program store (specification
    /// 34 §11.2), together with the project's configuration that its record carries and with
    /// `project`, its clients and what its program may reach ("A computer takes the project's
    /// configuration" and "… clients"). Returns the identity the store gives it and the clients that
    /// the runtime took.
    fn commit_program(
        &self,
        container: Vec<u8>,
        project: &ProjectClients,
    ) -> Result<(ProgramIdentity, Vec<ProjectClient>), String> {
        let root = self
            .project_root
            .as_deref()
            .ok_or_else(|| String::from("no project folder"))?;
        let sequenced =
            installation::decode_sequenced(&container).map_err(|error| error.to_string())?;
        let record =
            trust_runtime_core::deployment::DeploymentRecord::decode(sequenced.installed.record)
                .map_err(|error| error.to_string())?;
        let program = sequenced.installed.program;
        let install = || {
            let mut changes = Payload {
                files: configuration_apply::files_for(root, &record.configuration)?,
                ..Payload::default()
            };
            let taken = clients::add_to(&mut changes, root, program, project)?;
            Ok((program_store::install(root, changes, program)?, taken))
        };
        let installed = install().map_err(|error: StoreError| error.to_string())?;
        // The stopped scan thread notes it: its next stepped cold restart loads the program
        // (specification 11 section 6.8.1). A `restart` loads it after any stop.
        let _ = self
            .resource
            .send_command(ResourceCommand::ProgramInstalled);
        Ok(installed)
    }
}

impl IoQueuePort for ControlState {
    /// The published snapshot of the host's snapshot slot. A slot that cannot be read answers
    /// `I/O snapshot unavailable`; a slot that holds no snapshot yet answers `no snapshot
    /// available`, as the host's `io.list` and `io.read` answer today.
    fn io_snapshot(&self) -> IoSnapshotRead {
        match self.io_snapshot.lock() {
            Ok(guard) => match guard.as_ref() {
                Some(snapshot) => IoSnapshotRead::Published(PortableIoSnapshot::from(snapshot)),
                None => IoSnapshotRead::Missing,
            },
            Err(_) => IoSnapshotRead::Unavailable,
        }
    }

    fn enqueue_io_write(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.debug.try_enqueue_io_write(address, value)
    }

    fn force_io(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.debug.try_force_io(address, value)
    }

    fn release_io(&self, address: &IoAddress) {
        self.debug.release_io(address);
    }

    /// The image of the program the resource runs, whose bindings type a value at an address
    /// (specification 11, "Live Values").
    fn with_program_image(
        &self,
        read: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>),
    ) -> bool {
        program_image(self, read)
    }
}

/// Runs `read` on the image of the program the resource runs, which the debugger holds without the
/// program's memory; `false` before a program is set.
fn program_image(
    state: &ControlState,
    read: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>),
) -> bool {
    let Some(image) = state.debug.program_image() else {
        return false;
    };
    read(&image.image());
    true
}

impl VariableQueuePort for ControlState {
    fn generation(&self) -> Generation {
        self.debug.generation()
    }

    fn enqueue_var_write(
        &self,
        target: PendingVarTarget,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        match target {
            PendingVarTarget::Global(name) => self.debug.try_enqueue_global_write(name, value),
            PendingVarTarget::Retain(name) => self.debug.try_enqueue_retain_write(name, value),
            PendingVarTarget::Instance(generation, instance, name) => self
                .debug
                .try_enqueue_instance_write(generation, instance, name, value),
            PendingVarTarget::Local(frame, name) => {
                self.debug.try_enqueue_local_write(frame, name, value)
            }
        }
    }

    fn enqueue_var_writes(
        &self,
        writes: Vec<(PendingVarTarget, Value)>,
    ) -> Result<(), RequestQueueFull> {
        self.debug.try_enqueue_var_writes(writes)
    }

    fn force_var(&self, target: ForcedVarTarget, value: Value) -> Result<(), RequestQueueFull> {
        match target {
            ForcedVarTarget::Global(name) => self.debug.try_force_global(name, value),
            ForcedVarTarget::Retain(name) => self.debug.try_force_retain(name, value),
            ForcedVarTarget::Instance(generation, instance, name) => self
                .debug
                .try_force_instance(generation, instance, name, value),
        }
    }

    fn release_global(&self, name: &str) {
        self.debug.release_global(name);
    }

    fn release_retain(&self, name: &str) {
        self.debug.release_retain(name);
    }

    fn release_instance(&self, instance: InstanceId, name: &str) {
        self.debug.release_instance(instance, name);
    }

    fn forced_snapshot(&self) -> ForcedSnapshot {
        self.debug.forced_snapshot()
    }

    /// The image of the program the resource runs, whose tables resolve a target and its declared
    /// type (specification 11, "Live Values").
    fn with_program_image(
        &self,
        read: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>),
    ) -> bool {
        program_image(self, read)
    }
}

/// A computer keeps no device settings: its operating system holds them (specification 34
/// TARGET-02), so the device requests answer `unsupported request`.
impl trust_runtime_services::ports::DevicePort for ControlState {}

impl ExtensionDispatch for ControlState {
    fn dispatch_extension(&self, request: &ControlRequest) -> Option<ControlResponse> {
        handlers::dispatch(request, self)
    }

    fn audit_details(&self, request: &ControlRequest) -> Option<serde_json::Value> {
        comm_handlers::audit_details_for_comm_request(
            request.r#type.as_str(),
            request.params.as_ref(),
        )
    }
}
