//! Specification 11, §6.9.7: a runtime admits a POST from another computer only with its own
//! `Origin`. Every request that one runtime posts to another names the address it posts to in
//! `Host` and in `Origin`, as the other runtime's own pages do. That holds for Runtime Cloud's
//! dispatch, control proxy and I/O configuration proxy, for the control proxy and for the
//! discovery probe, so each is admitted across computers. The tests run on one computer, where the
//! rules admit a loopback peer without an `Origin`, so each test captures the request it sends.
//! Checklist G419e: the dispatch, both control proxies and the probe sent no `Origin`, so another
//! computer's runtime refused them with 403 `missing Origin header`.

use super::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Instant;

/// The head of one HTTP request: its request line and headers, after reading its declared body.
/// `None` for a connection that ends before its headers, as Runtime Cloud's presence probe does:
/// it connects to a runtime's web port and sends nothing (specification 11, "Runtime cloud
/// presence").
fn read_request(stream: &mut TcpStream) -> Option<String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    let mut request = Vec::new();
    let mut chunk = [0_u8; 1024];
    let head_end = loop {
        if let Some(end) = request.windows(4).position(|window| window == b"\r\n\r\n") {
            break end;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(read) => request.extend_from_slice(&chunk[..read]),
        }
    };
    let head = String::from_utf8_lossy(&request[..head_end]).into_owned();
    let length: usize = header_values(&head, "Content-Length")
        .first()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    // Read the body before answering, so that Windows does not reset the connection.
    while request.len() < head_end + 4 + length {
        let read = stream.read(&mut chunk).expect("read the body");
        assert!(read > 0, "the request ended before its body");
        request.extend_from_slice(&chunk[..read]);
    }
    Some(head)
}

/// The values of the header `name` in a request head, whose names compare without regard to case.
fn header_values(head: &str, name: &str) -> Vec<String> {
    head.lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .filter(|(header, _)| header.trim().eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_string())
        .collect()
}

/// A stand-in for another runtime at `http://127.0.0.1:<port>`, whose thread keeps its listener.
struct OtherRuntime {
    port: u16,
    /// The head of the first POST that it receives, or `None` after 20 s.
    post: thread::JoinHandle<Option<String>>,
}

/// Starts an [`OtherRuntime`]: it answers every request with `answer` until a POST comes, and skips
/// a connection that sends no request.
fn other_runtime(answer: &'static str) -> OtherRuntime {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the other runtime");
    let port = listener.local_addr().expect("its address").port();
    listener.set_nonblocking(true).expect("non-blocking accept");
    let join = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let mut stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(error) => panic!("accept: {error}"),
            };
            stream.set_nonblocking(false).expect("blocking stream");
            let Some(head) = read_request(&mut stream) else {
                continue;
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{answer}",
                answer.len()
            );
            stream.write_all(response.as_bytes()).expect("answer");
            if head.starts_with("POST ") {
                return Some(head);
            }
        }
        None
    });
    OtherRuntime { port, post: join }
}

/// A runtime whose discovery knows the other runtime, `runtime-b`, at `127.0.0.1:<port>`.
fn runtime_that_discovered(name: &str, port: u16) -> (PathBuf, String) {
    let project = make_project(name);
    let discovery = Arc::new(DiscoveryState::new());
    discovery.replace_entries(vec![DiscoveryEntry {
        id: SmolStr::new("runtime-b"),
        name: SmolStr::new("runtime-b"),
        addresses: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        web_port: Some(port),
        web_tls: false,
        mesh_port: None,
        control: None,
        host_group: None,
        site: None,
        last_seen_ns: now_ns(),
    }]);
    let state = control_state_named(source_fixture(), "runtime-a");
    let base = start_test_server_with_discovery(state, project.clone(), Some(discovery));
    (project, base)
}

/// Sends `body` to `route` of the runtime at `base`, whatever it answers.
fn post(base: &str, route: &str, body: &Value) {
    let _ = ureq::post(&format!("{base}{route}"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("Content-Type", "application/json")
        .send(body.to_string().as_str())
        .unwrap_or_else(|error| panic!("POST {route}: {error}"));
}

/// The request that reached the other runtime at `port` asks for `path`, with one `Host` and one
/// `Origin`, both naming `http://127.0.0.1:<port>`, which that runtime's rules compare.
fn assert_names_the_other_runtime(head: Option<String>, path: &str, port: u16, client: &str) {
    let head = head.unwrap_or_else(|| panic!("{client}: no POST reached the other runtime"));
    assert!(
        head.starts_with(&format!("POST {path} ")),
        "{client}: the request line: {head}"
    );
    assert_eq!(
        (header_values(&head, "Host"), header_values(&head, "Origin")),
        (
            vec![format!("127.0.0.1:{port}")],
            vec![format!("http://127.0.0.1:{port}")]
        ),
        "{client}: {head}"
    );
}

/// Runtime Cloud's dispatch of a status read to `runtime-b`. Catches a dispatch that posts with no
/// `Origin`, as it did (G419e).
#[test]
fn runtime_cloud_dispatch_names_the_other_runtime_in_host_and_origin() {
    let other = other_runtime(r#"{"ok":true,"result":{"plc_name":"runtime-b"}}"#);
    let (project, base) = runtime_that_discovered("peer-origin-dispatch", other.port);
    post(
        &base,
        "/api/runtime-cloud/actions/dispatch",
        &json!({
            "api_version": "1.0",
            "request_id": "req-peer-origin-dispatch",
            "connected_via": "runtime-a",
            "target_runtimes": ["runtime-b"],
            "actor": "spiffe://trust/default-site/operator-1",
            "action_type": "status_read",
            "dry_run": false,
            "payload": {}
        }),
    );
    let head = other.post.join().expect("the other runtime");
    let _ = std::fs::remove_dir_all(&project);
    assert_names_the_other_runtime(head, "/api/control", other.port, "dispatch");
}

/// Runtime Cloud's control proxy to `runtime-b`. Catches a proxy that posts with no `Origin`.
#[test]
fn runtime_cloud_control_proxy_names_the_other_runtime_in_host_and_origin() {
    let other = other_runtime(r#"{"ok":true,"result":{"plc_name":"runtime-b"}}"#);
    let (project, base) = runtime_that_discovered("peer-origin-control-proxy", other.port);
    post(
        &base,
        "/api/runtime-cloud/control/proxy",
        &json!({
            "api_version": "1.0",
            "actor": "spiffe://trust/default-site/operator-1",
            "target_runtime": "runtime-b",
            "control_request": { "type": "status", "request_id": "req-peer-origin-proxy" }
        }),
    );
    let head = other.post.join().expect("the other runtime");
    let _ = std::fs::remove_dir_all(&project);
    assert_names_the_other_runtime(
        head,
        "/api/control",
        other.port,
        "Runtime Cloud control proxy",
    );
}

/// Runtime Cloud's I/O configuration proxy, which saves `runtime-b`'s I/O configuration. Catches a
/// proxy that posts with no `Origin`, which the I/O configuration's rules would refuse from
/// another computer.
#[test]
fn runtime_cloud_io_config_proxy_names_the_other_runtime_in_host_and_origin() {
    let other = other_runtime(r#"{"ok":true,"message":"I/O config saved"}"#);
    let (project, base) = runtime_that_discovered("peer-origin-io-proxy", other.port);
    post(
        &base,
        "/api/runtime-cloud/io/config",
        &json!({
            "api_version": "1.0",
            "actor": "spiffe://trust/default-site/engineer-1",
            "target_runtime": "runtime-b",
            "drivers": [{
                "name": "mqtt",
                "params": {
                    "broker": "127.0.0.1:1883",
                    "topic_in": "trust/io/in",
                    "topic_out": "trust/io/out"
                }
            }]
        }),
    );
    let head = other.post.join().expect("the other runtime");
    let _ = std::fs::remove_dir_all(&project);
    assert_names_the_other_runtime(
        head,
        "/api/io/config",
        other.port,
        "I/O configuration proxy",
    );
}

/// The control proxy, which takes the other runtime's address in its body, as the IDE's deploy
/// does. Catches a proxy that stops naming it.
#[test]
fn control_proxy_names_the_other_runtime_in_host_and_origin() {
    let other = other_runtime(r#"{"ok":true,"result":{"proxied":true}}"#);
    let project = make_project("peer-origin-control");
    let base = start_test_server(control_state(source_fixture()), project.clone());
    post(
        &base,
        "/api/control/proxy",
        &json!({
            "target": format!("http://127.0.0.1:{}", other.port),
            "control_request": { "id": 1, "type": "status" }
        }),
    );
    let head = other.post.join().expect("the other runtime");
    let _ = std::fs::remove_dir_all(&project);
    assert_names_the_other_runtime(head, "/api/control", other.port, "control proxy");
}

/// The discovery probe, which asks the runtime at an address for its status. Catches a probe that
/// posts with no `Origin`, as it did (G419e).
#[test]
fn discovery_probe_names_the_other_runtime_in_host_and_origin() {
    let other = other_runtime(r#"{"ok":true,"result":{"plc_name":"runtime-b"}}"#);
    let project = make_project("peer-origin-probe");
    let base = start_test_server(control_state(source_fixture()), project.clone());
    post(
        &base,
        "/api/probe",
        &json!({ "url": format!("http://127.0.0.1:{}", other.port), "username": "", "password": "" }),
    );
    let head = other.post.join().expect("the other runtime");
    let _ = std::fs::remove_dir_all(&project);
    assert_names_the_other_runtime(head, "/api/control", other.port, "discovery probe");
}
