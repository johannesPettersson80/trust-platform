/// Requests the stop of a resource thread: the stop flag, the end of a debugger hold, and the
/// wake of a sleeping clock. A stop is independent of a debugger pause (specification 13,
/// "Pause"), so the scan thread must not need a `resume` before it can end. The control
/// `shutdown`, SIGINT and SIGTERM all end here (specification 11 section 6.9, "Operations while
/// the debugger holds the scan").
fn request_stop<C: Clock>(stop: &AtomicBool, debug: Option<&DebugControl>, clock: &C) {
    stop.store(true, Ordering::SeqCst);
    release_hold_and_wake(debug, clock);
}

/// Requests the stop of the program that a resource thread runs, for the control `shutdown`: the
/// thread stops the program, as for [`request_stop`], and then waits in the Stopped state instead
/// of ending (specification 34, STATE-08). The end of a debugger hold and the wake of a sleeping
/// clock are the same as for a stop of the thread.
///
/// The debugger is released before the request is made, so the arming of the debugger at the
/// program's next start always follows the release, however quickly the thread acts on the request.
fn request_program_stop<C: Clock>(
    supervision: &supervisor::ScanSupervision,
    debug: Option<&DebugControl>,
    clock: &C,
) {
    if let Some(debug) = debug {
        debug.release_for_stop();
    }
    supervision.request_program_stop();
    clock.wake();
}

fn release_hold_and_wake<C: Clock>(debug: Option<&DebugControl>, clock: &C) {
    if let Some(debug) = debug {
        debug.release_for_stop();
    }
    clock.wake();
}

/// How long a host without a scan thread of its own may take to answer a simulation request.
const SIMULATION_ANSWER: std::time::Duration = std::time::Duration::from_millis(250);

/// How long `variables.read` waits for the scan thread, which answers between two scans or in its
/// wait while the resource does not run.
const VARIABLES_ANSWER: std::time::Duration = std::time::Duration::from_secs(5);

/// A host without a scan thread of its own that did not answer a simulation request in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationUnanswered;

/// Handle to a running resource thread.
#[derive(Debug)]
pub struct ResourceHandle<C: Clock + Clone> {
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<ResourceState>>,
    last_error: Arc<Mutex<Option<RuntimeError>>>,
    supervision: Arc<supervisor::ScanSupervision>,
    thread_id: thread::ThreadId,
    clock: C,
    join: Option<thread::JoinHandle<()>>,
    cmd_tx: std::sync::mpsc::SyncSender<ResourceCommand>,
    /// The exchange the resource's `Hmi.Display` calls serve (specification 39, §18 Phase 5).
    pub(crate) hmi: Arc<crate::hmi::exchange::HmiExchange>,
    /// The shared speed of the resource's simulation, when it runs on simulation time.
    simulation_speed: Option<SimulationSpeed>,
    /// The simulation the resource runs, which its controls read without the scan thread.
    simulation: LiveSimulation,
    /// The debugger of the resource's runtime, which a stop releases from its hold.
    debug: Option<DebugControl>,
    /// Why the resource started without a program ([`ResourceRunner::without_program`]).
    missing_program: Option<MissingProgram>,
}

impl<C: Clock + Clone> ResourceHandle<C> {
    /// Cloneable control handle for external management.
    #[must_use]
    pub fn control(&self) -> ResourceControl<C> {
        ResourceControl {
            stop: self.stop.clone(),
            state: self.state.clone(),
            last_error: self.last_error.clone(),
            supervision: self.supervision.clone(),
            clock: self.clock.clone(),
            cmd_tx: self.cmd_tx.clone(),
            hmi: self.hmi.clone(),
            simulation_speed: self.simulation_speed.clone(),
            simulation: Some(self.simulation.clone()),
            debug: self.debug.clone(),
            missing_program: self.missing_program.clone(),
        }
    }
    /// Signal the resource thread to stop. A debugger hold on the scan ends with the request, so
    /// the thread ends without a `resume`.
    pub fn stop(&self) {
        request_stop(&self.stop, self.debug.as_ref(), &self.clock);
    }

    /// Ask the resource thread to stop the program and keep waiting in the Stopped state, as the
    /// control `shutdown` does. The thread ends only on [`Self::stop`].
    pub fn stop_program(&self) {
        request_program_stop(&self.supervision, self.debug.as_ref(), &self.clock);
    }

    /// Retrieve the last error if the resource faulted.
    #[must_use]
    pub fn last_error(&self) -> Option<RuntimeError> {
        self.last_error
            .lock()
            .expect("resource error poisoned")
            .clone()
    }

    /// Current resource state.
    #[must_use]
    pub fn state(&self) -> ResourceState {
        *self.state.lock().expect("resource state poisoned")
    }

    /// Whether hosted hang supervision found a call that did not return: one of the scan thread's,
    /// or an operation of library code.
    #[must_use]
    pub fn is_hung(&self) -> bool {
        self.supervision.hung_call().is_some()
    }

    /// Thread id for the running resource.
    #[must_use]
    pub fn thread_id(&self) -> thread::ThreadId {
        self.thread_id
    }

    /// Join the resource thread.
    pub fn join(&mut self) -> thread::Result<()> {
        if let Some(join) = self.join.take() {
            return join.join();
        }
        Ok(())
    }
}

/// Lightweight control handle for a running resource.
#[derive(Debug, Clone)]
pub struct ResourceControl<C: Clock + Clone> {
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<ResourceState>>,
    last_error: Arc<Mutex<Option<RuntimeError>>>,
    supervision: Arc<supervisor::ScanSupervision>,
    clock: C,
    cmd_tx: std::sync::mpsc::SyncSender<ResourceCommand>,
    hmi: Arc<crate::hmi::exchange::HmiExchange>,
    simulation_speed: Option<SimulationSpeed>,
    /// The simulation of a resource with a scan thread; a stub has none and is asked by command.
    simulation: Option<LiveSimulation>,
    /// The debugger of the resource's runtime, which a stop releases from its hold. A stub has no
    /// scan thread and so no debugger.
    debug: Option<DebugControl>,
    /// Why the resource started without a program ([`ResourceRunner::without_program`]).
    missing_program: Option<MissingProgram>,
}

impl<C: Clock + Clone> ResourceControl<C> {
    /// Why the resource started without a program: the reason that its `restart` is refused with
    /// until a program is installed, which the host that owns the program store decides
    /// (specification 11 §6.8, the first bullet). None for a resource that started with one.
    #[must_use]
    pub fn missing_program(&self) -> Option<&str> {
        self.missing_program
            .as_ref()
            .map(|missing| missing.reason.as_str())
    }

    /// The identity of the project's program files whose program image the launch refused, when
    /// the resource started without a program for that ([`ResourceRunner::without_program`]):
    /// those files stay in the folder, and only other program files are a program installed since
    /// (specification 34, STATE-08). None for a resource that started with a program or found none.
    #[must_use]
    pub fn refused_program(&self) -> Option<&[u8; 32]> {
        self.missing_program.as_ref()?.refused.as_ref()
    }

    /// The exchange between the screens and the program's `Hmi.Display` calls.
    #[must_use]
    pub fn hmi_exchange(&self) -> Arc<crate::hmi::exchange::HmiExchange> {
        self.hmi.clone()
    }

    /// The shared speed of this resource's simulation, when it runs on simulation time (specification 46, §6.1
    /// item 5). `config.set` changes the speed through it.
    #[must_use]
    pub fn simulation_speed(&self) -> Option<SimulationSpeed> {
        self.simulation_speed.clone()
    }

    /// The plants' status and trace (specification 47, `plant.status`): read from the simulation
    /// the resource runs, so that a debugger hold of its scan does not keep the answer
    /// (specification 13, "Pause"); `None` when it runs none. A host without a scan thread of its
    /// own is asked by command and answers within 250 ms.
    ///
    /// # Errors
    ///
    /// [`SimulationUnanswered`] when such a host does not answer.
    pub fn simulation_snapshot(
        &self,
    ) -> Result<Option<crate::simulation::SimulationRuntimeSnapshot>, SimulationUnanswered> {
        if let Some(simulation) = &self.simulation {
            return Ok(simulation.snapshot(self.simulation_speed.as_ref()));
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        self.send_command(ResourceCommand::SimulationSnapshot { respond_to: sender })
            .map_err(|_| SimulationUnanswered)?;
        receiver
            .recv_timeout(SIMULATION_ANSWER)
            .map_err(|_| SimulationUnanswered)
    }

    /// Clears the trace of the plant `plant_id` when the active configuration is the revision
    /// `revision` (specification 47, `plant.trace.clear`), in the simulation itself as
    /// [`Self::simulation_snapshot`] reads it.
    ///
    /// # Errors
    ///
    /// [`SimulationUnanswered`] when a host without a scan thread of its own does not answer.
    pub fn clear_plant_trace(
        &self,
        plant_id: &str,
        revision: &str,
    ) -> Result<
        Result<crate::simulation::PlantTraceClearResult, crate::simulation::PlantTraceClearError>,
        SimulationUnanswered,
    > {
        if let Some(simulation) = &self.simulation {
            return Ok(simulation.clear_plant_trace(plant_id, revision));
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        self.send_command(ResourceCommand::SimulationTraceClear {
            plant_id: plant_id.to_string(),
            active_configuration_revision: revision.to_string(),
            respond_to: sender,
        })
        .map_err(|_| SimulationUnanswered)?;
        receiver
            .recv_timeout(SIMULATION_ANSWER)
            .map_err(|_| SimulationUnanswered)
    }

    /// The values of `paths` that the last completed scan left, read on the scan thread between two
    /// scans (specification 11 §6.8.1, "Reading variables").
    ///
    /// # Errors
    ///
    /// The scan thread's refusal, and `ReadRefusal::Unavailable` when it takes no command or does
    /// not answer in time.
    pub fn read_variables(
        &self,
        paths: &[String],
    ) -> Result<
        trust_runtime_services::variables::ReadSet,
        trust_runtime_services::variables::ReadRefusal,
    > {
        use trust_runtime_services::variables::ReadRefusal;
        let (sender, receiver) = std::sync::mpsc::channel();
        self.send_command(ResourceCommand::ReadVariables {
            paths: paths.to_vec(),
            respond_to: sender,
        })
        .map_err(|error| ReadRefusal::Unavailable(error.to_string()))?;
        receiver.recv_timeout(VARIABLES_ANSWER).unwrap_or_else(|_| {
            Err(ReadRefusal::Unavailable(
                "the scan did not answer".to_string(),
            ))
        })
    }

    /// Attaches the speed of a resource that runs on simulation time.
    #[must_use]
    pub fn with_simulation_speed(mut self, speed: SimulationSpeed) -> Self {
        self.simulation_speed = Some(speed);
        self
    }

    /// Create a lightweight stub control with a command receiver.
    ///
    /// Intended for debug/control IPC where no scheduler thread is running.
    pub fn stub(clock: C) -> (Self, std::sync::mpsc::Receiver<ResourceCommand>) {
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(ResourceState::Ready));
        let last_error = Arc::new(Mutex::new(None));
        let supervision = Arc::new(supervisor::ScanSupervision::new(
            state.clone(),
            last_error.clone(),
        ));
        let (cmd_tx, cmd_rx) = command_channel();
        (
            Self {
                stop,
                state,
                last_error,
                supervision,
                clock,
                cmd_tx,
                hmi: Arc::new(crate::hmi::exchange::HmiExchange::new()),
                simulation_speed: None,
                simulation: None,
                debug: None,
                missing_program: None,
            },
            cmd_rx,
        )
    }

    /// Create a test-only stub control with a specific state/error.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn stub_with_state(
        clock: C,
        initial_state: ResourceState,
        initial_error: Option<RuntimeError>,
    ) -> (Self, std::sync::mpsc::Receiver<ResourceCommand>) {
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(initial_state));
        let last_error = Arc::new(Mutex::new(initial_error));
        let supervision = Arc::new(supervisor::ScanSupervision::new(
            state.clone(),
            last_error.clone(),
        ));
        let (cmd_tx, cmd_rx) = command_channel();
        (
            Self {
                stop,
                state,
                last_error,
                supervision,
                clock,
                cmd_tx,
                hmi: Arc::new(crate::hmi::exchange::HmiExchange::new()),
                simulation_speed: None,
                simulation: None,
                debug: None,
                missing_program: None,
            },
            cmd_rx,
        )
    }

    /// Mark the stub as hung, as hosted hang supervision does when the scan thread does not return.
    #[cfg(test)]
    pub(crate) fn mark_hung_for_test(&self) {
        self.supervision.set_hung_for_test(true);
    }

    /// Pause the runtime cycles.
    pub fn pause(&self) -> Result<(), CommandSendError> {
        self.send_command(ResourceCommand::Pause)?;
        self.supervision.pause_queued();
        self.clock.wake();
        Ok(())
    }

    /// Whether a pause waits for the scan thread, so that the state does not show it yet.
    pub(crate) fn pause_waits(&self) -> bool {
        self.supervision.pause_waits()
    }

    /// Resume the runtime cycles.
    pub fn resume(&self) -> Result<(), CommandSendError> {
        self.send_command(ResourceCommand::Resume)?;
        self.clock.wake();
        Ok(())
    }

    /// Signal the resource thread to stop, which ends it. The termination signals and the
    /// explicit exit, `shutdown` with `{"exit": true}`, call this. A debugger hold on the scan
    /// ends with the request, so the thread ends without a `resume`.
    pub fn stop(&self) {
        request_stop(&self.stop, self.debug.as_ref(), &self.clock);
    }

    /// Ask the resource thread to stop the program and keep waiting in the Stopped state, where
    /// the runtime stays reachable and a `restart` starts the installed program again. The control
    /// `shutdown` calls this (specification 34, STATE-08). A debugger hold on the scan ends with
    /// the request.
    pub fn stop_program(&self) {
        request_program_stop(&self.supervision, self.debug.as_ref(), &self.clock);
    }

    #[cfg(test)]
    pub(crate) fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn program_stop_requested(&self) -> bool {
        self.supervision.program_stop_requested()
    }

    /// Current resource state.
    #[must_use]
    pub fn state(&self) -> ResourceState {
        *self.state.lock().expect("resource state poisoned")
    }

    /// Whether hosted hang supervision found a call that did not return: one of the scan thread's,
    /// or an operation of library code.
    #[must_use]
    pub fn is_hung(&self) -> bool {
        self.supervision.hung_call().is_some()
    }

    /// What did not return, once hosted hang supervision declared it.
    #[must_use]
    pub fn hung_call(&self) -> Option<SmolStr> {
        self.supervision.hung_call()
    }

    /// Retrieve the last error if the resource faulted.
    #[must_use]
    pub fn last_error(&self) -> Option<RuntimeError> {
        self.last_error
            .lock()
            .expect("resource error poisoned")
            .clone()
    }

    /// Queue a command for the running resource without blocking. A full queue refuses the
    /// command with [`CommandSendError::Full`] and queues nothing (specification 11 section 6.9).
    pub fn send_command(&self, command: ResourceCommand) -> Result<(), CommandSendError> {
        try_queue(&self.cmd_tx, command)?;
        // A clock that holds its time holds the scan loop until a request wakes it (specification
        // 11 §6.8.1, "Simulator for machine tests"); every other loop takes it at its next pass.
        if self.clock.holds_time() {
            self.clock.wake();
        }
        Ok(())
    }

    /// The resource's clock.
    #[must_use]
    pub fn clock(&self) -> &C {
        &self.clock
    }
}

/// Why a resource started without a program ([`ResourceRunner::without_program`]).
#[derive(Debug, Clone)]
struct MissingProgram {
    /// The reason that its `restart` is refused with until a program is installed.
    reason: SmolStr,
    /// The identity of the project's program files whose program image the launch refused, when it
    /// refused one ([`crate::deployment::program_files_identity`]).
    refused: Option<[u8; 32]>,
}
