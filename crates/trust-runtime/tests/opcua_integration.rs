#![cfg(feature = "opcua-wire")]
//! The OPC UA server against a reference client, serving the variables of a compiled program's
//! published snapshot.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use trust_runtime::config::{validate_runtime_toml_text, RuntimeConfig};
use trust_runtime::debug::DebugControl;
use trust_runtime::harness::TestHarness;
use trust_runtime::opcua::{
    start_wire_server, OpcUaClientIdentity, OpcUaClientOptions, OpcUaDataType, OpcUaVariant,
};

/// A free loopback port this process has not handed out before. The fixture servers bind their
/// port only after the reservation is released, so two tests running in parallel must never get
/// the same released port.
// port-retry-ok: `start_fixture_server_with` tries another port when this one is taken.
fn reserve_loopback_port() -> u16 {
    static RESERVED: Mutex<Vec<u16>> = Mutex::new(Vec::new());
    let mut reserved = RESERVED.lock().expect("reserved ports");
    loop {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local port");
        let port = listener.local_addr().expect("local addr").port();
        if !reserved.contains(&port) {
            reserved.push(port);
            return port;
        }
    }
}

/// A fresh directory for each call. Clock resolution alone is not enough: macOS reports
/// microseconds, so two tests writing the same fixture in parallel could share a directory and one
/// could read the other's half-written `runtime.toml`.
fn temp_runtime_root(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-runtime-opcua-{name}-{}-{sequence}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("create temp runtime root");
    root
}

fn load_runtime_fixture(name: &str, port: u16) -> RuntimeConfig {
    let template = match name {
        "interop" => include_str!("fixtures/opcua/interop/runtime.toml"),
        "perf" => include_str!("fixtures/opcua/perf/runtime.toml"),
        "security" => include_str!("fixtures/opcua/security/runtime.toml"),
        "secure-anonymous" => include_str!("fixtures/opcua/secure-anonymous/runtime.toml"),
        other => panic!("unknown OPC UA integration fixture: {other}"),
    };
    let text = template.replace("__PORT__", &port.to_string());
    validate_runtime_toml_text(&text).expect("runtime fixture validates");
    let root = temp_runtime_root(name);
    let runtime_path = root.join("runtime.toml");
    std::fs::write(&runtime_path, text).expect("write runtime fixture");
    RuntimeConfig::load(runtime_path).expect("load runtime fixture")
}

fn snapshot_provider() -> Arc<dyn Fn() -> Option<trust_runtime::debug::DebugSnapshot> + Send + Sync>
{
    let snapshot = fixture_snapshot();
    Arc::new(move || Some(snapshot.clone()))
}

/// The snapshot the fixture program publishes at the end of its first scan.
fn fixture_snapshot() -> trust_runtime::debug::DebugSnapshot {
    let mut harness = TestHarness::from_source(include_str!("fixtures/opcua/program/main.st"))
        .expect("build opcua harness");
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    debug
        .snapshot()
        .expect("the scan publishes the program's state")
}

fn start_fixture_server(name: &str) -> trust_runtime::opcua::OpcUaWireServer {
    start_fixture_server_with(name, snapshot_provider())
}

/// The fixture server `name` on a free loopback port, serving `provider`'s snapshots. The server
/// binds the port after the reservation released it, so another process can take the port in
/// between; the server refuses a port in use at once, and the fixture tries another, ten times at
/// most. An OPC UA server cannot listen on port 0: its endpoint URL names its port.
fn start_fixture_server_with(
    name: &str,
    provider: Arc<dyn Fn() -> Option<trust_runtime::debug::DebugSnapshot> + Send + Sync>,
) -> trust_runtime::opcua::OpcUaWireServer {
    let mut taken = Vec::new();
    for _ in 0..10 {
        let port = reserve_loopback_port();
        let runtime = load_runtime_fixture(name, port);
        let runtime_root = temp_runtime_root(name);
        match start_wire_server(
            runtime.resource_name.as_str(),
            &runtime.opcua,
            Arc::clone(&provider),
            Some(runtime_root.as_path()),
            Box::new(|_| {}),
        ) {
            Ok(server) => return server.expect("opcua enabled"),
            Err(error) if error.to_string().contains("is unavailable") => taken.push(port),
            Err(error) => panic!("start opcua wire server: {error}"),
        }
    }
    panic!("another process took each reserved port before the server bound it: {taken:?}");
}

/// The fixture server `name` on the loopback port `port`.
fn start_fixture_server_on(name: &str, port: u16) -> trust_runtime::opcua::OpcUaWireServer {
    let runtime = load_runtime_fixture(name, port);
    let runtime_root = temp_runtime_root(name);
    start_wire_server(
        runtime.resource_name.as_str(),
        &runtime.opcua,
        snapshot_provider(),
        Some(runtime_root.as_path()),
        Box::new(|_| {}),
    )
    .expect("start opcua wire server")
    .expect("opcua enabled")
}

fn preferred_node_name(server: &trust_runtime::opcua::OpcUaWireServer) -> String {
    server
        .exposed_nodes()
        .iter()
        .find(|node| matches!(node.data_type, OpcUaDataType::Int32))
        .or_else(|| server.exposed_nodes().first())
        .map(|node| node.name.to_string())
        .expect("at least one exposed node")
}

#[test]
fn opcua_interop_reads_exposed_scalars_with_reference_client() {
    let mut server = start_fixture_server("interop");
    assert!(
        !server.exposed_nodes().is_empty(),
        "expected at least one exposed OPC UA node"
    );

    let node_name = preferred_node_name(&server);
    let value = server
        .probe_read(node_name.as_str(), OpcUaClientIdentity::Anonymous)
        .expect("read exposed node");
    assert!(matches!(
        value,
        OpcUaVariant::Boolean(_)
            | OpcUaVariant::Int16(_)
            | OpcUaVariant::Int32(_)
            | OpcUaVariant::Int64(_)
            | OpcUaVariant::UInt16(_)
            | OpcUaVariant::UInt32(_)
            | OpcUaVariant::UInt64(_)
            | OpcUaVariant::Float(_)
            | OpcUaVariant::Double(_)
            | OpcUaVariant::String(_)
    ));
    server.stop();
}

/// The interop fixture's `expose = ["counter", "ready", "name", "App.*"]` publishes the globals by
/// their names and then the program instance `App`'s variable `level` as `App.level`, an `INT` as
/// the signed 16-bit integer of specification 11's projection, but not its hidden `secret`
/// (specification 10 §4.8), although `App.*` matches it, nor its method `Tally`'s `INT` static
/// `calls`, which the instance holds under an internal name (specification 44 §5.7). Catches a
/// program's variables left out of the server, which made every pattern naming one match nothing
/// (G353), a hidden variable published, and a method's static published under its internal name
/// (G664).
#[test]
fn opcua_publishes_a_program_variable_by_its_instance_path_but_not_a_hidden_one() {
    let server = start_fixture_server("interop");
    let published: Vec<_> = server
        .exposed_nodes()
        .iter()
        .map(|node| (node.name.to_string(), node.data_type))
        .collect();
    assert_eq!(
        published,
        vec![
            ("counter".to_string(), OpcUaDataType::Int32),
            ("ready".to_string(), OpcUaDataType::Boolean),
            ("name".to_string(), OpcUaDataType::String),
            ("App.level".to_string(), OpcUaDataType::Int16),
        ]
    );
}

#[test]
fn opcua_server_start_refuses_a_listen_address_in_use() {
    let occupant = TcpListener::bind("127.0.0.1:0").expect("occupy a loopback port");
    let port = occupant.local_addr().expect("occupant address").port();
    let runtime = load_runtime_fixture("interop", port);
    let runtime_root = temp_runtime_root("in-use");

    let error = match start_wire_server(
        runtime.resource_name.as_str(),
        &runtime.opcua,
        snapshot_provider(),
        Some(runtime_root.as_path()),
        Box::new(|_| {}),
    ) {
        Ok(_) => panic!("a listen address in use must not start a server"),
        Err(error) => error.to_string(),
    };

    assert!(
        error.contains("OPC UA listen address") && error.contains("is unavailable"),
        "unexpected error: {error}"
    );
    assert_eq!(
        occupant.local_addr().expect("occupant address").port(),
        port,
        "the occupying listener keeps its port"
    );
}

#[test]
fn opcua_server_cold_starts_before_first_runtime_snapshot() {
    let snapshot_slot = Arc::new(Mutex::new(None));
    let provider_slot = snapshot_slot.clone();
    let provider: Arc<dyn Fn() -> Option<trust_runtime::debug::DebugSnapshot> + Send + Sync> =
        Arc::new(move || {
            provider_slot
                .lock()
                .expect("snapshot slot")
                .as_ref()
                .cloned()
        });

    let mut server = start_fixture_server_with("interop", provider);

    *snapshot_slot.lock().expect("snapshot slot") = Some(fixture_snapshot());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut last_error = None;
    while std::time::Instant::now() < deadline {
        match server.probe_read("counter", OpcUaClientIdentity::Anonymous) {
            Ok(value) => {
                assert_eq!(value, OpcUaVariant::Int32(42));
                server.stop();
                return;
            }
            Err(error) => {
                last_error = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
    panic!("counter was not published after snapshot: {last_error:?}");
}

#[test]
fn opcua_security_enforces_user_auth_and_certificate_trust() {
    let mut server = start_fixture_server("security");
    let node_name = preferred_node_name(&server);
    let anonymous = server.probe_read(node_name.as_str(), OpcUaClientIdentity::Anonymous);
    assert!(anonymous.is_err(), "anonymous read unexpectedly succeeded");

    let untrusted = server.probe_read_with_options(
        node_name.as_str(),
        OpcUaClientIdentity::UserName {
            username: "operator",
            password: "secret",
        },
        OpcUaClientOptions {
            trust_server_certificate: false,
        },
    );
    assert!(
        untrusted.is_err(),
        "read with certificate verification unexpectedly succeeded"
    );

    let trusted = server
        .probe_read(
            node_name.as_str(),
            OpcUaClientIdentity::UserName {
                username: "operator",
                password: "secret",
            },
        )
        .expect("authenticated read");
    assert!(matches!(
        trusted,
        OpcUaVariant::Boolean(_)
            | OpcUaVariant::Int16(_)
            | OpcUaVariant::Int32(_)
            | OpcUaVariant::Int64(_)
            | OpcUaVariant::UInt16(_)
            | OpcUaVariant::UInt32(_)
            | OpcUaVariant::UInt64(_)
            | OpcUaVariant::Float(_)
            | OpcUaVariant::Double(_)
            | OpcUaVariant::String(_)
    ));
    server.stop();
}

/// Specification 11, "OPC UA client configuration, trust, and one-shot operation integrity": the
/// client says whose certificate is refused, and a browse gives the fingerprint of the one that the
/// server shows. Catches `BadSecurityChecksFailed` alone for a server that the client does not trust,
/// which sent the user to the login.
#[test]
fn a_server_that_is_not_trusted_yet_says_so() {
    use sha2::Digest as _;
    use trust_runtime::opcua::{
        classify_opcua_client_error, opcua_client_pki_dir, test_opcua_client_endpoint,
        OpcUaClientAuthConfig, OpcUaClientErrorCode,
    };
    let mut server = start_fixture_server("secure-anonymous");
    let project = temp_runtime_root("client-store-untrusted");
    let store = opcua_client_pki_dir(Some(&project));
    let test = |trust_server_certificate| {
        test_opcua_client_endpoint(
            &store,
            server.endpoint_url(),
            server.security_profile(),
            OpcUaClientAuthConfig::Anonymous,
            trust_server_certificate,
        )
    };

    let error = test(false).expect_err("nobody trusted the server");
    let said = error.to_string();
    assert!(
        said.contains("the server's certificate is not trusted yet"),
        "{said}"
    );
    assert_eq!(
        classify_opcua_client_error(&error),
        OpcUaClientErrorCode::CertUntrusted
    );

    let browsed = trust_runtime::control::offline_comm_browse_symbols_project_json(
        &project,
        serde_json::json!({ "protocol": "opcua_client", "kind": "nodes", "target": {
            "endpoint_url": server.endpoint_url(),
            "security_policy": "basic256sha256",
            "security_mode": "sign_and_encrypt",
            "auth": "anonymous",
        } }),
    )
    .expect("a browse request");
    let error = &browsed["error"];
    assert_eq!(error["code"], "cert_untrusted", "{browsed}");
    // The client keeps the certificate that it refused.
    let mut refused = std::fs::read_dir(store.join("rejected")).expect("the refused ones");
    let refused = refused.next().expect("a certificate").expect("a file");
    let shown = std::fs::read(refused.path()).expect("the certificate");
    assert_eq!(
        error["server_certificate_sha256"],
        hex::encode(sha2::Sha256::digest(shown)),
        "{browsed}"
    );

    test(true).expect("the user trusts it");
    test(false).expect("the store remembers it");
    server.stop();
}

#[test]
fn opcua_load_fixture_rejects_writes_to_snapshot_backed_variables() {
    let mut server = start_fixture_server("perf");
    let node_name = preferred_node_name(&server);
    let report = server
        .run_load_fixture(
            node_name.as_str(),
            20,
            OpcUaClientIdentity::Anonymous,
            OpcUaClientOptions::default(),
        )
        .expect("load fixture");

    assert_eq!(report.iterations, 20);
    assert_eq!(report.browse_ok, 20);
    assert_eq!(report.read_ok, 20);
    assert_eq!(
        report.write_ok, 0,
        "snapshot-backed server variables must remain read-only"
    );
    server.stop();
}

/// A client connection of this server's `counter` 42, a value that never changes, publishing every
/// `poll_interval_ms` with the stale timeout `timeout_ms`, whose worker has taken the first value.
/// The connection keeps the client's certificate store of `project`.
fn steady_client(
    server: &trust_runtime::opcua::OpcUaWireServer,
    poll_interval_ms: u64,
    timeout_ms: u64,
    project: &std::path::Path,
) -> (
    trust_runtime::opcua::OpcUaClientBridge,
    trust_runtime::opcua::OpcUaClientWorker<trust_runtime::opcua::OpcUaWireClientTransport>,
) {
    use trust_runtime::opcua::{
        opcua_client_now_ms, opcua_client_pki_dir, OpcUaClientAuthConfig, OpcUaClientBinding,
        OpcUaClientBridge, OpcUaClientConnectionConfig, OpcUaClientPointAccess,
        OpcUaClientPointConfig, OpcUaWireClientTransport,
    };
    let node = server
        .exposed_nodes()
        .iter()
        .find(|node| node.name == "counter")
        .expect("the counter node")
        .clone();
    let point = OpcUaClientPointConfig {
        var: node.name.clone(),
        node_id: node.node_id.clone(),
        data_type: node.data_type,
        access: OpcUaClientPointAccess::Read,
    };
    let connection = OpcUaClientConnectionConfig {
        name: "steady".into(),
        endpoint_url: server.endpoint_url().to_string(),
        security: server.security_profile(),
        auth: OpcUaClientAuthConfig::Anonymous,
        trust_server_certificate: true,
        poll_interval_ms,
        timeout_ms,
        points: vec![point.clone()],
    };
    let binding = OpcUaClientBinding {
        point,
        target: trust_runtime::BoundGlobal(node.name.clone()),
        shape: trust_runtime_core::native::memory::TypeShape::Other,
        enumeration: None,
    };
    let (bridge, mut worker) = OpcUaClientBridge::with_transport(
        connection,
        OpcUaWireClientTransport::new(opcua_client_pki_dir(Some(project))),
        vec![binding],
    )
    .expect("the client bridge");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !counter_is_live(&bridge) {
        assert!(
            std::time::Instant::now() < deadline,
            "no value within 10 s: {}",
            bridge.snapshot().detail
        );
        let _ = worker.tick(opcua_client_now_ms());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (bridge, worker)
}

/// Whether the point `counter` is live with its value 42.
fn counter_is_live(bridge: &trust_runtime::opcua::OpcUaClientBridge) -> bool {
    let snapshot = bridge.snapshot();
    snapshot.point_statuses[0].state == trust_runtime::opcua::OpcUaClientConnectionState::Connected
        && snapshot.values.get("counter") == Some(&trust_runtime::value::Value::DInt(42))
}

/// Specification 11's OPC UA client against this server, whose values do not change: the
/// subscription's heartbeat, the server's current time, keeps the connection and its point live for
/// three seconds, past the stale bound of two seconds (the default timeout, more than three
/// publishing intervals of 50 ms), though the point reports its value 42 only once. Catches a client
/// that calls a steady subscription stale, and a heartbeat that the server never reports.
#[test]
fn a_steady_subscription_stays_live_through_its_heartbeat() {
    use trust_runtime::opcua::{opcua_client_now_ms, OpcUaClientConnectionState};
    let mut server = start_fixture_server("interop");
    let (bridge, mut worker) = steady_client(&server, 50, 2_000, &temp_runtime_root("steady"));
    let first = std::time::Instant::now();
    while first.elapsed() < std::time::Duration::from_secs(3) {
        worker.tick(opcua_client_now_ms()).expect("a tick");
        assert_eq!(
            bridge.state(),
            OpcUaClientConnectionState::Connected,
            "{} after {:?}",
            bridge.snapshot().detail,
            first.elapsed()
        );
        assert!(
            counter_is_live(&bridge),
            "the point after {:?}",
            first.elapsed()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(worker);
    server.stop();
}

/// Specification 11's OPC UA client: its subscription publishes at the connection's
/// `poll_interval_ms`, here 1,000 ms, so its heartbeat arrives about once a second. The test takes
/// six heartbeats, waiting at most 30 s, and the median of their five gaps is between 600 and
/// 2,000 ms. The median holds while a busy computer stretches a gap or two: on 25 November 2026 a
/// loaded macOS runner went 5 s without a heartbeat, which a fixed window of five seconds took for
/// a silent subscription. Catches a subscription that publishes at a fixed rate whatever the
/// connection asks (it published every 250 ms), one far slower than asked, and a heartbeat that
/// never arrives.
#[test]
fn the_subscription_publishes_at_the_poll_interval() {
    use trust_runtime::opcua::opcua_client_now_ms;
    let mut server = start_fixture_server("interop");
    let (bridge, mut worker) = steady_client(&server, 1_000, 60_000, &temp_runtime_root("steady"));
    let mut seen = Vec::new();
    let first = std::time::Instant::now();
    while seen.len() < 6 {
        assert!(
            first.elapsed() < std::time::Duration::from_secs(30),
            "{} heartbeats in 30 s, at {seen:?}",
            seen.len()
        );
        worker.tick(opcua_client_now_ms()).expect("a tick");
        let last_seen = bridge.snapshot().last_seen_ms.expect("a notification time");
        if seen.last() != Some(&last_seen) {
            seen.push(last_seen);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let mut gaps: Vec<u64> = seen.windows(2).map(|pair| pair[1] - pair[0]).collect();
    gaps.sort_unstable();
    let median = gaps[gaps.len() / 2];
    assert!((600..=2_000).contains(&median), "gaps {gaps:?}");
    drop(worker);
    server.stop();
}

/// Specification 11's OPC UA client: a wire client's session ends cleanly while its server runs.
/// Twice, a client connection takes this server's `counter` 42, and its transport's disconnect
/// stops the session's run loop, which reconnects a session that it finds disconnected, and closes
/// the session within ten seconds. Catches a teardown that lets the run loop reconnect the session
/// it is closing, which aborted the process (opcua's session, dropped half reconnected, panicked in
/// its drop), or that waits for that loop forever.
#[test]
fn a_wire_client_disconnects_while_its_server_runs() {
    use trust_runtime::opcua::OpcUaClientTransport;
    let mut server = start_fixture_server("interop");
    for round in 1..=2 {
        let (bridge, mut worker) = steady_client(&server, 250, 2_000, &temp_runtime_root("steady"));
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(worker.transport_mut().disconnect());
        });
        let disconnected = finished
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap_or_else(|_| panic!("round {round}: no disconnect within 10 s"));
        assert_eq!(disconnected, Ok(()), "round {round}");
        drop(bridge);
    }
    server.stop();
}

/// The port of `server`'s endpoint, `opc.tcp://127.0.0.1:<port>/<path>`.
fn port_of(server: &trust_runtime::opcua::OpcUaWireServer) -> u16 {
    let authority = server
        .endpoint_url()
        .trim_start_matches("opc.tcp://")
        .split('/')
        .next()
        .expect("the endpoint's authority");
    authority
        .rsplit_once(':')
        .expect("the endpoint's port")
        .1
        .parse()
        .expect("a port number")
}

/// Specification 11's OPC UA client: a client connection whose server restarts gets its values
/// again. A steady client of this server's `counter` 42 is live; the server stops, and a new server
/// takes the same port a second later, before the worker's first reconnect, 2 s after the loss.
/// Within twenty seconds the client is live again, and it stays live for three seconds, past its
/// stale bound of two, so its subscription notifies again. Catches a client that reconnects its
/// session with no run loop left to drive its subscription, so that it falls silent, and one that
/// never reconnects.
#[test]
fn a_client_gets_its_values_again_after_its_server_restarts() {
    use trust_runtime::opcua::{opcua_client_now_ms, OpcUaClientConnectionState};
    let mut server = start_fixture_server("interop");
    let port = port_of(&server);
    let (bridge, mut worker) = steady_client(&server, 250, 2_000, &temp_runtime_root("steady"));
    server.stop();
    let down = std::time::Instant::now();
    while down.elapsed() < std::time::Duration::from_secs(1) {
        let _ = worker.tick(opcua_client_now_ms());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The restart binds the same port, where the client looks for its server; the port has been
    // free for a second, and no other test of this process is handed it again.
    let mut restarted = start_fixture_server_on("interop", port);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut live_since: Option<std::time::Instant> = None;
    while live_since.is_none_or(|since| since.elapsed() < std::time::Duration::from_secs(3)) {
        assert!(
            std::time::Instant::now() < deadline,
            "not live for 3 s within 20 s of the restart: {:?}, {}",
            bridge.state(),
            bridge.snapshot().detail
        );
        let _ = worker.tick(opcua_client_now_ms());
        let live =
            bridge.state() == OpcUaClientConnectionState::Connected && counter_is_live(&bridge);
        live_since = match (live, live_since) {
            (true, None) => Some(std::time::Instant::now()),
            (true, since) => since,
            (false, _) => None,
        };
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(worker);
    restarted.stop();
}

/// The OPC UA client's certificate store of `project`, in the folder of its runtime files
/// (specification 11, "OPC UA client configuration, trust, and one-shot operation integrity").
fn client_store(project: &std::path::Path) -> PathBuf {
    project
        .join("security")
        .join("opcua")
        .join("client-connections")
}

/// Asserts that `operation`, the first to use the certificate store of `project`, made the client's
/// certificate there for the client's one application URI, trusted the server's certificate there,
/// and kept the store out of version control.
fn assert_one_identity_in_the_projects_store(project: &std::path::Path, operation: &str) {
    let store = client_store(project);
    let der = std::fs::read(store.join("own").join("cert.der")).unwrap_or_else(|error| {
        panic!("{operation}: the project's store holds no client certificate: {error}")
    });
    let certificate = opcua::crypto::X509::from_der(&der).expect("the client certificate reads");
    assert!(
        certificate
            .is_application_uri_valid("urn:trust:runtime:opcua:client")
            .is_good(),
        "{operation}: the client certificate names another application URI"
    );
    let trusted = std::fs::read_dir(store.join("trusted"))
        .unwrap_or_else(|error| panic!("{operation}: the store has no trusted folder: {error}"))
        .count();
    assert_eq!(
        trusted, 1,
        "{operation}: the server's certificate is trusted in the project's store"
    );
    assert_eq!(
        std::fs::read_to_string(store.join(".gitignore"))
            .ok()
            .as_deref(),
        Some("*\n"),
        "{operation}: the store's .gitignore keeps the client's private key out of version control"
    );
}

/// Specification 11, "OPC UA client configuration, trust, and one-shot operation integrity": each
/// operation of the client that opens a session (`comm.test` and browsing of a project, a one-shot
/// read and a one-shot write, and a connection's worker) keeps the client's certificate in its
/// project's store, presents the one application URI `urn:trust:runtime:opcua:client` that the
/// certificate names, keeps there the server's certificate that it trusts, and writes the store's
/// `.gitignore` of `*`, which keeps the client's private key out of version control. Each operation runs
/// with a store of its own, so the certificate that its first session makes names the URI that the
/// operation presented. Catches an operation that keeps its identity and trust in the temporary
/// folder, which a restart may empty, and one that presents another URI than its certificate
/// names, which a server may refuse (OPC UA Part 4 §5.6.2, `Bad_CertificateUriInvalid`).
#[test]
fn every_client_operation_keeps_one_identity_in_its_projects_store() {
    use trust_runtime::opcua::{
        opcua_client_pki_dir, read_opcua_client_point_values, write_opcua_client_point_values,
        OpcUaClientAuthConfig, OpcUaClientConnectionConfig, OpcUaClientPointAccess,
        OpcUaClientPointConfig,
    };
    let mut server = start_fixture_server("secure-anonymous");
    let target = serde_json::json!({
        "endpoint_url": server.endpoint_url(),
        "security_policy": "basic256sha256",
        "security_mode": "sign_and_encrypt",
        "auth": "anonymous",
        "trust_server_certificate": true,
    });

    let project = temp_runtime_root("client-store-test");
    let tested =
        trust_runtime::control::offline_comm_test_json(&project, "opcua_client", target.clone());
    assert_eq!(tested["ok"], serde_json::json!(true), "{tested}");
    assert_one_identity_in_the_projects_store(&project, "comm.test");

    let project = temp_runtime_root("client-store-browse");
    let browsed = trust_runtime::control::offline_comm_browse_symbols_project_json(
        &project,
        serde_json::json!({ "protocol": "opcua_client", "kind": "nodes", "target": target }),
    )
    .expect("a browse request");
    assert!(browsed.get("error").is_none(), "{browsed}");
    assert!(
        !browsed["tree"].as_array().expect("a tree").is_empty(),
        "{browsed}"
    );
    assert_one_identity_in_the_projects_store(&project, "browse");

    let node = server
        .exposed_nodes()
        .iter()
        .find(|node| node.name == "counter")
        .expect("the counter node")
        .clone();
    let point = OpcUaClientPointConfig {
        var: node.name.clone(),
        node_id: node.node_id.clone(),
        data_type: node.data_type,
        access: OpcUaClientPointAccess::Read,
    };
    let connection = OpcUaClientConnectionConfig {
        name: "store".into(),
        endpoint_url: server.endpoint_url().to_string(),
        security: server.security_profile(),
        auth: OpcUaClientAuthConfig::Anonymous,
        trust_server_certificate: true,
        poll_interval_ms: 250,
        timeout_ms: 2_000,
        points: vec![point.clone()],
    };

    let project = temp_runtime_root("client-store-read");
    let read = read_opcua_client_point_values(
        &opcua_client_pki_dir(Some(&project)),
        &connection,
        std::slice::from_ref(&point),
    )
    .expect("read the counter");
    assert_eq!(
        read,
        vec![(node.name.clone(), trust_runtime::value::Value::DInt(42))]
    );
    assert_one_identity_in_the_projects_store(&project, "read");

    // The server publishes its variables read-only, so the write's session opens and the write
    // itself is refused.
    let project = temp_runtime_root("client-store-write");
    let refused = write_opcua_client_point_values(
        &opcua_client_pki_dir(Some(&project)),
        &connection,
        &[(point, trust_runtime::value::Value::DInt(7))],
    )
    .expect_err("the server's variables are read-only");
    assert!(refused.to_string().contains("write returned"), "{refused}");
    assert_one_identity_in_the_projects_store(&project, "write");

    let project = temp_runtime_root("client-store-worker");
    let (_bridge, _worker) = steady_client(&server, 250, 2_000, &project);
    assert_one_identity_in_the_projects_store(&project, "a connection's worker");

    server.stop();
}
