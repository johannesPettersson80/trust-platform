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
