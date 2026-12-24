//! A platform for the contract tests: every port over plain fields, recording what the shared
//! services ask of it.

use alloc::collections::VecDeque;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use serde_json::json;
use smol_str::SmolStr;
use trust_runtime_core::deployment::DeviceDescriptor;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::memory::{Generation, InstanceId};
use trust_runtime_core::ports::{MonotonicClock, MonotonicInstant, WallClock};
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::value::Value;

use crate::access::pairing::{PairingFile, PairingPort, PairingService, Pairings};
use crate::access::{resolve_role, AccessRole, AuthFailure};
use crate::capabilities::LastReset;
use crate::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use crate::events::{RuntimeEvent, EVENT_STORE_CAPACITY};
use crate::identify::{Identify, IdentifyOutput, IdentifyState};
use crate::installation::Admitted;
use crate::live_values::io_requests::{IoQueuePort, IoSnapshotRead};
use crate::live_values::queues::{
    ForcedSnapshot, ForcedVarTarget, LiveValueQueues, PendingVarTarget,
};
use crate::live_values::var_requests::VariableQueuePort;
use crate::live_values::RequestQueueFull;
use crate::loading::deployment_hold::DeploymentHold;
use crate::metrics::RuntimeMetricsSnapshot;
use crate::ports::{
    AccessPort, AuditRecord, AuditSink, BrokenBinding, EventSink, ExtensionDispatch,
    ProgramControl, ProgramIdentities, ProgramIdentity, RecordsPort, ResourcePort, StatusPort,
    TransferSessionError,
};
use crate::project_clients::{ProjectClient, ProjectClients};
use crate::protocol::{ControlRequest, ControlResponse};
use crate::resource::commands::CommandSendError;
use crate::status::{IoDriverStatus, StatusSettings};
use crate::tests::runner_ports::TestClock;
use crate::transfer::TransferSession;

/// The wall time the fake platform reports, in Unix milliseconds.
pub(crate) const WALL_TIME_MS: u64 = 1_792_108_800_000;

/// The identify output of the fake platform: it records every drive with the time the clock
/// showed, in milliseconds, and refuses to be made ready or to be driven when a test says so.
#[derive(Clone, Default)]
pub(crate) struct RecordingOutput {
    clock: TestClock,
    /// Every drive, as the clock's reading in milliseconds and the level.
    pub(crate) drives: Rc<RefCell<Vec<(u128, bool)>>>,
    /// How many times the output was made ready.
    pub(crate) prepares: Rc<Cell<u32>>,
    /// The failure of the next preparation, if a test set one.
    pub(crate) prepare_failure: Rc<RefCell<Option<RuntimeError>>>,
    /// The failure of every drive while a test keeps one set.
    pub(crate) drive_failure: Rc<RefCell<Option<RuntimeError>>>,
}

impl RecordingOutput {
    /// An output that reads the time from `clock`.
    pub(crate) fn on(clock: &TestClock) -> Self {
        Self {
            clock: clock.clone(),
            ..Self::default()
        }
    }

    /// The drives so far.
    pub(crate) fn drives(&self) -> Vec<(u128, bool)> {
        self.drives.borrow().clone()
    }
}

impl IdentifyOutput for RecordingOutput {
    fn prepare(&mut self) -> Result<(), RuntimeError> {
        self.prepares.set(self.prepares.get() + 1);
        match self.prepare_failure.borrow_mut().take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn drive(&mut self, on: bool) -> Result<(), RuntimeError> {
        if let Some(error) = self.drive_failure.borrow().clone() {
            return Err(error);
        }
        let now = self.clock.now().since_origin().as_millis();
        self.drives.borrow_mut().push((now, on));
        Ok(())
    }
}

/// The identify state a test gives the fake platform.
pub(crate) type FakeIdentify = Identify<TestClock, RecordingOutput>;

/// One audit record as the fake platform stored it.
#[derive(Debug, Clone)]
pub(crate) struct StoredAudit {
    pub(crate) request_id: u64,
    pub(crate) request_type: String,
    pub(crate) correlation_id: Option<String>,
    pub(crate) ok: bool,
    pub(crate) error: Option<String>,
    pub(crate) auth_present: bool,
    pub(crate) client: Option<String>,
    pub(crate) details: Option<serde_json::Value>,
}

/// What the platform was asked to do to the scan, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    SchedulerPause,
    SchedulerResume,
    DebuggerPause,
    DebuggerContinue,
}

#[allow(clippy::struct_excessive_bools)] // one flag per platform condition under test
pub(crate) struct FakeHost {
    pub(crate) resource_name: &'static str,
    /// The platform the fake host reports, standing for the computer the tests run on.
    pub(crate) platform: &'static str,
    /// The stable runtime ID the fake host reports.
    pub(crate) runtime_id: &'static str,
    pub(crate) control_token: Option<&'static str>,
    pub(crate) requires_auth: bool,
    pub(crate) pairing: Option<(&'static str, AccessRole)>,
    pub(crate) debug_enabled: bool,
    pub(crate) audits: RefCell<Vec<StoredAudit>>,
    pub(crate) events: RefCell<VecDeque<RuntimeEvent>>,
    pub(crate) state: Cell<ResourceState>,
    pub(crate) last_error: Option<RuntimeError>,
    pub(crate) hung: bool,
    /// What did not return, in a refusal.
    pub(crate) hung_call: &'static str,
    /// Refuses every scheduler command with this error and then reports this state.
    pub(crate) command_refusal: Option<(CommandSendError, ResourceState)>,
    /// Whether a queued pause waits for the scan.
    pub(crate) pause_waits: bool,
    pub(crate) debug_mode: bool,
    pub(crate) actions: RefCell<Vec<Action>>,
    pub(crate) pending_restart: RefCell<Option<RestartMode>>,
    /// Values that cannot be read: `settings`, `io`, `metrics`, `realtime`, `control_mode`,
    /// `openot`, `event_capacity`, `events` or `restart_slot`.
    pub(crate) unreadable: Vec<&'static str>,
    pub(crate) debug_hold: Option<&'static str>,
    pub(crate) io_drivers: Vec<IoDriverStatus>,
    pub(crate) metrics: RuntimeMetricsSnapshot,
    /// The newest events the fake platform's event store keeps.
    pub(crate) event_capacity: usize,
    pub(crate) realtime_errors: bool,
    pub(crate) extension_calls: RefCell<Vec<String>>,
    /// The wall clock: [`WALL_TIME_MS`], or `None` while the time is not set.
    pub(crate) utc_ms: Option<u64>,
    /// Whether `restart` starts a stopped resource (a device without an operating system).
    pub(crate) starts_when_stopped: bool,
    /// The Live Values queues: I/O writes, variable writes and active forces.
    pub(crate) live_values: RefCell<LiveValueQueues>,
    /// The published I/O snapshot the shared `io.*` operations answer from.
    pub(crate) io_snapshot: RefCell<IoSnapshotRead>,
    /// The installation generation an instance-targeted request is resolved in.
    pub(crate) generation: Generation,
    /// Why a device has no installed program, when it has none.
    pub(crate) missing_program: Option<&'static str>,
    /// The device descriptor the `capabilities` operation reports; a computer's by default.
    pub(crate) device_descriptor: DeviceDescriptor,
    /// The reset the platform's boot read; `None` for a computer, which starts as a new process.
    pub(crate) last_reset: Option<LastReset>,
    /// The program-control posture the fake host reports.
    pub(crate) program_control: ProgramControl,
    /// The transfer session the transfer operations use; `None` for a platform without one.
    pub(crate) transfers: Option<RefCell<TransferSession>>,
    /// The identities `program.active` reports; `None` for a platform without a program store.
    pub(crate) program_identities: Option<ProgramIdentities>,
    /// The identify state; `None` for a platform without an identify output.
    pub(crate) identify: Option<Rc<RefCell<FakeIdentify>>>,
    /// Whether the platform keeps a program store that `program.install` commits to.
    pub(crate) has_program_store: bool,
    /// The retained-value check's refusal text, when the check refuses.
    pub(crate) retained_refusal: Option<&'static str>,
    /// What the HMI binding check of an install answers: the bindings the program breaks, or why
    /// the check could not run.
    pub(crate) hmi_bindings: Result<Vec<BrokenBinding>, &'static str>,
    /// The programs whose HMI bindings were checked, in order.
    pub(crate) binding_checks: RefCell<Vec<Vec<u8>>>,
    /// The containers the commit was asked to store, in order.
    pub(crate) commits: RefCell<Vec<Vec<u8>>>,
    /// What each commit was given of the project beside the program.
    pub(crate) committed_projects: RefCell<Vec<ProjectClients>>,
    /// Whether the platform takes the project's clients, as a computer does and a chip does not.
    pub(crate) takes_clients: bool,
    /// The identity a commit gives the program; `None` refuses every commit.
    pub(crate) commit_identity: Option<ProgramIdentity>,
    /// The steps the platform was asked to run, in order.
    pub(crate) steps: RefCell<Vec<StepRequest>>,
    /// The services' heartbeats the runtime accepted, each with the period it named, in order.
    pub(crate) heartbeats: RefCell<Vec<(String, Option<u64>)>>,
    /// What every step answers; `None` for a platform without stepped scans.
    pub(crate) step_answer: Option<Result<StepOutcome, StepRefusal>>,
    /// What `variables.read` reads, and the paths it was asked for, in order.
    pub(crate) variables: Result<crate::variables::ReadSet, crate::variables::ReadRefusal>,
    pub(crate) variable_reads: RefCell<Vec<Vec<String>>>,
    /// The runtime's pairings, which the service requests read their service tokens from; none
    /// unless a test gives them.
    pub(crate) pairings: Option<RefCell<Pairings<MemoryPairings>>>,
    /// The image of the program the variable requests write, which they resolve their paths and
    /// types against; none unless a test gives one.
    pub(crate) program_image: Option<Vec<u8>>,
    /// The runtime's deployment hold, which every runtime keeps.
    pub(crate) deployment_hold: RefCell<DeploymentHold>,
    /// The reading of the monotonic clock that the hold is measured on, in whole seconds from the
    /// clock's origin; a test moves it on.
    pub(crate) monotonic_s: Cell<u64>,
    /// When a test sets it, each commit asks for the deployment hold as another client would while
    /// the install runs, and keeps the answer in `holds_asked_at_commit`.
    pub(crate) ask_hold_at_commit: bool,
    pub(crate) holds_asked_at_commit: RefCell<Vec<ControlResponse>>,
    /// The one socket block's link and its traffic, when a test gives them (`comm.traffic`).
    pub(crate) traffic: Option<(&'static str, trust_runtime_core::sockets::traffic::Traffic)>,
    /// The latest capture of the traffic, with its id (`comm.traffic` with `"format": "pcapng"`).
    pub(crate) capture: RefCell<Option<(u64, Vec<u8>)>>,
    /// The one socket block's link and the diagnosis its runtime gives, when a test gives them
    /// (`comm.diagnose`).
    pub(crate) diagnosis: Option<(&'static str, trust_runtime_core::sockets::diagnose::Report)>,
}

/// Pairings kept in memory: an empty file, writes that succeed, and zero bytes as random numbers,
/// so that every token is 43 `A`.
pub(crate) struct MemoryPairings;

impl PairingPort for MemoryPairings {
    fn load(&mut self) -> Result<PairingFile, String> {
        Ok(PairingFile::default())
    }

    fn save(&mut self, _file: &PairingFile) -> Result<(), String> {
        Ok(())
    }

    fn random(&mut self, bytes: &mut [u8]) -> Result<(), String> {
        bytes.fill(0);
        Ok(())
    }
}

impl FakeHost {
    /// A running runtime in production mode without access control.
    pub(crate) fn running() -> Self {
        Self {
            resource_name: "RESOURCE",
            platform: "test-platform",
            runtime_id: "test-runtime-id",
            control_token: None,
            requires_auth: false,
            pairing: None,
            debug_enabled: true,
            audits: RefCell::new(Vec::new()),
            events: RefCell::new(VecDeque::new()),
            state: Cell::new(ResourceState::Running),
            last_error: None,
            hung: false,
            hung_call: "resource scan thread",
            command_refusal: None,
            pause_waits: false,
            debug_mode: false,
            actions: RefCell::new(Vec::new()),
            pending_restart: RefCell::new(None),
            unreadable: Vec::new(),
            debug_hold: None,
            io_drivers: Vec::new(),
            metrics: RuntimeMetricsSnapshot::default(),
            event_capacity: EVENT_STORE_CAPACITY,
            realtime_errors: false,
            extension_calls: RefCell::new(Vec::new()),
            utc_ms: Some(WALL_TIME_MS),
            starts_when_stopped: false,
            live_values: RefCell::new(LiveValueQueues::new()),
            io_snapshot: RefCell::new(IoSnapshotRead::Missing),
            generation: Generation::FIRST,
            missing_program: None,
            device_descriptor: DeviceDescriptor::hosted(
                &trust_runtime_core::components::Component::ALL,
            ),
            last_reset: None,
            program_control: ProgramControl::Process,
            transfers: None,
            program_identities: None,
            identify: None,
            has_program_store: false,
            retained_refusal: None,
            hmi_bindings: Ok(Vec::new()),
            binding_checks: RefCell::new(Vec::new()),
            commits: RefCell::new(Vec::new()),
            committed_projects: RefCell::new(Vec::new()),
            takes_clients: false,
            commit_identity: None,
            steps: RefCell::new(Vec::new()),
            heartbeats: RefCell::new(Vec::new()),
            step_answer: None,
            variables: Err(crate::variables::ReadRefusal::NoCompletedScan),
            variable_reads: RefCell::new(Vec::new()),
            pairings: None,
            program_image: None,
            deployment_hold: RefCell::new(DeploymentHold::default()),
            monotonic_s: Cell::new(0),
            ask_hold_at_commit: false,
            holds_asked_at_commit: RefCell::new(Vec::new()),
            traffic: None,
            capture: RefCell::new(None),
            diagnosis: None,
        }
    }

    /// This host with an identify output measured on `clock`; the returned state is the one the
    /// host answers `identify` from, so a test can tick it, and the returned output holds the
    /// drives.
    pub(crate) fn with_identify_output(
        mut self,
        clock: &TestClock,
    ) -> (Self, Rc<RefCell<FakeIdentify>>, RecordingOutput) {
        let output = RecordingOutput::on(clock);
        let identify = Rc::new(RefCell::new(Identify::new(clock.clone(), output.clone())));
        self.identify = Some(Rc::clone(&identify));
        (self, identify, output)
    }

    /// The actions taken so far.
    pub(crate) fn actions(&self) -> Vec<Action> {
        self.actions.borrow().clone()
    }

    /// The audit records written so far.
    pub(crate) fn audits(&self) -> Vec<StoredAudit> {
        self.audits.borrow().clone()
    }

    fn readable(&self, value: &str) -> bool {
        !self.unreadable.contains(&value)
    }

    fn send(&self, action: Action) -> Result<(), CommandSendError> {
        if let Some((error, state)) = self.command_refusal {
            self.state.set(state);
            return Err(error);
        }
        self.actions.borrow_mut().push(action);
        Ok(())
    }
}

impl AccessPort for FakeHost {
    fn request_role(
        &self,
        request: &ControlRequest,
        client: Option<&str>,
    ) -> Result<AccessRole, AuthFailure> {
        resolve_role(
            request.auth.as_deref(),
            self.control_token,
            self.requires_auth,
            client,
            |token| {
                self.pairing
                    .filter(|(paired, _)| *paired == token)
                    .map(|(_, role)| role)
            },
        )
    }

    fn debug_enabled(&self) -> bool {
        self.debug_enabled
    }

    fn pairing(&self) -> Option<&dyn PairingService> {
        self.pairings
            .as_ref()
            .map(|pairings| pairings as &dyn PairingService)
    }

    fn note_service_heartbeat(&self, service: &str, period_ms: Option<u64>) {
        self.heartbeats
            .borrow_mut()
            .push((service.to_string(), period_ms));
    }
}

impl AuditSink for FakeHost {
    fn record_audit(&self, record: AuditRecord<'_>) -> Option<SmolStr> {
        let mut audits = self.audits.borrow_mut();
        audits.push(StoredAudit {
            request_id: record.request_id,
            request_type: String::from(record.request_type.as_str()),
            correlation_id: record.correlation_id.map(String::from),
            ok: record.ok,
            error: record.error.as_deref().map(String::from),
            auth_present: record.auth_present,
            client: record.client.map(String::from),
            details: record.details,
        });
        Some(SmolStr::new(format!("audit-{}", audits.len())))
    }
}

impl EventSink for FakeHost {
    fn record_event(&self, event: RuntimeEvent) {
        self.events.borrow_mut().push_back(event);
    }
}

impl WallClock for FakeHost {
    fn utc_ms(&self) -> Option<u64> {
        self.utc_ms
    }
}

impl ResourcePort for FakeHost {
    fn resource_state(&self) -> ResourceState {
        self.state.get()
    }

    fn traffic_part(
        &self,
        link: &str,
        after: Option<u64>,
    ) -> Option<trust_runtime_core::sockets::traffic::Part> {
        let (name, traffic) = self.traffic.as_ref()?;
        (*name == link).then(|| traffic.part(after))
    }

    fn traffic_pieces(
        &self,
        link: &str,
    ) -> Option<Vec<trust_runtime_core::sockets::traffic::Piece>> {
        let (name, traffic) = self.traffic.as_ref()?;
        (*name == link).then(|| traffic.pieces().cloned().collect())
    }

    fn diagnose_link(&self, link: &str) -> Option<trust_runtime_core::sockets::diagnose::Report> {
        let (name, report) = self.diagnosis.as_ref()?;
        (*name == link).then(|| report.clone())
    }

    fn keep_capture(&self, file: Vec<u8>) -> Option<u64> {
        let mut capture = self.capture.borrow_mut();
        let id = capture.as_ref().map_or(0, |(id, _)| *id) + 1;
        *capture = Some((id, file));
        Some(id)
    }

    fn capture_bytes(&self, capture: u64) -> Option<usize> {
        let kept = self.capture.borrow();
        let (id, file) = kept.as_ref()?;
        (*id == capture).then_some(file.len())
    }

    fn capture_part(&self, capture: u64, offset: usize, out: &mut [u8]) -> Option<usize> {
        let kept = self.capture.borrow();
        let (id, file) = kept.as_ref()?;
        let rest = file.get(offset..).filter(|_| *id == capture)?;
        let count = rest.len().min(out.len());
        out[..count].copy_from_slice(&rest[..count]);
        Some(count)
    }

    fn read_variables(
        &self,
        paths: &[String],
    ) -> Result<crate::variables::ReadSet, crate::variables::ReadRefusal> {
        self.variable_reads.borrow_mut().push(paths.to_vec());
        self.variables.clone()
    }

    fn last_error(&self) -> Option<RuntimeError> {
        self.last_error.clone()
    }

    fn is_hung(&self) -> bool {
        self.hung
    }

    fn hung_call(&self) -> SmolStr {
        SmolStr::new_static(self.hung_call)
    }

    fn pause_resource(&self) -> Result<(), CommandSendError> {
        self.send(Action::SchedulerPause)
    }

    fn resume_resource(&self) -> Result<(), CommandSendError> {
        self.send(Action::SchedulerResume)
    }

    fn pause_waits(&self) -> bool {
        self.pause_waits
    }

    fn debug_control_mode(&self) -> bool {
        self.debug_mode
    }

    fn debugger_pause(&self) {
        self.actions.borrow_mut().push(Action::DebuggerPause);
    }

    fn debugger_continue(&self) {
        self.actions.borrow_mut().push(Action::DebuggerContinue);
    }

    fn update_pending_restart(&self, update: impl FnOnce(&mut Option<RestartMode>)) {
        if self.readable("restart_slot") {
            let mut slot = self.pending_restart.borrow_mut();
            let pending: &mut Option<RestartMode> = &mut slot;
            update(pending);
        }
    }

    fn starts_when_stopped(&self) -> bool {
        self.starts_when_stopped
    }

    fn missing_program(&self) -> Option<&str> {
        self.missing_program
    }

    fn step_cycle(&self, request: &StepRequest) -> Result<StepOutcome, StepRefusal> {
        self.steps.borrow_mut().push(request.clone());
        self.step_answer
            .clone()
            .unwrap_or(Err(StepRefusal::Unsupported))
    }
}

impl StatusPort for FakeHost {
    fn resource_name(&self) -> SmolStr {
        SmolStr::new_static(self.resource_name)
    }

    fn platform(&self) -> &str {
        self.platform
    }

    fn runtime_id(&self) -> &str {
        self.runtime_id
    }

    fn program_control(&self) -> ProgramControl {
        self.program_control
    }

    fn status_settings(&self) -> Option<StatusSettings> {
        self.readable("settings").then(|| StatusSettings {
            execution_backend: "native",
            execution_backend_source: "default",
            simulation_enabled: false,
            simulation_time_scale: 1,
            simulation_mode: SmolStr::new("production"),
            simulation_warning: SmolStr::default(),
        })
    }

    fn io_drivers(&self) -> Option<Vec<IoDriverStatus>> {
        self.readable("io").then(|| self.io_drivers.clone())
    }

    fn realtime_status(&self) -> Option<serde_json::Value> {
        self.readable("realtime")
            .then(|| json!({"profile": "disabled", "errors": []}))
    }

    fn realtime_has_errors(&self) -> Option<bool> {
        self.readable("realtime").then_some(self.realtime_errors)
    }

    fn openot_persistence(&self) -> Option<serde_json::Value> {
        self.readable("openot")
            .then(|| json!({"state": "disabled"}))
    }

    fn device_descriptor(&self) -> DeviceDescriptor {
        self.device_descriptor.clone()
    }

    fn last_reset(&self) -> Option<LastReset> {
        self.last_reset.clone()
    }
}

impl RecordsPort for FakeHost {
    fn debug_hold(&self) -> Option<&'static str> {
        self.debug_hold
    }

    fn control_mode_label(&self) -> Option<String> {
        let label = if self.debug_mode {
            "debug"
        } else {
            "production"
        };
        self.readable("control_mode").then(|| String::from(label))
    }

    fn metrics_snapshot(&self) -> Option<RuntimeMetricsSnapshot> {
        self.readable("metrics").then(|| self.metrics.clone())
    }

    fn event_capacity(&self) -> Option<usize> {
        self.readable("event_capacity")
            .then_some(self.event_capacity)
    }

    fn read_events<R>(&self, read: impl FnOnce(&VecDeque<RuntimeEvent>) -> R) -> Option<R> {
        if !self.readable("events") {
            return None;
        }
        let events = self.events.borrow();
        let store: &VecDeque<RuntimeEvent> = &events;
        Some(read(store))
    }

    fn with_transfers<R>(
        &self,
        use_session: impl FnOnce(&mut TransferSession) -> R,
    ) -> Result<R, TransferSessionError> {
        let Some(session) = &self.transfers else {
            return Err(TransferSessionError::Unsupported);
        };
        match session.try_borrow_mut() {
            Ok(mut session) => Ok(use_session(&mut session)),
            Err(_) => Err(TransferSessionError::Unavailable),
        }
    }

    fn program_identities(&self) -> Option<ProgramIdentities> {
        self.program_identities
    }

    fn with_identify<R>(
        &self,
        use_identify: impl FnOnce(&mut dyn IdentifyState) -> R,
    ) -> Option<R> {
        let mut identify = self.identify.as_ref()?.try_borrow_mut().ok()?;
        Some(use_identify(&mut *identify))
    }

    fn has_program_store(&self) -> bool {
        self.has_program_store
    }

    fn with_deployment_hold<R>(
        &self,
        use_hold: impl FnOnce(&mut DeploymentHold, MonotonicInstant) -> R,
    ) -> Option<R> {
        let now =
            MonotonicInstant::from_origin(core::time::Duration::from_secs(self.monotonic_s.get()));
        Some(use_hold(&mut self.deployment_hold.borrow_mut(), now))
    }

    fn check_retained_values(&self, _admitted: &Admitted<'_>) -> Result<(), RuntimeError> {
        match self.retained_refusal {
            Some(text) => Err(RuntimeError::RetainMigration(text.into())),
            None => Ok(()),
        }
    }

    fn broken_hmi_bindings(&self, program: &[u8]) -> Result<Vec<BrokenBinding>, String> {
        self.binding_checks.borrow_mut().push(program.to_vec());
        self.hmi_bindings.clone().map_err(String::from)
    }

    fn commit_program(
        &self,
        container: Vec<u8>,
        project: &ProjectClients,
    ) -> Result<(ProgramIdentity, Vec<ProjectClient>), String> {
        if self.ask_hold_at_commit {
            let answer = crate::loading::deployment_hold::hold(9, self);
            self.holds_asked_at_commit.borrow_mut().push(answer);
        }
        self.commits.borrow_mut().push(container);
        self.committed_projects.borrow_mut().push(project.clone());
        let given = project.files.iter().flatten();
        let taken = given
            .map(|(client, _)| *client)
            .filter(|_| self.takes_clients);
        self.commit_identity
            .map(|identity| (identity, taken.collect()))
            .ok_or_else(|| String::from("the fake store refuses the commit"))
    }
}

impl crate::ports::DevicePort for FakeHost {}

impl ExtensionDispatch for FakeHost {
    fn dispatch_extension(&self, request: &ControlRequest) -> Option<ControlResponse> {
        self.extension_calls
            .borrow_mut()
            .push(request.r#type.clone());
        (request.r#type == "config.get")
            .then(|| ControlResponse::ok(request.id, json!({"answered_by": "platform"})))
    }

    fn audit_details(&self, request: &ControlRequest) -> Option<serde_json::Value> {
        request
            .r#type
            .starts_with("comm.")
            .then(|| json!({"params": request.params}))
    }
}

impl IoQueuePort for FakeHost {
    fn io_snapshot(&self) -> IoSnapshotRead {
        self.io_snapshot.borrow().clone()
    }

    fn enqueue_io_write(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.live_values
            .borrow_mut()
            .try_enqueue_io_write(address, value)
    }

    fn force_io(&self, address: IoAddress, value: Value) -> Result<(), RequestQueueFull> {
        self.live_values
            .borrow_mut()
            .try_upsert_forced_io(address, value)
    }

    fn release_io(&self, address: &IoAddress) {
        self.live_values.borrow_mut().release_io(address);
    }
}

impl VariableQueuePort for FakeHost {
    fn generation(&self) -> Generation {
        self.generation
    }

    fn enqueue_var_write(
        &self,
        target: PendingVarTarget,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        self.live_values
            .borrow_mut()
            .try_upsert_var_write(target, value)
    }

    fn enqueue_var_writes(
        &self,
        writes: Vec<(PendingVarTarget, Value)>,
    ) -> Result<(), RequestQueueFull> {
        self.live_values
            .borrow_mut()
            .try_upsert_var_writes(writes, trust_runtime_core::trace::ChangeSource::Service)
    }

    fn with_program_image(
        &self,
        read: &mut dyn FnMut(&trust_runtime_core::native::image::Image<'_>),
    ) -> bool {
        let Some(bytes) = &self.program_image else {
            return false;
        };
        match trust_runtime_core::native::image::Image::parse(bytes) {
            Ok(image) => {
                read(&image);
                true
            }
            Err(_) => false,
        }
    }

    fn force_var(&self, target: ForcedVarTarget, value: Value) -> Result<(), RequestQueueFull> {
        self.live_values
            .borrow_mut()
            .try_upsert_forced_var(target, value)
    }

    fn release_global(&self, name: &str) {
        self.live_values.borrow_mut().clear_forced_vars(
            |target| matches!(target, ForcedVarTarget::Global(current) if current.as_str() == name),
        );
    }

    fn release_retain(&self, name: &str) {
        self.live_values.borrow_mut().clear_forced_vars(
            |target| matches!(target, ForcedVarTarget::Retain(current) if current.as_str() == name),
        );
    }

    fn release_instance(&self, instance: InstanceId, name: &str) {
        self.live_values.borrow_mut().clear_forced_vars(|target| {
            matches!(target, ForcedVarTarget::Instance(_, current_id, current_name) if *current_id == instance && current_name.as_str() == name)
        });
    }

    fn forced_snapshot(&self) -> ForcedSnapshot {
        self.live_values.borrow().forced_snapshot()
    }
}
