//! The `tls://` control endpoint (specification 11, 6.8.0b): the server over TLS and its
//! credentials, the pinned client, `trust-runtime ctl` and `trust-runtime tls generate` against it,
//! and the endpoint file of a runtime at one.
//!
//! The control state of these tests has no program, so they need no toolchain. The certificate of
//! the server is the fixture `tests/fixtures/tls/server-cert.pem`, which names `localhost`,
//! `127.0.0.1` and `::1`, or one that `tls generate` made.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use indexmap::IndexMap;
use rustls::client::danger::ServerCertVerifier;
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{RootCertStore, SignatureScheme};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use smol_str::SmolStr;
use trust_runtime::bundle_template::render_runtime_toml;
use trust_runtime::config::ControlMode;
use trust_runtime::control::endpoint::PublishedEndpoint;
use trust_runtime::control::{
    ControlEndpoint, ControlServer, ControlState, LocalControl, SourceRegistry,
};
use trust_runtime::debug::DebugControl;
use trust_runtime::io::IdentifyHandle;
use trust_runtime::metrics::RuntimeMetrics;
use trust_runtime::scheduler::{ResourceControl, StdClock};
use trust_runtime::security::pairing::PairingStore;
use trust_runtime::security::{
    certificate_sha256, rustls_server_config, tls_crypto_provider, AccessRole, TlsMaterials,
};
use trust_runtime::settings::{
    BaseSettings, DiscoverySettings, MeshSettings, RuntimeSettings, SimulationSettings, WebSettings,
};
use trust_runtime::watchdog::{FaultPolicy, RetainMode, WatchdogPolicy};
use trust_runtime_client::{ControlClient, ControlEndpoint as ClientEndpoint};

/// The control token of the runtimes of these tests.
const CONTROL_TOKEN: &str = "tls-control-test-token";

// ---------------------------------------------------------------------------------------------
// The runtime under test
// ---------------------------------------------------------------------------------------------

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tls")
        .join(name)
}

fn unique_dir(label: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time after the epoch")
        .as_nanos();
    let path = trust_test_support::unique_temp_path(&format!(
        "trust-runtime-tls-{label}-{}-{nanos}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).expect("create a temporary folder");
    path
}

fn materials(certificate: &Path, key: &Path) -> TlsMaterials {
    let certificate_pem = std::fs::read(certificate).expect("read the certificate");
    TlsMaterials {
        cert_path: certificate.to_path_buf(),
        key_path: key.to_path_buf(),
        ca_path: None,
        private_key_pem: std::fs::read(key).expect("read the key"),
        ca_pem: certificate_pem.clone(),
        certificate_pem,
    }
}

fn first_certificate(path: &Path) -> CertificateDer<'static> {
    CertificateDer::pem_file_iter(path)
        .expect("open the certificate file")
        .next()
        .expect("the file holds a certificate")
        .expect("the certificate parses")
}

/// The SHA-256 sum of the first certificate of `path`, worked out here from its DER bytes: 64
/// lowercase hexadecimal digits.
fn sum_of(path: &Path) -> String {
    let digest: [u8; 32] = Sha256::digest(first_certificate(path).as_ref()).into();
    hex::encode(digest)
}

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
            enabled: false,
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

/// The control state of a runtime without a program, as the runtime builds it for an endpoint that
/// needs the control token for every request: the token is `CONTROL_TOKEN` and `requires_auth`
/// says whether the state requires it.
fn control_state(requires_auth: bool, pairing: Option<Arc<PairingStore>>) -> Arc<ControlState> {
    let (resource, commands) = ResourceControl::stub(StdClock::new());
    // The resource of this state runs no scan: its commands are taken and not answered.
    thread::spawn(move || while commands.recv().is_ok() {});
    let mut state = ControlState::local(LocalControl {
        traces: trust_runtime::control::new_traces(),
        traffic: trust_runtime::control::new_traffic(),
        debug: DebugControl::new(),
        identify: IdentifyHandle::default(),
        resource,
        sources: SourceRegistry::new(Vec::new()),
        io_snapshot: Arc::new(Mutex::new(None)),
        io_snapshot_seen_ms: Arc::new(AtomicU64::new(0)),
        pending_restart: Arc::new(Mutex::new(None)),
        control_mode: ControlMode::Production,
        metrics: Arc::new(Mutex::new(RuntimeMetrics::default())),
        events: Arc::new(Mutex::new(VecDeque::new())),
        settings: runtime_settings(),
        project_root: None,
        resource_name: SmolStr::new("RESOURCE"),
        runtime_id: SmolStr::new("tls-test-runtime"),
        io_health: Arc::new(Mutex::new(Vec::new())),
        debug_enabled: Arc::new(AtomicBool::new(false)),
    });
    state.auth_token = Arc::new(Mutex::new(Some(SmolStr::new(CONTROL_TOKEN))));
    state.control_requires_auth = requires_auth;
    state.pairing = pairing;
    Arc::new(state)
}

/// A control server at a `tls://` endpoint, and the sum of the certificate that it presents.
struct TlsRuntime {
    /// Keeps the server's endpoint; the server itself serves on threads of its own.
    server: ControlServer,
    /// The SHA-256 sum of the server's certificate, worked out from the file.
    sum: String,
}

impl TlsRuntime {
    /// The port that the operating system gave the server.
    fn port(&self) -> u16 {
        match self.server.endpoint() {
            ControlEndpoint::Tls(address) if address.port() != 0 => address.port(),
            other => panic!("the control server reports no bound tls port: {other:?}"),
        }
    }

    /// The address of the server on this computer.
    fn loopback(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.port()))
    }

    /// A client that trusts the server's certificate by its sum and sends `token`.
    fn client(&self, token: Option<&str>) -> ControlClient {
        ControlClient::connect_pinned(
            &ClientEndpoint::Tls(self.loopback().to_string()),
            token,
            Duration::from_secs(5),
            &self.sum,
        )
        .expect("connect to the tls control endpoint")
    }
}

/// Starts a control server at `tls://<listen>` with the fixture certificate.
fn serve_on(listen: &str, state: Arc<ControlState>) -> TlsRuntime {
    let certificate = fixture("server-cert.pem");
    let config = rustls_server_config(&materials(&certificate, &fixture("server-key.pem")))
        .expect("the TLS configuration of the server");
    let listen: SocketAddr = listen.parse().expect("a socket address");
    let server = ControlServer::start_with_tls(ControlEndpoint::Tls(listen), state, Some(config))
        .expect("start the tls control server");
    TlsRuntime {
        server,
        sum: sum_of(&certificate),
    }
}

fn serve(state: Arc<ControlState>) -> TlsRuntime {
    serve_on("127.0.0.1:0", state)
}

fn refusal_code(response: &Value) -> Option<&str> {
    assert_eq!(
        response["ok"],
        json!(false),
        "the request was served: {response}"
    );
    response["error_code"].as_str()
}

// ---------------------------------------------------------------------------------------------
// The server
// ---------------------------------------------------------------------------------------------

// Specification 11, 6.8.0b, "The connection": the server binds, completes a TLS handshake with the
// certificate of `[runtime.tls]` and then runs the control protocol line for line, one request
// after another on the connection. Catches a server that does not speak TLS, one that answers the
// first request only, and a port 0 that is not replaced by the port that was bound.
#[test]
fn a_tls_client_with_the_token_gets_status() {
    let runtime = serve(control_state(true, None));
    let mut client = runtime.client(Some(CONTROL_TOKEN));

    for _ in 0..2 {
        let response = client.exchange("status", None).expect("status over TLS");
        assert_eq!(response["ok"], json!(true), "{response}");
        assert!(response["result"]["state"].is_string(), "{response}");
    }
}

// Specification 11, 6.8.0b, "The connection": a connection whose handshake fails is closed and
// reaches no request handler. A client that speaks no TLS, here a plain control line with the
// right token, gets no JSON reply: its connection is closed, with nothing or a TLS alert, or it
// times out. Catches a TLS endpoint that falls back to plain text, which would serve the line.
#[test]
fn a_plain_tcp_client_on_a_tls_endpoint_gets_no_reply() {
    let runtime = serve(control_state(true, None));
    let mut stream = TcpStream::connect(runtime.loopback()).expect("connect without TLS");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("set a read timeout");
    let line = format!(
        "{}\n",
        json!({"id": 1, "type": "status", "auth": CONTROL_TOKEN})
    );
    stream
        .write_all(line.as_bytes())
        .expect("write the plain line");

    let mut received = Vec::new();
    // The end of the stream, a reset and a timeout all leave `received` as it was read.
    let _ = stream.read_to_end(&mut received);

    let text = String::from_utf8_lossy(&received);
    assert!(
        !text.contains("\"ok\"") && !text.contains("\"result\"") && !text.contains('{'),
        "a plain line was answered over a TLS endpoint: {text}"
    );
}

// Specification 11, 6.8.0b: a handshake that fails closes that connection only. Catches a server
// whose listener or state is left unusable by a client that speaks no TLS.
#[test]
fn a_failed_handshake_leaves_the_endpoint_serving() {
    let runtime = serve(control_state(true, None));
    for attempt in [b"not TLS at all\n".as_slice(), b"".as_slice()] {
        let mut stream = TcpStream::connect(runtime.loopback()).expect("connect without TLS");
        stream.write_all(attempt).expect("write");
        drop(stream);
    }

    let response = runtime
        .client(Some(CONTROL_TOKEN))
        .exchange("status", None)
        .expect("status after failed handshakes");
    assert_eq!(response["ok"], json!(true), "{response}");
}

// Specification 11, 6.8.0b, "What it needs" and "Credentials": a `tls://` endpoint is served only
// with the TLS of `[runtime.tls]` and a state in which every request needs the control token.
// Catches a server that starts without them: it would serve requests that need no credential.
#[test]
fn a_tls_endpoint_is_not_served_without_tls_a_token_or_required_credentials() {
    let listen = ControlEndpoint::Tls(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)));
    let config = rustls_server_config(&materials(
        &fixture("server-cert.pem"),
        &fixture("server-key.pem"),
    ))
    .expect("the TLS configuration of the server");

    let error = ControlServer::start_with_tls(listen.clone(), control_state(true, None), None)
        .expect_err("a tls endpoint without TLS");
    assert!(
        error
            .to_string()
            .contains("a tls:// control endpoint needs [runtime.tls] with a certificate and a key"),
        "{error}"
    );

    let error = ControlServer::start_with_tls(
        listen.clone(),
        control_state(false, None),
        Some(config.clone()),
    )
    .expect_err("a tls endpoint whose state does not require credentials");
    assert!(
        error
            .to_string()
            .contains("every request needs a credential"),
        "{error}"
    );

    let state = control_state(true, None);
    *state.auth_token.lock().expect("the token") = None;
    let error = ControlServer::start_with_tls(listen, state, Some(config))
        .expect_err("a tls endpoint without a control token");
    assert!(
        error
            .to_string()
            .contains("a tls:// control endpoint needs [runtime.control] auth_token"),
        "{error}"
    );
}

// ---------------------------------------------------------------------------------------------
// Credentials
// ---------------------------------------------------------------------------------------------

// Specification 11, 6.8.0b, "Credentials": a request without a credential is refused with
// `missing_auth_token`; the role that 6.9.6 rule 4 gives a network client without credentials never
// applies. The client here is on the loopback address, which a request without credentials would
// otherwise make a local client with the Admin role. Catches an endpoint that serves an anonymous
// request.
#[test]
fn tls_request_without_a_token_is_refused() {
    let runtime = serve(control_state(true, None));
    let response = runtime
        .client(None)
        .exchange("status", None)
        .expect("a refusal is a response");

    assert_eq!(
        refusal_code(&response),
        Some("missing_auth_token"),
        "{response}"
    );
}

// Specification 11, 6.8.0b, "Credentials": a wrong token is refused with `invalid_auth_token`.
// Catches a token that is not compared, compared by prefix or case, or answered as a missing one.
#[test]
fn tls_request_with_a_wrong_token_is_refused() {
    let runtime = serve(control_state(true, None));
    // The client trims a credential, so none of these differs from the control token by spaces.
    for wrong in [
        "wrong-token",
        "TLS-CONTROL-TEST-TOKEN",
        "tls-control-test-toke",
        "tls-control-test-token-and-more",
    ] {
        let response = runtime
            .client(Some(wrong))
            .exchange("status", None)
            .expect("a refusal is a response");
        assert_eq!(
            refusal_code(&response),
            Some("invalid_auth_token"),
            "{wrong:?}: {response}"
        );
    }
}

// Specification 11, 6.8.0b, "Credentials", and 6.9.5: the control token grants Admin and a pairing
// token grants its stored role; `pair.list` needs Admin and `status` needs Viewer. Catches a
// token of either kind that grants more or less than its role, and a role denial that is not the
// stable code `insufficient_role`.
#[test]
fn tls_request_with_a_credential_has_the_role_that_it_grants() {
    let folder = unique_dir("pairing");
    let pairings = Arc::new(PairingStore::load(folder.join("pairings.json")));
    let code = pairings.start_pairing();
    let viewer_token = pairings
        .claim(&code.code, Some(AccessRole::Viewer))
        .expect("a pairing token");
    let runtime = serve(control_state(true, Some(pairings)));

    let mut admin = runtime.client(Some(CONTROL_TOKEN));
    let response = admin.exchange("pair.list", None).expect("pair.list");
    assert_eq!(
        response["ok"],
        json!(true),
        "the control token is Admin: {response}"
    );

    let mut viewer = runtime.client(Some(viewer_token.as_str()));
    let response = viewer.exchange("status", None).expect("status");
    assert_eq!(
        response["ok"],
        json!(true),
        "a Viewer reads status: {response}"
    );
    let response = viewer.exchange("pair.list", None).expect("pair.list");
    assert_eq!(
        refusal_code(&response),
        Some("insufficient_role"),
        "a Viewer is not Admin: {response}"
    );
    let _ = std::fs::remove_dir_all(folder);
}

// ---------------------------------------------------------------------------------------------
// `trust-runtime ctl`
// ---------------------------------------------------------------------------------------------

/// The `trust-runtime` command, with the variables that name a token or a certificate sum taken
/// out of its environment, so that no test depends on the environment of the person who runs it.
fn trust_runtime() -> Command {
    let mut command = Command::new(
        std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo must provide the trust-runtime binary while it runs integration tests"),
    );
    command
        .env_remove("TRUST_CTL_TOKEN")
        .env_remove("TRUST_CTL_CERT_SHA256");
    command
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Writes the `runtime.toml` of a project whose control endpoint is `endpoint` and whose control
/// token is `CONTROL_TOKEN`.
fn write_project(root: &Path, endpoint: &str) {
    let runtime = render_runtime_toml(&SmolStr::new("tls-test"), 10).replacen(
        "[runtime.control]\n",
        &format!(
            "[runtime.control]\nendpoint = \"{endpoint}\"\nauth_token = \"{CONTROL_TOKEN}\"\n"
        ),
        1,
    );
    std::fs::write(root.join("runtime.toml"), runtime).expect("write the runtime configuration");
}

// Specification 11, 6.8.0b, "The client": `ctl --endpoint tls://<host>:<port>` takes the sum of the
// certificate from `--cert-sha256` or `TRUST_CTL_CERT_SHA256`, in either case, and trusts exactly
// that certificate; another certificate is refused with the stated words, and without a sum the
// certificate must be one that the computer trusts. Catches a sum that is ignored, one that is
// compared with case, a refusal in other words, and a self-signed certificate that is trusted
// without a sum.
#[test]
fn ctl_reaches_a_tls_endpoint_with_the_certificate_sum_of_a_flag_or_the_environment() {
    let runtime = serve(control_state(true, None));
    let endpoint = format!("tls://{}", runtime.loopback());

    let output = trust_runtime()
        .args(["ctl", "--endpoint", &endpoint, "--token", CONTROL_TOKEN])
        .args(["--cert-sha256", &runtime.sum, "status"])
        .output()
        .expect("run ctl with the sum as a flag");
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stdout_of(&output).starts_with("state="),
        "{}",
        stdout_of(&output)
    );

    let output = trust_runtime()
        .env("TRUST_CTL_CERT_SHA256", runtime.sum.to_uppercase())
        .args([
            "ctl",
            "--endpoint",
            &endpoint,
            "--token",
            CONTROL_TOKEN,
            "status",
        ])
        .output()
        .expect("run ctl with the sum in the environment");
    assert!(output.status.success(), "{}", stderr_of(&output));

    let other = sum_of(&fixture("other-host-cert.pem"));
    let output = trust_runtime()
        .args(["ctl", "--endpoint", &endpoint, "--token", CONTROL_TOKEN])
        .args(["--cert-sha256", &other, "status"])
        .output()
        .expect("run ctl with another certificate's sum");
    assert!(!output.status.success(), "another certificate was trusted");
    let expected = format!(
        "the runtime's certificate is {}, not the expected {other}; check the computer before you \
         trust it",
        runtime.sum
    );
    assert!(
        stderr_of(&output).contains(&expected),
        "{}",
        stderr_of(&output)
    );

    let output = trust_runtime()
        .args([
            "ctl",
            "--endpoint",
            &endpoint,
            "--token",
            CONTROL_TOKEN,
            "status",
        ])
        .output()
        .expect("run ctl without a sum");
    assert!(
        !output.status.success(),
        "a self-signed certificate was trusted without its sum: {}",
        stdout_of(&output)
    );
}

// Specification 11, 6.8.0b, "The client": a sum that is not 64 hexadecimal digits is refused before
// the client connects, whether it comes from the flag or from the environment. The runtime here is
// a listener that no connection may reach; the same command with a sum of the right shape does
// connect to it. Catches a malformed sum that is sent on to the connection, where it would fail as
// a certificate that does not match, after the client has talked to the computer.
#[test]
fn ctl_refuses_a_malformed_certificate_sum() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a listener");
    listener
        .set_nonblocking(true)
        .expect("make the listener non-blocking");
    let endpoint = format!("tls://{}", listener.local_addr().expect("listener address"));
    let malformed = [
        "",
        "abc",
        &"a".repeat(63),
        &"a".repeat(65),
        &format!("{}g", "a".repeat(63)),
        &format!(" {}", "a".repeat(63)),
        &format!("{} ", "a".repeat(63)),
    ];

    for sum in malformed {
        let output = trust_runtime()
            .args(["ctl", "--endpoint", &endpoint, "--token", CONTROL_TOKEN])
            .args(["--cert-sha256", sum, "status"])
            .output()
            .expect("run ctl with a malformed sum");
        assert!(!output.status.success(), "{sum:?} was accepted");
        assert!(
            stderr_of(&output).contains("--cert-sha256 must be 64 hexadecimal digits"),
            "{sum:?}: {}",
            stderr_of(&output)
        );
    }
    let output = trust_runtime()
        .env("TRUST_CTL_CERT_SHA256", "not-a-sum")
        .args([
            "ctl",
            "--endpoint",
            &endpoint,
            "--token",
            CONTROL_TOKEN,
            "status",
        ])
        .output()
        .expect("run ctl with a malformed sum in the environment");
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("TRUST_CTL_CERT_SHA256 must be 64 hexadecimal digits"),
        "{}",
        stderr_of(&output)
    );
    match listener.accept() {
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
        other => panic!("ctl connected before it refused the sum: {other:?}"),
    }

    // A sum of the right shape is no reason to refuse: the client connects, and the handshake with
    // a listener that speaks no TLS fails. The listener takes the connection and closes it, and
    // gives up after 20 seconds.
    let accepted = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            match listener.accept() {
                Ok(_) => return true,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return false,
            }
        }
        false
    });
    let output = trust_runtime()
        .args(["ctl", "--endpoint", &endpoint, "--token", CONTROL_TOKEN])
        .args(["--cert-sha256", &"A".repeat(64), "status"])
        .output()
        .expect("run ctl with a well-formed sum");
    assert!(!output.status.success());
    assert!(
        accepted.join().expect("the accepting thread"),
        "a sum of the right shape was refused before ctl connected"
    );
}

// ---------------------------------------------------------------------------------------------
// The endpoint file of a runtime at a `tls://` endpoint
// ---------------------------------------------------------------------------------------------

// Specification 11, 6.8.0b, "On the runtime's own computer": `ctl endpoint --json` prints the sum
// that the endpoint file names as `cert_sha256`, and `null` for a `tcp://` or `unix://` runtime.
// Catches a report without the field, a sum that is not the file's, and a field that is left out
// instead of `null` for an endpoint without a certificate.
#[test]
fn endpoint_command_prints_the_certificate_sum() {
    let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let report_of = |endpoint: &ControlEndpoint, cert: Option<&str>| -> Value {
        let project = unique_dir("endpoint-command");
        write_project(&project, "tcp://127.0.0.1:1");
        let published = PublishedEndpoint::publish_certified(&project, endpoint, None, cert)
            .expect("publish the endpoint file");
        let output = trust_runtime()
            .arg("ctl")
            .arg("--project")
            .arg(&project)
            .args(["endpoint", "--json"])
            .output()
            .expect("run ctl endpoint");
        drop(published);
        assert!(output.status.success(), "{}", stderr_of(&output));
        let _ = std::fs::remove_dir_all(project);
        serde_json::from_slice(&output.stdout).expect("ctl endpoint --json prints JSON")
    };

    let tls = ControlEndpoint::parse("tls://192.168.7.2:4850").expect("a tls endpoint");
    let report = report_of(&tls, Some(sum));
    assert_eq!(report["cert_sha256"], json!(sum), "{report}");
    assert_eq!(
        report["endpoint"],
        json!("tls://192.168.7.2:4850"),
        "{report}"
    );
    assert_eq!(report["source"], json!("endpoint_file"), "{report}");

    let tcp = ControlEndpoint::parse("tcp://127.0.0.1:4851").expect("a tcp endpoint");
    let report = report_of(&tcp, None);
    assert_eq!(report.get("cert_sha256"), Some(&Value::Null), "{report}");

    #[cfg(unix)]
    {
        let unix = ControlEndpoint::parse("unix:///tmp/trust-tls-test.sock").expect("a unix one");
        let report = report_of(&unix, None);
        assert_eq!(report.get("cert_sha256"), Some(&Value::Null), "{report}");
    }
}

// Specification 11, 6.8.0b, "On the runtime's own computer": a client that takes its endpoint from the
// endpoint file pins the sum that the file names and, where the endpoint is the unspecified address,
// connects to the loopback address of the same family: `127.0.0.1` for `0.0.0.0`, `[::1]` for
// `[::]`. The command here names no endpoint, token or sum. Catches a client that connects to the
// unspecified address, one that uses the IPv4 loopback for an IPv6 runtime, and one that does not
// pin the file's sum, which a self-signed certificate then fails.
#[test]
fn a_client_from_the_endpoint_file_reaches_a_runtime_on_every_address() {
    for (listen, probe) in [("0.0.0.0:0", "127.0.0.1:0"), ("[::]:0", "[::1]:0")] {
        if TcpListener::bind(probe).is_err() {
            eprintln!("skipping {listen}: this computer has no {probe} to connect to");
            continue;
        }
        let runtime = serve_on(listen, control_state(true, None));
        let project = unique_dir("endpoint-file-client");
        write_project(&project, "tcp://127.0.0.1:1");
        let published = PublishedEndpoint::publish_certified(
            &project,
            runtime.server.endpoint(),
            None,
            Some(&runtime.sum),
        )
        .expect("publish the endpoint file");

        let output = trust_runtime()
            .arg("ctl")
            .arg("--project")
            .arg(&project)
            .arg("status")
            .output()
            .expect("run ctl status");

        drop(published);
        assert!(output.status.success(), "{listen}: {}", stderr_of(&output));
        assert!(
            stdout_of(&output).starts_with("state="),
            "{listen}: {}",
            stdout_of(&output)
        );
        let _ = std::fs::remove_dir_all(project);
    }
}

// ---------------------------------------------------------------------------------------------
// `trust-runtime tls generate`
// ---------------------------------------------------------------------------------------------

fn generate(project: &Path, options: &[&str]) -> Output {
    trust_runtime()
        .args(["tls", "generate", "--project"])
        .arg(project)
        .args(options)
        .output()
        .expect("run tls generate")
}

/// The lines of `output` that are 64 lowercase hexadecimal digits.
fn printed_sums(output: &Output) -> Vec<String> {
    stdout_of(output)
        .lines()
        .filter(|line| {
            line.len() == 64
                && line
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        .map(str::to_string)
        .collect()
}

fn generated_files(project: &Path) -> (PathBuf, PathBuf) {
    let folder = project.join(".trust-runtime").join("tls");
    (folder.join("cert.pem"), folder.join("key.pem"))
}

// Specification 11, 6.8.0b, "Its certificate": the command writes `cert.pem` and `key.pem`, prints
// the certificate's SHA-256 sum as 64 lowercase hexadecimal digits on a line of its own, makes the
// key readable by its owner alone, and makes a new ECDSA P-256 key and a certificate for the host
// name, `localhost` and each `--address`, valid from the day before for ten years. The sum is
// worked out here from the file. Catches a sum that is not the file's, a key that others read, a
// key of another kind, a missing name, and a validity that starts late or ends early.
#[test]
fn tls_generate_writes_a_certificate_whose_sum_it_prints() {
    let project = unique_dir("generate");
    let output = generate(&project, &["--address", "192.168.7.2", "--address", "::1"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let (certificate_file, key_file) = generated_files(&project);

    let expected = sum_of(&certificate_file);
    assert_eq!(
        printed_sums(&output),
        vec![expected],
        "{}",
        stdout_of(&output)
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&key_file)
            .expect("the key file")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o777,
            0o600,
            "the key is readable by its owner alone"
        );
    }

    let key = PrivateKeyDer::from_pem_file(&key_file).expect("the key file holds a key");
    let signing_key =
        rustls::crypto::aws_lc_rs::sign::any_ecdsa_type(&key).expect("the key is an ECDSA key");
    assert!(
        rustls::sign::SigningKey::choose_scheme(
            signing_key.as_ref(),
            &[SignatureScheme::ECDSA_NISTP256_SHA256]
        )
        .is_some(),
        "the key is a P-256 key"
    );
    assert!(
        rustls::sign::SigningKey::choose_scheme(
            signing_key.as_ref(),
            &[
                SignatureScheme::ECDSA_NISTP384_SHA384,
                SignatureScheme::ECDSA_NISTP521_SHA512
            ]
        )
        .is_none(),
        "the key is no P-384 or P-521 key"
    );

    // The certificate is its own trust anchor, so that the verifier of a TLS client checks its
    // names and its validity at a time that the test chooses.
    let certificate = first_certificate(&certificate_file);
    let mut roots = RootCertStore::empty();
    roots
        .add(certificate.clone())
        .expect("the certificate is a trust anchor");
    let verifier =
        WebPkiServerVerifier::builder_with_provider(Arc::new(roots), tls_crypto_provider())
            .build()
            .expect("a verifier");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time after the epoch");
    let verify = |name: &str, at: Duration| -> Result<(), rustls::Error> {
        let server_name = match name.parse::<IpAddr>() {
            Ok(address) => ServerName::from(address),
            Err(_) => ServerName::try_from(name.to_string()).expect("a DNS name"),
        };
        verifier
            .verify_server_cert(
                &certificate,
                &[],
                &server_name,
                &[],
                UnixTime::since_unix_epoch(at),
            )
            .map(|_| ())
    };
    let mut names = vec!["localhost", "192.168.7.2", "::1"];
    // The command names the computer by its host name when that is ASCII alone and valid as a DNS
    // name; any other host name is left out of the certificate, with a warning.
    let host = trust_runtime::discovery::mdns_host_name();
    if host.is_ascii() && ServerName::try_from(host.clone()).is_ok() {
        names.push(host.as_str());
    }
    for name in names {
        verify(name, now).unwrap_or_else(|error| panic!("{name} is not a name of it: {error}"));
    }
    for name in ["another.example", "192.168.7.3", "127.0.0.1"] {
        assert!(
            matches!(
                verify(name, now),
                Err(rustls::Error::InvalidCertificate(
                    rustls::CertificateError::NotValidForName
                        | rustls::CertificateError::NotValidForNameContext { .. }
                ))
            ),
            "{name} is a name of it"
        );
    }

    let day = Duration::from_secs(24 * 60 * 60);
    verify("localhost", now - day / 2).expect("valid from the day before it was made");
    verify("localhost", now + 3640 * day).expect("valid for almost ten years");
    assert!(
        matches!(
            verify("localhost", now - 3 * day),
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::NotValidYet
                    | rustls::CertificateError::NotValidYetContext { .. }
            ))
        ),
        "valid three days before it was made"
    );
    assert!(
        matches!(
            verify("localhost", now + 3660 * day),
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::Expired | rustls::CertificateError::ExpiredContext { .. }
            ))
        ),
        "valid for more than ten years"
    );
    let _ = std::fs::remove_dir_all(project);
}

// Specification 11, 6.8.0b, "Its certificate": the command refuses to replace either file unless
// `--force` is given, and `--force` makes a new key. Catches a certificate or key that is replaced
// silently, a refusal that leaves half of a pair behind, and a `--force` that keeps the old key.
#[test]
fn tls_generate_refuses_to_replace_without_force() {
    let project = unique_dir("generate-force");
    let first = generate(&project, &[]);
    assert!(first.status.success(), "{}", stderr_of(&first));
    let (certificate_file, key_file) = generated_files(&project);
    let written = (
        std::fs::read(&certificate_file).expect("the certificate"),
        std::fs::read(&key_file).expect("the key"),
    );

    let refused = generate(&project, &[]);
    assert!(!refused.status.success(), "an existing pair was replaced");
    assert!(printed_sums(&refused).is_empty(), "{}", stdout_of(&refused));
    assert!(
        stderr_of(&refused).contains("exists; --force replaces the certificate and the key"),
        "{}",
        stderr_of(&refused)
    );
    assert_eq!(
        std::fs::read(&certificate_file).expect("the certificate"),
        written.0
    );
    assert_eq!(std::fs::read(&key_file).expect("the key"), written.1);

    // Either file alone is enough to refuse, and a refusal writes nothing.
    std::fs::remove_file(&key_file).expect("remove the key");
    let refused = generate(&project, &[]);
    assert!(
        !refused.status.success(),
        "a certificate without its key was replaced"
    );
    assert!(!key_file.exists(), "a refused run wrote a key");
    assert_eq!(
        std::fs::read(&certificate_file).expect("the certificate"),
        written.0
    );

    let forced = generate(&project, &["--force"]);
    assert!(forced.status.success(), "{}", stderr_of(&forced));
    let replaced = (
        std::fs::read(&certificate_file).expect("the certificate"),
        std::fs::read(&key_file).expect("the key"),
    );
    assert_ne!(replaced.0, written.0, "--force kept the old certificate");
    assert_ne!(replaced.1, written.1, "--force kept the old key");
    assert_eq!(printed_sums(&forced), vec![sum_of(&certificate_file)]);
    let _ = std::fs::remove_dir_all(project);
}

// Specification 11, 6.8.0b, "Its certificate": the files name what `[runtime.tls]` takes, and the
// sum the command prints is the one a client pins. A runtime started with the generated files
// serves the control protocol over TLS, and a client that pins the printed sum reaches it. Catches
// a pair that does not match, a key or certificate of a kind that the server cannot use, and a
// printed sum that differs from the one the runtime publishes in its endpoint file.
#[test]
fn a_runtime_serves_tls_with_a_generated_certificate() {
    let project = unique_dir("generated-serves");
    let output = generate(&project, &["--address", "127.0.0.1"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let printed = printed_sums(&output).pop().expect("the printed sum");
    let (certificate_file, key_file) = generated_files(&project);
    let generated = materials(&certificate_file, &key_file);
    assert_eq!(
        certificate_sha256(&generated).expect("the sum of the certificate"),
        printed,
        "the runtime publishes the sum that the command printed"
    );

    let config = rustls_server_config(&generated).expect("a TLS configuration of the pair");
    let server = ControlServer::start_with_tls(
        ControlEndpoint::Tls(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))),
        control_state(true, None),
        Some(config),
    )
    .expect("start the tls control server");
    let ControlEndpoint::Tls(address) = server.endpoint().clone() else {
        panic!("the server reports no tls endpoint");
    };
    let mut client = ControlClient::connect_pinned(
        &ClientEndpoint::Tls(address.to_string()),
        Some(CONTROL_TOKEN),
        Duration::from_secs(5),
        &printed,
    )
    .expect("connect with the printed sum");
    let response = client.exchange("status", None).expect("status");
    assert_eq!(response["ok"], json!(true), "{response}");
    let _ = std::fs::remove_dir_all(project);
}

#[path = "control_tls/computer_command.rs"]
mod computer_command;
#[path = "control_tls/known_runtimes.rs"]
mod known_runtimes;
