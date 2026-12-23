/// Drives a runtime with a scheduling clock.
pub struct ResourceRunner<C: Clock + Clone> {
    runtime: CompiledRuntime,
    clock: C,
    cycle_interval: Duration,
    timing: CycleTiming,
    /// Where the achieved simulation speed is reported (specification 46, §6.1 item 3), also by a
    /// program loaded again after a stop.
    simulation_metrics: Option<Arc<Mutex<crate::metrics::RuntimeMetrics>>>,
    restart_signal: Option<Arc<Mutex<Option<crate::RestartMode>>>>,
    start_gate: Option<Arc<StartGate>>,
    command_rx: Option<std::sync::mpsc::Receiver<ResourceCommand>>,
    /// The simulation it runs, shared with its handles, so that they read the plants while the
    /// debugger holds the scan (`LiveSimulation`).
    simulation: LiveSimulation,
    thread_init_hook: Option<Arc<dyn Fn() -> Result<(), RuntimeError> + Send + Sync>>,
    hang_action: crate::watchdog::HangAction,
    /// The supervision of the thread that the runner runs in, once it is spawned.
    supervision: Option<Arc<supervisor::ScanSupervision>>,
    /// The thread that checks the supervision, while the watchdog is enabled.
    hang_supervisor: Option<supervisor::HangSupervisor>,
    program_loader: Option<ProgramLoader>,
    /// Whether the next restart loads the installed program instead of restarting the one in the
    /// runtime: the program stopped, or the last load did not end in a started program.
    reload_required: bool,
    /// Why the resource holds no program, until the first `restart` loads the installed one
    /// ([`Self::without_program`]).
    missing_program: Option<MissingProgram>,
    /// The scheduler clock's reading when the program's first cycle started. The program's logical
    /// time counts from it (specification 10 §4.3), so a program started again begins at zero.
    program_origin: Duration,
    /// The program time at which the tasks' timing last began: the program's start or its last
    /// restart (specification 10 §4.3).
    task_origin: Duration,
    /// Whether the tasks' timing begins again when the next cycle starts: a restart begins it at
    /// its first cycle's start, not when the restart ends (specification 10 §4.3).
    timing_restarts: bool,
    /// Whether the program's time begins at zero when the next cycle starts: a program's time
    /// begins with its first cycle, in a new process as when it is loaded again after a stop
    /// (specification 10 §4.3; specification 34, STATE-08). On a clock that holds its time, the
    /// clock's own time, which begins at 0, is the program's.
    time_restarts: bool,
    /// Whether the tasks' timing began again since the scan loop last took the grid's origin.
    grid_restarted: bool,
    /// Whether the last [`Self::restart`] started the program again and the watchdog halted it then, whose
    /// fault the program has already.
    halted_by_restart: bool,
    /// Whether a `MeshCatalogue` request is refused, as a debug session's program publishes no
    /// runtime mesh catalogue (specification 43, "Debug-session boundary").
    refuse_mesh_catalogue: bool,
}

impl<C: Clock + Clone> ResourceRunner<C> {
    /// The runner of `runtime` at the resource's `cycle_interval`, which its programs without a
    /// task run at and read as their task's interval (specification 44 §8.2).
    #[must_use]
    pub fn new(mut runtime: CompiledRuntime, clock: C, cycle_interval: Duration) -> Self {
        runtime.set_cycle_interval(cycle_interval);
        let time_restarts = !clock.holds_time();
        Self {
            runtime,
            clock,
            cycle_interval,
            timing: CycleTiming::wall_clock(),
            simulation_metrics: None,
            restart_signal: None,
            start_gate: None,
            command_rx: None,
            simulation: LiveSimulation::default(),
            thread_init_hook: None,
            hang_action: crate::watchdog::HangAction::default(),
            supervision: None,
            hang_supervisor: None,
            program_loader: None,
            reload_required: false,
            missing_program: None,
            program_origin: Duration::ZERO,
            task_origin: Duration::ZERO,
            timing_restarts: false,
            time_restarts,
            grid_restarted: true,
            halted_by_restart: false,
            refuse_mesh_catalogue: false,
        }
    }

    /// Attach a restart signal for external control.
    #[must_use]
    pub fn with_restart_signal(mut self, signal: Arc<Mutex<Option<crate::RestartMode>>>) -> Self {
        self.restart_signal = Some(signal);
        self
    }

    /// Attach a start gate that must be opened before the scheduler runs.
    #[must_use]
    pub fn with_start_gate(mut self, gate: Arc<StartGate>) -> Self {
        self.start_gate = Some(gate);
        self
    }

    /// Run on simulation time at the shared `speed` (specification 46, §6.1). Each executed cycle advances
    /// simulation time by one cycle interval, and cycles are paced at the cycle interval divided by the speed.
    /// With `metrics`, the achieved speed is reported to control.status. Without this, process time follows the
    /// wall clock.
    #[must_use]
    pub fn with_simulation_speed(
        mut self,
        speed: SimulationSpeed,
        metrics: Option<Arc<Mutex<crate::metrics::RuntimeMetrics>>>,
    ) -> Self {
        self.timing = CycleTiming::simulated(speed, metrics.clone());
        self.simulation_metrics = metrics;
        self
    }

    /// Attach a simulation controller for coupling/disturbance hooks.
    #[must_use]
    pub fn with_simulation(self, simulation: crate::simulation::SimulationController) -> Self {
        self.simulation
            .set(Some(simulation), self.runtime.simulation_only_io());
        self
    }

    /// Run a thread-local startup hook before the scheduler loop begins.
    #[must_use]
    pub fn with_thread_init_hook(
        mut self,
        hook: Arc<dyn Fn() -> Result<(), RuntimeError> + Send + Sync>,
    ) -> Self {
        self.thread_init_hook = Some(hook);
        self
    }

    /// Select what hosted hang supervision does after it records a hung scan thread
    /// (`runtime.watchdog.hang_action`). The default is [`crate::watchdog::HangAction::Fault`].
    #[must_use]
    pub fn with_hang_action(mut self, action: crate::watchdog::HangAction) -> Self {
        self.hang_action = action;
        self
    }

    /// The runner of a debug session's program, which publishes no runtime mesh catalogue
    /// (specification 43, "Debug-session boundary"): it answers every `MeshCatalogue` request with
    /// the error `mesh catalogue unavailable in debug control` instead of the program's catalogue,
    /// while the program runs, is stopped or is faulted.
    #[must_use]
    pub fn refusing_mesh_catalogue(mut self) -> Self {
        self.refuse_mesh_catalogue = true;
        self
    }

    /// Attach the loader that a `restart` of a stopped program uses to load the installed program
    /// again. Without one, a restart restarts the program that stopped, in place (specification 34,
    /// STATE-08).
    #[must_use]
    pub fn with_program_loader(mut self, loader: ProgramLoader) -> Self {
        self.program_loader = Some(loader);
        self
    }

    /// The runner of a resource that holds no program: the runtime it is given stands in for one
    /// ([`CompiledRuntime::without_program`]), and the resource starts `Stopped` with no fault, as
    /// after a `shutdown`, until a `restart` loads the installed program through the loader
    /// ([`Self::with_program_loader`], which it needs) and starts it (specification 11 §6.8, the
    /// first bullet; specification 34, STATE-08). `reason` says why there is none, which the
    /// resource's control reports ([`ResourceControl::missing_program`]). `refused` is the identity
    /// of the project's program files when the launch refused the program image they hold
    /// ([`crate::deployment::program_files_identity`]), which stay in the folder: only other
    /// program files are a program installed since ([`ResourceControl::refused_program`]).
    #[must_use]
    pub fn without_program(
        mut self,
        reason: impl Into<SmolStr>,
        refused: Option<[u8; 32]>,
    ) -> Self {
        self.missing_program = Some(MissingProgram {
            reason: reason.into(),
            refused,
        });
        self.reload_required = true;
        self
    }

    /// The program the runner runs.
    #[must_use]
    pub fn program(&self) -> &CompiledRuntime {
        &self.runtime
    }

    /// The program the runner runs.
    pub fn program_mut(&mut self) -> &mut CompiledRuntime {
        &mut self.runtime
    }

    /// The program's time on the scheduler clock: the clock's reading `clock_now` less its reading
    /// when the program started.
    fn program_time(&self, clock_now: Duration) -> Duration {
        Duration::from_nanos(
            clock_now
                .as_nanos()
                .saturating_sub(self.program_origin.as_nanos()),
        )
    }

    /// The scheduler clock's reading at `program_time`, a time of the program's (the inverse of
    /// [`Self::program_time`]).
    fn clock_time(&self, program_time: Duration) -> Duration {
        Duration::from_nanos(
            program_time
                .as_nanos()
                .saturating_add(self.program_origin.as_nanos()),
        )
    }

    /// The program time at which a restart in place goes on, which `TIME()` gives its initialization
    /// (specification 10 §4.8): the last simulation time in simulation (specification 46, §6.1 item 4), and
    /// the time now otherwise; zero before the program's first cycle.
    fn restart_time(&self) -> Duration {
        let now = if self.time_restarts {
            Duration::ZERO
        } else {
            self.program_time(self.clock.now())
        };
        self.timing.restart_time(now)
    }

    /// Restart the runtime while preserving the runner's live clock baseline.
    pub fn restart(&mut self, mode: crate::RestartMode) -> Result<(), RuntimeError> {
        self.halted_by_restart = false;
        let calls = self.library_calls();
        let at = self.restart_time();
        self.runtime.restart_watched(mode, at, &calls)?;
        self.recreate_plants();
        self.continue_after_restart();
        // A Stop of library code that returned only after the supervisor had declared the thread hung:
        // the watchdog acts on the program that has started again, and its action `restart` is this
        // restart (specification 44 NX-33).
        if calls.declared_hung() {
            let action = self.runtime.watchdog_policy().action;
            if action != crate::watchdog::WatchdogAction::Restart {
                self.halted_by_restart = true;
                return Err(self.runtime.halted_by_a_late_stop());
            }
            self.runtime.count_a_late_stop();
        }
        Ok(())
    }

    /// Restart and apply the configured retain store for warm mode.
    pub fn restart_with_retain_store(
        &mut self,
        mode: crate::RestartMode,
    ) -> Result<(), RuntimeError> {
        self.runtime.restart_with_retain_store(mode)?;
        self.recreate_plants();
        self.continue_after_restart();
        Ok(())
    }

    /// A cold and a warm restart recreate every simulated plant from its configuration
    /// (specification 46 §5.3): plant state is not retained through a restart. The plants start at
    /// the process time the restarted runtime continues from, so that they catch up no time from
    /// before the restart.
    fn recreate_plants(&mut self) {
        if self.simulation.is_attached() {
            let origin = self.restart_time();
            self.simulation
                .with(|simulation| *simulation = simulation.recreated_at(origin));
        }
    }

    /// Restarts the simulation schedule after a restart, and has the tasks' timing begin again when
    /// the restart's first cycle starts (`take_grid_origin`).
    fn continue_after_restart(&mut self) {
        self.timing_restarts = true;
        self.timing.restart_schedule();
    }

    /// The first boundary of the cycle grid on the scheduler clock when the tasks' timing began
    /// again since the last call, for a cycle that starts at the clock reading `cycle_start`: the
    /// moment the timing began, so that the grid's boundaries are the tasks' deadlines and no
    /// cycle finds a task of the cycle interval not yet due (specification 10 §4.3).
    ///
    /// A start, a restart and a recovery from a fault by a restart begin the tasks' timing here, at
    /// `cycle_start`, not when they end: the scan thread can wait between the two, for the start
    /// gate, for the `resume` of a program started paused, for an automatic restart's backoff or
    /// while the operating system holds it, and the tasks count no deadline in that wait. Process
    /// time goes on from the last simulation time in simulation (specification 46, §6.1 item 4) and
    /// from the program's time on the scheduler clock otherwise, which a start, in a new process as
    /// after a stop, begins at zero here (specification 34, STATE-08).
    fn take_grid_origin(&mut self, cycle_start: Duration) -> Option<Duration> {
        if std::mem::take(&mut self.time_restarts) {
            self.program_origin = cycle_start;
        }
        if std::mem::take(&mut self.timing_restarts) {
            let now = self.timing.restart_time(self.program_time(cycle_start));
            self.runtime.reset_task_timing(now);
            self.task_origin = now;
            self.grid_restarted = true;
        }
        std::mem::take(&mut self.grid_restarted).then(|| self.clock_time(self.task_origin))
    }

    /// The simulation snapshot for plant status. Its configured speed is the live speed.
    pub(crate) fn simulation_snapshot(
        &self,
    ) -> Option<crate::simulation::SimulationRuntimeSnapshot> {
        self.simulation
            .snapshot(self.timing.simulation_speed().as_ref())
    }

    /// Takes the `restart` request `mode`. A program that stopped, or that did not start, is
    /// loaded again through the program loader, when there is one, and started as a new process
    /// starts it: its logical time begins at zero, and a warm start restores the retained values
    /// from the retain store, which the stop saved. A program that starts after a stop can be held
    /// by the debugger again (specification 34, STATE-08). Any other program, running, paused or
    /// faulted, restarts in place as [`Self::restart`] restarts it: a warm restart keeps the values
    /// its retained variables hold, the values they had when the restart stopped the program (IEC
    /// 61131-3 §6.5.6.1), and reads no retain store, which holds the values of the last save
    /// (specification 11 §6.7).
    fn restart_or_reload(&mut self, mode: crate::RestartMode) -> Result<(), RuntimeError> {
        if !self.reload_required {
            return self.restart(mode);
        }
        // No program starts beside a call that did not return (specification 44 NX-33).
        self.runtime.refuse_beside_a_hung_operation()?;
        // A failed load leaves `reload_required` set, so the next restart loads again.
        if !self.load_installed(mode)? {
            self.start_held(mode)?;
        }
        if let Some(debug) = self.runtime.debug_control() {
            debug.rearm_after_stop();
        }
        self.reload_required = false;
        Ok(())
    }

    /// Starts the program that a runner without a loader holds in `mode`, as a new process starts it: its
    /// logical time begins at zero when its first cycle starts (`take_grid_origin`), the simulation's too
    /// (specification 46, §6.1 item 4). A start that fails leaves the time as it was, with the program.
    fn start_held(&mut self, mode: crate::RestartMode) -> Result<(), RuntimeError> {
        let before = self.runtime.current_time();
        self.runtime.set_current_time(Duration::ZERO);
        if let Err(error) = self.runtime.restart_with_retain_store(mode) {
            self.runtime.set_current_time(before);
            return Err(error);
        }
        let simulates = self.timing.simulation_speed().is_some();
        self.timing = self.timing_of_loaded(simulates, self.timing.scale());
        self.time_restarts = true;
        self.recreate_plants();
        self.continue_after_restart();
        // Its reads have no scan yet, as those of a new process.
        if let Some(debug) = self.runtime.debug_control() {
            debug.forget_io_snapshot();
        }
        Ok(())
    }

    /// Loads the installed program anew through the program loader and starts it in `mode`, as a
    /// new process starts it: its logical time begins at zero. False, with nothing changed, for a
    /// runner without a loader.
    fn load_installed(&mut self, mode: crate::RestartMode) -> Result<bool, RuntimeError> {
        let Some(loader) = self.program_loader.as_mut() else {
            return Ok(false);
        };
        // The screens read the exchange that the resource's handle shares, which the program's
        // `Hmi.Display` calls serve (specification 39 §18 phase 5). The loader puts a new runtime
        // in the slot, so the exchange goes to it, as it went to the program before it: also when
        // the new program fails to start after the slot changed, so that the next load finds it.
        // Sharing it withdraws the method commands queued for the program that stopped (§21.2).
        let exchange = self.runtime.hmi_exchange();
        // The resource keeps its communication worker, which its supervisor checks.
        let worker = self.runtime.communication_worker().clone();
        let loaded = loader(&mut self.runtime, mode);
        if let Some(exchange) = exchange {
            self.runtime.set_hmi_exchange(exchange);
        }
        self.runtime.set_communication_worker(worker)?;
        let started = loaded?;
        self.cycle_interval = started.cycle_interval;
        self.runtime.set_cycle_interval(self.cycle_interval);
        self.timing = self.timing_of_loaded(started.simulation.is_some(), started.time_scale);
        self.simulation
            .set(started.simulation, self.runtime.simulation_only_io());
        self.hang_action = started.hang_action;
        // Its time begins at zero when its first cycle starts (`take_grid_origin`).
        self.time_restarts = true;
        self.runtime.reset_task_timing(Duration::ZERO);
        self.task_origin = Duration::ZERO;
        self.grid_restarted = true;
        Ok(true)
    }

    /// The cycle timing of a program loaded anew, from its configuration (specification 46, §6.1): on simulation
    /// time when it `simulates`, at its speed `time_scale`, which this resource's shared speed takes so that
    /// `config.set` still changes it (item 5), with simulation time beginning again at zero with the program, as
    /// in a new process (specification 34, STATE-08); otherwise on the wall clock.
    fn timing_of_loaded(&self, simulates: bool, time_scale: u32) -> CycleTiming {
        if !simulates {
            return CycleTiming::wall_clock();
        }
        let speed = self
            .timing
            .simulation_speed()
            .unwrap_or_else(|| SimulationSpeed::new(time_scale));
        speed.set(time_scale);
        CycleTiming::simulated(speed, self.simulation_metrics.clone())
    }

    /// Execute one cycle using the current clock time.
    pub fn tick(&mut self) -> Result<(), RuntimeError> {
        // The clock's reading is the program's time here, so a restart goes on from it, and the tasks'
        // timing begins again with the first cycle after one, as `take_grid_origin` begins it.
        self.time_restarts = false;
        let now = self.clock.now();
        if std::mem::take(&mut self.timing_restarts) {
            self.runtime.reset_task_timing(now);
        }
        self.runtime.set_current_time(now);
        self.runtime.execute_cycle()
    }

    /// Spawn the runner in a dedicated OS thread.
    pub fn spawn(self, name: impl Into<String>) -> Result<ResourceHandle<C>, RuntimeError> {
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(ResourceState::Boot));
        let last_error = Arc::new(Mutex::new(None));
        let supervision = supervisor::ScanSupervision::new(state.clone(), last_error.clone())
            .with_worker(self.runtime.communication_worker().clone());
        let supervision = Arc::new(supervision);
        let clock = self.clock.clone();
        let simulation_speed = self.timing.simulation_speed();
        let (cmd_tx, cmd_rx) = command_channel();
        let mut runner = self;
        runner.command_rx = Some(cmd_rx);
        runner.supervision = Some(supervision.clone());
        // The exchange the program's `Hmi.Display` calls serve (specification 39, §18 Phase 5): the
        // runtime's own, or a new one that the runtime and the handle share.
        let hmi = runner.runtime.hmi_exchange().unwrap_or_else(|| {
            let exchange = Arc::new(crate::hmi::exchange::HmiExchange::new());
            runner.runtime.set_hmi_exchange(exchange.clone());
            exchange
        });
        let debug = debug_for_new_thread(&runner.runtime);
        let simulation = runner.simulation.clone();
        let missing_program = runner.missing_program.clone();

        let stop_thread = stop.clone();
        let state_thread = state.clone();
        let last_error_thread = last_error.clone();
        let supervision_thread = supervision.clone();

        let (id_tx, id_rx) = std::sync::mpsc::channel();
        let thread_init_hook = runner.thread_init_hook.clone();
        let scan = move || {
            run_guarded_resource_thread(
                thread_init_hook,
                id_tx,
                state_thread.clone(),
                last_error_thread.clone(),
                move || {
                    run_resource_loop(
                        runner,
                        stop_thread,
                        state_thread,
                        last_error_thread,
                        supervision_thread,
                    );
                },
            );
        };
        let join = trust_plc_abi::kernel::spawn_marked(name.into(), SCAN_THREAD_STACK_BYTES, scan)
            .map_err(|err| RuntimeError::ThreadSpawn(err.to_string().into()))?;

        let thread_id = match id_rx.recv() {
            Ok(Ok(thread_id)) => thread_id,
            Ok(Err(err)) => {
                let _ = join.join();
                return Err(err);
            }
            Err(_) => join.thread().id(),
        };

        Ok(ResourceHandle {
            stop,
            state,
            last_error,
            supervision,
            thread_id,
            clock,
            join: Some(join),
            cmd_tx: cmd_tx.clone(),
            hmi,
            simulation_speed,
            simulation,
            debug,
            missing_program,
        })
    }
}

/// The debugger of `runtime`, ready for a resource thread that is about to start. A stop that
/// ended an earlier thread no longer keeps the debugger from holding the scan, so a control that
/// outlives its resource is not left inert. This runs on the spawning thread, before any stop
/// request can reach the new thread (specification 11 section 6.9, "Operations while the debugger
/// holds the scan").
fn debug_for_new_thread(runtime: &CompiledRuntime) -> Option<DebugControl> {
    let debug = runtime.debug_control();
    if let Some(debug) = &debug {
        debug.rearm_after_stop();
    }
    debug
}

fn run_guarded_resource_thread(
    thread_init_hook: Option<Arc<dyn Fn() -> Result<(), RuntimeError> + Send + Sync>>,
    id_tx: std::sync::mpsc::Sender<Result<thread::ThreadId, RuntimeError>>,
    state: Arc<Mutex<ResourceState>>,
    last_error: Arc<Mutex<Option<RuntimeError>>>,
    body: impl FnOnce(),
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(hook) = thread_init_hook.as_ref()
            && let Err(err) = hook()
        {
            set_last_error(&last_error, err.clone());
            set_resource_state(&state, ResourceState::Faulted);
            let _ = id_tx.send(Err(err));
            return;
        }
        let _ = id_tx.send(Ok(thread::current().id()));
        body();
    }));

    if let Err(payload) = result {
        let err = RuntimeError::ResourcePanic(panic_payload_message(payload));
        set_last_error(&last_error, err.clone());
        set_resource_state(&state, ResourceState::Faulted);
        let _ = id_tx.send(Err(err));
    }
}
