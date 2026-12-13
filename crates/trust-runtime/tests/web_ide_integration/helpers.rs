// The imports and helpers that the web IDE's integration tests share: `include!`d by
// `web_ide_integration.rs` and `web_ide_performance_gate.rs`, whose test modules use them through
// `use super::*`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use serde_json::{json, Value};
use smol_str::SmolStr;
use trust_runtime::config::{ControlMode, WebAuthMode, WebConfig};
use trust_runtime::control::{ControlState, SourceFile, SourceRegistry};
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::linux_rt::LinuxRtRuntimeStatus;
use trust_runtime::metrics::RuntimeMetrics;
use trust_runtime::scheduler::{ResourceCommand, ResourceControl, StdClock};
use trust_runtime::settings::{
    BaseSettings, DiscoverySettings, MeshSettings, RuntimeSettings, SimulationSettings, WebSettings,
};
use trust_runtime::watchdog::{FaultPolicy, RetainMode, WatchdogPolicy};
use trust_runtime::web::start_web_server;

fn runtime_settings() -> RuntimeSettings {
    RuntimeSettings::new(
        trust_runtime::value::Duration::from_millis(10),
        BaseSettings {
            log_level: SmolStr::new("info"),
            watchdog: WatchdogPolicy::default(),
            fault_policy: FaultPolicy::SafeHalt,
            retain_mode: RetainMode::None,
            retain_save_interval: None,
        },
        WebSettings {
            enabled: true,
            listen: SmolStr::new("127.0.0.1:0"),
            auth: SmolStr::new("local"),
            tls: false,
        },
        DiscoverySettings {
            enabled: false,
            service_name: SmolStr::new("truST"),
            advertise: false,
            interfaces: Vec::new(),
            host_group: None,
        },
        MeshSettings {
            enabled: false,
            role: trust_runtime::config::MeshRole::Peer,
            listen: SmolStr::new("127.0.0.1:0"),
            connect: Vec::new(),
            tls: false,
            auth_token: None,
            publish: Vec::new(),
            subscribe: IndexMap::new(),
            zenohd_version: SmolStr::new("1.7.2"),
            plugin_versions: IndexMap::new(),
        },
        SimulationSettings {
            enabled: false,
            time_scale: 1,
            mode_label: SmolStr::new("production"),
            warning: SmolStr::new(""),
        },
    )
}

fn control_state(source: &str, mode: ControlMode, auth_token: Option<&str>) -> Arc<ControlState> {
    let mut harness = TestHarness::from_source(source).expect("build test harness");
    let debug = trust_runtime::debug::DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    harness.cycle();

    let snapshot = trust_runtime::debug::DebugSnapshot {
        storage: trust_runtime::memory::VariableStorage::new(),
        now: harness.runtime().current_time(),
        compiled: Some(Arc::new(
            harness.runtime().snapshot().expect("the program's state"),
        )),
    };

    let (resource, cmd_rx) = ResourceControl::stub(StdClock::new());
    thread::spawn(move || {
        while let Ok(command) = cmd_rx.recv() {
            match command {
                ResourceCommand::ReloadBytecode { respond_to, .. } => {
                    let _ = respond_to
                        .send(Err(RuntimeError::ControlError(SmolStr::new("unsupported"))));
                }
                ResourceCommand::MeshSnapshot { respond_to, .. } => {
                    let _ = respond_to.send(IndexMap::new());
                }
                ResourceCommand::Snapshot { respond_to } => {
                    let _ = respond_to.send(snapshot.clone());
                }
                ResourceCommand::AdsStatus { respond_to } => {
                    let _ = respond_to.send(trust_runtime::ads::diagnostics::AdsStatusReport {
                        schema_version:
                            trust_runtime::ads::diagnostics::ADS_DIAGNOSTICS_SCHEMA_VERSION,
                        role: trust_runtime::ads::diagnostics::DoctorRole::Client,
                        overall: trust_runtime::ads::diagnostics::AdsStatusOverall::Disabled,
                        runtime_identity_hash: None,
                        deployed_ads_config_hash: None,
                        connections: Vec::new(),
                        summary: "ADS is not configured.".to_string(),
                    });
                }
                ResourceCommand::ActiveAdsDevice { respond_to, .. } => {
                    let _ = respond_to.send(None);
                }
                _ => {}
            }
        }
    });

    let sources = SourceRegistry::new(vec![SourceFile {
        id: 1,
        path: PathBuf::from("main.st"),
        text: source.to_string(),
    }]);

    Arc::new(ControlState {
        transfers: trust_runtime::control::new_transfer_session(),
        traces: trust_runtime::control::new_traces(),
        traffic: trust_runtime::control::new_traffic(),
        debug,
        identify: trust_runtime::io::IdentifyHandle::default(),
        resource,
        sources,
        io_snapshot: Arc::new(Mutex::new(None)),
        io_snapshot_seen_ms: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        deployment_hold: Default::default(),
        pending_restart: Arc::new(Mutex::new(None)),
        auth_token: Arc::new(Mutex::new(auth_token.map(SmolStr::new))),
        control_requires_auth: auth_token.is_some(),
        control_mode: Arc::new(Mutex::new(mode)),
        audit_tx: None,
        metrics: Arc::new(Mutex::new(RuntimeMetrics::default())),
        events: Arc::new(Mutex::new(VecDeque::new())),
        settings: Arc::new(Mutex::new(runtime_settings())),
        discovery: Arc::new(trust_runtime::discovery::DiscoveryState::new()),
        mesh_topology: Arc::new(Mutex::new(None)),
        realtime_status: Arc::new(Mutex::new(LinuxRtRuntimeStatus::from_config(
            trust_runtime::linux_rt::LinuxRtConfig::default(),
        ))),
        web_listener_bound: Arc::new(AtomicBool::new(false)),
        opcua_server_bound: Arc::new(AtomicBool::new(false)),
        project_root: None,
        plant_service: Arc::new(trust_runtime::control::PlantControlService::default()),
        experiments: trust_runtime::control::ControlExperimentService::default(),
        controllers: trust_runtime::control::ControllerParameterService::default(),
        searches: trust_runtime::control::search::SearchService::default(),
        resource_name: SmolStr::new("RESOURCE"),
        runtime_id: SmolStr::new("test-runtime-id"),
        io_health: Arc::new(Mutex::new(Vec::new())),
        debug_enabled: Arc::new(AtomicBool::new(true)),
        historian: None,
        openot_persistence_status: None,
        pairing: None,
        search: Default::default(),
        ads_doctor_jobs: Arc::new(Mutex::new(
            trust_runtime::control::AdsDoctorJobStore::default(),
        )),
        ads_client_config: Arc::new(Mutex::new(None)),
        opcua_client_config: Arc::new(Mutex::new(None)),
        ads_server_config: Arc::new(Mutex::new(None)),
        #[cfg(feature = "ads-server")]
        ads_server_runtime: Arc::new(Mutex::new(None)),
    })
}

fn start_test_server_with_root(
    state: Arc<ControlState>,
    project_root: Option<PathBuf>,
    auth: WebAuthMode,
) -> String {
    // Port 0: the server binds a free port itself and names it in `listen`, so no other test
    // can take the port between choosing and binding it (checklist W21).
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth,
        tls: false,
        hmi: Default::default(),
    };
    let server =
        start_web_server(&config, state, None, None, project_root, None).expect("start server");
    let base = format!("http://{}", server.listen);
    wait_for_server(&base);
    base
}

fn start_test_server(state: Arc<ControlState>, project_root: PathBuf, auth: WebAuthMode) -> String {
    start_test_server_with_root(state, Some(project_root), auth)
}

fn wait_for_server(base: &str) {
    for _ in 0..100 {
        if ureq::get(&format!("{base}/ide")).call().is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("web server did not become reachable at {base}");
}

fn request_json(
    method: &str,
    url: &str,
    payload: Option<Value>,
    headers: &[(&str, &str)],
) -> (u16, Value) {
    match method {
        "GET" => {
            let mut request = ureq::get(url);
            for &(name, value) in headers {
                request = request.header(name, value);
            }
            let mut response = request
                .config()
                .http_status_as_error(false)
                .build()
                .call()
                .unwrap_or_else(|err| panic!("request failed: {err}"));
            let status = response.status().as_u16();
            let body = response
                .body_mut()
                .read_to_string()
                .expect("read response body");
            let json = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
            (status, json)
        }
        "POST" => {
            let mut request = ureq::post(url).header("Content-Type", "application/json");
            for &(name, value) in headers {
                request = request.header(name, value);
            }
            let mut response = request
                .config()
                .http_status_as_error(false)
                .build()
                .send(payload.unwrap_or_else(|| json!({})).to_string().as_str())
                .unwrap_or_else(|err| panic!("request failed: {err}"));
            let status = response.status().as_u16();
            let body = response
                .body_mut()
                .read_to_string()
                .expect("read response body");
            let json = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
            (status, json)
        }
        other => panic!("unsupported method {other}"),
    }
}

fn post_raw_json(url: &str, body: &str, headers: &[(&str, &str)]) -> (u16, Value) {
    let mut request = ureq::post(url).header("Content-Type", "application/json");
    for &(name, value) in headers {
        request = request.header(name, value);
    }
    let mut response = request
        .config()
        .http_status_as_error(false)
        .build()
        .send(body)
        .unwrap_or_else(|err| panic!("request failed: {err}"));
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .expect("read response body");
    let json = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
    (status, json)
}

fn make_project(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let root = trust_test_support::unique_temp_path(&format!("trust-runtime-web-ide-{name}-{stamp}"));
    std::fs::create_dir_all(&root).expect("create project dir");
    std::fs::write(
        root.join("main.st"),
        "PROGRAM Main\nVAR\nCounter : INT := 1;\nEND_VAR\nEND_PROGRAM\n",
    )
    .expect("write source");
    root
}

fn make_project_in_current_dir(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let root = std::env::current_dir()
        .expect("current dir")
        .join("target")
        .join("trust-runtime-web-ide")
        .join(format!("{name}-{stamp}"));
    std::fs::create_dir_all(&root).expect("create project dir");
    std::fs::write(
        root.join("main.st"),
        "PROGRAM Main\nVAR\nCounter : INT := 1;\nEND_VAR\nEND_PROGRAM\n",
    )
    .expect("write source");
    root
}

fn source_fixture() -> &'static str {
    "PROGRAM Main\nEND_PROGRAM\n"
}

fn position_for(text: &str, needle: &str) -> (u32, u32) {
    let byte_index = text.find(needle).expect("needle should exist");
    let before = &text[..byte_index];
    let line = before.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let character = before
        .rsplit_once('\n')
        .map(|(_, tail)| tail.chars().count() as u32)
        .unwrap_or_else(|| before.chars().count() as u32);
    (line, character)
}
