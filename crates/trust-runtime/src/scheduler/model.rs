// The scheduler's policy set, which `config.set` changes as one command, is shared runtime code
// (spec 34 ARCH-11; specification 11 section 6.8.1).
pub use trust_runtime_services::resource::commands::SchedulerPolicies;

/// One fleet read between scans, covering every protocol client in the running program.
#[derive(Debug)]
pub struct FleetClientStatus {
    pub(crate) ads: crate::ads::diagnostics::AdsStatusReport,
    pub(crate) opcua: crate::opcua::OpcUaClientStatusReport,
    pub(crate) industrial: Vec<(Option<String>, crate::runtime::LinkReading)>,
}

/// Commands applied to a running resource.
#[derive(Debug, Clone)]
pub enum ResourceCommand {
    Pause,
    Resume,
    UpdateSchedulerPolicies(SchedulerPolicies),
    /// What the program's socket blocks may reach, which a `config.set` changed (specification 49
    /// §3 item 5), with the scheduler policies the same request changed: one command, so a full
    /// queue refuses all of it or none (specification 11 §6.8.1).
    UpdateSocketAllowList {
        allow: trust_runtime_core::sockets::SocketAllowList,
        policies: Option<SchedulerPolicies>,
    },
    UpdateIoSafeState(crate::io::IoSafeState),
    ReloadBytecode {
        bytes: Vec<u8>,
        /// Shared with the waiting request, which withdraws the reload if it times out first.
        claim: ReloadClaim,
        respond_to: std::sync::mpsc::Sender<Result<(), RuntimeError>>,
    },
    MeshSnapshot {
        names: Vec<SmolStr>,
        respond_to: std::sync::mpsc::Sender<IndexMap<SmolStr, Value>>,
    },
    MeshCatalogue {
        names: Vec<String>,
        respond_to:
            std::sync::mpsc::Sender<Result<Vec<crate::hmi::variable_tree::VariableNode>, String>>,
    },
    MeshApply {
        updates: IndexMap<SmolStr, Value>,
        source: Option<SmolStr>,
        sequence: Option<u64>,
    },
    Snapshot {
        respond_to: std::sync::mpsc::Sender<crate::debug::DebugSnapshot>,
    },
    /// `variables.read` (specification 11 §6.8.1, "Reading variables"): the values of `paths` that
    /// the last completed scan left, read on the scan thread between two scans.
    ReadVariables {
        paths: Vec<String>,
        respond_to: std::sync::mpsc::Sender<
            Result<
                trust_runtime_services::variables::ReadSet,
                trust_runtime_services::variables::ReadRefusal,
            >,
        >,
    },
    SimulationSnapshot {
        respond_to: std::sync::mpsc::Sender<Option<crate::simulation::SimulationRuntimeSnapshot>>,
    },
    SimulationTraceClear {
        plant_id: String,
        active_configuration_revision: String,
        respond_to: std::sync::mpsc::Sender<
            Result<
                crate::simulation::PlantTraceClearResult,
                crate::simulation::PlantTraceClearError,
            >,
        >,
    },
    AdsStatus {
        respond_to: std::sync::mpsc::Sender<crate::ads::diagnostics::AdsStatusReport>,
    },
    OpcUaClientStatus {
        respond_to: std::sync::mpsc::Sender<crate::opcua::OpcUaClientStatusReport>,
    },
    FleetClientStatus {
        respond_to: std::sync::mpsc::Sender<FleetClientStatus>,
    },
    ActiveAdsDevice {
        target: crate::ads::diagnostics::TargetIdentity,
        local: Option<crate::ads::diagnostics::LocalIdentity>,
        respond_to:
            std::sync::mpsc::Sender<Option<crate::ads::onboarding::ActiveAdsDeviceSnapshot>>,
    },
    /// `program.install` installed a program while the resource is stopped (specification 34
    /// section 11.2): the next stepped cold restart loads it.
    ProgramInstalled,
    /// One stepped scan of the stopped program (`cycle.step`, specification 11 section 6.8.1),
    /// which only the stopped wait runs.
    StepCycle {
        request: Box<StepRequest>,
        respond_to: std::sync::mpsc::Sender<Result<StepOutcome, StepRefusal>>,
    },
    /// A tool's method call between scans (`method.call`, specification 11 section 6.8.1;
    /// specification 44 section 13.3), which a running resource makes between two scans.
    CallMethod {
        call: Box<trust_runtime_services::method_call::MethodCall>,
        respond_to: std::sync::mpsc::Sender<
            Result<Value, trust_runtime_services::method_call::MethodCallRefusal>,
        >,
    },
    /// Starts a cycle trace at the next cycle (`trace.record`, specification 11 section 6.8.1;
    /// specification 48 RU-59), its memory reserved between two scans.
    StartTrace(Box<TraceStart>),
    /// Ends a cycle trace at once (`trace.stop`).
    StopTrace(TraceStop),
    /// Replays a cycle trace in a simulator before its first cycle (`simulator.replay`,
    /// specification 11 section 6.8.1; specification 48 RU-60).
    ReplayTrace {
        trace: Vec<u8>,
        respond_to: std::sync::mpsc::Sender<
            Result<
                trust_runtime_services::simulator_replay::ReplayReport,
                trust_runtime_services::simulator_replay::ReplayRefusal,
            >,
        >,
    },
}

/// What a program start leaves to the scan thread: the scheduling settings of the program's own
/// configuration, which the thread takes over (specification 34, STATE-08).
pub struct StartedProgram {
    /// The cycle interval of the program's configuration.
    pub cycle_interval: Duration,
    /// The simulation time scale of the program's configuration, at least 1.
    pub time_scale: u32,
    /// The simulation of the program's configuration, when it has one.
    pub simulation: Option<crate::simulation::SimulationController>,
    /// What hosted hang supervision does after it records a hung scan thread.
    pub hang_action: crate::watchdog::HangAction,
}

/// Loads the installed program into the runtime slot and starts it in the given mode, as a new
/// process loads and starts its program (specification 34, STATE-08).
///
/// The loader reads the program first and changes the slot only once that has succeeded. It drops
/// the program that stopped, with its I/O drivers, before it builds the drivers of the new one.
/// When it fails the slot holds either the program that stopped or a new program that did not
/// start, so the next `restart` loads the program again.
pub type ProgramLoader = Box<
    dyn FnMut(&mut CompiledRuntime, crate::RestartMode) -> Result<StartedProgram, RuntimeError>
        + Send,
>;

/// The kind of work `command` asks for; the shared supervisor rules decide what each kind does
/// while running and while faulted.
fn command_class(command: &ResourceCommand) -> CommandClass {
    match command {
        ResourceCommand::Pause => CommandClass::Pause,
        ResourceCommand::Resume => CommandClass::Resume,
        ResourceCommand::ReloadBytecode { .. } => CommandClass::Reload,
        ResourceCommand::MeshApply { .. } => CommandClass::VariableWrite,
        ResourceCommand::UpdateSchedulerPolicies(_)
        | ResourceCommand::UpdateSocketAllowList { .. }
        | ResourceCommand::UpdateIoSafeState(_)
        | ResourceCommand::MeshSnapshot { .. }
        | ResourceCommand::Snapshot { .. }
        | ResourceCommand::ReadVariables { .. }
        | ResourceCommand::AdsStatus { .. }
        | ResourceCommand::OpcUaClientStatus { .. }
        | ResourceCommand::FleetClientStatus { .. }
        | ResourceCommand::ActiveAdsDevice { .. }
        | ResourceCommand::ProgramInstalled
        | ResourceCommand::StepCycle { .. }
        | ResourceCommand::CallMethod { .. }
        | ResourceCommand::StartTrace(_)
        | ResourceCommand::StopTrace(_)
        | ResourceCommand::ReplayTrace { .. }
        | ResourceCommand::MeshCatalogue { .. }
        | ResourceCommand::SimulationSnapshot { .. }
        | ResourceCommand::SimulationTraceClear { .. } => CommandClass::Service,
    }
}

/// Gate that blocks resource execution until opened.
#[derive(Debug, Default)]
pub struct StartGate {
    open: Mutex<bool>,
    cvar: Condvar,
}

impl StartGate {
    #[must_use]
    pub fn new() -> Self {
        Self {
            open: Mutex::new(false),
            cvar: Condvar::new(),
        }
    }

    pub fn open(&self) {
        let mut guard = self.open.lock().expect("start gate lock poisoned");
        *guard = true;
        self.cvar.notify_all();
    }

    fn wait_open(&self, stop: &AtomicBool) -> bool {
        let mut guard = self.open.lock().expect("start gate lock poisoned");
        while !*guard {
            if stop.load(Ordering::SeqCst) {
                return false;
            }
            let (next, _) = self
                .cvar
                .wait_timeout(guard, std::time::Duration::from_millis(50))
                .expect("start gate wait poisoned");
            guard = next;
        }
        true
    }
}
