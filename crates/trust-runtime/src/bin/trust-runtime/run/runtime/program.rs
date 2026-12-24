// The program of a launch, and of a `restart` that finds the resource Stopped: loaded, attached to
// the process's control surfaces and started the same way (specification 34, STATE-08).

/// The handles through which a running program reports to the control surfaces.
struct ProgramWiring {
    debug: trust_runtime::debug::DebugControl,
    metrics: Arc<Mutex<RuntimeMetrics>>,
    io_health: Arc<Mutex<Vec<trust_runtime_services::status::IoDriverStatus>>>,
    /// The identify state, which the control state shares with every program of the process
    /// (specification 11, "Identify"). A program's start sets its output.
    identify: trust_runtime::io::IdentifyHandle,
    /// The slot of the cycle traces that the control link reads, which every program's flight
    /// recorder reports its fault's trace into (specification 11 §6.8.1, "Cycle traces").
    traces: trust_runtime::control::SharedTraces,
    /// The traffic of the socket blocks that the control link reads, which every program keeps its
    /// blocks' traffic in (specification 49 §8 item 3).
    traffic: trust_runtime::control::SharedTraffic,
    /// The runtime's identity as `status` gives it, which a trace names; none without a project.
    runtime_id: Option<smol_str::SmolStr>,
    /// The runtime's log, whose level is the live `log.level` once the settings exist, as every
    /// clone's is, so that a reload's warnings follow `config.set` too.
    logger: RuntimeLogger,
    /// The mesh settings of the launch's bundle, which the process's mesh runs with: a reload does
    /// not start the mesh again, so each start checks its program against these (specification 11,
    /// "A mesh name that takes nothing is warned about").
    mesh: Option<trust_runtime::config::MeshConfig>,
}

/// The cycle interval of a bundle's program, and the computer's default for a launch without one.
fn bundle_cycle_interval(bundle: Option<&RuntimeBundle>) -> Duration {
    bundle
        .map(|bundle| bundle.runtime.cycle_interval)
        .unwrap_or_else(|| Duration::from_millis(10))
}

/// What hosted hang supervision does for a bundle's program.
fn bundle_hang_action(bundle: Option<&RuntimeBundle>) -> trust_runtime::watchdog::HangAction {
    bundle
        .map(|bundle| bundle.runtime.watchdog_hang_action)
        .unwrap_or_default()
}

/// The identify state that a bundle's `[runtime.identify] output` names, or none when the bundle
/// names no output.
fn identify_state(
    bundle: Option<&RuntimeBundle>,
) -> anyhow::Result<Option<trust_runtime::io::HostIdentify>> {
    let Some(bundle) = bundle else {
        return Ok(None);
    };
    let Some(output) = &bundle.runtime.identify_output else {
        return Ok(None);
    };
    Ok(Some(trust_runtime::io::host_identify(output, &bundle.io)?))
}

/// Attaches a freshly loaded `program` to the control surfaces, applies the runtime-level services
/// of its bundle, and starts it in `restart_mode`, as a new process starts its program
/// (specification 44 §8.8).
fn start_program(
    program: &mut trust_runtime::CompiledRuntime,
    bundle: Option<&RuntimeBundle>,
    wiring: &ProgramWiring,
    restart_mode: RestartMode,
) -> anyhow::Result<()> {
    program.set_debug_control(wiring.debug.clone());
    program.set_metrics_sink(wiring.metrics.clone());
    program.set_io_health_sink(Some(wiring.io_health.clone()));
    // The identify output is read from the bundle at every start, as a new process reads it: a
    // restart that reloads the program takes the project's current `[runtime.identify]`, and a run
    // in progress ends with the program that it was started on (specification 11, "Identify").
    program.set_identify_handle(wiring.identify.clone());
    program.set_socket_traffic(wiring.traffic.clone());
    wiring.identify.set(identify_state(bundle)?);
    if let Some(bundle) = bundle {
        apply_bundle_services(program, bundle)?;
        // Each start, a reload's too, warns of composed drivers that fill the same input bytes
        // (specification 11 §6.5).
        log_input_overlaps(&wiring.logger, program);
    }
    // The project's flight recorder, kept by every program start, a restart's reload among them
    // (specification 48 RU-59).
    program.set_flight_recorder(bundle.zip(wiring.runtime_id.clone()).map(|(bundle, runtime_id)| {
        trust_runtime::control::FlightSettings {
            cycles: bundle.runtime.flight_recorder,
            traces: wiring.traces.clone(),
            runtime_id,
            files: Some(trust_runtime::runtime_files::runtime_files_folder(&bundle.root)),
        }
    }));
    // A warm start takes the retained values of the retain file (specification 44 §11).
    program.restart_with_retain_store(restart_mode)?;
    // Each start, a reload's too, warns of the running mesh's names that the program does not have
    // (specification 11, "A mesh name that takes nothing is warned about").
    if let Some(mesh) = &wiring.mesh {
        log_unmatched_mesh_names(mesh, program, &wiring.logger);
    }
    Ok(())
}

/// Attaches the program that does nothing, which stands in for the program of a project that holds
/// none, to the debugger's control and to nothing else (specification 11 §6.8, the first bullet;
/// specification 34, STATE-08). No program starts: no I/O driver is built, no retain file is opened
/// or written, and none of the bundle's services that belong to a program is applied, so that the
/// first `restart` after an installation loads the installed program and starts it with all of
/// them (`ProgramReload::load`). The log says why the resource waits Stopped.
fn attach_without_program(
    program: &mut trust_runtime::CompiledRuntime,
    wiring: &ProgramWiring,
    reason: &str,
) {
    program.share_debug_control(wiring.debug.clone());
    wiring.logger.log(
        LogLevel::Info,
        "no_installed_program",
        json!({ "reason": reason }),
    );
}

/// What a `restart` that finds the resource Stopped needs to load the installed program again: where
/// the program comes from, the launch options that shape it, and the records of the process that
/// start empty with the new program (specification 34, STATE-08).
struct ProgramReload {
    /// The project folder, configuration file and runtime root of the launch.
    source: (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>),
    simulation: bool,
    time_scale: u32,
    wiring: ProgramWiring,
    events: Arc<Mutex<VecDeque<trust_runtime::debug::RuntimeEvent>>>,
    settings: Arc<Mutex<RuntimeSettings>>,
    /// The control mode that the control state reads, which each program's start takes from the
    /// project's `[runtime.control] mode` (specification 34 §11.2 and STATE-08).
    control_mode: Arc<Mutex<trust_runtime::config::ControlMode>>,
    /// The switch of the debug surface that the debugger's hook and the control state read, which
    /// each program's start takes from the project's `[runtime.control] debug_enabled`.
    debug_enabled: Arc<std::sync::atomic::AtomicBool>,
}

impl ProgramReload {
    /// The loader the scheduler calls on a restart of a stopped program.
    fn into_loader(self) -> trust_runtime::scheduler::ProgramLoader {
        Box::new(move |slot, restart_mode| {
            self.load(slot, restart_mode).map_err(|error| {
                trust_runtime::error::RuntimeError::InvalidBundle(format!("{error:#}").into())
            })
        })
    }

    /// Loads the program that the launch's project folder names now into `slot` and starts it.
    ///
    /// The program is read first, so a bundle that cannot be read changes nothing. The program that
    /// stopped leaves its instances, as before a download, and the new program's records begin with
    /// the fault of that exit (specification 44 §6.7). It is dropped, with its I/O drivers, before
    /// the drivers of the new one are built, so a
    /// driver that holds a device alone is released first (specification 34, STATE-08). The
    /// metrics, the event store and the I/O health start empty with the new program, and the
    /// settings that the program's configuration gives the resource are read again: those of the
    /// scan, and the control mode and the debug surface, as a chip takes them from the record of
    /// the program it loads (specification 34 §11.2 and STATE-08).
    fn load(
        &self,
        slot: &mut trust_runtime::CompiledRuntime,
        restart_mode: RestartMode,
    ) -> anyhow::Result<trust_runtime::scheduler::StartedProgram> {
        let (project, config, runtime_root) = self.source.clone();
        let LoadedRuntime {
            bundle,
            runtime,
            ide_shell_mode,
            ..
        } = load_runtime(project, config, runtime_root)?;
        let plan = build_simulation_plan(bundle.as_ref(), self.simulation, self.time_scale)?;

        // The program that stopped leaves its instances first, as before a download; the new
        // program's records begin with its fault there, and it is loaded all the same
        // (specification 44 §6.7).
        let left = slot.leave_program().err();
        *slot = runtime;
        // The reloaded program is a simulated target as the launch's simulation decides
        // (specification 35, A2.4).
        slot.set_simulation_enabled(plan.enabled);
        self.restart_records();
        if let Some(error) = left {
            self.wiring
                .debug
                .push_runtime_event(trust_runtime::debug::RuntimeEvent::fault(
                    &error,
                    trust_runtime::value::Duration::ZERO,
                ));
        }
        start_program(slot, bundle.as_ref(), &self.wiring, restart_mode)?;

        if let Ok(mut settings) = self.settings.lock() {
            let fresh = build_runtime_settings(
                bundle.as_ref(),
                ide_shell_mode,
                slot.watchdog_policy(),
                slot.fault_policy(),
                &SimulationPlan {
                    enabled: plan.enabled,
                    time_scale: plan.time_scale,
                    warning: plan.warning.clone(),
                    controller: None,
                },
                execution_backend_source(bundle.as_ref()),
            );
            refresh_resource_settings(&mut settings, fresh);
        }
        // A project downloaded with debugging can be debugged from this start on, also where the
        // process started in production (17 December 2026, review of #1247).
        if let Some(bundle) = bundle.as_ref() {
            if let Ok(mut mode) = self.control_mode.lock() {
                *mode = bundle.runtime.control_mode;
            }
            self.debug_enabled.store(
                bundle.runtime.control_debug_enabled,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        // The reloaded project's simulation draws from its own effective seed, a fresh one for
        // `seed = "random"` (specification 46 §3.1).
        if let Some(simulation) = &plan.controller {
            log_simulation_seed(&self.wiring.logger, simulation);
        }
        Ok(trust_runtime::scheduler::StartedProgram {
            cycle_interval: bundle_cycle_interval(bundle.as_ref()),
            time_scale: plan.time_scale,
            simulation: plan.controller,
            hang_action: bundle_hang_action(bundle.as_ref()),
        })
    }

    /// Starts the records of the process again, as a new process starts them: empty metrics whose
    /// uptime counts from now, an empty event store and no I/O driver health.
    fn restart_records(&self) {
        if let Ok(mut metrics) = self.wiring.metrics.lock() {
            metrics.restart(trust_runtime::metrics::HostMonotonicClock::default());
        }
        if let Ok(mut events) = self.events.lock() {
            events.clear();
        }
        if let Ok(mut io_health) = self.wiring.io_health.lock() {
            io_health.clear();
        }
    }
}

/// Takes the settings that the program's own configuration gives the resource from `fresh`: its
/// name, the cycle interval, the watchdog and fault policy, the retain settings, the log level, the event
/// store's capacity, the simulation and what the program's socket blocks may reach, which the
/// loaded program took from `runtime.toml` (specification 34 §11.2; specification 49 §3 item 5).
/// The settings of the process's services keep the values the process started with
/// (specification 34, STATE-08).
fn refresh_resource_settings(settings: &mut RuntimeSettings, fresh: RuntimeSettings) {
    settings.resource_name = fresh.resource_name;
    settings.cycle_interval = fresh.cycle_interval;
    settings.log_level = fresh.log_level;
    settings.event_capacity = fresh.event_capacity;
    settings.watchdog = fresh.watchdog;
    settings.watchdog_hang_action = fresh.watchdog_hang_action;
    settings.fault_policy = fresh.fault_policy;
    settings.retain_mode = fresh.retain_mode;
    settings.retain_save_interval = fresh.retain_save_interval;
    settings.simulation = fresh.simulation;
    settings.sockets = fresh.sockets;
}
