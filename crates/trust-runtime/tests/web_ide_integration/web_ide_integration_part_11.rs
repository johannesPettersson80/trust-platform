//! Specification 11, §6.9.7: in `local` authentication a client on the runtime's own computer is
//! Admin without a credential only when it names the runtime by an IP address or `localhost`. A
//! web page whose own name an attacker re-resolves to 127.0.0.1 (DNS rebinding) reaches the
//! runtime from loopback, and its browser sends the page's name as `Host` and the page's origin as
//! `Origin`, which match each other. The socket alone made such a page Admin, so it could open an
//! IDE session, read and change the project, and command the runtime (checklist G423).

use super::*;
use std::io::{Read, Write};
use std::net::TcpStream;

/// The status code of `POST <route>` with the JSON `body`, sent to the server at `base` as a
/// browser sends it from a page served under `host`: with that `Host` and that page's `Origin`.
fn post_from_page_under(base: &str, host: &str, route: &str, body: &str) -> u16 {
    let address = base.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).expect("connect to the runtime");
    let request = format!(
        "POST {route} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .expect("send the request");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("read the answer");
    answer
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no status line in {answer:?}"))
}

/// A page under a name that resolves to loopback gets neither an IDE session nor an answer to a
/// control request from a `local` runtime: 401, as an unauthenticated client. The same requests
/// under `127.0.0.1`, `localhost` and `[::1]` are answered. Catches local authentication that
/// trusts the socket alone.
#[test]
fn a_page_under_a_name_resolved_to_loopback_gets_nothing_from_a_local_runtime() {
    let project = make_project("dns-rebinding");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let port = base.rsplit(':').next().expect("the server's port");
    let answers: Vec<(String, u16, u16)> = ["attacker.example", "127.0.0.1", "localhost", "[::1]"]
        .into_iter()
        .map(|name| {
            let host = format!("{name}:{port}");
            let session =
                post_from_page_under(&base, &host, "/api/ide/session", r#"{"role":"editor"}"#);
            let control =
                post_from_page_under(&base, &host, "/api/control", r#"{"id":1,"type":"status"}"#);
            (name.to_string(), session, control)
        })
        .collect();
    let _ = std::fs::remove_dir_all(project);
    let expected: Vec<(String, u16, u16)> = [
        ("attacker.example", 401, 401),
        ("127.0.0.1", 200, 200),
        ("localhost", 200, 200),
        ("[::1]", 200, 200),
    ]
    .into_iter()
    .map(|(name, session, control)| (name.to_string(), session, control))
    .collect();
    assert_eq!(answers, expected);
}

/// The status and JSON answer of `GET <route>` sent to the server at `base` with `host` as `Host`,
/// as a browser on the runtime's own computer sends it when it opens the runtime under that name.
fn get_under(base: &str, host: &str, route: &str) -> (u16, Value) {
    let address = base.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).expect("connect to the runtime");
    let request = format!("GET {route} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .expect("send the request");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("read the answer");
    let status = answer
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no status line in {answer:?}"));
    let body = answer.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    (status, serde_json::from_str(body).unwrap_or(Value::Null))
}

/// A browser on the runtime's own computer that opens a `local` runtime by the computer's name, as
/// Debian, Ubuntu and Raspberry Pi OS resolve it to 127.0.1.1, is told what to do (specification
/// 11, §6.9.7; checklist G425). The IDE's first request and the HMI's page are refused with 401,
/// the stable `unauthorized` and the hint that the specification gives; under `localhost` the
/// IDE's first request is answered (200). Wrong behaviour caught: the bare 401 after G423, which
/// left the user with no way to tell why the runtime that worked under its name no longer did.
#[test]
fn a_browser_that_opens_a_local_runtime_by_its_computers_name_is_told_what_to_do() {
    let project = make_project("local-refusal-hint");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let port = base.rsplit(':').next().expect("the server's port");
    let by_name = format!("raspberrypi:{port}");
    let by_localhost = format!("localhost:{port}");
    let routes = ["/api/ide/capabilities", "/api/hmi/page"];
    let refused: Vec<_> = routes
        .iter()
        .map(|route| get_under(&base, &by_name, route))
        .collect();
    let (answered, capabilities) = get_under(&base, &by_localhost, "/api/ide/capabilities");
    let _ = std::fs::remove_dir_all(project);
    let refusal = json!({
        "ok": false,
        "error": "unauthorized",
        "hint": "local authentication admits only a browser or program on the runtime's own \
                 computer that opens it as localhost or 127.0.0.1 with the same port; to open it \
                 under another name or from another computer, set auth = \"token\" under \
                 [runtime.web] in runtime.toml"
    });
    assert_eq!(refused, vec![(401, refusal.clone()), (401, refusal)]);
    assert_eq!(answered, 200, "under localhost: {capabilities}");
}
