//! The simulator of a project compiled for this computer (specification 44 §8.9, NX-16): the
//! adapter builds the project's image from the launch's sources, runs it in its own process as
//! trust-runtime runs a compiled program (the resource's scheduler, the `io.toml` drivers, the
//! clients that `runtime.toml` turns on and a control server at the launch's endpoint), and debugs
//! it through the control protocol as an attach does.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::Value;
use smol_str::SmolStr;
use trust_hir::Dialect;
use trust_runtime::config::{IoConfig, RuntimeBundle, RuntimeConfig};
use trust_runtime::control::ControlEndpoint;
use trust_runtime::harness::SourceFile;
use trust_runtime::native::{
    build_project_with_language, debug_hooks, triple, NativeError, Options, RustDiagnostic,
    RustSeverity, Target, Toolchain,
};
use trust_runtime::scheduler::{
    ResourceHandle, ResourceRunner, SimulationSpeed, StartGate, StdClock,
};
use trust_runtime::simulation::SimulationController;
use trust_runtime::value::Duration;
use trust_runtime::{CompiledRuntime, RestartMode};

use crate::protocol::{LaunchArguments, ReloadArguments, Request};
use crate::runtime::DebugRuntime;
use crate::session::{
    attaches_physical_io, load_project_simulation, SimulationFacts, SourceOptionsUpdate,
};

use super::build_diagnostics::{self, BUILD_DIAGNOSTICS_EVENT};
use super::control_bridge::{
    default_control_endpoint, DebugControlServer, ServedProgram, SimulatorRun,
};
use super::launch::{launch_control_auth_token, launch_control_endpoint, launch_runtime_root};
use super::remote::RemoteSession;
use super::{DebugAdapter, DispatchOutcome};

/// The launch's sources as the native build takes them, each labelled by its path in the project
/// folder `root`, as `trust-runtime build` labels them (specification 44 §5.3).
fn labelled(root: &Path, sources: &[(String, String)]) -> Vec<SourceFile> {
    sources
        .iter()
        .map(|(path, text)| {
            let path = Path::new(path);
            let label = path.strip_prefix(root).unwrap_or(path);
            SourceFile::with_path(label.to_string_lossy().replace('\\', "/"), text.clone())
        })
        .collect()
}

/// The image of [`build_reporting`] alone, as the tests' simulators start it.
///
/// # Errors
///
/// Why the build failed.
#[cfg(test)]
pub(super) fn build_image(
    root: &Path,
    sources: &[(String, String)],
    language: Dialect,
) -> Result<Vec<u8>, String> {
    build_reporting(root, sources, language)
        .map(|(image, _)| image)
        .map_err(|failure| failure.message)
}

/// A build of the simulator that failed: why, and the errors and warnings of the project's Rust
/// crate when its crate does not compile (specification 48 RU-44).
pub(super) struct BuildFailure {
    /// Why the build failed.
    pub(super) message: String,
    /// The crate's diagnostics, each where it is; none when the crate is not why.
    pub(super) diagnostics: Vec<RustDiagnostic>,
}

/// The project's image built from `sources` as `trust-runtime build` builds it, a debug image
/// unless `[build] debug` says otherwise (specification 44 §13.2), with the language rules
/// `language` of the project's `vendor_profile`, which the session resolved with the sources
/// (docs/specs/07-standard-functions.md 2.10), in the project's build folder, with the toolchain
/// of §4.6, and with the project's Rust crate when it has one (specification 48 RU-76, §9.1);
/// with the crate's warnings, which the build's event reports (specification 25 §6.10). It waits
/// for another build of the project to end (specification 11 §6.8.1d).
///
/// # Errors
///
/// No toolchain, sources that do not compile, a project whose generated files are out of date,
/// or a build that fails, with the crate's diagnostics when its crate does not compile.
pub(super) fn build_reporting(
    root: &Path,
    sources: &[(String, String)],
    language: Dialect,
) -> Result<(Vec<u8>, Vec<RustDiagnostic>), BuildFailure> {
    let failed = |message: String| BuildFailure {
        message,
        diagnostics: Vec::new(),
    };
    let toolchain = Toolchain::find().map_err(|error| failed(error.to_string()))?;
    let target = Target::this_cpu()
        .ok_or_else(|| failed(String::from("this computer's CPU runs no compiled program")))?;
    let hooks = debug_hooks(root).map_err(|error| failed(error.to_string()))?;
    let work = root.join("build").join("simulator").join(triple(target));
    match build_project_with_language(
        root,
        &labelled(root, sources),
        &[],
        &Options { target, hooks },
        language,
        &toolchain,
        &work,
    ) {
        Ok(built) => Ok((built.image, built.crate_warnings)),
        Err(error) => {
            let message = error.to_string();
            let diagnostics = match error {
                NativeError::Rust(failure) => failure.diagnostics,
                _ => Vec::new(),
            };
            Err(BuildFailure {
                message,
                diagnostics,
            })
        }
    }
}

/// Why a reload left the running program as it was, with the number of errors of the project's
/// Rust crate when its crate does not compile, which Problems shows (specification 25 §6.3).
pub(super) struct ReloadFailure {
    /// Why.
    pub(super) message: String,
    /// The crate's errors; 0 when the crate is not why.
    pub(super) crate_errors: usize,
}

impl From<String> for ReloadFailure {
    fn from(message: String) -> Self {
        Self {
            message,
            crate_errors: 0,
        }
    }
}

/// The compiled program a launch runs: its scheduler, which waits for [`Self::open`], and the
/// control server the adapter and the panels connect to.
pub(super) struct Simulator {
    handle: ResourceHandle<StdClock>,
    gate: Arc<StartGate>,
    server: DebugControlServer,
    /// The launch's program file and project folder, which a reload builds from again.
    program: String,
    root: PathBuf,
}

impl Simulator {
    /// Starts `image` as trust-runtime starts a compiled program (specification 44 §8.8): the
    /// resource and its cycle of `runtime.toml` when the project has one, else the 10 ms cycle
    /// (specification 13), the drivers of `io.toml`, the clients that `runtime.toml` turns on, the
    /// simulation of `simulation.toml` (specification 46), a cold start, and the control server at
    /// `endpoint`, which reports the tasks and serves the sources of `session` and whose `restart`
    /// requests the scheduler takes.
    ///
    /// # Errors
    ///
    /// The error of an image, a configuration or a driver that does not load, or of a control
    /// server that does not start.
    pub(super) fn start(
        image: Vec<u8>,
        program_file: &str,
        root: &Path,
        session: &dyn DebugRuntime,
        endpoint: ControlEndpoint,
        auth_token: Option<String>,
    ) -> Result<Self, String> {
        let runtime_toml = root.join("runtime.toml");
        let config = runtime_toml
            .is_file()
            .then(|| RuntimeConfig::load(&runtime_toml))
            .transpose()
            .map_err(|error| error.to_string())?;
        let mut program = match &config {
            Some(config) => CompiledRuntime::load_with_statement_budget(
                image,
                config.resource_name.clone(),
                config.max_statements_per_scan,
            ),
            None => CompiledRuntime::load(image, SmolStr::new("RESOURCE")),
        }
        .map_err(|error| error.to_string())?;
        let served = ServedProgram::default();
        program.set_debug_control(served.debug.clone());
        program.set_metrics_sink(served.metrics.clone());
        program.set_io_health_sink(Some(served.io_health.clone()));
        program.set_socket_traffic(served.traffic.clone());
        if let Some(config) = &config {
            program.set_watchdog_policy(config.watchdog);
            program.set_fault_policy(config.fault_policy);
        }
        let io_toml = root.join("io.toml");
        let mut io = IoConfig::default();
        if io_toml.is_file() {
            io = IoConfig::load(&io_toml).map_err(|error| error.to_string())?;
            program
                .add_io_config(&io, root)
                .map_err(|error| format!("io.toml: {error}"))?;
        }
        let physical_io = attaches_physical_io(&io);
        // What the program reads and writes of other controllers, servers and devices, as
        // trust-runtime connects it. A project without a `runtime.toml` turns no client on.
        let project = config
            .clone()
            .map(|config| RuntimeBundle::without_program(root, config, io))
            .transpose()
            .map_err(|error| error.to_string())?;
        if let Some(project) = &project {
            program
                .start_project_clients(project)
                .map_err(|error| error.to_string())?;
        }
        // The project's `simulation.toml`: its speed, and its plants when they are enabled, which
        // the scheduler runs around each scan with the revision of the file, for which
        // `plant.status` answers (specification 46, §6.1 and §13; specification 47). The target is
        // simulated unless a physical driver is attached (specification 35, A2.4).
        let simulation_file = load_project_simulation(root).map_err(|error| error.to_string())?;
        let facts = SimulationFacts::for_io(
            physical_io,
            simulation_file
                .as_ref()
                .map_or(1, |(config, _)| config.time_scale),
        );
        let simulation =
            simulation_file
                .filter(|(config, _)| config.enabled)
                .map(|(config, revision)| {
                    SimulationController::new(config).with_active_configuration_revision(revision)
                });
        // The runtime reports the simulated target from its first scan (specification 35, A2.4;
        // specification 46, §6.1).
        program.set_simulation_enabled(facts.enabled);
        program
            .restart(RestartMode::Cold)
            .map_err(|error| error.to_string())?;
        let cycle_interval = config
            .as_ref()
            .map_or(Duration::from_millis(10), |config| config.cycle_interval);
        let run = SimulatorRun {
            cycle_interval,
            watchdog: program.watchdog_policy(),
            fault_policy: program.fault_policy(),
            simulation: facts,
            project: project.as_ref(),
        };
        let gate = Arc::new(StartGate::new());
        // The scheduler takes the `restart` requests the control server queues (specification 11
        // §6.7), as trust-runtime's does. A debug session publishes no runtime mesh catalogue, so
        // its runner answers a `MeshCatalogue` request with an explicit unavailable result
        // (specification 43, "Debug-session boundary").
        let mut runner = ResourceRunner::new(program, StdClock::new(), cycle_interval)
            .with_start_gate(gate.clone())
            .with_restart_signal(served.pending_restart.clone())
            .refusing_mesh_catalogue();
        if facts.enabled {
            // A simulated target runs on simulation time at the project's speed, which `config.set`
            // changes, and reports the speed it achieves (specification 46, §6.1 items 1 to 6).
            runner = runner.with_simulation_speed(
                SimulationSpeed::new(facts.time_scale),
                Some(served.metrics.clone()),
            );
        }
        if let Some(simulation) = simulation {
            runner = runner.with_simulation(simulation);
        }
        let handle = runner
            .spawn("trust-simulator")
            .map_err(|error| error.to_string())?;
        let server = DebugControlServer::start_compiled(
            served,
            run,
            handle.control(),
            session,
            endpoint,
            auth_token,
            Some(root.to_path_buf()),
        )
        .map_err(|error| error.to_string())?;
        Ok(Self {
            handle,
            gate,
            server,
            program: program_file.to_string(),
            root: root.to_path_buf(),
        })
    }

    /// Lets the scheduler start its first scan.
    pub(super) fn open(&self) {
        self.gate.open();
    }

    /// The control server the adapter and the panels connect to.
    pub(super) fn control_server(&self) -> &DebugControlServer {
        &self.server
    }

    /// Stops the program and its scheduler and closes its control server.
    pub(super) fn stop(mut self) {
        self.handle.stop();
        self.gate.open();
        let _ = self.handle.join();
    }
}

/// The project folder of a launch: its `runtimeRoot` (or `cwd`), else the folder of its program.
fn launch_root(args: &LaunchArguments, program: &str) -> PathBuf {
    launch_runtime_root(args)
        .map(PathBuf::from)
        .or_else(|| Path::new(program).parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

impl DebugAdapter {
    /// The folder the file labels of the debugged program resolve against (specification 13, "Stack
    /// Trace and Navigation"): the folder a launch built the program from, else the project root an
    /// attach names.
    pub(super) fn label_root(&self) -> Option<PathBuf> {
        self.simulator
            .as_ref()
            .map(|simulator| simulator.root.clone())
            .or_else(|| self.session.source_root().map(PathBuf::from))
    }

    /// The launch of `program` compiled for this computer (specification 44 NX-16): the image is
    /// built and started with its control server, the adapter connects to it as an attach does,
    /// the breakpoints set while the launch was pending reach it, `stopOnEntry` pauses it, and its
    /// scheduler then starts.
    pub(super) fn launch_compiled(
        &mut self,
        request: &Request<Value>,
        args: &LaunchArguments,
        program: &str,
        stop_on_entry: bool,
        mut events: Vec<Value>,
    ) -> DispatchOutcome {
        let root = launch_root(args, program);
        let sources = match self.session.launch_sources(program) {
            Ok(sources) => sources,
            Err(error) => return self.launch_failed(request, events, &error.to_string()),
        };
        // Each build reports the crate's diagnostics, which replace the last build's in Problems
        // (specification 25 §6.10).
        let image = match build_reporting(&root, &sources, self.session.language_profile()) {
            Ok((image, diagnostics)) => {
                events.push(self.build_diagnostics_event(&root, &diagnostics));
                image
            }
            Err(failure) => {
                events.push(self.build_diagnostics_event(&root, &failure.diagnostics));
                let message = format!("the build: {}", failure.message);
                return self.launch_failed(request, events, &message);
            }
        };
        let endpoint = match launch_control_endpoint(args) {
            Some(text) => match ControlEndpoint::parse(&text) {
                Ok(endpoint) => endpoint,
                Err(error) => {
                    let message = format!("control endpoint error: {error}");
                    return self.launch_failed(request, events, &message);
                }
            },
            None => default_control_endpoint(),
        };
        // The control server requires a token on every TCP endpoint, the adapter's requests
        // included, so a launch that names none gets a new one (specification 25 §6.8).
        let token = match launch_control_auth_token(args) {
            Some(token) => Some(token),
            None if matches!(endpoint, ControlEndpoint::Tcp(_)) => {
                match trust_runtime::control::endpoint::generate_control_token() {
                    Ok(token) => Some(token),
                    Err(error) => {
                        let message = format!("control token error: {error}");
                        return self.launch_failed(request, events, &message);
                    }
                }
            }
            None => None,
        };
        let simulator = match Simulator::start(
            image,
            program,
            &root,
            self.session.as_ref(),
            endpoint,
            token.clone(),
        ) {
            Ok(simulator) => simulator,
            Err(error) => return self.launch_failed(request, events, &error),
        };
        // The endpoint the server bound: a TCP port of 0 is the port the operating system chose.
        let bound = simulator.control_server().endpoint().client_endpoint();
        let remote = match RemoteSession::connect(bound, token) {
            Ok(remote) => remote,
            Err(error) => {
                simulator.stop();
                let message = format!("connecting to the simulator: {error}");
                return self.launch_failed(request, events, &message);
            }
        };
        self.remote_session = Some(remote);
        self.simulator = Some(simulator);
        events.push(self.debug_output_message(
            "[trust-debug] launch: the program runs compiled for this computer",
        ));
        events.extend(self.apply_attach_breakpoints());
        if stop_on_entry {
            self.pause_expected.store(true, Ordering::SeqCst);
            if let Some(remote) = self.remote_session.as_mut() {
                let _ = remote.pause();
            }
        }
        if let Some(simulator) = &self.simulator {
            simulator.open();
        }
        self.start_remote_polling();
        DispatchOutcome {
            responses: vec![self.ok_response::<Value>(request, None)],
            events,
            ..DispatchOutcome::default()
        }
    }

    /// The answer of a launch that did not happen, and why; none of the breakpoints that waited for
    /// it is kept. A start of the Simulator that names itself (`simulatorLaunchId`) shows the reason
    /// with the Simulator, so VS Code shows no dialog for it (specification 25 §5.10).
    pub(super) fn launch_failed(
        &mut self,
        request: &Request<Value>,
        events: Vec<Value>,
        message: &str,
    ) -> DispatchOutcome {
        self.attach_breakpoints.clear();
        let mut response = self.error_response(request, message);
        let named = |arguments: &Value| arguments.get("simulatorLaunchId").is_some();
        if request.arguments.as_ref().is_some_and(named) {
            response["body"] =
                serde_json::json!({ "error": { "id": 1, "format": message, "showUser": false } });
        }
        DispatchOutcome {
            responses: vec![response],
            events,
            ..DispatchOutcome::default()
        }
    }

    /// `stReload` of a compiled launch (specification 44 NX-16): the project is built again from
    /// the sources the reload names and the runtime changes its running program online with the
    /// new image (§12), keeping a pause; a build or a change that fails leaves the running program
    /// as it was.
    ///
    /// The build's diagnostics go into `events` (specification 25 §6.10).
    ///
    /// # Errors
    ///
    /// Why the program was not changed.
    pub(super) fn reload_compiled(
        &mut self,
        args: ReloadArguments,
        events: &mut Vec<Value>,
    ) -> Result<(), ReloadFailure> {
        self.session.update_source_options(SourceOptionsUpdate {
            root: args.runtime_root,
            include_globs: args.runtime_include_globs,
            exclude_globs: args.runtime_exclude_globs,
            ignore_pragmas: args.runtime_ignore_pragmas,
        });
        let (program, root) = match &self.simulator {
            Some(simulator) => (
                args.program.unwrap_or_else(|| simulator.program.clone()),
                simulator.root.clone(),
            ),
            None => return Err(String::from("no compiled program runs").into()),
        };
        let sources = self
            .session
            .launch_sources(&program)
            .map_err(|error| error.to_string())?;
        // The simulator reads the project's speed again at a reload (specification 46, §6.1 item
        // 5); a `simulation.toml` that does not read leaves the running program as it was.
        let time_scale = load_project_simulation(&root)
            .map_err(|error| error.to_string())?
            .map_or(1, |(config, _)| config.time_scale);
        let image = match build_reporting(&root, &sources, self.session.language_profile()) {
            Ok((image, diagnostics)) => {
                events.push(self.build_diagnostics_event(&root, &diagnostics));
                image
            }
            Err(failure) => {
                events.push(self.build_diagnostics_event(&root, &failure.diagnostics));
                let crate_errors = failure
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.severity == RustSeverity::Error)
                    .count();
                return Err(ReloadFailure {
                    message: failure.message,
                    crate_errors,
                });
            }
        };
        let remote = self
            .remote_session
            .as_mut()
            .ok_or_else(|| String::from("not connected to the simulator"))?;
        remote.reload_program(&image)?;
        // The control server reports the program that now runs (specification 35, A2.3).
        self.sync_control_program(time_scale);
        Ok(())
    }

    /// The event of a build's diagnostics `diagnostics` of the project at `root`.
    fn build_diagnostics_event(&self, root: &Path, diagnostics: &[RustDiagnostic]) -> Value {
        self.event(
            BUILD_DIAGNOSTICS_EVENT,
            Some(build_diagnostics::body(root, diagnostics)),
        )
    }

    /// Stops a compiled launch's program and closes its control server.
    pub(super) fn stop_simulator(&mut self) {
        if let Some(simulator) = self.simulator.take() {
            simulator.stop();
        }
    }
}
