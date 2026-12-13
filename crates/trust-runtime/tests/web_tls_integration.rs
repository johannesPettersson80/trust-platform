use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use indexmap::IndexMap;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::NamedGroup;
use smol_str::SmolStr;
use trust_runtime::config::{ControlMode, WebAuthMode, WebConfig};
use trust_runtime::control::{ControlState, SourceFile, SourceRegistry};
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::linux_rt::LinuxRtRuntimeStatus;
use trust_runtime::metrics::RuntimeMetrics;
use trust_runtime::scheduler::{ResourceCommand, ResourceControl, StdClock};
use trust_runtime::security::{rustls_client_config, TlsMaterials};
use trust_runtime::settings::{
    BaseSettings, DiscoverySettings, MeshSettings, RuntimeSettings, SimulationSettings, WebSettings,
};
use trust_runtime::value::Duration as PlcDuration;
use trust_runtime::watchdog::{FaultPolicy, RetainMode, WatchdogPolicy};
use trust_runtime::web::start_web_server;

fn runtime_settings() -> RuntimeSettings {
    RuntimeSettings::new(
        PlcDuration::from_millis(10),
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
            tls: true,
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
    let mut harness = TestHarness::from_source(source).expect("build harness");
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
        path: std::path::PathBuf::from("main.st"),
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

/// GETs `path` from the TLS server at `listen` with the client configuration `config`: the key
/// exchange group that the handshake negotiated, and the raw response.
fn https_get_with(
    listen: &str,
    path: &str,
    config: Arc<rustls::ClientConfig>,
) -> anyhow::Result<(Option<NamedGroup>, String)> {
    let server_name = ServerName::try_from("localhost".to_string())
        .map_err(|_| anyhow::anyhow!("server name"))?;
    let tcp = TcpStream::connect(listen)?;
    let connection = rustls::ClientConnection::new(config, server_name)?;
    let mut stream = rustls::StreamOwned::new(connection, tcp);
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()?;
    let mut response = String::new();
    if let Err(err) = stream.read_to_string(&mut response) {
        // tiny_http may close the socket without TLS close_notify after fully writing
        // the response body. Accept that EOF when payload bytes were already received.
        let tolerated = !response.is_empty()
            && err
                .to_string()
                .contains("peer closed connection without sending TLS close_notify");
        if !tolerated {
            return Err(err.into());
        }
    }
    let group = stream
        .conn
        .negotiated_key_exchange_group()
        .map(|group| group.name());
    Ok((group, response))
}

/// The first answer to a GET of `path` from the TLS server at `listen` with `config`, asked again
/// while the server is not yet answering: the key exchange group that its handshake negotiated,
/// and the raw response.
fn answered(
    listen: &str,
    path: &str,
    config: &Arc<rustls::ClientConfig>,
) -> (Option<NamedGroup>, String) {
    let mut last_error = String::new();
    for _ in 0..240 {
        match https_get_with(listen, path, Arc::clone(config)) {
            Ok(answer) => return answer,
            Err(err) => {
                last_error = err.to_string();
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
    panic!("https response (last error: {last_error})");
}

/// A client that trusts the CA of `materials` and offers X25519 alone, as a peer without
/// post-quantum key exchange does.
fn classical_client(materials: &TlsMaterials) -> Arc<rustls::ClientConfig> {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519];
    let mut roots = rustls::RootCertStore::empty();
    for certificate in CertificateDer::pem_slice_iter(&materials.ca_pem) {
        roots
            .add(certificate.expect("a CA certificate"))
            .expect("a trusted CA");
    }
    Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .expect("the classical client's TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

fn tls_materials() -> Arc<TlsMaterials> {
    let cert = include_bytes!("fixtures/tls/server-cert.pem").to_vec();
    let key = include_bytes!("fixtures/tls/server-key.pem").to_vec();
    Arc::new(TlsMaterials {
        cert_path: std::path::PathBuf::from("tests/fixtures/tls/server-cert.pem"),
        key_path: std::path::PathBuf::from("tests/fixtures/tls/server-key.pem"),
        ca_path: Some(std::path::PathBuf::from(
            "tests/fixtures/tls/server-cert.pem",
        )),
        certificate_pem: cert.clone(),
        private_key_pem: key,
        ca_pem: cert,
    })
}

/// Specification 11, fleet topology and `config.get`: the web server records the address it bound,
/// and the URL it serves there, before it reports the listener bound; the fleet topology names that
/// address and `config.get` that URL. With a configured port 0 it is the port the system chose. The
/// recording follows the bind of either scheme; this file's TLS listener runs it. Wrong behaviour
/// caught: nothing recorded, so the topology keeps the configured `127.0.0.1:0`; an address other
/// than the one the server serves on; a URL with `http` for a listener that serves `https`.
#[test]
fn web_server_records_the_address_it_bound_on_port_0() {
    let state = control_state("PROGRAM Main\nEND_PROGRAM\n");
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Local,
        tls: true,
        hmi: Default::default(),
    };
    let server = start_web_server(
        &config,
        state.clone(),
        None,
        None,
        None,
        Some(tls_materials()),
    )
    .expect("start tls web server");

    let settings = state.settings.lock().expect("settings lock").clone();
    assert_eq!(
        settings.web_bound_address.as_deref(),
        Some(server.listen.as_str())
    );
    assert_eq!(server.url, format!("https://{}", server.listen));
    assert_eq!(settings.web_url.as_deref(), Some(server.url.as_str()));
    assert!(
        !server.listen.ends_with(":0"),
        "the bound address names the chosen port: {}",
        server.listen
    );
    assert!(state
        .web_listener_bound
        .load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn web_tls_handshake_and_downgrade_prevention() {
    let state = control_state("PROGRAM Main\nEND_PROGRAM\n");
    // Port 0: the operating system chooses a free port, and the server reports the one it bound.
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Local,
        tls: true,
        hmi: Default::default(),
    };
    let tls = tls_materials();
    let server = start_web_server(&config, state, None, None, None, Some(tls.clone()))
        .expect("start tls web server");
    let listen = server.listen.clone();

    let client = rustls_client_config(&tls).expect("build tls client config");
    let (_, response) = answered(&listen, "/ide", &client);
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.contains("truST Web IDE"));

    let mut plain = TcpStream::connect(&listen).expect("connect plain http socket");
    plain
        .set_read_timeout(Some(Duration::from_millis(250)))
        .expect("set read timeout");
    plain
        .write_all(b"GET /ide HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .expect("write plaintext request");
    let mut buffer = [0_u8; 32];
    match plain.read(&mut buffer) {
        Ok(0) | Err(_) => {}
        Ok(count) => {
            let text = String::from_utf8_lossy(&buffer[..count]);
            assert!(
                !text.starts_with("HTTP/1.1"),
                "plaintext downgrade unexpectedly returned HTTP response"
            );
        }
    }
}

/// Specification 11, 6.9.6: the web server's TLS and the runtime's client configuration negotiate
/// the hybrid post-quantum key exchange X25519MLKEM768, and a client that offers X25519 alone
/// negotiates X25519 and gets its page all the same. Catches a server or client configuration on
/// rustls's ring provider, which has no post-quantum group, so that X25519 is negotiated; and a
/// server that accepts the hybrid alone, which refuses the classical client.
#[test]
fn the_web_server_negotiates_the_hybrid_post_quantum_key_exchange() {
    let state = control_state("PROGRAM Main\nEND_PROGRAM\n");
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Local,
        tls: true,
        hmi: Default::default(),
    };
    let tls = tls_materials();
    let server = start_web_server(&config, state, None, None, None, Some(tls.clone()))
        .expect("start tls web server");
    let runtime_client = rustls_client_config(&tls).expect("the runtime's client configuration");
    for (client, expected) in [
        (runtime_client, NamedGroup::X25519MLKEM768),
        (classical_client(&tls), NamedGroup::X25519),
    ] {
        let (group, response) = answered(&server.listen, "/ide", &client);
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert_eq!(group, Some(expected));
    }
}

/// Specification 11 §6.9.6: a rustls server configuration rejects malformed or empty key material, a
/// visible control error rather than a crash. A key file that holds only a certificate and one whose
/// base64 is broken fail the TLS web server's start with `web tls bind:` and the private key named.
/// Wrong behaviour caught: tiny_http 0.12.0, before it was vendored onto rustls 0.23, panicked on
/// both, indexing an empty list of RSA keys and calling `expect` on the PEM reader, in the thread
/// that starts the runtime.
#[test]
fn a_malformed_tls_key_fails_the_web_servers_start_without_a_panic() {
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Local,
        tls: true,
        hmi: Default::default(),
    };
    let certificate = include_bytes!("fixtures/tls/server-cert.pem").to_vec();
    let broken = b"-----BEGIN PRIVATE KEY-----\n!!!!\n-----END PRIVATE KEY-----\n".to_vec();
    for (case, key) in [("a certificate", certificate), ("broken base64", broken)] {
        let materials = Arc::new(TlsMaterials {
            private_key_pem: key,
            ..(*tls_materials()).clone()
        });
        let state = control_state("PROGRAM Main\nEND_PROGRAM\n");
        let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            start_web_server(&config, state, None, None, None, Some(materials))
        }));
        let error = match started {
            Ok(Ok(_)) => panic!("{case}: the TLS web server started with a malformed key"),
            Ok(Err(error)) => error.to_string(),
            Err(_) => panic!("{case}: the TLS web server's start panicked"),
        };
        assert!(error.contains("web tls bind"), "{case}: {error}");
        assert!(error.contains("private key"), "{case}: {error}");
    }
}
