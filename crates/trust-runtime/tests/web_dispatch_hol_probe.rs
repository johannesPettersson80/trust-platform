use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use indexmap::IndexMap;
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

fn control_state(source: &str) -> Arc<ControlState> {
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
        auth_token: Arc::new(Mutex::new(None)),
        control_requires_auth: false,
        control_mode: Arc::new(Mutex::new(ControlMode::Debug)),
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

fn start_test_server(state: Arc<ControlState>) -> String {
    // Port 0: the server binds a free port itself and names it in `listen`, so no other test
    // can take the port between choosing and binding it (checklist W21).
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Local,
        tls: false,
        hmi: Default::default(),
    };
    let server =
        start_web_server(&config, state, None, None, None, None).expect("start web server");
    wait_for_web_ready(&server.listen);
    format!("http://{}", server.listen)
}

fn wait_for_web_ready(addr: &str) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if raw_get(addr, "/ide", Duration::from_millis(250))
            .is_ok_and(|response| response.starts_with("HTTP/1.1 200"))
        {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("web server did not become reachable at {addr}");
}

fn raw_get(addr: &str, path: &str, timeout: Duration) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    Ok(response)
}

fn raw_post(addr: &str, path: &str, body: &str, timeout: Duration) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    write!(
        stream,
        "POST {path} HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n\
         {body}",
        body.len()
    )?;
    stream.flush()?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    Ok(response)
}

fn open_incomplete_pair_claim(addr: &str) -> TcpStream {
    let mut stream = TcpStream::connect(addr).expect("connect slow request");
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .expect("set admission timeout");
    stream
        .set_write_timeout(Some(Duration::from_millis(250)))
        .expect("set slow request write timeout");
    write!(
        stream,
        "POST /api/pair/claim HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: 4096\r\n\
         Expect: 100-continue\r\n\
         Connection: keep-alive\r\n\
         \r\n"
    )
    .expect("write pair claim headers");

    // tiny_http sends 100 when the handler opens the body reader. At that
    // point the worker holds its permit until we finish or close the body.
    let mut reader = BufReader::new(&stream);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        let bytes = reader.read_line(&mut headers).expect("read admission");
        assert_ne!(bytes, 0, "connection closed before admission: {headers:?}");
    }
    assert!(
        headers.starts_with("HTTP/1.1 100 "),
        "expected the worker to start reading the body, got {headers:?}"
    );
    stream
        .write_all(b"{\"code\":\"")
        .expect("write incomplete pair claim");
    stream
}

/// Specification 39, decision 12 and section 11: legacy assets/export stay removed,
/// while the new display shell and page-addressed socket use the replacement contract.
#[test]
fn legacy_hmi_assets_stay_removed_while_new_display_routes_are_served() {
    let state = control_state("PROGRAM Main\nEND_PROGRAM\n");
    let base = start_test_server(state);
    let addr = base
        .strip_prefix("http://")
        .expect("test server base should be http");

    for path in [
        "/hmi/app.js",
        "/hmi/styles.css",
        "/hmi/modules/hmi-model.js",
        "/hmi/assets/pump.svg",
        "/hmi/export.json",
    ] {
        let response = raw_get(addr, path, Duration::from_secs(1)).expect("server responds");
        assert!(
            response.starts_with("HTTP/1.1 404"),
            "{path} must not be served, got {}",
            response.lines().next().unwrap_or_default()
        );
    }
    for path in ["/hmi", "/hmi/"] {
        let response = raw_get(addr, path, Duration::from_secs(1)).expect("display shell responds");
        assert!(
            response.starts_with("HTTP/1.1 200"),
            "the new display shell is served: {path}"
        );
    }
    let response = raw_get(addr, "/ws/hmi", Duration::from_secs(1)).expect("socket route responds");
    assert!(
        response.starts_with("HTTP/1.1 400"),
        "a stream requires a page address"
    );
    assert!(
        response.contains("/ws/hmi?page="),
        "the rejection explains the new stream contract"
    );
}

#[test]
fn incomplete_body_does_not_block_unrelated_hmi_request() {
    let state = control_state("PROGRAM Main\nEND_PROGRAM\n");
    let base = start_test_server(state);
    let addr = base
        .strip_prefix("http://")
        .expect("test server base should be http");

    let slow_stream = open_incomplete_pair_claim(addr);

    let response = raw_get(addr, "/ide", Duration::from_secs(1));
    assert!(
        response
            .as_ref()
            .is_ok_and(|response| response.starts_with("HTTP/1.1 200")),
        "incomplete POST body must not block unrelated /ide traffic, got {response:?}"
    );

    drop(slow_stream);
    wait_for_web_ready(addr);
}

/// Specification 11 §6.12 admits four bodies. The fifth must be refused
/// immediately while the separate read lane still serves the page.
#[test]
fn saturated_body_lane_rejects_promptly_without_blocking_hmi_and_recovers() {
    let state = control_state("PROGRAM Main\nEND_PROGRAM\n");
    let base = start_test_server(state);
    let addr = base
        .strip_prefix("http://")
        .expect("test server base should be http");

    let slow_streams = (0..4)
        .map(|_| open_incomplete_pair_claim(addr))
        .collect::<Vec<_>>();

    let overloaded = raw_post(
        addr,
        "/api/pair/claim",
        r#"{"code":"invalid"}"#,
        Duration::from_secs(1),
    )
    .expect("saturated body lane must respond instead of blocking");
    assert!(
        overloaded.starts_with("HTTP/1.1 503"),
        "saturated body lane must return 503, got {overloaded:?}"
    );
    assert!(
        overloaded
            .lines()
            .take_while(|line| !line.is_empty())
            .any(|line| line.eq_ignore_ascii_case("Retry-After: 1")),
        "saturated response must carry Retry-After: 1, got {overloaded:?}"
    );
    assert!(
        overloaded.contains("\"denial_code\":\"server_busy\""),
        "saturated response must carry server_busy, got {overloaded:?}"
    );

    let page = raw_get(addr, "/ide", Duration::from_secs(1))
        .expect("read lane must remain responsive while body lane is saturated");
    assert!(
        page.starts_with("HTTP/1.1 200"),
        "body saturation must not block /ide, got {page:?}"
    );

    drop(slow_streams);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let response = raw_post(
            addr,
            "/api/pair/claim",
            r#"{"code":"invalid"}"#,
            Duration::from_millis(500),
        );
        if response
            .as_ref()
            .is_ok_and(|response| response.starts_with("HTTP/1.1 200"))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "body lane did not recover after slow clients disconnected: {response:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Specification 11, "Every connection is read": a browser opens up to six connections to one
/// server at once. Worked by hand: a new server, idle for 100 ms as a browser that opens a page
/// finds it, reads its connections with four idle threads; six connections opened at once and held
/// open each send `GET /ide`, and each is answered `HTTP/1.1 200` within 5 s, in each of three
/// rounds on a new server. Catches a pool that leaves the last connections of a burst unread while
/// the first ones stay open (until 6 December 2026, checklist G474: tiny_http 0.12.0's pool left
/// one or two of them unanswered in 24 of 30 such rounds on the builder).
#[test]
fn a_burst_of_six_held_connections_is_each_answered() {
    for round in 0..3 {
        let base = start_test_server(control_state("PROGRAM Main\nEND_PROGRAM\n"));
        let addr = base
            .strip_prefix("http://")
            .expect("test server base should be http");
        // The pause lets the threads that served the readiness check fall idle; threads that have
        // just run wake at once and hide a pool that miscounts its idle threads.
        thread::sleep(Duration::from_millis(100));
        let mut streams: Vec<TcpStream> = (0..6)
            .map(|_| TcpStream::connect(addr).expect("connect"))
            .collect();
        for stream in &mut streams {
            write!(
                stream,
                "GET /ide HTTP/1.1\r\nHost: {addr}\r\nConnection: keep-alive\r\n\r\n"
            )
            .expect("send the request");
        }
        let answers: Vec<String> = streams
            .iter_mut()
            .map(|stream| {
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .expect("set the read timeout");
                let mut status = [0_u8; 12];
                match stream.read_exact(&mut status) {
                    Ok(()) => String::from_utf8_lossy(&status).into_owned(),
                    Err(error) => format!("no answer: {error}"),
                }
            })
            .collect();
        assert_eq!(
            answers,
            vec!["HTTP/1.1 200"; 6],
            "round {round}: each held connection is answered"
        );
    }
}

/// The threads that read the web server's connections: tiny_http's `TaskPool`
/// (`third_party/tiny_http/src/util/task_pool.rs`), which reads each open connection on a thread of
/// its own. The vendored tiny_http is outside the workspace (`third_party/tiny_http/VENDORED.md`), so
/// the pool's own unit test runs here: upstream's
/// `a_burst_of_blocking_jobs_does_not_reserve_an_idle_worker_twice`, in which each connection of a
/// burst that stays open is read (specification 11, "Every connection is read";
/// tiny-http/tiny-http#291). The vendored code keeps upstream's form and lints.
#[rustfmt::skip]
#[allow(warnings, clippy::all, clippy::pedantic)]
#[path = "../../../third_party/tiny_http/src/util/task_pool.rs"]
mod task_pool;
