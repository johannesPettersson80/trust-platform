// The product event store keeps the newest runtime events for `events.tail` and `faults`; its
// bound is shared runtime code (spec 34 ARCH-11, specification 11 event store).
use trust_runtime_services::events::{store_event, EVENT_STORE_CAPACITY};

#[allow(clippy::too_many_arguments)]
pub fn run_runtime(
    project: Option<PathBuf>,
    config: Option<PathBuf>,
    runtime_root: Option<PathBuf>,
    restart: String,
    verbose: bool,
    show_banner: bool,
    console: ConsoleMode,
    beginner: bool,
    simulation: bool,
    time_scale: u32,
    paused: bool,
) -> anyhow::Result<()> {
    let restart_mode = validate_runtime_launch_options(&restart, time_scale)?;
    // Where the program comes from, kept for a `restart` that finds the resource Stopped: it loads
    // the installed program again from the same place (specification 34, STATE-08).
    let program_source = (project.clone(), config.clone(), runtime_root.clone());
    let LoadedRuntime {
        bundle,
        mut runtime,
        sources,
        ide_shell_mode,
        missing_program,
    } = load_runtime_to_run(project, config, runtime_root)?;
    let backend_source = execution_backend_source(bundle.as_ref());

    let simulation_requested = simulation;
    let simulation = build_simulation_plan(bundle.as_ref(), simulation, time_scale)?;
    let SimulationPlan {
        enabled: simulation_enabled,
        time_scale: simulation_time_scale,
        warning: simulation_warning,
        controller: simulation_controller,
    } = simulation;
    if simulation_enabled {
        // The simulated-target fact of Control Studio's status (specification 35, A2.4).
        runtime.set_simulation_enabled(true);
    }

    // The debugger is attached for every run so that `config.set` can enable it later. The
    // configured `runtime.control.debug_enabled` is the initial value of the switch that both the
    // debugger's hook and the control state read, so the setting decides whether the hook runs
    // (specification 11 section 6.9).
    let debug_enabled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
        bundle
            .as_ref()
            .map(|bundle| bundle.runtime.control_debug_enabled)
            .unwrap_or(true),
    ));
    // Attached the way `enable_debug` attaches a control, but with the shared switch.
    let debug = trust_runtime::debug::DebugControl::new()
        .with_enabled_flag(std::sync::Arc::clone(&debug_enabled));
    let metrics = Arc::new(Mutex::new(RuntimeMetrics::new()));
    let io_health = Arc::new(Mutex::new(Vec::new()));
    // The identify state of the process (specification 11, "Identify"): the control state answers
    // `identify` from it, and the runtime's scan and waits blink it. Every program start sets its
    // output from the project's `[runtime.identify]` (`start_program`).
    let identify = trust_runtime::io::IdentifyHandle::new();
    // The stable runtime ID is read back, or generated once, on every start, even while
    // announcing is disabled, so a file that cannot be read or holds an invalid ID is an error
    // rather than a silently new ID (spec 11, runtime discovery; O36). A project folder that cannot
    // hold the ID has it kept for the user; when no place can hold it, the runtime starts with an
    // ID for this process and says so (spec 34, ARCH-07). One value serves `status`, the
    // announcement and the cycle traces, the flight recorder's among them; its place is logged
    // below, once the logger runs.
    let runtime_identity = bundle
        .as_ref()
        .map(|bundle| trust_runtime::runtime_id::runtime_identity(bundle.root.as_path()))
        .transpose()?;
    // The slot of the cycle traces that the control link reads, which the flight recorder reports
    // its fault's trace into (specification 11 §6.8.1, "Cycle traces").
    let traces = trust_runtime::control::new_traces();
    // The traffic of the socket blocks that the control link reads, which outlives a stop and a
    // reload (specification 49 §8 item 3).
    let traffic = trust_runtime::control::new_traffic();
    let logger = RuntimeLogger::for_bundle(bundle.as_ref());
    let wiring = ProgramWiring {
        debug: debug.clone(),
        metrics: metrics.clone(),
        io_health: io_health.clone(),
        identify: identify.clone(),
        traces: traces.clone(),
        traffic: traffic.clone(),
        runtime_id: runtime_identity.as_ref().map(|identity| identity.id.clone()),
        logger: logger.clone(),
        mesh: bundle.as_ref().map(|bundle| bundle.runtime.mesh.clone()),
    };
    let io_snapshot = Arc::new(Mutex::new(None));
    let io_snapshot_seen_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (io_tx, io_rx) = std::sync::mpsc::channel();
    debug.set_io_sender(io_tx);
    {
        let io_snapshot = io_snapshot.clone();
        let io_snapshot_seen_ms = io_snapshot_seen_ms.clone();
        std::thread::spawn(move || {
            for snapshot in io_rx {
                if let Ok(mut guard) = io_snapshot.lock() {
                    *guard = Some(snapshot);
                    io_snapshot_seen_ms.store(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|duration| duration.as_millis() as u64)
                            .unwrap_or(0),
                        std::sync::atomic::Ordering::Relaxed,
                    );
                }
            }
        });
    }

    match &missing_program {
        Some(reason) => attach_without_program(&mut runtime, &wiring, reason),
        None => start_program(&mut runtime, bundle.as_ref(), &wiring, restart_mode)?,
    }
    let mut openot_persistence = bundle
        .as_ref()
        .map(start_openot_persistence_service)
        .transpose()?
        .flatten();

    logger.log(
        LogLevel::Info,
        "execution_backend_selected",
        json!({
            "backend": trust_runtime::execution_backend::EXECUTION_BACKEND,
            "source": backend_source.as_str(),
        }),
    );

    // The settings of the process. A restart's reload takes the resource's own from the project it
    // loads (specification 34 STATE-08).
    let default_watchdog = runtime.watchdog_policy();
    let default_fault = runtime.fault_policy();
    let initial_settings = build_runtime_settings(
        bundle.as_ref(),
        ide_shell_mode,
        default_watchdog,
        default_fault,
        &SimulationPlan {
            enabled: simulation_enabled,
            time_scale: simulation_time_scale,
            warning: simulation_warning.clone(),
            controller: None,
        },
        backend_source,
    );
    let web_config = resolve_web_config(bundle.as_ref(), &initial_settings);
    let settings = Arc::new(Mutex::new(initial_settings));
    logger.follow(settings.clone());

    // The event store of the project's `runtime.events.capacity`, the computer's default when the
    // project sets none (specification 11, the event store). It keeps as many events as the
    // settings say, as the control state's own events read them, so that the capacity that a
    // restart's reload takes from the project holds for every event (specification 34 §11.2).
    let event_capacity = bundle.as_ref().map_or(EVENT_STORE_CAPACITY, |bundle| {
        bundle.runtime.event_store_capacity()
    });
    let events = Arc::new(Mutex::new(VecDeque::with_capacity(event_capacity + 1)));
    let event_log = {
        let events = events.clone();
        let event_logger = logger.clone();
        let event_settings = settings.clone();
        EventLog::start(&debug, move |event| {
            log_runtime_event(&event_logger, &event);
            let capacity = event_settings
                .lock()
                .map_or(event_capacity, |settings| settings.event_capacity);
            if let Ok(mut guard) = events.lock() {
                store_event(&mut guard, event, capacity);
            }
        })
    };

    let pending_restart = Arc::new(Mutex::new(None));
    let start_gate = Arc::new(StartGate::new());
    let realtime_config = bundle
        .as_ref()
        .map(|bundle| bundle.runtime.realtime.clone())
        .unwrap_or_default();
    let realtime_status = Arc::new(Mutex::new(LinuxRtRuntimeStatus::from_config(
        realtime_config.clone(),
    )));

    let control_binding = parse_control_binding(bundle.as_ref())?;
    let control_endpoint = control_binding.endpoint.clone();
    let tls_materials = if let Some(bundle) = bundle.as_ref() {
        load_tls_materials(&bundle.runtime.tls, Some(bundle.root.as_path()))?.map(Arc::new)
    } else {
        None
    };
    ensure_control_auth_requirements(&control_binding, ide_shell_mode)?;
    // A `tls://` control endpoint is served with the certificate and key of `[runtime.tls]`, and
    // its endpoint file names the certificate's sum (specification 11, 6.8.0b).
    let (control_tls, certificate_sum) = match (&control_endpoint, tls_materials.as_deref()) {
        (ControlEndpoint::Tls(_), Some(materials)) => (
            Some(rustls_server_config(materials)?),
            Some(certificate_sha256(materials)?),
        ),
        (ControlEndpoint::Tls(_), None) => {
            anyhow::bail!(
                "a tls:// control endpoint needs [runtime.tls] with a certificate and a key"
            )
        }
        _ => (None, None),
    };

    let cycle_interval = bundle_cycle_interval(bundle.as_ref());
    let hang_action = bundle_hang_action(bundle.as_ref());
    // The control mode that the control state reads, which a restart's reload takes from the
    // project it loads, as it takes the switch of the debug surface (specification 34 §11.2).
    let control_mode = Arc::new(Mutex::new(
        bundle
            .as_ref()
            .map(|bundle| bundle.runtime.control_mode)
            .unwrap_or(trust_runtime::config::ControlMode::Debug),
    ));
    let program_reload = ProgramReload {
        source: program_source,
        simulation: simulation_requested,
        time_scale,
        wiring,
        events: events.clone(),
        settings: settings.clone(),
        control_mode: control_mode.clone(),
        debug_enabled: debug_enabled.clone(),
    };
    let mut runner = ResourceRunner::new(runtime, StdClock::new(), cycle_interval)
        .with_restart_signal(pending_restart.clone())
        .with_start_gate(start_gate.clone())
        .with_hang_action(hang_action)
        .with_program_loader(program_reload.into_loader());
    // A resource without a program waits Stopped for the first `restart` after an installation.
    // The program files whose image the launch refused stay in the folder, and only other files
    // are a program installed since (specification 34, STATE-08).
    if let Some(reason) = &missing_program {
        let refused = bundle
            .as_ref()
            .and_then(|bundle| trust_runtime::deployment::program_files_identity(&bundle.root));
        runner = runner.without_program(reason.as_str(), refused);
    }
    if simulation_enabled {
        runner = runner.with_simulation_speed(
            SimulationSpeed::new(simulation_time_scale),
            Some(metrics.clone()),
        );
    }
    if realtime_config.enabled {
        runner = runner.with_thread_init_hook(make_thread_init_hook(
            realtime_config.clone(),
            realtime_status.clone(),
        ));
    }
    if let Some(simulation) = simulation_controller {
        log_simulation_seed(&logger, &simulation);
        runner = runner.with_simulation(simulation);
    }
    let mut handle = runner.spawn("trust-runtime")?;
    if let Ok(status) = realtime_status.lock() {
        logger.log(
            if status.active {
                LogLevel::Info
            } else if status.requested.enabled {
                LogLevel::Warn
            } else {
                LogLevel::Info
            },
            "linux_rt_profile",
            json!({
                "profile": status.requested.profile_name(),
                "enabled": status.requested.enabled,
                "strict": status.requested.strict,
                "kernel_realtime": status.kernel_realtime,
                "memory_lock_applied": status.memory_lock_applied,
                "affinity_applied": status.affinity_applied_by_runtime,
                "scheduler": status.active_scheduler.map(|value| value.as_str()),
                "priority": status.active_priority,
                "cpu_affinity": status.active_cpu_affinity,
                "memory_locked_kb": status.memory_locked_kb,
                "warnings": status
                    .warnings
                    .iter()
                    .map(|value| value.as_str())
                    .collect::<Vec<_>>(),
                "errors": status
                    .errors
                    .iter()
                    .map(|value| value.as_str())
                    .collect::<Vec<_>>(),
            }),
        );
    }
    let control = handle.control();
    let _signal_shutdown = install_runtime_signal_shutdown(control.clone())?;
    let published_copy = published_copy_reader(control.clone(), debug.clone());

    let auth_token_value = control_binding.auth_token.as_ref().map(ToString::to_string);
    // Only a token the runtime generated belongs in the endpoint file; a configured one is read
    // from runtime.toml by the clients.
    let generated_token = if control_binding.generated_token {
        auth_token_value.clone()
    } else {
        None
    };
    let auth_token = Arc::new(Mutex::new(control_binding.auth_token.clone()));
    // The pairings and the history are files the runtime writes, kept in the folder of its runtime
    // files: a program store's own folder, so an install keeps them (spec 11 §6.8.0a).
    let pairing = bundle
        .as_ref()
        .map(|bundle| {
            trust_runtime::runtime_files::prepare_runtime_file(
                &bundle.root,
                Path::new(trust_runtime::security::pairing::PAIRING_FILE),
                &[],
            )
            .map(|path| Arc::new(PairingStore::load(path)))
        })
        .transpose()?;
    let historian = if let Some(bundle) = &bundle {
        if bundle.runtime.observability.enabled {
            trust_runtime::runtime_files::prepare_runtime_file(
                &bundle.root,
                &bundle.runtime.observability.history_path,
                &[],
            )?;
            let service = HistorianService::new(
                bundle.runtime.observability.clone(),
                Some(trust_runtime::runtime_files::runtime_files_folder(&bundle.root).as_path()),
            )?;
            let copy = Arc::clone(&published_copy);
            service.clone().start_sampler(move || copy());
            Some(service)
        } else {
            None
        }
    } else {
        None
    };

    let (audit_tx, audit_rx) = std::sync::mpsc::channel();
    let audit_logger = logger.clone();
    std::thread::spawn(move || {
        for event in audit_rx {
            log_control_audit(&audit_logger, event);
        }
    });

    let ads_server_config = Arc::new(Mutex::new(
        bundle
            .as_ref()
            .map(|bundle| bundle.runtime.ads_server.clone()),
    ));
    let ads_client_config = Arc::new(Mutex::new(
        bundle.as_ref().and_then(|bundle| bundle.ads.clone()),
    ));
    let opcua_client_config = Arc::new(Mutex::new(
        bundle
            .as_ref()
            .and_then(|bundle| bundle.opcua_client.clone()),
    ));
    let discovery_state = Arc::new(DiscoveryState::new());
    let mesh_topology = Arc::new(Mutex::new(None));
    let web_listener_bound = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let opcua_server_bound = Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(feature = "ads-server")]
    let ads_server_runtime = Arc::new(Mutex::new(None));

    let resource_name = bundle
        .as_ref()
        .map(|bundle| bundle.runtime.resource_name.clone())
        .unwrap_or_else(|| smol_str::SmolStr::new("RESOURCE"));
    // The runtime ID read above; where it is kept is logged now.
    let runtime_id = match &runtime_identity {
        Some(identity) => {
            log_runtime_id_place(&logger, identity);
            identity.id.clone()
        }
        None => resource_name.clone(),
    };

    let state = Arc::new(ControlState {
        transfers: trust_runtime::control::new_transfer_session(),
        traces,
        traffic,
        debug: debug.clone(),
        identify,
        resource: control.clone(),
        sources,
        io_snapshot: io_snapshot.clone(),
        io_snapshot_seen_ms: io_snapshot_seen_ms.clone(),
        deployment_hold: Default::default(),
        pending_restart,
        auth_token: auth_token.clone(),
        control_requires_auth: matches!(
            control_endpoint,
            ControlEndpoint::Tcp(_) | ControlEndpoint::Tls(_)
        ),
        control_mode,
        audit_tx: Some(audit_tx.clone()),
        metrics: metrics.clone(),
        events: events.clone(),
        settings,
        discovery: discovery_state.clone(),
        mesh_topology: mesh_topology.clone(),
        realtime_status: realtime_status.clone(),
        web_listener_bound: web_listener_bound.clone(),
        opcua_server_bound: opcua_server_bound.clone(),
        project_root: bundle.as_ref().map(|bundle| bundle.root.clone()),
        plant_service: Arc::new(trust_runtime::control::PlantControlService::default()),
        experiments: trust_runtime::control::ControlExperimentService::default(),
        controllers: trust_runtime::control::ControllerParameterService::default(),
        searches: trust_runtime::control::search::SearchService::default(),
        resource_name: resource_name.clone(),
        runtime_id: runtime_id.clone(),
        io_health: io_health.clone(),
        debug_enabled,
        historian: historian.clone(),
        openot_persistence_status: openot_persistence
            .as_ref()
            .map(OpenOtPersistenceService::status_handle),
        pairing: pairing.clone(),
        search: Default::default(),
        ads_doctor_jobs: Arc::new(Mutex::new(
            trust_runtime::control::AdsDoctorJobStore::default(),
        )),
        ads_client_config,
        opcua_client_config,
        ads_server_config,
        #[cfg(feature = "ads-server")]
        ads_server_runtime: ads_server_runtime.clone(),
    });
    // The run log's fault lines name where the program faulted, as the fault entries do
    // (specification 11, the fault entry).
    let places = Arc::clone(&state);
    logger.locate(FaultPlaces(Arc::new(move |site| {
        trust_runtime_services::ports::RecordsPort::fault_place(&*places, site)
    })));
    state.connect_experiments();

    let mut opcua_server: Option<OpcUaWireServer> = None;
    if let Some(bundle) = &bundle {
        // Each `expose` pattern that matches no variable the server can publish, once the server
        // has read the program's variables (specification 11, "OPC UA server surface, security,
        // and cold start").
        let unmatched_logger = logger.clone();
        opcua_server = start_wire_server(
            bundle.runtime.resource_name.as_str(),
            &bundle.runtime.opcua,
            Arc::clone(&published_copy),
            Some(bundle.root.as_path()),
            Box::new(move |unmatched| {
                for pattern in &unmatched {
                    unmatched_logger.log(
                        LogLevel::Warn,
                        trust_runtime::opcua::EXPOSE_UNMATCHED_EVENT,
                        trust_runtime::opcua::expose_unmatched_event_data(pattern),
                    );
                }
            }),
        )?;
        opcua_server_bound.store(opcua_server.is_some(), std::sync::atomic::Ordering::Relaxed);
    }

    let _server =
        ControlServer::start_with_tls(control_endpoint.clone(), state.clone(), control_tls)?;
    // From here on the endpoint is the bound one: a TCP port of 0 now has its real port.
    let control_endpoint = _server.endpoint().clone();
    // Clients find the bound endpoint in the endpoint file. It is removed again on a clean stop. A
    // file that cannot be written is a warning, not a reason to stop.
    let _endpoint_file = bundle.as_ref().and_then(|bundle| {
        publish_endpoint_file(
            &bundle.root,
            &control_endpoint,
            generated_token.as_deref(),
            certificate_sum.as_deref(),
            &debug,
            &state.settings,
        )
    });
    let _mesh = if let Some(bundle) = &bundle {
        start_mesh_with_tls(
            &bundle.runtime.mesh,
            bundle.runtime.resource_name.clone(),
            runtime_id.clone(),
            control.clone(),
            tls_materials.as_deref(),
        )?
    } else {
        None
    };
    // A mesh that does not start says so; the runtime runs on without it (specification 11).
    if let Some(reason) = _mesh.as_ref().and_then(|mesh| mesh.degraded_reason()) {
        logger.log(LogLevel::Warn, "mesh_unavailable", json!({ "reason": reason }));
    }
    // A mesh says which peers come, go or stay away (specification 11).
    if let (Some(mesh), Some(bundle)) = (_mesh.as_ref(), &bundle) {
        log_mesh_presence(mesh.peers(), &bundle.runtime.mesh.subscribe, logger.clone());
    }
    if let Some(bundle) = &bundle
        && bundle.runtime.mesh.enabled
    {
        let access = Arc::new(bundle.runtime.web.hmi.clone());
        let sessions = Arc::new(trust_runtime::hmi::access::sessions::SessionStore::new(
            (*access).clone(),
        ));
        trust_runtime::hmi::remote_operations::configure_owner(
            &control.hmi_exchange(),
            sessions,
            access,
            state.audit_tx.clone(),
        );
    }
    if let Some(mesh) = _mesh.as_ref()
        && let Ok(mut guard) = mesh_topology.lock()
    {
        *guard = Some(mesh.topology_evidence());
    }
    let _discovery_handle = if let Some(bundle) = &bundle {
        if bundle.runtime.discovery.enabled {
            let web_listen = bundle.runtime.web.listen.as_str();
            let web_listen = web_config.enabled.then_some(web_listen);
            let mesh_listen = _mesh
                .as_ref()
                .and_then(|service| service.discovery_mesh_listen());
            let handle = start_discovery_with_state(
                &bundle.runtime.discovery,
                &bundle.runtime.resource_name,
                runtime_id.as_str(),
                Some(&control_endpoint),
                web_listen,
                bundle.runtime.web.tls,
                mesh_listen,
                discovery_state.clone(),
            )?;
            Some(handle)
        } else {
            None
        }
    } else {
        None
    };
    let web_server = if web_config.enabled {
        Some(start_web_server(
            &web_config,
            state.clone(),
            Some(discovery_state.clone()),
            pairing.clone(),
            bundle.as_ref().map(|bundle| bundle.root.clone()),
            tls_materials.clone(),
        )?)
    } else {
        None
    };

    // `--paused` or `[runtime.control] start_paused` pauses the resource before its first scan, so
    // that no scan runs until `resume` (specification 11 §6.8): the pause waits in the queue the
    // scan thread drains before its first scan.
    if paused
        || bundle
            .as_ref()
            .is_some_and(|bundle| bundle.runtime.control_start_paused)
    {
        // As the debug surface is set above: a launch without a project keeps it on.
        let debug_surface = bundle
            .as_ref()
            .is_none_or(|bundle| bundle.runtime.control_debug_enabled);
        if paused && !debug_surface {
            anyhow::bail!(
                "--paused needs the debug surface, since only `resume`, a debug operation, ends the \
                 pause: set runtime.control.debug_enabled = true or mode = \"debug\""
            );
        }
        control
            .pause()
            .map_err(|error| anyhow::anyhow!("pause the resource before its first scan: {error}"))?;
    }
    start_gate.open();

    #[cfg(feature = "ads-server")]
    if let Some(bundle) = &bundle {
        let snapshot_control = control.clone();
        let snapshot_provider = Arc::new(move || {
            let (tx, rx) = std::sync::mpsc::channel();
            if snapshot_control
                .send_command(ResourceCommand::Snapshot { respond_to: tx })
                .is_ok()
                && let Ok(snapshot) = rx.recv_timeout(std::time::Duration::from_millis(250))
            {
                return Some(snapshot);
            }
            None
        });
        let server = trust_runtime::ads::server::start_ads_server_runtime(
            bundle.runtime.resource_name.as_str(),
            &bundle.runtime.ads_server,
            debug.clone(),
            control.clone(),
            snapshot_provider,
            Some(audit_tx.clone()),
        )?;
        if let Some(server) = server
            && let Ok(mut slot) = ads_server_runtime.lock()
        {
            *slot = Some(server);
        }
    }

    #[cfg(not(feature = "ads-server"))]
    if let Some(bundle) = &bundle
        && bundle.runtime.ads_server.enabled
    {
        anyhow::bail!(
        "runtime.ads_server.enabled=true requires trust-runtime built with feature 'ads-server'"
    );
    }

    if show_banner {
        // The URL the web server serves, as `config.get` reports it: with a configured port 0, the
        // port it was given.
        let web_url = web_server.as_ref().map(|server| server.url.as_str());
        print_trust_banner(
            bundle.as_ref(),
            web_url,
            simulation_enabled,
            simulation_time_scale,
            backend_source,
        );
    }

    let wants_console = match console {
        ConsoleMode::Auto => std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        ConsoleMode::Enabled => true,
        ConsoleMode::Disabled => false,
    };
    if wants_console {
        if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
            anyhow::bail!("interactive console requires a TTY (use --no-console)");
        }
        let bundle_root = bundle.as_ref().map(|bundle| bundle.root.clone());
        if bundle_root.is_none() {
            anyhow::bail!("interactive console requires a project bundle");
        }
        let endpoint = format_endpoint(&control_endpoint);
        // The console trusts this runtime's own certificate (specification 11, 6.8.0b).
        trust_runtime::ui::run_ui(
            bundle_root,
            Some(endpoint),
            auth_token_value.clone(),
            certificate_sum.clone(),
            250,
            false,
            beginner,
        )?;
        outln!("Console closed. Runtime still running. Press Ctrl+C to stop.");
    }

    if let Some(bundle) = &bundle {
        let io_drivers = enabled_io_driver_names(bundle);
        if verbose {
            print_startup_summary(
                bundle,
                restart_mode,
                &control_endpoint,
                opcua_server.as_ref().map(|server| server.endpoint_url()),
                simulation_enabled,
                simulation_time_scale,
                backend_source,
            );
        }
        logger.log(
            LogLevel::Debug,
            "runtime_start",
            json!({
                "project": bundle.root.display().to_string(),
                "project_version": bundle.runtime.bundle_version,
                "resource": bundle.runtime.resource_name.to_string(),
                "restart": format!("{restart_mode:?}"),
                "cycle_interval_ms": bundle.runtime.cycle_interval.as_millis(),
                "io_driver": io_drivers.first().cloned().unwrap_or_default(),
                "io_drivers": io_drivers,
                "retain_mode": format_retain_mode(bundle.runtime.retain_mode),
                "retain_path": bundle.runtime.retain_path.as_ref().map(|p| p.display().to_string()),
                "retain_save_ms": bundle.runtime.retain_save_interval.as_millis(),
                "watchdog_enabled": bundle.runtime.watchdog.enabled,
                "watchdog_timeout_ms": bundle.runtime.watchdog.timeout.as_millis(),
                "watchdog_action": format!("{:?}", bundle.runtime.watchdog.action),
                "fault_policy": format!("{:?}", bundle.runtime.fault_policy),
                "control_endpoint": format_endpoint(&control_endpoint),
                "control_auth_token_set": auth_token_value.is_some(),
                "control_auth_token_length": auth_token_value.as_ref().map(|t| t.len()),
                "control_debug_enabled": bundle.runtime.control_debug_enabled,
                "control_mode": format!("{:?}", bundle.runtime.control_mode),
                "web_enabled": bundle.runtime.web.enabled,
                "web_listen": bundle.runtime.web.listen.to_string(),
                "web_tls": bundle.runtime.web.tls,
                "discovery_enabled": bundle.runtime.discovery.enabled,
                "mesh_enabled": bundle.runtime.mesh.enabled,
                "mesh_tls": bundle.runtime.mesh.tls,
                "runtime_cloud_profile": bundle.runtime.runtime_cloud_profile.as_str(),
                "runtime_cloud_wan_allow_write_rules": bundle.runtime.runtime_cloud_wan_allow_write.len(),
                "opcua_enabled": bundle.runtime.opcua.enabled,
                "opcua_endpoint": opcua_server
                    .as_ref()
                    .map(|server| server.endpoint_url().to_string()),
                "opcua_security_policy": bundle.runtime.opcua.security.policy.as_config_value(),
                "opcua_security_mode": bundle.runtime.opcua.security.mode.as_config_value(),
                "opcua_allow_anonymous": bundle.runtime.opcua.security.allow_anonymous,
                "opcua_username_set": bundle.runtime.opcua.username.is_some(),
                "opcua_exposed_patterns": bundle.runtime.opcua.expose.len(),
                "simulation_mode": if simulation_enabled { "simulation" } else { "production" },
                "simulation_time_scale": simulation_time_scale,
                "execution_backend": trust_runtime::execution_backend::EXECUTION_BACKEND,
                "execution_backend_source": backend_source.as_str(),
            }),
        );
    }

    // The control server, the web server and the other services above stay up while the program is
    // stopped: `shutdown` stops the program and not the scan thread, so the join returns only when
    // a signal or the explicit exit ends the thread (specification 34, STATE-08).
    let join_result = handle
        .join()
        .map_err(|_| anyhow::anyhow!("runtime thread panicked"));
    // The stop's events, the safe state's among them, reach the log before `runtime_exit`
    // (specification 11, the runtime's structured logging).
    let _ = event_log.finish(&debug, EVENT_LOG_DRAIN_LIMIT);
    // A halting fault keeps the thread alive until a stop request, so the final state is known
    // only after the join. It selects the exit status below.
    let final_state = handle.state();
    let final_error = handle.last_error();
    if let Some(service) = openot_persistence.as_mut() {
        service.shutdown();
    }
    if let Some(server) = opcua_server.as_mut() {
        server.stop();
    }
    #[cfg(feature = "ads-server")]
    if let Ok(mut slot) = ads_server_runtime.lock()
        && let Some(mut server) = slot.take()
    {
        server.shutdown();
    }
    join_result?;
    // A resource that ends Faulted, or Stopped with the fault of the program it stopped, exits with
    // status 1, so a service manager can tell a clean stop from a failure (specification 11 §6.6;
    // specification 34 STATE-08).
    let ended_by_fault = match final_state {
        trust_runtime::scheduler::ResourceState::Faulted => true,
        trust_runtime::scheduler::ResourceState::Stopped => final_error.is_some(),
        _ => false,
    };
    if ended_by_fault {
        let detail = final_error.map_or_else(|| "unknown fault".to_string(), |err| err.to_string());
        logger.log(
            LogLevel::Error,
            "runtime_exit",
            json!({ "status": "faulted", "error": detail }),
        );
        // Returned through the binary's error path, so the process exits with status 1.
        anyhow::bail!("runtime resource faulted: {detail}");
    }
    logger.log(
        LogLevel::Debug,
        "runtime_exit",
        json!({ "status": "stopped" }),
    );
    Ok(())
}

/// The scan's published copy of the program, which the historian and the OPC UA server read
/// (specification 44 NX-14): the resource's own, taken between scans whether or not debugging is
/// enabled, and the debugger's when the resource does not answer within 250 ms, as while the debugger
/// holds the scan.
fn published_copy_reader(
    control: trust_runtime::scheduler::ResourceControl<StdClock>,
    debug: trust_runtime::debug::DebugControl,
) -> Arc<dyn Fn() -> Option<trust_runtime::debug::DebugSnapshot> + Send + Sync> {
    Arc::new(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        if control
            .send_command(ResourceCommand::Snapshot { respond_to: tx })
            .is_ok()
            && let Ok(snapshot) = rx.recv_timeout(std::time::Duration::from_millis(250))
        {
            return Some(snapshot);
        }
        debug.snapshot()
    })
}

fn parse_restart_mode(restart: &str) -> anyhow::Result<RestartMode> {
    match restart.to_ascii_lowercase().as_str() {
        "cold" => Ok(RestartMode::Cold),
        "warm" => Ok(RestartMode::Warm),
        _ => anyhow::bail!(
            "Invalid restart mode: {restart}. Expected: cold or warm. Tip: run trust-runtime play --help"
        ),
    }
}

/// Where the execution backend that `status` reports came from: the project's
/// `runtime.execution_backend`, when it names one.
fn execution_backend_source(
    bundle: Option<&RuntimeBundle>,
) -> trust_runtime::execution_backend::ExecutionBackendSource {
    bundle.map_or_else(Default::default, |bundle| {
        bundle.runtime.execution_backend_source
    })
}
