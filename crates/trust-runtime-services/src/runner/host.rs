//! The dispatcher's view of the resource loop: the platform's ports, the installed program's
//! I/O drivers, and the resource state, metrics and events that the loop keeps itself.

use alloc::collections::VecDeque;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::deployment::{ControlMode, DeviceDescriptor};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::fault::FaultSite;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::memory::{Generation, InstanceId};
use trust_runtime_core::native::fault_place::fault_place;
use trust_runtime_core::native::live::io_bindings;
use trust_runtime_core::ports::{HardwareWatchdog, MonotonicClock, MonotonicInstant, WallClock};
use trust_runtime_core::retain::checkpoint::Slot;
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::sockets::traffic::{Part, Piece};
use trust_runtime_core::value::{Duration, Value};

use super::config::ConfigState;
use super::debugger::ChipDebug;
use super::diagnosis::DiagnosisState;
use super::install::InstallState;
use super::live::DeviceLiveValues;
use super::online_change::ChangeState;
use super::state::{Records, ResourceCell};
use super::stepping::StepState;
use crate::access::{AccessRole, AuthFailure, PairingService};
use crate::capabilities::{HeapFacts, LastReset};
use crate::chip::network::NetworkFacts;
use crate::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use crate::debug::Debugger;
use crate::device_settings::{DeviceInterfaces, DeviceSettings};
use crate::events::{NamedPlace, RuntimeEvent};
use crate::firmware::{FirmwareFacts, FirmwareImage};
use crate::installation::Admitted;
use crate::live_values::io_requests::{IoQueuePort, IoSnapshotRead};
use crate::live_values::queues::{ForcedSnapshot, ForcedVarTarget, PendingVarTarget};
use crate::live_values::var_requests::VariableQueuePort;
use crate::live_values::RequestQueueFull;
use crate::loading::deployment_hold::DeploymentHold;
use crate::loading::install::Checked;
use crate::loading::reload;
use crate::method_call::{MethodCall, MethodCallRefusal};
use crate::metrics::RuntimeMetricsSnapshot;
use crate::ports::{
    part_in_memory, AccessPort, AuditRecord, AuditSink, DevicePort, Diagnosis, EventSink,
    ExtensionDispatch, ProgramControl, ProgramIdentities, ProgramIdentity, RecordsPort,
    ResourcePort, StatusPort, TransferSessionError,
};
use crate::protocol::{ControlRequest, ControlResponse};
use crate::resource::commands::{CommandClass, CommandSendError};
use crate::resource::replies::no_installed_program;
use crate::settings::{RuntimeSettings, TokenChange};
use crate::sockets::blocks::Begun;
use crate::status::{IoDriverStatus, StatusSettings};
use crate::trace::requests::{RecordRequest, TraceName, TraceRefusal, TraceStarted, TraceState};
use crate::trace::session::{Device, Program as TraceProgram};
use crate::transfer::{StoredUpload, TransferId, TransferSession};
use crate::variables::{ReadRefusal, ReadSet};

/// What the platform supplies to the resource loop besides the link, the wait, the clock and the
/// installed program: the access rights, the audit sink, the wall clock, the values the platform
/// knows, the operations only the platform answers, the hardware watchdog and the Live Values
/// queues. A request the platform does not answer gets trust-runtime's `unsupported request`.
///
/// The loop hands each audit record to the platform's sink in the pass that serves the request.
/// trust-runtime reports `audit_dropped` when its audit logger thread has ended and the channel
/// to it refuses a record; a device has no audit thread and no channel, so it never reports
/// `audit_dropped`.
pub trait RunnerPlatform:
    AccessPort
    + AuditSink
    + WallClock
    + StatusPort
    + ExtensionDispatch
    + DevicePort
    + HardwareWatchdog
    + IoQueuePort
    + VariableQueuePort
{
    /// The Live Values the runner applies at its cycle phases and the platform answers the
    /// `io.*`, `set` and `var.*` requests from (specification 11, "Live Values"; specification 34
    /// §4.3.1). The platform owns it, and the runner takes a handle on the same state when it
    /// starts ([`DeviceLiveValues`] is a handle), so a platform returns the same one for as long as
    /// its program lives. A device that loads a program in place gives the platform the Live Values
    /// of each program it loads (`unload_program`, then its loader), and the loop takes a handle on
    /// them as that program starts (specification 34 STATE-08).
    fn live_values(&self) -> &DeviceLiveValues;

    /// Work between scans, for example servicing a communication driver; the loop runs it once
    /// per pass, and so does the pass of a debugger hold on a scan, which keeps communication
    /// drivers running as trust-runtime's threads keep running (specification 34, STATE-07). It
    /// must not wait. The default does nothing.
    fn idle(&mut self) {}

    /// When the idle work is next due, for example a network's retransmission or address lease
    /// (specification 34 ARCH-12): the loop's wait ends then at the latest, and no sooner than a
    /// millisecond after it starts. The default has none.
    fn idle_due(&self) -> Option<MonotonicInstant> {
        None
    }

    /// The control mode the platform's deployment record carries (specification 34 §5.1.1,
    /// section 7; specification 11 §6.9): `runtime.control.mode` from the record's configuration.
    /// A platform without a deployment record reports `production`, the record's default.
    fn control_mode(&self) -> ControlMode {
        ControlMode::Production
    }

    /// The settings of the installed program's record, as `config.get` reports them and
    /// `config.set` changed them (specification 11, the runtime configuration contract). The loop
    /// answers both requests from them; a platform that keeps none, the default, answers them
    /// itself.
    fn runtime_settings(&self) -> Option<RuntimeSettings> {
        None
    }

    /// The length of the control token a request must carry, none without one. The token itself is
    /// never reported.
    fn control_token_length(&self) -> Option<usize> {
        None
    }

    /// Whether the control connection requires a token, so that `config.set` cannot clear it
    /// (specification 11, the runtime configuration contract): a device that serves its control
    /// connection over a network requires one. The default does not.
    fn control_token_required(&self) -> bool {
        false
    }

    /// Whether the platform's hardware watchdog takes the interval for a cycle watchdog timeout of
    /// `cycle_timeout_ms` (specification 34 TIME-04). The default takes every timeout.
    fn takes_cycle_timeout_ms(&self, _cycle_timeout_ms: u32) -> bool {
        true
    }

    /// Takes the settings and the token of a `config.set` that every check passed, before its reply
    /// is written. The default keeps nothing.
    fn commit_settings(&mut self, _settings: RuntimeSettings, _token: TokenChange) {}

    /// The transfer session the platform keeps for the transfer operations (specification 34,
    /// PORT-05). A platform without one keeps the default, and the transfer operations are then
    /// unsupported on it, unless the device gave its loop a session of its own
    /// ([`Runner::with_transfers`](crate::runner::Runner::with_transfers)), which the loop uses first.
    ///
    /// # Errors
    ///
    /// [`TransferSessionError::Unsupported`] when the platform keeps no session, and
    /// [`TransferSessionError::Unavailable`] when the session cannot be locked.
    fn with_transfers<R>(
        &self,
        _use_session: impl FnOnce(&mut TransferSession) -> R,
    ) -> Result<R, TransferSessionError> {
        Err(TransferSessionError::Unsupported)
    }

    /// The selected program and the program before it, which `program.active` reports (specification
    /// 34 §11.2). A platform without a program store keeps the default. A loop that was given a
    /// program store answers `program.active` from that store instead
    /// ([`Runner::with_program_store`](crate::runner::Runner::with_program_store)).
    fn program_identities(&self) -> Option<ProgramIdentities> {
        None
    }

    /// Resets the device into the firmware its boot loader selects: after the reply to a
    /// `firmware.install` or a `device.reset` is sent (specification 34 TARGET-04, TARGET-02). On a
    /// chip it does not return. A computer never resets, so the default does nothing.
    fn reset_device(&mut self) {}

    /// The program that ended is dropped: the platform lets go of the values of its record, which a
    /// device that loads a program in place replaces when it loads the next (specification 34
    /// STATE-08). The Live Values of the program that ended hold memory the next program needs, so
    /// they are emptied here. The default does nothing, for a platform that never loads in place.
    fn unload_program(&mut self) {}
}

/// What the dispatcher reads of the installed program while the loop serves a request: whether
/// there is one, and the health of its I/O drivers.
///
/// Between scans that is the program itself. While a debugger holds a scan the program is inside
/// its scan and cannot be asked, so the view is the health its cycle published before the program
/// ran (specification 34, STATE-07).
pub(super) trait ProgramView {
    /// Why no program is installed, when none is.
    fn missing_program(&self) -> Option<&str>;

    /// The health of the program's I/O drivers, in `io.toml` order.
    fn driver_health(&self) -> Vec<IoDriverStatus>;

    /// The memory figure of the installed program (specification 44 §10.4), beside which a
    /// recording leaves an online change its memory (specification 48 RU-59). The default, the
    /// view of a scan a debugger holds, where no recording starts, has none.
    fn program_memory(&self) -> Option<crate::metrics::ProgramMemory> {
        None
    }

    /// Runs one stepped scan of the stopped program (`cycle.step`, specification 11 §6.8.1).
    ///
    /// # Errors
    ///
    /// The [`StepRefusal`] of a step that ran no scan or whose values cannot be read.
    fn step(&self, request: &StepRequest) -> Result<StepOutcome, StepRefusal>;

    /// What a debug read sees of the program (specification 11 §6.13.1; specification 44 §13.2):
    /// its memory between scans, and its held scan's memory and frames while the debugger holds it.
    /// None without a debugger.
    fn compiled_state(&self) -> Option<super::cycle::CompiledView<'_>> {
        None
    }

    /// Runs `with` on the installed program's image and the interval its scans run at, which a
    /// cycle trace records (specification 48 RU-59), whatever the debug surface, and returns
    /// whether there is one. The default is the view of a scan a debugger holds, where no recording
    /// starts.
    fn with_trace_program(
        &self,
        _with: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>, Duration),
    ) -> bool {
        false
    }

    /// The name the debugger gives the variable that `path` names, which a cycle trace's file
    /// uses (specification 48 Appendix C, C.6); none without a program. The default has none.
    fn display_path(&self, _path: &str) -> Option<alloc::string::String> {
        None
    }

    /// Runs `read` on the installed program's image and returns whether there is one: the tables
    /// that resolve a target and type a literal (specification 11, "Live Values"). The default
    /// reads it through [`ProgramView::compiled_state`].
    fn with_image(
        &self,
        read: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>),
    ) -> bool {
        let Some(view) = self.compiled_state() else {
            return false;
        };
        read(&view.memory.image());
        true
    }

    /// The values of `paths` that the last completed scan left (specification 11 §6.8.1,
    /// "Reading variables"). The default is the view of a scan a debugger holds, which is inside
    /// its scan: no completed scan's values are at hand.
    ///
    /// # Errors
    ///
    /// The [`ReadRefusal`] of a set that is not read.
    fn read_variables(&self, _paths: &[String]) -> Result<ReadSet, ReadRefusal> {
        Err(ReadRefusal::Unavailable("a debugger holds the scan".into()))
    }

    /// Writes `value` at `at` into the scan the debugger holds, at once (specification 44 §13.2,
    /// `debug.set`); `None` between scans, where no scan is held and nothing is written.
    fn write_held(
        &self,
        _at: &trust_runtime_core::native::reflect::Located,
        _value: &Value,
    ) -> Option<Result<(), RuntimeError>> {
        None
    }

    /// Makes a tool's method call between scans (`method.call`, specification 44 §13.3). The
    /// default is the view of a scan a debugger holds, which is inside its scan: the kernel's
    /// refusal of a call while a scan runs.
    ///
    /// # Errors
    ///
    /// The [`MethodCallRefusal`] of a call that was not made or whose method faulted.
    fn call_method(&self, _call: &MethodCall) -> Result<Value, MethodCallRefusal> {
        Err(MethodCallRefusal::Refused(
            RuntimeError::ControlError(SmolStr::new_static(
                trust_runtime_core::native::tool::DURING_A_SCAN,
            ))
            .to_string(),
        ))
    }
}

/// The ports the dispatcher reads and acts through while the loop serves a request.
pub(super) struct RunnerHost<'a, P, C> {
    pub(super) platform: &'a P,
    pub(super) program: &'a dyn ProgramView,
    pub(super) resource: &'a ResourceCell,
    pub(super) records: &'a Records<C>,
    pub(super) debug: &'a ChipDebug,
    /// The transfers, the program store and the install the loop keeps.
    pub(super) install: &'a InstallState,
    /// The online change that waits for the program's next boundary.
    pub(super) change: &'a ChangeState,
    /// The diagnosis of a socket block whose reply the loop holds.
    pub(super) diagnosis: &'a DiagnosisState,
    /// The step deferred to the loop.
    pub(super) step: &'a StepState,
    /// The change of a `config.set` and the scheduler's copies it left for the loop.
    pub(super) config: &'a ConfigState,
    /// The cycle traces: the recording on demand and the slot `trace.read` reads.
    pub(super) traces: super::trace::SharedTraces<'a>,
}

impl<P: RunnerPlatform, C> AccessPort for RunnerHost<'_, P, C> {
    fn request_role(
        &self,
        request: &ControlRequest,
        client: Option<&str>,
    ) -> Result<AccessRole, AuthFailure> {
        self.platform.request_role(request, client)
    }

    fn debug_enabled(&self) -> bool {
        self.platform.debug_enabled()
    }

    fn pairing(&self) -> Option<&dyn PairingService> {
        self.platform.pairing()
    }
}

impl<P: RunnerPlatform, C> AuditSink for RunnerHost<'_, P, C> {
    fn record_audit(&self, record: AuditRecord<'_>) -> Option<SmolStr> {
        self.platform.record_audit(record)
    }
}

impl<P, C: MonotonicClock> EventSink for RunnerHost<'_, P, C> {
    fn record_event(&self, event: RuntimeEvent) {
        self.records.push_event(event);
    }
}

impl<P: RunnerPlatform, C> WallClock for RunnerHost<'_, P, C> {
    fn utc_ms(&self) -> Option<u64> {
        self.platform.utc_ms()
    }

    fn set_utc_ms(&self, utc_ms: u64) -> bool {
        self.platform.set_utc_ms(utc_ms)
    }
}

/// The resource loop's own resource. The control mode comes from the platform's deployment
/// record, so `pause` and `resume` take trust-runtime's path for that mode (specification 11
/// §6.9): the scheduler between cycles in production, the debugger in debug. The debugger holds
/// the scan at a statement start (specification 13, "Pause"), and `resume` releases the hold in
/// either mode.
impl<P: RunnerPlatform, C> ResourcePort for RunnerHost<'_, P, C> {
    fn resource_state(&self) -> ResourceState {
        self.resource.state()
    }

    /// The traffic of the program's socket blocks, which its Live Values keep (specification 49
    /// §8 item 3).
    fn traffic_part(&self, link: &str, after: Option<u64>) -> Option<Part> {
        self.platform.live_values().block_traffic_part(link, after)
    }

    fn traffic_pieces(&self, link: &str) -> Option<Vec<Piece>> {
        self.platform.live_values().block_traffic_pieces(link)
    }

    /// Begins the diagnosis of a socket block, whose steps the loop takes over its next passes and
    /// whose reply it holds (specification 34 PORT-05, "A diagnosis of a socket block").
    fn diagnose_link(&self, link: &str) -> Diagnosis {
        match self.platform.live_values().begin_block_diagnosis(link) {
            Begun::Started => {
                self.diagnosis.set_began(link);
                Diagnosis::Deferred
            }
            Begun::NoBlock => Diagnosis::NoBlock,
            Begun::Busy => Diagnosis::Busy,
        }
    }

    fn keep_capture(&self, file: Vec<u8>) -> Option<u64> {
        self.platform.live_values().keep_block_capture(file)
    }

    fn capture_bytes(&self, capture: u64) -> Option<usize> {
        self.platform.live_values().block_capture_bytes(capture)
    }

    fn capture_part(&self, capture: u64, offset: usize, out: &mut [u8]) -> Option<usize> {
        self.platform
            .live_values()
            .block_capture_part(capture, offset, out)
    }

    fn read_variables(&self, paths: &[String]) -> Result<ReadSet, ReadRefusal> {
        self.program.read_variables(paths)
    }

    fn last_error(&self) -> Option<RuntimeError> {
        self.resource.last_error()
    }

    /// The loop itself runs the scan, so a request is served only between scans, or while a
    /// debugger holds a scan, which waits by design and is no hang (specification 11 §6.9).
    fn is_hung(&self) -> bool {
        false
    }

    fn pause_resource(&self) -> Result<(), CommandSendError> {
        self.resource.command(CommandClass::Pause)
    }

    fn resume_resource(&self) -> Result<(), CommandSendError> {
        self.resource.command(CommandClass::Resume)
    }

    fn debug_control_mode(&self) -> bool {
        matches!(self.platform.control_mode(), ControlMode::Debug)
    }

    /// A program with a debugger but without a statement table has no statement start to hold at
    /// (specification 11 §6.13.3). A program that no debugger is attached to is not asked.
    fn debugger_unavailable(&self) -> bool {
        self.program
            .compiled_state()
            .is_some_and(|view| view.sources.is_none())
    }

    fn undebuggable(&self) -> Option<&'static str> {
        if self
            .program
            .compiled_state()
            .is_some_and(|view| view.release)
        {
            return Some(crate::debug::replies::NO_DEBUG_HOOKS);
        }
        None
    }

    fn debugger_pause(&self) {
        self.debug.pause();
    }

    fn debugger_continue(&self) {
        self.debug.resume();
    }

    fn update_pending_restart(&self, update: impl FnOnce(&mut Option<RestartMode>)) {
        self.resource.update_pending_restart(update);
    }

    /// The program takes the place of the process (spec 34 STATE-08).
    fn starts_when_stopped(&self) -> bool {
        true
    }

    /// Why the resource has no program, unless the store holds a container newer than the one the loop
    /// refused or lacked: a `restart` then loads it in place (specification 34 STATE-08). A store that
    /// cannot be ordered keeps the refusal.
    fn missing_program(&self) -> Option<&str> {
        let reason = self.program.missing_program()?;
        if self.install.newer_container().unwrap_or(false) {
            None
        } else {
            Some(reason)
        }
    }

    /// The loop lends its program between scans; a scan that a debugger holds cannot step. A cold
    /// restart that finds a program installed since the program was loaded loads it first, as
    /// `restart` loads it (specification 34 STATE-08), which only the loop can do: the step is
    /// deferred to the loop.
    fn step_cycle(&self, request: &StepRequest) -> Result<StepOutcome, StepRefusal> {
        if request.restart == Some(RestartMode::Cold)
            && self.install.newer_container().unwrap_or(false)
        {
            self.step.defer(request.clone());
            return Err(StepRefusal::Deferred);
        }
        self.program.step(request)
    }

    /// A tool's method call between scans, which a running recording keeps as its next cycle's
    /// change once the call is made (specification 48 RU-59).
    fn call_method(&self, call: &MethodCall) -> Result<Value, MethodCallRefusal> {
        // A recording keeps the call with the wall clock's readings it made (specification 48
        // RU-59).
        let recording = self.traces.arm_call_readings();
        let called = self.program.call_method(call);
        if recording {
            self.traces.method_called(call, called.is_ok());
        }
        called
    }

    /// Starts a recording at the next cycle (`trace.record`), while the resource runs, as a
    /// computer does: the program's image and cycle interval, the device as `status` names it,
    /// the heap the chip can give a recording beside an online change of the program for the
    /// budget, and its UTC time (specification 48 RU-59).
    fn trace_record(&self, request: &RecordRequest) -> Result<TraceStarted, TraceRefusal> {
        let state = self.resource.state();
        if state != ResourceState::Running {
            return Err(TraceRefusal::NotRunning(state));
        }
        let free = StatusPort::recording_room(self);
        let now_utc_ms = self
            .platform
            .utc_ms()
            .and_then(|millis| i64::try_from(millis).ok())
            .unwrap_or(0);
        let device = Device {
            runtime_id: self.platform.runtime_id(),
            platform: self.platform.platform(),
        };
        let resource = SmolStr::new(self.platform.resource_name());
        let mut outcome = Err(TraceRefusal::Unavailable(String::from(
            "no program is installed",
        )));
        self.program
            .with_trace_program(&mut |image, cycle_interval| {
                outcome = match io_bindings(image) {
                    Err(error) => Err(TraceRefusal::Unavailable(error.to_string())),
                    Ok((bindings, binding_names)) => {
                        let program = TraceProgram {
                            image,
                            bindings: &bindings,
                            binding_names: &binding_names,
                            resource: &resource,
                            cycle_interval,
                        };
                        self.traces
                            .with(|traces| {
                                traces.record(request, &program, &device, free, now_utc_ms)
                            })
                            .unwrap_or_else(|| {
                                Err(TraceRefusal::Unavailable(String::from(
                                    "the loop's traces are in use",
                                )))
                            })
                    }
                };
            });
        outcome
    }

    fn trace_state(&self, name: TraceName) -> TraceState {
        self.traces
            .with(|traces| traces.state(name))
            .unwrap_or(TraceState::Unknown)
    }

    fn trace_part(&self, name: TraceName, offset: usize, out: &mut [u8]) -> Option<usize> {
        self.traces
            .with(|traces| traces.part(name, offset, out))
            .flatten()
    }

    /// Ends the recording `trace` at once (`trace.stop`), its trace named as the program names its
    /// variables.
    fn trace_stop(&self, trace: u64) -> TraceState {
        let program = self.program;
        self.traces
            .with(|traces| traces.stop(trace, &mut |path| program.display_path(path)))
            .unwrap_or(TraceState::Unknown)
    }
}

impl<P: RunnerPlatform, C> StatusPort for RunnerHost<'_, P, C> {
    fn resource_name(&self) -> &str {
        self.platform.resource_name()
    }

    fn platform(&self) -> &str {
        self.platform.platform()
    }

    /// The runner's runtime ID is its platform's, which the device without an operating system
    /// knows on its own (specification 11, `status`).
    fn runtime_id(&self) -> &str {
        self.platform.runtime_id()
    }

    /// A device without an operating system keeps control after `shutdown`: its program takes the
    /// place of the process, so it still answers and `restart` starts the program again
    /// (spec 34 STATE-08). The device never asks the platform, which cannot answer otherwise.
    fn program_control(&self) -> ProgramControl {
        ProgramControl::KeepsControl
    }

    /// How the platform admits program images by their signature (specification 44 §5.11).
    fn signature(&self) -> &'static str {
        self.platform.signature()
    }

    fn status_settings(&self) -> Option<StatusSettings> {
        self.platform.status_settings()
    }

    /// The installed program's I/O drivers, then those the platform runs itself.
    fn io_drivers(&self) -> Option<Vec<IoDriverStatus>> {
        let mut drivers = self.program.driver_health();
        drivers.extend(self.platform.io_drivers()?);
        Some(drivers)
    }

    fn realtime_status(&self) -> Option<serde_json::Value> {
        self.platform.realtime_status()
    }

    fn realtime_has_errors(&self) -> Option<bool> {
        self.platform.realtime_has_errors()
    }

    fn openot_persistence(&self) -> Option<serde_json::Value> {
        self.platform.openot_persistence()
    }

    /// The platform's descriptor, so a device answers its own and a hosted runtime the computer's.
    fn device_descriptor(&self) -> DeviceDescriptor {
        self.platform.device_descriptor()
    }

    /// The reset the platform's boot read, `None` on a computer.
    fn last_reset(&self) -> Option<LastReset> {
        self.platform.last_reset()
    }

    fn firmware(&self) -> Option<FirmwareFacts> {
        self.platform.firmware()
    }

    fn network(&self) -> Option<NetworkFacts> {
        self.platform.network()
    }

    fn heap(&self) -> Option<HeapFacts> {
        self.platform.heap()
    }

    /// The platform's room less what an online change of the program that runs takes beside it
    /// (specification 48 RU-59, "Memory").
    fn recording_room(&self) -> Option<usize> {
        super::trace::room_beside_change(
            self.platform.recording_room(),
            self.program.program_memory(),
        )
    }

    fn trace_part_bytes(&self) -> usize {
        self.platform.trace_part_bytes()
    }
}

impl<P: RunnerPlatform, C: MonotonicClock> RecordsPort for RunnerHost<'_, P, C> {
    /// The reason a debugger holds the scan, as trust-runtime's `status` reports it (specification
    /// 11 §6.9).
    fn debug_hold(&self) -> Option<&'static str> {
        self.debug.hold_label()
    }

    /// The place of a fault of the installed program, from its image's tables, as a computer names
    /// it (specification 11, the fault entry); a fault of a program that a restart or an online
    /// change replaced names none.
    fn fault_place(&self, site: FaultSite) -> Option<NamedPlace> {
        if site.generation != self.platform.generation() {
            return None;
        }
        let mut found = None;
        self.program.with_trace_program(&mut |image, _| {
            found = fault_place(image, site).map(|place| NamedPlace {
                pou: place.pou.into(),
                file: place.file.into(),
                line: place.line,
            });
        });
        found
    }

    fn control_mode_label(&self) -> Option<String> {
        let label = match self.platform.control_mode() {
            ControlMode::Production => "production",
            ControlMode::Debug => "debug",
        };
        Some(String::from(label))
    }

    fn metrics_snapshot(&self) -> Option<RuntimeMetricsSnapshot> {
        self.records.metrics_snapshot()
    }

    fn event_capacity(&self) -> Option<usize> {
        Some(self.records.event_capacity())
    }

    fn read_events<R>(&self, read: impl FnOnce(&VecDeque<RuntimeEvent>) -> R) -> Option<R> {
        self.records.read_events(read)
    }

    /// The loop's own session when the device gave it one, else the platform's.
    fn with_transfers<R>(
        &self,
        use_session: impl FnOnce(&mut TransferSession) -> R,
    ) -> Result<R, TransferSessionError> {
        if self.install.keeps_transfers() {
            self.install.with_transfers(use_session)
        } else {
            self.platform.with_transfers(use_session)
        }
    }

    /// An upload in the loop's own session, written into its program store while the resource is
    /// Stopped (specification 34 §5.1), else in the platform's session.
    fn begin_upload(
        &self,
        bytes: u64,
        digest: [u8; 32],
    ) -> Result<Result<TransferId, String>, TransferSessionError> {
        if self.install.keeps_transfers() {
            let stopped = matches!(self.resource.state(), ResourceState::Stopped);
            self.install.begin_upload(bytes, digest, stopped)
        } else {
            self.platform.with_transfers(|session| {
                session
                    .begin(bytes, digest)
                    .map_err(|error| error.to_string())
            })
        }
    }

    /// A part of an upload in the loop's own session, which a store upload writes into the store
    /// (specification 34 §5.1), else in the platform's session.
    fn receive_part(
        &self,
        transfer: TransferId,
        offset: u64,
        encoded: &str,
        crc: u32,
    ) -> Result<Result<usize, String>, TransferSessionError> {
        if self.install.keeps_transfers() {
            self.install.receive_part(transfer, offset, encoded, crc)
        } else {
            self.platform
                .with_transfers(|session| part_in_memory(session, transfer, offset, encoded, crc))
        }
    }

    /// The bytes of an upload the loop wrote into its store, where they lie in its slot.
    fn stored_upload(&self, upload: &StoredUpload) -> Option<&'static [u8]> {
        self.install.stored_region(upload)
    }

    /// Begins the stepped commit of an upload the loop wrote into its store: its header and magic
    /// (specification 34 §5.1, §11.2).
    fn commit_stored(
        &self,
        upload: StoredUpload,
        checked: Checked,
    ) -> Result<ProgramIdentity, String> {
        self.install.begin_stored(upload, checked)
    }

    fn program_identities(&self) -> Option<ProgramIdentities> {
        self.platform.program_identities()
    }

    /// The identities of the loop's own program store when it has one, read in bounded reads, else the
    /// platform's (specification 34 §11.2).
    fn read_program_identities(&self) -> Result<Option<ProgramIdentities>, String> {
        match self.install.identities() {
            Some(identities) => identities.map(Some).map_err(|error| error.to_string()),
            None => Ok(self.platform.program_identities()),
        }
    }

    /// Whether the device gave its loop a program store (specification 34 §11.2).
    fn has_program_store(&self) -> bool {
        self.install.has_store()
    }

    /// The retained-value check of an install, read from the newest checkpoint (decision G13).
    fn check_retained_values(&self, admitted: &Admitted<'_>) -> Result<(), RuntimeError> {
        self.install.check_retained(admitted)
    }

    /// Begins the stepped commit of the checked container; the loop writes the `installed` reply
    /// when the last step is done (specification 34 §11.2, PORT-05).
    fn commit_program(&self, container: Vec<u8>) -> Result<ProgramIdentity, String> {
        self.install.begin(container)
    }

    /// The deployment hold of this boot, measured on the platform's clock, which a restart of the
    /// program does not set back (specification 34 §11.2, "The deployment hold").
    fn with_deployment_hold<R>(
        &self,
        use_hold: impl FnOnce(&mut DeploymentHold, MonotonicInstant) -> R,
    ) -> Option<R> {
        let now = self.records.monotonic_now();
        self.install.with_hold(|hold| use_hold(hold, now))
    }

    /// A firmware upload in the loop's own session, written into the firmware slot the chip does not
    /// run from (specification 34 TARGET-04).
    fn begin_firmware_upload(
        &self,
        bytes: u64,
        digest: [u8; 32],
    ) -> Result<Result<TransferId, String>, TransferSessionError> {
        if !self.install.keeps_transfers() {
            return self
                .platform
                .with_transfers(|_| Err(String::from("unsupported request")));
        }
        self.install.begin_firmware_upload(bytes, digest)
    }

    fn is_firmware_upload(&self, transfer: TransferId) -> bool {
        self.install.is_firmware_upload(transfer)
    }

    /// Whether the device gave its loop firmware slots (specification 34 TARGET-04).
    fn has_firmware_slots(&self) -> bool {
        self.install.has_firmware()
    }

    /// Begins the stepped commit of a checked firmware upload; the loop writes the `installed` reply
    /// when the slot is selected and then resets the chip (specification 34 TARGET-04).
    fn commit_firmware(&self, upload: StoredUpload) -> Result<(FirmwareImage, Slot), String> {
        self.install.begin_firmware(&upload)
    }
}

impl<P: RunnerPlatform, C: MonotonicClock> RunnerHost<'_, P, C> {
    /// `bytecode.reload` on a loop that can change its program online (specification 34 §11.3): the
    /// shared rule admits the request ([`reload::admit`]), and the change is queued for the program's
    /// next boundary. The reply built here is `reloaded`, with the bindings of the HMI that the change
    /// accepted as broken ([`reload::reloaded`]), which the loop holds and writes when the change is
    /// applied; a failure replaces it (the loop's `finish_change`). A loop that has no program to
    /// change refuses with the reason it has none.
    fn queue_online_change(&self, request: &ControlRequest) -> ControlResponse {
        let id = request.id;
        let change = match reload::admit(id, request.params.clone(), self) {
            Ok(change) => change,
            Err(refusal) => return refusal,
        };
        if let Some(reason) = self.program.missing_program() {
            return no_installed_program(id, reason);
        }
        match self.change.begin(change.program) {
            Ok(()) => reload::reloaded(id, &change.broken),
            Err(refusal) => ControlResponse::error(id, refusal),
        }
    }
}

impl<P: RunnerPlatform, C> DevicePort for RunnerHost<'_, P, C> {
    fn device_interfaces(&self) -> Option<DeviceInterfaces> {
        self.platform.device_interfaces()
    }

    fn device_settings(&self) -> Result<Option<(u32, DeviceSettings)>, String> {
        self.platform.device_settings()
    }

    fn store_device_settings(&self, settings: &DeviceSettings) -> Result<u32, String> {
        self.platform.store_device_settings(settings)
    }

    /// The loop resets the device once the reply is sent (specification 34 TARGET-02).
    fn request_device_reset(&self) -> bool {
        self.install.request_reset();
        true
    }
}

impl<P: RunnerPlatform, C: MonotonicClock> ExtensionDispatch for RunnerHost<'_, P, C> {
    /// The loop answers `bytecode.reload` itself when it was given a loader that builds candidates;
    /// every other operation, and `bytecode.reload` on a loop without one, goes to the platform.
    fn dispatch_extension(&self, request: &ControlRequest) -> Option<ControlResponse> {
        if request.r#type == reload::OPERATION && self.change.enabled() {
            return Some(self.queue_online_change(request));
        }
        if let Some(response) = self.answer_config(request) {
            return Some(response);
        }
        self.platform.dispatch_extension(request)
    }

    /// The loop's own debugger answers the debug operations when a debugger is attached to the
    /// program (specification 44 §13.2); a program without one leaves them to the platform, which
    /// has none.
    fn debugger(&self) -> Option<&dyn Debugger> {
        self.program
            .compiled_state()
            .is_some()
            .then_some(self as &dyn Debugger)
    }

    fn audit_details(&self, request: &ControlRequest) -> Option<serde_json::Value> {
        self.platform.audit_details(request)
    }
}

/// The platform owns the Live Values queues and the published snapshot, as `ControlState` does
/// for trust-runtime; the loop only passes them through.
impl<P: RunnerPlatform, C> IoQueuePort for RunnerHost<'_, P, C> {
    fn io_snapshot(&self) -> IoSnapshotRead {
        self.platform.io_snapshot()
    }

    fn enqueue_io_write(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.platform.enqueue_io_write(address, value)
    }

    fn force_io(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.platform.force_io(address, value)
    }

    fn release_io(&self, address: &IoAddress) {
        self.platform.release_io(address);
    }

    /// The image of the installed program, whose bindings type a value at an address
    /// (specification 11, "Live Values").
    fn with_program_image(
        &self,
        read: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>),
    ) -> bool {
        self.program.with_image(read)
    }
}

impl<P: RunnerPlatform, C> VariableQueuePort for RunnerHost<'_, P, C> {
    fn generation(&self) -> Generation {
        self.platform.generation()
    }

    fn enqueue_var_write(
        &self,
        target: PendingVarTarget,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        self.platform.enqueue_var_write(target, value)
    }

    fn enqueue_var_writes(
        &self,
        writes: Vec<(PendingVarTarget, Value)>,
    ) -> Result<(), RequestQueueFull> {
        self.platform.enqueue_var_writes(writes)
    }

    fn force_var(&self, target: ForcedVarTarget, value: Value) -> Result<(), RequestQueueFull> {
        self.platform.force_var(target, value)
    }

    fn release_global(&self, name: &str) {
        self.platform.release_global(name);
    }

    fn release_retain(&self, name: &str) {
        self.platform.release_retain(name);
    }

    fn release_instance(&self, instance: InstanceId, name: &str) {
        self.platform.release_instance(instance, name);
    }

    fn forced_snapshot(&self) -> ForcedSnapshot {
        self.platform.forced_snapshot()
    }

    /// The image of the installed program, whose tables resolve a target and its declared type
    /// (specification 11, "Live Values").
    fn with_program_image(
        &self,
        read: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>),
    ) -> bool {
        self.program.with_image(read)
    }
}
