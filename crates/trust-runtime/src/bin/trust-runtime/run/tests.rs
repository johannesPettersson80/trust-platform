//! The launcher's tests. The tests that build a program need the toolchain of specification 44
//! §4.6 at `TRUST_TOOLCHAIN`.

use super::simulation_warning_message;
use super::{runtime_fault_fields, FaultPlaces, RuntimeLogger};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use smol_str::SmolStr;
use trust_ads_core::{
    AdsDataTypeDescriptor, IecDataType, PointQuality, SymbolDescriptor, SymbolFlag,
};
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::{SourceFile, TestHarness};
use trust_runtime::io::IoDriver;
use trust_runtime::value::{Duration, Value};
use trust_runtime_core::fault::LibraryPart;
use trust_runtime_core::native::fault_place::FaultPlace;
use trust_runtime_services::events::NamedPlace;

#[path = "tests/console_stop.rs"]
mod console_stop;
#[path = "tests/mqtt_install_tag_mapping.rs"]
mod mqtt_install_tag_mapping;
#[path = "tests/mqtt_tag_mapping.rs"]
mod mqtt_tag_mapping;
#[path = "tests/programless_launch.rs"]
mod programless_launch;

fn test_bundle() -> trust_runtime::config::RuntimeBundle {
    trust_runtime::config::RuntimeBundle {
        root: std::path::PathBuf::from("."),
        runtime: trust_runtime::config::RuntimeConfig {
            bundle_version: 1,
            resource_name: smol_str::SmolStr::new("RESOURCE"),
            cycle_interval: trust_runtime::value::Duration::from_millis(10),
            max_statements_per_scan: 1_000_000,
            execution_backend_source:
                trust_runtime::execution_backend::ExecutionBackendSource::Config,
            control_endpoint: Some(smol_str::SmolStr::new("tcp://127.0.0.1:9000")),
            control_auth_token: Some(smol_str::SmolStr::new("secret")),
            control_debug_enabled: true,
            control_start_paused: false,
            control_mode: trust_runtime::config::ControlMode::Debug,
            log_level: smol_str::SmolStr::new("info"),
            event_capacity: None,
            flight_recorder: 0,
            identify_output: None,
            retain_mode: trust_runtime::watchdog::RetainMode::None,
            retain_path: None,
            retain_save_interval: trust_runtime::value::Duration::from_millis(1000),
            watchdog: trust_runtime::watchdog::WatchdogPolicy::default(),
            watchdog_hang_action: trust_runtime::watchdog::HangAction::default(),
            fault_policy: trust_runtime::watchdog::FaultPolicy::SafeHalt,
            web: trust_runtime::config::WebConfig {
                enabled: false,
                listen: smol_str::SmolStr::new("127.0.0.1:8080"),
                auth: trust_runtime::config::WebAuthMode::Local,
                tls: false,
                hmi: trust_runtime::hmi::access::config::HmiAccessConfig::default(),
            },
            tls: trust_runtime::config::TlsConfig {
                mode: trust_runtime::config::TlsMode::Disabled,
                cert_path: None,
                key_path: None,
                ca_path: None,
                require_remote: false,
            },
            deploy: trust_runtime::config::DeployConfig {
                require_signed: false,
                keyring_path: None,
            },
            discovery: trust_runtime::config::DiscoveryConfig {
                enabled: false,
                service_name: smol_str::SmolStr::new("truST"),
                advertise: false,
                interfaces: Vec::new(),
                host_group: None,
                site: None,
            },
            mesh: trust_runtime::config::MeshConfig {
                enabled: false,
                role: trust_runtime::config::MeshRole::Peer,
                listen: smol_str::SmolStr::new("0.0.0.0:5200"),
                connect: Vec::new(),
                tls: false,
                auth_token: None,
                publish: Vec::new(),
                subscribe: indexmap::IndexMap::new(),
                zenohd_version: smol_str::SmolStr::new("1.7.2"),
                plugin_versions: indexmap::IndexMap::new(),
                site: None,
            },
            runtime_cloud_profile: trust_runtime::config::RuntimeCloudProfile::Dev,
            runtime_cloud_site: None,
            runtime_cloud_wan_allow_write: Vec::new(),
            runtime_cloud_link_preferences: Vec::new(),
            realtime: trust_runtime::linux_rt::LinuxRtConfig::default(),
            openot: trust_runtime::config::OpenOtTelemetryConfig::default(),
            observability: trust_runtime::historian::HistorianConfig::default(),
            ads: trust_runtime::config::AdsRuntimeConfig::default(),
            ads_server: trust_runtime::ads::server::AdsServerRuntimeConfig::default(),
            enip: trust_runtime::config::EnipRuntimeConfig::default(),
            opcua_client: trust_runtime::config::OpcUaClientRuntimeConfig::default(),
            s7: trust_runtime::config::S7RuntimeConfig::default(),
            opcua: trust_runtime::opcua::OpcUaRuntimeConfig::default(),
            sockets: trust_runtime_core::sockets::SocketAllowList::default(),
            tasks: None,
        },
        io: trust_runtime::config::IoConfig {
            drivers: Vec::new(),
            safe_state: trust_runtime::io::IoSafeState::default(),
        },
        ads: None,
        ads_config_hash: None,
        enip: None,
        opcua_client: None,
        opcua_client_config_hash: None,
        s7: None,
        s7_config_hash: None,
        simulation: None,
        image: Vec::new(),
    }
}

/// The compiled program of `source`, as the harness builds it for this computer.
fn compiled_program(source: &str) -> trust_runtime::CompiledRuntime {
    TestHarness::from_source(source)
        .expect("build the program")
        .into_runtime()
}

/// The program image of `source` for this computer, built as `trust-runtime build` builds a
/// project's program.
fn program_image(source: &str) -> Vec<u8> {
    let toolchain = trust_runtime::native::Toolchain::find().expect("the toolchain");
    let target = trust_runtime::native::Target::this_cpu().expect("this computer's CPU");
    let work = unique_temp_dir("run-image");
    let built = trust_runtime::native::build(
        &[SourceFile::with_path("src/main.st", source)],
        &trust_runtime::native::Options {
            target,
            hooks: true,
        },
        &toolchain,
        &work,
    )
    .expect("build the program image");
    let _ = std::fs::remove_dir_all(work);
    built.image
}

/// A driver that drives the bytes of `inputs` into the start of the input image the scan gives it,
/// and keeps the input and output images it saw: the program's own image with the bytes of the MQTT
/// tags after it (specification 44 §13.3).
#[derive(Clone, Default)]
struct ImageProbe {
    inputs: Arc<Mutex<Vec<u8>>>,
    seen_inputs: Arc<Mutex<Vec<u8>>>,
    outputs: Arc<Mutex<Vec<u8>>>,
}

impl ImageProbe {
    fn driving(inputs: &[u8]) -> Self {
        let probe = Self::default();
        *probe.inputs.lock().unwrap() = inputs.to_vec();
        probe
    }

    fn seen_inputs(&self) -> Vec<u8> {
        self.seen_inputs.lock().unwrap().clone()
    }

    fn outputs(&self) -> Vec<u8> {
        self.outputs.lock().unwrap().clone()
    }
}

impl IoDriver for ImageProbe {
    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
        let driven = self.inputs.lock().unwrap();
        inputs[..driven.len()].copy_from_slice(&driven);
        *self.seen_inputs.lock().unwrap() = inputs.to_vec();
        Ok(())
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        *self.outputs.lock().unwrap() = outputs.to_vec();
        Ok(())
    }

    fn exchanges_mappings(&self) -> bool {
        true
    }
}

/// The enumeration value of `value`: its type, member and numeric value.
fn enum_parts(value: &Value) -> (String, String, i64) {
    let Value::Enum(value) = value else {
        panic!("expected an enumeration value, got {value:?}");
    };
    (
        value.type_name().to_string(),
        value.variant_name().to_string(),
        value.numeric_value(),
    )
}

/// Binds the MQTT tag mappings of `params` to `program`'s variables, as `io.toml` binds them before
/// the driver starts (specification 32 §5), and returns the driver's lowered parameters.
fn install_tag_mappings(
    program: &mut trust_runtime::CompiledRuntime,
    params: &toml::Value,
) -> Result<toml::Value, RuntimeError> {
    let tags = resolve_tag_mappings(program, params)?;
    program.link_mqtt_tags(0, &tags.links)?;
    Ok(tags.params)
}

/// The MQTT tag mappings of `params` resolved against `program`, whose only `mqtt` driver has them.
fn resolve_tag_mappings(
    program: &trust_runtime::CompiledRuntime,
    params: &toml::Value,
) -> Result<trust_runtime::io::MqttTags, RuntimeError> {
    let names = program.names();
    let mut storage = trust_runtime::io::TagStorage::past(
        names.process_image_bytes(trust_runtime::memory::IoArea::Input),
        names.process_image_bytes(trust_runtime::memory::IoArea::Output),
    );
    trust_runtime::io::resolve_compiled_mqtt_tag_mappings(&names, params, &mut storage)
}

#[test]
fn simulation_warning_includes_mode_and_safety_note() {
    let message = simulation_warning_message(true, 8).expect("message");
    assert!(message.contains("Simulation mode active"));
    assert!(message.contains("Not for live hardware"));
    assert!(message.contains("x8"));
}

#[test]
fn disabled_openot_persistence_creates_no_runtime_service() {
    let bundle = test_bundle();
    let service = super::start_openot_persistence_service(&bundle)
        .expect("disabled persistence must not fail startup");
    assert!(service.is_none());
}

#[test]
fn simulation_warning_omitted_in_production_mode() {
    assert!(simulation_warning_message(false, 1).is_none());
}

#[test]
fn simulation_rejects_an_enabled_physical_io_driver_before_runtime_start() {
    let mut bundle = test_bundle();
    bundle.simulation = Some(trust_runtime::simulation::SimulationConfig {
        enabled: true,
        ..Default::default()
    });
    bundle
        .io
        .drivers
        .push(trust_runtime::config::IoDriverConfig {
            name: smol_str::SmolStr::new("gpio"),
            params: toml::Value::Table(toml::map::Map::new()),
            enabled: true,
        });

    let error = match super::build_simulation_plan(Some(&bundle), false, 1) {
        Ok(_) => panic!("simulation and a physical output driver must fail closed"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("gpio"));
    assert!(error.to_string().contains("simulation"));
}

#[test]
fn simulation_allows_only_nonphysical_and_disabled_io_drivers() {
    let mut bundle = test_bundle();
    bundle.simulation = Some(trust_runtime::simulation::SimulationConfig {
        enabled: true,
        ..Default::default()
    });
    for (name, enabled) in [("sim", true), ("loopback", true), ("ethercat", false)] {
        bundle
            .io
            .drivers
            .push(trust_runtime::config::IoDriverConfig {
                name: smol_str::SmolStr::new(name),
                params: toml::Value::Table(toml::map::Map::new()),
                enabled,
            });
    }

    assert!(super::build_simulation_plan(Some(&bundle), false, 1).is_ok());
}

#[test]
fn runtime_logger_threshold_uses_canonical_severity_order() {
    let logger = super::RuntimeLogger::new(super::LogLevel::Warn);

    assert!(logger.enabled(super::LogLevel::Error));
    assert!(logger.enabled(super::LogLevel::Warn));
    assert!(!logger.enabled(super::LogLevel::Info));
    assert!(!logger.enabled(super::LogLevel::Debug));
    assert!(!logger.enabled(super::LogLevel::Trace));
    assert_eq!(
        super::LogLevel::parse(" WARNING "),
        Some(super::LogLevel::Warn)
    );
    assert_eq!(super::LogLevel::Warn.as_str(), "warn");
}

/// `config.set` changes `log.level` while the runtime runs (specification 11, the runtime
/// configuration contract: a live update), so a logger that follows the settings writes by their
/// level, not the level it started with: `warn` at the start, then `debug` and `error` as the
/// settings say. Catches a logger that keeps its starting level, as trust-runtime's did.
#[test]
fn runtime_logger_follows_a_live_log_level_change() {
    let logger = super::RuntimeLogger::new(super::LogLevel::Warn);
    let clone = logger.clone();
    let mut settings = trust_runtime::settings::RuntimeSettings::new(
        trust_runtime::value::Duration::from_millis(10),
        trust_runtime::settings::BaseSettings {
            log_level: SmolStr::new_static("warn"),
            watchdog: trust_runtime::watchdog::WatchdogPolicy::default(),
            fault_policy: trust_runtime::watchdog::FaultPolicy::Halt,
            retain_mode: trust_runtime::watchdog::RetainMode::None,
            retain_save_interval: None,
        },
        trust_runtime::settings::WebSettings {
            enabled: false,
            listen: SmolStr::new_static("127.0.0.1:0"),
            auth: SmolStr::new_static("local"),
            tls: false,
        },
        trust_runtime::settings::DiscoverySettings {
            enabled: false,
            service_name: SmolStr::new_static("truST"),
            advertise: false,
            interfaces: Vec::new(),
            host_group: None,
        },
        trust_runtime::settings::MeshSettings {
            enabled: false,
            role: trust_runtime::config::MeshRole::Peer,
            listen: SmolStr::new_static("127.0.0.1:0"),
            connect: Vec::new(),
            tls: false,
            auth_token: None,
            publish: Vec::new(),
            subscribe: indexmap::IndexMap::new(),
            zenohd_version: SmolStr::new_static("1.7.2"),
            plugin_versions: indexmap::IndexMap::new(),
        },
        trust_runtime::settings::SimulationSettings {
            enabled: false,
            time_scale: 1,
            mode_label: SmolStr::new_static("production"),
            warning: SmolStr::new_static(""),
        },
    );
    settings.log_level = SmolStr::new_static("debug");
    let shared = std::sync::Arc::new(std::sync::Mutex::new(settings));
    logger.follow(shared.clone());
    assert!(clone.enabled(super::LogLevel::Debug), "a clone follows too");
    assert!(!clone.enabled(super::LogLevel::Trace));
    shared.lock().expect("settings").log_level = SmolStr::new_static("error");
    assert!(!logger.enabled(super::LogLevel::Warn));
    assert!(logger.enabled(super::LogLevel::Error));
}

#[test]
fn status_reports_where_the_execution_backend_came_from() {
    // Specification 44 §15: no backend is selected, but `status` reports whether the project names
    // `runtime.execution_backend`. Catches a launch that reports the project's key for a launch
    // without a project, or drops it for a project that names it.
    assert_eq!(
        super::execution_backend_source(None),
        trust_runtime::execution_backend::ExecutionBackendSource::Default
    );
    let mut bundle = test_bundle();
    assert_eq!(
        super::execution_backend_source(Some(&bundle)),
        trust_runtime::execution_backend::ExecutionBackendSource::Config
    );
    bundle.runtime.execution_backend_source =
        trust_runtime::execution_backend::ExecutionBackendSource::Default;
    assert_eq!(
        super::execution_backend_source(Some(&bundle)),
        trust_runtime::execution_backend::ExecutionBackendSource::Default
    );
}

#[test]
fn modbus_io_source_label_uses_register_direction() {
    let params: toml::Value = toml::toml! {
        address = "127.0.0.1:1502"
        input_start = 10
        output_start = 20
    }
    .into();
    let driver = trust_runtime::config::IoDriverConfig {
        name: smol_str::SmolStr::new("modbus-tcp"),
        params,
        enabled: true,
    };

    let input = trust_runtime::io::IoAddress::parse("%IX4.0").expect("input address");
    let output = trust_runtime::io::IoAddress::parse("%QX2.0").expect("output address");

    assert_eq!(
        trust_runtime::io::io_source_label_for_driver_address(&driver, &input).as_deref(),
        Some("Modbus 127.0.0.1:1502 · input reg 12")
    );
    assert_eq!(
        trust_runtime::io::io_source_label_for_driver_address(&driver, &output).as_deref(),
        Some("Modbus 127.0.0.1:1502 · output reg 21")
    );
}

#[test]
fn mqtt_io_source_label_uses_directional_topic() {
    let params: toml::Value = toml::toml! {
        topic_in = "trust/examples/mqtt/in"
        topic_out = "trust/examples/mqtt/out"
    }
    .into();
    let driver = trust_runtime::config::IoDriverConfig {
        name: smol_str::SmolStr::new("mqtt"),
        params,
        enabled: true,
    };

    let input = trust_runtime::io::IoAddress::parse("%IX0.0").expect("input address");
    let output = trust_runtime::io::IoAddress::parse("%QX0.0").expect("output address");

    assert_eq!(
        trust_runtime::io::io_source_label_for_driver_address(&driver, &input).as_deref(),
        Some("MQTT topic trust/examples/mqtt/in")
    );
    assert_eq!(
        trust_runtime::io::io_source_label_for_driver_address(&driver, &output).as_deref(),
        Some("MQTT topic trust/examples/mqtt/out")
    );
}

#[cfg(unix)]
#[derive(Debug)]
struct FakeSignalSource {
    signal: Option<super::RuntimeShutdownSignal>,
}

#[cfg(unix)]
impl super::RuntimeSignalSource for FakeSignalSource {
    fn recv_shutdown_signal(&mut self) -> std::io::Result<super::RuntimeShutdownSignal> {
        self.signal
            .take()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "no fake signal"))
    }
}

#[derive(Debug, Default)]
struct RecordingShutdownTarget {
    called: AtomicBool,
}

impl super::RuntimeShutdownTarget for RecordingShutdownTarget {
    fn request_shutdown(&self) {
        self.called.store(true, Ordering::SeqCst);
    }
}

#[cfg(unix)]
#[test]
fn signal_abstraction_requests_regular_runtime_shutdown() {
    for signal in [
        super::RuntimeShutdownSignal::Interrupt,
        super::RuntimeShutdownSignal::Terminate,
    ] {
        let mut source = FakeSignalSource {
            signal: Some(signal),
        };
        let target = RecordingShutdownTarget::default();

        let observed =
            super::request_shutdown_from_signal(&mut source, &target).expect("signal shutdown");

        assert_eq!(observed, signal);
        assert!(
            target.called.load(Ordering::SeqCst),
            "signal shutdown must use the ordinary stop target"
        );
    }
}

#[cfg(unix)]
#[test]
fn unix_signal_mapping_covers_sigint_and_sigterm() {
    assert_eq!(
        super::map_runtime_shutdown_signal(signal_hook::consts::signal::SIGINT),
        Some(super::RuntimeShutdownSignal::Interrupt)
    );
    assert_eq!(
        super::map_runtime_shutdown_signal(signal_hook::consts::signal::SIGTERM),
        Some(super::RuntimeShutdownSignal::Terminate)
    );
}

#[cfg(unix)]
#[test]
fn unix_signal_mapping_rejects_unreviewed_shutdown_signals() {
    for signal in [
        signal_hook::consts::signal::SIGHUP,
        signal_hook::consts::signal::SIGUSR1,
    ] {
        assert_eq!(super::map_runtime_shutdown_signal(signal), None);
    }
}

#[test]
fn startup_retain_load_respects_restart_mode() {
    // Specification 44 §11: a program starts cold with its starting memory and warm with the
    // values of its retain file. Catches a launch that loads the retain file on a cold start, or
    // ignores it on a warm one.
    let source = r#"
VAR_GLOBAL RETAIN
    r : INT := 1;
END_VAR

PROGRAM Main
END_PROGRAM
"#;
    let path = trust_test_support::unique_temp_path("trust_runtime_startup_retain.bin");
    let _ = std::fs::remove_file(&path);
    let retain_file = || -> Option<Box<dyn trust_runtime::retain::RetainStore>> {
        Some(Box::new(trust_runtime::retain::FileRetainStore::new(&path)))
    };

    let mut saver = compiled_program(source);
    saver
        .set_retain_store(retain_file(), Some(Duration::from_millis(1)))
        .expect("set the saver's retain file");
    saver
        .write_variable("r", &Value::Int(42))
        .expect("write the retained global");
    saver.save_retain_store().expect("save retain");

    let wiring = || super::ProgramWiring {
        debug: trust_runtime::debug::DebugControl::new(),
        metrics: Arc::new(Mutex::new(trust_runtime::metrics::RuntimeMetrics::new())),
        io_health: Arc::new(Mutex::new(Vec::new())),
        identify: trust_runtime::io::IdentifyHandle::new(),
        traces: trust_runtime::control::new_traces(),
        traffic: trust_runtime::control::new_traffic(),
        runtime_id: None,
        logger: super::RuntimeLogger::new(super::LogLevel::Warn),
        mesh: None,
    };
    let mut cold = compiled_program(source);
    cold.set_retain_store(retain_file(), Some(Duration::from_millis(1)))
        .expect("set the cold program's retain file");
    super::start_program(&mut cold, None, &wiring(), trust_runtime::RestartMode::Cold)
        .expect("cold start");
    assert_eq!(cold.read_variable("r"), Ok(Value::Int(1)));

    let mut warm = compiled_program(source);
    warm.set_retain_store(retain_file(), Some(Duration::from_millis(1)))
        .expect("set the warm program's retain file");
    super::start_program(&mut warm, None, &wiring(), trust_runtime::RestartMode::Warm)
        .expect("warm start");
    assert_eq!(warm.read_variable("r"), Ok(Value::Int(42)));

    let _ = std::fs::remove_file(path);
}

#[test]
fn bundle_version_is_rejected_before_runtime_policy_mutation() {
    let mut runtime = compiled_program("PROGRAM Main\nEND_PROGRAM\n");
    let original_watchdog = runtime.watchdog_policy();
    let mut bundle = test_bundle();
    bundle.runtime.bundle_version = 2;
    bundle.runtime.watchdog = trust_runtime::watchdog::WatchdogPolicy {
        enabled: true,
        timeout: Duration::from_millis(25),
        action: trust_runtime::watchdog::WatchdogAction::SafeHalt,
    };

    let error = super::apply_bundle_services(&mut runtime, &bundle)
        .expect_err("unsupported bundle version must fail");
    assert!(error.to_string().contains("unsupported bundle version 2"));
    assert_eq!(runtime.watchdog_policy(), original_watchdog);
}

#[test]
fn accepted_bundle_applies_runtime_policies_to_the_program() {
    let mut runtime = compiled_program(
        r#"
VAR_GLOBAL
    marker : INT := 7;
END_VAR

PROGRAM Main
marker := marker + 1;
END_PROGRAM
"#,
    );
    let mut bundle = test_bundle();
    bundle.runtime.watchdog = trust_runtime::watchdog::WatchdogPolicy {
        enabled: true,
        timeout: Duration::from_millis(250),
        action: trust_runtime::watchdog::WatchdogAction::SafeHalt,
    };
    bundle.runtime.fault_policy = trust_runtime::watchdog::FaultPolicy::Restart;

    super::apply_bundle_services(&mut runtime, &bundle).expect("accepted bundle must apply");

    assert_eq!(runtime.watchdog_policy(), bundle.runtime.watchdog);
    assert_eq!(runtime.fault_policy(), bundle.runtime.fault_policy);
    runtime.execute_cycle().expect("execute the program");
    assert_eq!(runtime.read_variable("marker"), Ok(Value::Int(8)));
}

#[test]
fn ads_runtime_start_is_disabled_noop_and_missing_config_is_fail_closed() {
    let mut runtime = compiled_program("PROGRAM Main\nEND_PROGRAM\n");
    let mut bundle = test_bundle();
    let mut factory_calls = 0;

    runtime
        .start_ads_client_with(&bundle, |_connection| {
            factory_calls += 1;
            Ok(trust_runtime::ads::MockAdsTransport::new(Vec::new()))
        })
        .expect("disabled ADS startup must be a no-op");
    assert_eq!(factory_calls, 0);

    bundle.runtime.ads.enabled = true;
    let error = runtime
        .start_ads_client_with(&bundle, |_connection| {
            factory_calls += 1;
            Ok(trust_runtime::ads::MockAdsTransport::new(Vec::new()))
        })
        .expect_err("enabled ADS without configuration must reject");
    assert!(error
        .to_string()
        .contains("runtime.ads.enabled=true but no ADS client config was loaded"));
    assert_eq!(factory_calls, 0);
}

#[test]
fn play_explicit_project_shape_classification_is_fail_closed() {
    let root = unique_temp_dir("play-explicit-project-shapes");
    let missing = root.join("missing");
    let incomplete = root.join("incomplete");
    let complete = root.join("complete");
    let file = root.join("project-file");
    std::fs::create_dir_all(&incomplete).expect("create incomplete project");
    std::fs::create_dir_all(&complete).expect("create complete project");
    std::fs::write(complete.join("runtime.toml"), "").expect("write runtime.toml");
    std::fs::write(complete.join(trust_runtime::native::PROGRAM_IMAGE_FILE), [])
        .expect("write program.tpi");
    std::fs::create_dir_all(&root).expect("create project-shape root");
    std::fs::write(&file, "not a project directory").expect("write project file");

    assert!(super::should_auto_create(&missing).expect("missing project"));
    assert!(super::should_auto_create(&incomplete).expect("incomplete project"));
    assert!(!super::should_auto_create(&complete).expect("complete project"));
    assert!(super::should_auto_create(&file)
        .expect_err("file-shaped project must reject")
        .to_string()
        .contains("not a directory"));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn play_project_resolution_distinguishes_absence_from_detection_failure() {
    let root = unique_temp_dir("play-detected-projects");
    let incomplete = root.join("incomplete");
    let complete = root.join("complete");
    std::fs::create_dir_all(&incomplete).expect("create incomplete project");
    std::fs::create_dir_all(&complete).expect("create complete project");
    std::fs::write(complete.join("runtime.toml"), "").expect("write runtime.toml");
    std::fs::write(complete.join(trust_runtime::native::PROGRAM_IMAGE_FILE), [])
        .expect("write program.tpi");

    assert_eq!(
        super::plan_play_project(None, || Ok(complete.clone())).expect("detected complete project"),
        super::PlayProjectPlan::Use(complete.clone())
    );
    assert_eq!(
        super::plan_play_project(None, || Ok(incomplete.clone()))
            .expect("detected incomplete project"),
        super::PlayProjectPlan::Create(Some(incomplete.clone()))
    );
    assert_eq!(
        super::plan_play_project(None, || {
            Err(trust_runtime::error::RuntimeError::InvalidBundle(
                "project folder not found (run `trust-runtime` to launch setup, or pass --project <dir>)"
                    .into(),
            ))
        })
        .expect("ordinary project absence"),
        super::PlayProjectPlan::Create(None)
    );

    let error = super::plan_play_project(None, || {
        Err(trust_runtime::error::RuntimeError::InvalidConfig(
            "system io config is malformed".into(),
        ))
    })
    .expect_err("configuration failure must remain visible");
    assert!(error.to_string().contains("system io config is malformed"));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn ads_runtime_start_spawns_worker_and_scan_applies_mock_data() {
    let source = r#"
TYPE
    ADS_QUALITY : (Stale := 0, Good := 1, Error := 2);
END_TYPE

VAR_GLOBAL
    line1_temp : REAL;
    line1_temp_quality : ADS_QUALITY := Stale;
END_VAR

PROGRAM Main
END_PROGRAM
"#;
    let mut runtime = compiled_program(source);
    let mut bundle = test_bundle();
    bundle.runtime.ads.enabled = true;
    bundle.runtime.ads.worker_tick_interval = trust_runtime::value::Duration::from_millis(1);
    bundle.ads_config_hash = Some("sha256:test-ads-config".to_string());
    bundle.ads = Some(
        trust_runtime::ads::parse_ads_toml(
            r#"
[[connections]]
name = "line1"
target_net_id = "5.23.91.12.1.1"
host = "192.168.10.5"
ams_port = 851
transport = "plain"
insecure_transport = true

[[connections.points]]
symbol = "MAIN.Temperature"
var = "line1_temp"
type = "REAL"
"#,
        )
        .expect("parse ADS config"),
    );

    runtime
        .start_ads_client_with(&bundle, |_connection| {
            let mut transport =
                trust_runtime::ads::MockAdsTransport::new(vec![SymbolDescriptor::new(
                    "MAIN.Temperature",
                    AdsDataTypeDescriptor::scalar("REAL", IecDataType::Real),
                    0x4020,
                    0,
                    4,
                )
                .with_flag(SymbolFlag::Read)
                .with_flag(SymbolFlag::Write)]);
            transport.set_value("line1_temp", Value::Real(42.5), PointQuality::good(10));
            Ok(transport)
        })
        .expect("start ADS runtime");

    assert_eq!(runtime.ads_status_report().connections.len(), 1);
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        runtime.execute_cycle().expect("execute cycle");
        if runtime.read_variable("line1_temp") == Ok(Value::Real(42.5)) {
            break;
        }
    }

    assert_eq!(runtime.read_variable("line1_temp"), Ok(Value::Real(42.5)));
    assert_enum_variant(
        &runtime
            .read_variable("line1_temp_quality")
            .expect("quality global"),
        "Good",
    );
    let status = runtime.ads_status_report();
    assert_eq!(
        status.overall,
        trust_runtime::ads::diagnostics::AdsStatusOverall::Healthy
    );
    assert_eq!(
        status.deployed_ads_config_hash.as_deref(),
        Some("sha256:test-ads-config")
    );
    assert_eq!(status.connections.len(), 1);
    assert_eq!(status.connections[0].name, "line1");
    assert_eq!(status.connections[0].degraded_points, 0);
    assert_eq!(
        status.connections[0].state,
        trust_runtime::ads::diagnostics::AdsConnectionStatusState::Connected
    );
}

#[cfg(feature = "opcua-wire")]
#[derive(Default)]
struct NoopOpcUaTransport;

#[cfg(feature = "opcua-wire")]
impl trust_runtime::opcua::OpcUaClientTransport for NoopOpcUaTransport {
    fn connect(
        &mut self,
        connection: &trust_runtime::opcua::OpcUaClientConnectionConfig,
        _sink: trust_runtime::opcua::OpcUaClientEventSink,
    ) -> Result<
        trust_runtime::opcua::OpcUaClientSessionInfo,
        trust_runtime::opcua::OpcUaClientBridgeError,
    > {
        Ok(trust_runtime::opcua::OpcUaClientSessionInfo {
            requested_timeout_ms: connection.timeout_ms,
            revised_timeout_ms: Some(connection.timeout_ms),
            recovery_detail: None,
        })
    }

    fn subscribe_read_points(
        &mut self,
        _points: &[trust_runtime::opcua::OpcUaClientPointConfig],
        _sink: trust_runtime::opcua::OpcUaClientEventSink,
    ) -> Result<(), trust_runtime::opcua::OpcUaClientBridgeError> {
        Ok(())
    }

    fn write_values(
        &mut self,
        values: &[(trust_runtime::opcua::OpcUaClientPointConfig, Value)],
    ) -> Result<trust_runtime::opcua::OpcUaWriteAnswers, trust_runtime::opcua::OpcUaClientBridgeError>
    {
        Ok(vec![Ok(()); values.len()])
    }

    fn disconnect(&mut self) -> Result<(), trust_runtime::opcua::OpcUaClientBridgeError> {
        Ok(())
    }
}

#[cfg(feature = "opcua-wire")]
#[test]
fn opcua_runtime_start_spawns_configured_connection() {
    let source = r#"
VAR_GLOBAL
    opc_value : INT;
END_VAR

PROGRAM Main
END_PROGRAM
"#;
    let mut runtime = compiled_program(source);

    let mut bundle = test_bundle();
    bundle.runtime.opcua_client.enabled = true;
    bundle.runtime.opcua_client.poll_interval = Duration::from_millis(10);
    bundle.opcua_client_config_hash = Some("sha256:test-opcua-config".to_string());
    bundle.opcua_client = Some(
        trust_runtime::opcua::parse_opcua_client_toml(
            r#"
[[connections]]
name = "line1"
endpoint_url = "opc.tcp://127.0.0.1:4840/trust"
security_policy = "none"
security_mode = "none"
auth = "anonymous"
trust_server_certificate = true

[[connections.points]]
var = "opc_value"
node_id = "ns=2;s=Value"
type = "int"
access = "read"
"#,
        )
        .expect("parse OPC UA client config"),
    );

    runtime
        .start_opcua_client_with(&bundle, |_connection| Ok(NoopOpcUaTransport))
        .expect("start OPC UA client runtime");

    assert_eq!(runtime.opcua_client_status_report().connections.len(), 1);
    assert_eq!(
        runtime
            .opcua_client_status_report()
            .deployed_config_hash
            .as_deref(),
        Some("sha256:test-opcua-config")
    );
    runtime
        .reset_opcua_client_connections()
        .expect("shutdown OPC UA client worker");
}

/// Specification 11, "OPC UA client configuration, trust, and one-shot operation integrity": a
/// runtime's OPC UA client connections keep the client's certificate store in the folder of the
/// project's runtime files, which for a runtime on a program store's `current` link is the store
/// folder. The connection's first attempt makes the client's key pair there, even when the server
/// does not answer, and the store's `.gitignore` of `*`. Catches a runtime that keeps the store in
/// the temporary folder, which a restart may empty, or in the bundle that `current` names, which
/// the next deployment replaces.
#[cfg(all(unix, feature = "opcua-wire"))]
#[test]
fn opcua_runtime_keeps_the_client_store_beside_the_program_store() {
    let store = unique_temp_dir("opcua-client-store");
    std::fs::create_dir_all(store.join("bundles").join("b1")).expect("a bundle");
    std::os::unix::fs::symlink(
        std::path::Path::new("bundles").join("b1"),
        store.join("current"),
    )
    .expect("the current link");
    let mut runtime = compiled_program(
        "VAR_GLOBAL\n    opc_value : INT;\nEND_VAR\n\nPROGRAM Main\nEND_PROGRAM\n",
    );
    let mut bundle = test_bundle();
    bundle.root = store.join("current");
    bundle.runtime.opcua_client.enabled = true;
    bundle.runtime.opcua_client.poll_interval = Duration::from_millis(10);
    // Port 0, where no server can listen: the connection's attempt fails at once.
    bundle.opcua_client = Some(
        trust_runtime::opcua::parse_opcua_client_toml(
            r#"
[[connections]]
name = "line1"
endpoint_url = "opc.tcp://127.0.0.1:0/trust"
security_policy = "none"
security_mode = "none"
auth = "anonymous"

[[connections.points]]
var = "opc_value"
node_id = "ns=2;s=Value"
type = "int"
access = "read"
"#,
        )
        .expect("parse OPC UA client config"),
    );

    runtime
        .start_project_clients(&bundle)
        .expect("start OPC UA client runtime");
    let in_store = |folder: &std::path::Path| {
        folder
            .join("security")
            .join("opcua")
            .join("client-connections")
            .join("own")
            .join("cert.der")
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !in_store(&store).is_file() {
        assert!(
            std::time::Instant::now() < deadline,
            "the client made no key pair in the store folder within 10 s"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    runtime
        .reset_opcua_client_connections()
        .expect("shutdown OPC UA client worker");
    assert!(
        !in_store(&store.join("bundles").join("b1")).exists(),
        "the bundle holds no client store"
    );
    assert_eq!(
        std::fs::read_to_string(
            store
                .join("security")
                .join("opcua")
                .join("client-connections")
                .join(".gitignore")
        )
        .ok()
        .as_deref(),
        Some("*\n"),
        "the store keeps the client's private key out of version control"
    );
}

#[cfg(feature = "opcua-wire")]
#[test]
fn opcua_runtime_start_is_disabled_noop_and_missing_config_is_fail_closed() {
    let mut runtime = compiled_program("PROGRAM Main\nEND_PROGRAM\n");
    let mut bundle = test_bundle();
    let mut factory_calls = 0;

    runtime
        .start_opcua_client_with(&bundle, |_connection| {
            factory_calls += 1;
            Ok(NoopOpcUaTransport)
        })
        .expect("disabled OPC UA client startup must be a no-op");
    assert_eq!(factory_calls, 0);

    bundle.runtime.opcua_client.enabled = true;
    let error = runtime
        .start_opcua_client_with(&bundle, |_connection| {
            factory_calls += 1;
            Ok(NoopOpcUaTransport)
        })
        .expect_err("enabled OPC UA client without configuration must reject");
    assert!(error
        .to_string()
        .contains("runtime.opcua_client.enabled=true but no OPC UA client config was loaded"));
    assert_eq!(factory_calls, 0);
}

#[test]
fn project_runtime_load_includes_local_dependencies() {
    let root = unique_temp_dir("run-project-deps");
    let project = root.join("project");
    let dependency = root.join("dep");
    std::fs::create_dir_all(project.join("src")).expect("create project src");
    std::fs::create_dir_all(dependency.join("src")).expect("create dependency src");

    std::fs::write(
        project.join("trust-lsp.toml"),
        r#"[project]
include_paths = ["src"]

[dependencies]
DepLib = { path = "../dep" }
"#,
    )
    .expect("write project manifest");
    std::fs::write(
        dependency.join("trust-lsp.toml"),
        r#"[package]
version = "1.0.0"

[project]
include_paths = ["src"]
"#,
    )
    .expect("write dependency manifest");
    std::fs::write(
        dependency.join("src").join("shared.st"),
        r#"TYPE E_SHARED_STATE : (Idle := 0, Ready := 1) END_TYPE
"#,
    )
    .expect("write dependency source");
    std::fs::write(
        project.join("src").join("main.st"),
        r#"PROGRAM Main
VAR
    state : E_SHARED_STATE := E_SHARED_STATE#Ready;
END_VAR
END_PROGRAM
"#,
    )
    .expect("write project source");
    let toolchain = trust_runtime::native::Toolchain::find().expect("the toolchain");
    let target = trust_runtime::native::Target::this_cpu().expect("this computer's CPU");
    trust_runtime::bundle_builder::build_program_image(
        &project,
        &[],
        target,
        &toolchain,
        false,
        true,
    )
    .expect("build the project with its dependency");
    std::fs::write(
        project.join("io.toml"),
        r#"[io]
driver = "simulated"
params = {}
"#,
    )
    .expect("write io.toml");
    std::fs::write(
        project.join("runtime.toml"),
        r#"[bundle]
version = 1

[resource]
name = "DependencyRun"
cycle_interval_ms = 100

[runtime.control]
endpoint = "tcp://127.0.0.1:0"
mode = "production"
auth_token = "test-token"
debug_enabled = false

[runtime.web]
enabled = false
listen = "127.0.0.1:8080"
auth = "local"
tls = false

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 1000
action = "halt"

[runtime.fault]
policy = "halt"
"#,
    )
    .expect("write runtime.toml");

    let loaded = super::load_runtime(Some(project), None, None)
        .expect("project runtime load should compile sources and local dependencies");

    assert!(
        loaded
            .sources
            .files()
            .iter()
            .any(|file| file.path.ends_with("shared.st")),
        "dependency source must be included in project run source registry"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn runtime_load_modes_compile_legacy_sources_and_ide_bootstrap() {
    let legacy_root = unique_temp_dir("run-legacy-mode");
    std::fs::create_dir_all(&legacy_root).expect("create legacy runtime root");
    std::fs::write(legacy_root.join("main.st"), "PROGRAM Main\nEND_PROGRAM\n")
        .expect("write legacy source");

    let legacy = super::load_runtime(
        None,
        Some(legacy_root.join("legacy-runtime.toml")),
        Some(legacy_root.clone()),
    )
    .expect("legacy runtime mode must compile discovered sources");
    assert!(!legacy.ide_shell_mode);
    assert!(legacy.bundle.is_none());
    assert_eq!(legacy.sources.files().len(), 1);
    assert!(legacy.sources.files()[0].path.ends_with("main.st"));

    let ide_root = unique_temp_dir("run-ide-bootstrap");
    std::fs::create_dir_all(&ide_root).expect("create IDE runtime root");
    let ide = super::load_runtime(None, None, Some(ide_root.clone()))
        .expect("IDE shell mode must compile its bootstrap program");
    assert!(ide.ide_shell_mode);
    assert!(ide.bundle.is_none());
    assert_eq!(ide.sources.files().len(), 1);
    assert!(ide.sources.files()[0]
        .path
        .ends_with("__ide_bootstrap__.st"));
    assert_eq!(ide.sources.files()[0].text, "PROGRAM Main\nEND_PROGRAM\n");

    let _ = std::fs::remove_dir_all(legacy_root);
    let _ = std::fs::remove_dir_all(ide_root);
}

#[test]
fn legacy_runtime_root_source_loading_treats_paths_literally() {
    let root = unique_temp_dir("run-source-[literal]");
    let nested = root.join("nested");
    std::fs::create_dir_all(&nested).expect("create nested source directory");
    std::fs::write(root.join("main.st"), "PROGRAM Main\nEND_PROGRAM\n").expect("write root source");
    std::fs::write(
        nested.join("helper.POU"),
        "FUNCTION Helper : BOOL\nHelper := TRUE;\nEND_FUNCTION\n",
    )
    .expect("write nested source");

    let sources = super::load_sources(&root).expect("load literal runtime root");
    let paths = sources
        .files()
        .iter()
        .map(|source| source.path.clone())
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 2, "both recursive source files must load");
    assert!(paths[0] < paths[1], "source order must be deterministic");
    assert!(paths.iter().any(|path| path.ends_with("main.st")));
    assert!(paths.iter().any(|path| path.ends_with("helper.POU")));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn simulation_plan_rejects_zero_cli_scale() {
    let error = super::build_simulation_plan(None, false, 0)
        .err()
        .expect("zero time scale must fail");
    assert!(error.to_string().contains("--time-scale must be >= 1"));
}

#[test]
fn launch_time_scale_accepts_one_to_one_hundred_and_names_the_range_otherwise() {
    assert!(super::validate_runtime_launch_options("cold", 1).is_ok());
    assert!(super::validate_runtime_launch_options("cold", 100).is_ok());
    for scale in [0_u32, 101] {
        let error = super::validate_runtime_launch_options("cold", scale)
            .expect_err("an out-of-range --time-scale must fail the launch");
        assert!(
            error
                .to_string()
                .contains("--time-scale must be >= 1 and <= 100"),
            "{error}"
        );
    }
    let error = super::build_simulation_plan(None, false, 101)
        .err()
        .expect("an out-of-range --time-scale must fail the simulation plan");
    assert!(error
        .to_string()
        .contains("--time-scale must be >= 1 and <= 100"));
}

#[test]
fn simulation_plan_preserves_project_model_when_cli_enables_it() {
    let mut bundle = test_bundle();
    let config = trust_runtime::simulation::SimulationConfig {
        time_scale: 7,
        enabled: false,
        ..Default::default()
    };
    bundle.simulation = Some(config);

    let plan = super::build_simulation_plan(Some(&bundle), true, 1)
        .expect("CLI simulation flag should enable project model");
    assert!(plan.enabled);
    assert_eq!(plan.time_scale, 7);
    assert!(plan.controller.is_some());
}

#[test]
fn runtime_settings_project_effective_bundle_and_cli_selection() {
    let mut bundle = test_bundle();
    bundle.runtime.log_level = smol_str::SmolStr::new("trace");
    bundle.runtime.web.enabled = true;
    bundle.runtime.discovery.enabled = true;
    bundle.runtime.discovery.service_name = smol_str::SmolStr::new("settings-proof");
    bundle.runtime.opcua.enabled = true;
    bundle.runtime.opcua.listen = smol_str::SmolStr::new("127.0.0.1:4841");
    bundle.runtime.ads.config_path = std::path::PathBuf::from("configs/plc.toml");
    bundle.runtime.ads.worker_tick_interval = trust_runtime::value::Duration::from_millis(50);
    bundle.runtime.opcua_client.config_path = std::path::PathBuf::from("configs/client.toml");
    bundle.runtime.opcua_client.poll_interval = trust_runtime::value::Duration::from_millis(500);
    let simulation = super::SimulationPlan {
        enabled: true,
        time_scale: 9,
        warning: "simulation warning".to_string(),
        controller: None,
    };

    let settings = super::build_runtime_settings(
        Some(&bundle),
        false,
        trust_runtime::watchdog::WatchdogPolicy::default(),
        trust_runtime::watchdog::FaultPolicy::Halt,
        &simulation,
        trust_runtime::execution_backend::ExecutionBackendSource::Config,
    );

    assert_eq!(settings.log_level, "trace");
    assert!(settings.web.enabled);
    assert!(settings.discovery.enabled);
    assert_eq!(settings.discovery.service_name, "settings-proof");
    assert!(settings.opcua.enabled);
    assert_eq!(settings.opcua.listen, "127.0.0.1:4841");
    // The clients' sections, which the fleet topology gives beside their connections
    // (specification 11, fleet endpoint parameters; checklist G586).
    assert_eq!(
        settings.ads_client.config_path,
        std::path::PathBuf::from("configs/plc.toml")
    );
    assert_eq!(settings.ads_client.worker_tick_interval.as_millis(), 50);
    assert_eq!(
        settings.opcua_client.config_path,
        std::path::PathBuf::from("configs/client.toml")
    );
    assert_eq!(settings.opcua_client.poll_interval.as_millis(), 500);
    assert!(settings.simulation.enabled);
    assert_eq!(settings.simulation.time_scale, 9);
    assert_eq!(settings.simulation.warning, "simulation warning");
    assert_eq!(
        settings.execution_backend_source,
        trust_runtime::execution_backend::ExecutionBackendSource::Config
    );
}

/// A folder of its own for each call: the clock alone is not enough, as macOS counts it in whole
/// microseconds, and two tests that built at once in one folder removed it under each other.
fn unique_temp_dir(name: &str) -> std::path::PathBuf {
    trust_test_support::unique_temp_path(&format!("trust_runtime_{name}"))
}

fn assert_enum_variant(value: &Value, expected: &str) {
    let Value::Enum(value) = value else {
        panic!("expected enum value, got {value:?}");
    };
    assert_eq!(value.variant_name().as_str(), expected);
}

/// Specification 39, §12.7: every HMI command is logged, whatever the log level.
#[test]
fn hmi_command_audit_records_are_logged_at_info() {
    let event = |kind: &str| trust_runtime::control::ControlAuditEvent {
        event_id: smol_str::SmolStr::new("e"),
        timestamp_ms: 0,
        request_id: 1,
        request_type: smol_str::SmolStr::new(kind),
        correlation_id: None,
        ok: true,
        error: None,
        auth_present: true,
        client: None,
        details: None,
    };
    assert_eq!(
        super::audit_log_level(&event("hmi.command")),
        super::LogLevel::Info
    );
    assert_eq!(
        super::audit_log_level(&event("status")),
        super::LogLevel::Debug
    );
}

/// A project folder with `runtime.toml`, a simulated `io.toml` and `source` in `src/main.st`.
fn write_project(root: &std::path::Path, source: &str) {
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.st"), source).unwrap();
    std::fs::write(
        root.join("runtime.toml"),
        trust_runtime::bundle_template::render_runtime_toml(&"RESOURCE".into(), 10),
    )
    .unwrap();
    std::fs::write(
        root.join("io.toml"),
        "[io]\ndriver = \"simulated\"\nparams = {}\n",
    )
    .unwrap();
}

#[test]
fn project_loader_runs_the_program_image_not_the_sources() {
    // Specification 44 §8.8, NX-15: a computer runs the project's program image, `program.tpi`;
    // the sources in `src` are for the tools. The image adds 2 where the sources add 1, so the
    // first scan takes `marker` from 7 to 9. Catches a loader that compiles the sources instead.
    let source =
        "VAR_GLOBAL marker : INT := 7; END_VAR PROGRAM Main marker := marker + 1; END_PROGRAM";
    let root = unique_temp_dir("supplied-image");
    write_project(&root, source);
    std::fs::write(
        root.join(trust_runtime::native::PROGRAM_IMAGE_FILE),
        program_image(&source.replace("marker + 1", "marker + 2")),
    )
    .unwrap();

    let mut loaded = super::load_runtime(Some(root.clone()), None, None).unwrap();
    super::apply_bundle_services(&mut loaded.runtime, loaded.bundle.as_ref().unwrap()).unwrap();
    loaded
        .runtime
        .restart(trust_runtime::RestartMode::Cold)
        .unwrap();
    assert_eq!(loaded.runtime.read_variable("marker"), Ok(Value::Int(7)));
    loaded.runtime.execute_cycle().unwrap();
    assert_eq!(loaded.runtime.read_variable("marker"), Ok(Value::Int(9)));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn project_loader_refuses_a_bytecode_program_and_loads_a_project_without_sources() {
    // Specification 44 §8.8, NX-15: a project that holds only the bytecode engine's
    // `program.stbc` is built again, and a project of only its program image loads with no
    // sources. Catches a loader that runs nothing or reads `src` as the program.
    let root = unique_temp_dir("image-only-project");
    write_project(&root, "PROGRAM Main END_PROGRAM");
    std::fs::remove_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("program.stbc"), b"STBC").unwrap();
    let error = match super::load_runtime(Some(root.clone()), None, None) {
        Ok(_) => panic!("a bytecode program was accepted"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("rebuild the project"), "{error}");

    std::fs::write(
        root.join(trust_runtime::native::PROGRAM_IMAGE_FILE),
        program_image("PROGRAM Main END_PROGRAM"),
    )
    .unwrap();
    let loaded = super::load_runtime(Some(root.clone()), None, None).unwrap();
    assert!(loaded.sources.files().is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_projects_board_io_is_checked_before_its_program_is_loaded_but_not_for_a_simulator() {
    // Specification 34 §5.1.1, admission step 5 and section 11: a project whose configuration
    // enables `pwm` is refused by the runtimes of macOS and Windows, which lack it, as its program is
    // loaded, before any of it is made; Linux's loads it; and a simulator, which starts no driver,
    // loads it on every computer. Catches a restart that lets the program that stopped go before it
    // finds that the project cannot run here, and a Linux board's project that no longer simulates
    // on a Mac or a Windows computer.
    let root = unique_temp_dir("board-io");
    write_project(&root, "PROGRAM Main END_PROGRAM");
    std::fs::write(
        root.join(trust_runtime::native::PROGRAM_IMAGE_FILE),
        program_image("PROGRAM Main END_PROGRAM"),
    )
    .unwrap();
    let io = "[io]\ndriver = \"pwm\"\nparams = {}\n";
    std::fs::write(root.join("io.toml"), io).unwrap();

    let error = super::load_runtime(Some(root.clone()), None, None).err();
    let named = error.map(|error| error.to_string());
    let expected = "deployment refused: the program needs pwm, which the device does not implement";
    let expected = (!cfg!(target_os = "linux")).then(|| expected.to_owned());
    assert_eq!(named, expected);

    let bundle = trust_runtime::config::RuntimeBundle::load(&root).unwrap();
    assert!(super::load_project_program(bundle).is_ok());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_runtime_fault_line_names_where_the_program_faulted() {
    // Specification 11, the fault entry: a fault that the program raised names its POU, file and
    // line, and the run log's `runtime_fault` line names them as the entries do. Worked by hand
    // for the fault_trace example's division by zero at line 17 of src/Main.st in the POU Main, at
    // 5,000 ms: the line carries `pou` Main, `file` src/Main.st and `line` 17 beside its error and
    // time; a watchdog's fault at 3 ms names no place. Catches a log line without the place, and
    // a place named for a fault from outside the program.
    let placed = runtime_fault_fields(
        String::from("division by zero"),
        5_000,
        Some(NamedPlace::from(FaultPlace::Statement {
            pou: "Main",
            file: "src/Main.st",
            line: 17,
        })),
    );
    assert_eq!(
        placed,
        serde_json::json!({
            "event_id": "TRUST-RT-FAULT-001",
            "error": "division by zero",
            "time_ms": 5000,
            "pou": "Main",
            "file": "src/Main.st",
            "line": 17,
        })
    );
    // A fault of library code, here of the exchange of Comm's family sockets at the TcpClient
    // Main.Client, is named by its library, family, part, block and instance.
    let library = FaultPlace::Library {
        library: "Comm",
        family: "sockets",
        part: LibraryPart::Exchange,
        instance: Some(("TcpClient", "Main.Client")),
    };
    assert_eq!(
        runtime_fault_fields(String::from("division by zero"), 7, Some(library.into())),
        serde_json::json!({
            "event_id": "TRUST-RT-FAULT-001",
            "error": "division by zero",
            "time_ms": 7,
            "library": "Comm",
            "family": "sockets",
            "part": "exchange",
            "block": "TcpClient",
            "instance": "Main.Client",
        })
    );
    let unplaced = runtime_fault_fields(String::from("watchdog timeout"), 3, None);
    assert_eq!(
        unplaced,
        serde_json::json!({
            "event_id": "TRUST-RT-FAULT-001",
            "error": "watchdog timeout",
            "time_ms": 3,
        })
    );
}

#[test]
fn the_run_log_asks_the_control_state_for_a_faults_place_once_it_exists() {
    // Specification 11, the fault entry: the place comes from the program that runs, which the
    // control state holds once it exists. Before that, and for a fault from outside the program
    // (`FaultSite::None`), the logger names none; after it, the logger names what the lookup
    // names, for every clone. Catches a logger that never asks, one that asks for a fault from
    // outside the program, and a clone that does not share the lookup.
    use trust_runtime_core::fault::FaultSite;
    use trust_runtime_core::memory::Generation;
    let logger = RuntimeLogger::new(trust_runtime_core::deployment::LogLevel::Info);
    let clone = logger.clone();
    let site = FaultSite::Statement {
        pou: 0,
        statement: 3,
        generation: Generation(2),
    };
    let place = || {
        NamedPlace::from(FaultPlace::Statement {
            pou: "Main",
            file: "src/Main.st",
            line: 17,
        })
    };
    assert_eq!(clone.fault_place(site), None);
    logger.locate(FaultPlaces(Arc::new(move |asked: FaultSite| {
        (asked == site).then(place)
    })));
    assert_eq!(clone.fault_place(site), Some(place()));
    assert_eq!(clone.fault_place(FaultSite::None), None);
}
