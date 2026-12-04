//! Specification 11, runtime discovery: the probe takes the POST admission rules of §6.9.7 and
//! probes only a runtime's web origin. Before checklist G427 it took neither, so another site's
//! page could make a runtime in the default `local` authentication post to its own routes: the
//! probe sent its request to the URL's path, and the request drops a fragment, such as the `#` of
//! `http://127.0.0.1:8080/api/setup/apply#`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::*;

const JSON: (&str, &str) = ("Content-Type", "application/json");
const TEXT: (&str, &str) = ("Content-Type", "text/plain");
/// The `Origin` that a browser sends with a request of another site's page.
const FOREIGN_ORIGIN: (&str, &str) = ("Origin", "http://attacker.example");
/// What the other runtime answers to every request: a running status.
const STATUS: &str = r#"{"ok":true,"result":{"plc_name":"plc-b","state":"running"}}"#;

/// A runtime in the default `local` authentication on a project folder of its own, which its setup
/// route would write `runtime.toml` into, and the URL of its web server.
fn local_runtime(name: &str) -> (PathBuf, String) {
    let project = trust_test_support::unique_temp_path(&format!("trust-runtime-probe-{name}"));
    std::fs::create_dir_all(project.join("src")).expect("create the project folder");
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Local,
        tls: false,
        hmi: Default::default(),
    };
    let server = start_web_server(
        &config,
        control_state("PROGRAM Main\nEND_PROGRAM\n"),
        None,
        None,
        Some(project.clone()),
        None,
    )
    .expect("start web server");
    (project, format!("http://{}", server.listen))
}

/// The status and JSON answer of `POST /api/probe` with `headers` and the body `text`; an answer
/// that is not JSON is `Value::Null`.
fn probe(base: &str, headers: &[(&str, &str)], text: &str) -> (u16, Value) {
    let mut request = ureq::post(&format!("{base}/api/probe"))
        .config()
        .http_status_as_error(false)
        .build();
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.send(text).expect("web response");
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    (status, serde_json::from_str(&body).unwrap_or(Value::Null))
}

/// The probe's body for `url`.
fn probe_body(url: &str) -> String {
    json!({ "url": url }).to_string()
}

/// Whether `path` exists within `timeout`.
fn appears_within(path: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while !path.exists() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// A stand-in for another runtime at `http://127.0.0.1:<port>`, whose thread keeps its listener,
/// answers every request with [`STATUS`] and reports the request line of each.
struct OtherRuntime {
    port: u16,
    requests: mpsc::Receiver<String>,
}

/// Starts an [`OtherRuntime`].
fn other_runtime() -> OtherRuntime {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the other runtime");
    let port = listener.local_addr().expect("its address").port();
    let (sender, requests) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let Some(request_line) = read_request(&stream) else {
                continue;
            };
            // The line is reported before the answer, so the probe's answer comes after it.
            if sender.send(request_line).is_err() {
                return;
            }
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{STATUS}",
                STATUS.len()
            );
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    OtherRuntime { port, requests }
}

/// The request line of the request on `stream`, read with its headers and body, or `None` for a
/// connection that sends no request.
fn read_request(stream: &TcpStream) -> Option<String> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).ok()? == 0 {
        return None;
    }
    let mut length = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(request_line.trim_end().to_string())
}

/// Another site's page cannot make the runtime probe itself. The page sends what it can send
/// without asking the runtime first, a `text/plain` body, and JSON, which only a granted preflight
/// would let it send, each with its own `Origin`, and names the runtime's own setup route with a
/// fragment that the request drops: `<runtime>/api/setup/apply#`. Worked from §6.9.7, which the
/// probe takes: the `text/plain` body is refused with 415 and `contract_violation`, the JSON with
/// 403 and `permission_denied`, and setup writes no `runtime.toml`. Wrong behaviour caught: the
/// probe as it was, which read any body as JSON with no rules and posted its `status` request to
/// `/api/setup/apply`, which applied setup with its defaults (G427).
#[test]
fn another_sites_page_cannot_turn_the_probe_on_the_runtime_itself() {
    let (project, base) = local_runtime("foreign-page");
    let body = probe_body(&format!("{base}/api/setup/apply#"));
    let answers = [
        probe(&base, &[TEXT, FOREIGN_ORIGIN], &body),
        probe(&base, &[JSON, FOREIGN_ORIGIN], &body),
    ];
    let runtime_toml = project.join("runtime.toml");
    // A probe that ran posted to the setup route, which may write after the probe answered.
    let set_up = if answers
        .iter()
        .all(|(status, _)| matches!(status, 403 | 415))
    {
        runtime_toml.exists()
    } else {
        appears_within(&runtime_toml, Duration::from_secs(5))
    };
    let _ = std::fs::remove_dir_all(&project);
    let [(text, text_answer), (json, json_answer)] = answers;
    assert_eq!(
        (text, text_answer["denial_code"].as_str(), set_up),
        (415, Some("contract_violation"), false),
        "a text body from another site's page: {text_answer}"
    );
    assert_eq!(
        (json, json_answer["denial_code"].as_str()),
        (403, Some("permission_denied")),
        "JSON from another site's page: {json_answer}"
    );
}

/// The probe takes a runtime's web origin and nothing more. From the runtime's own page, with JSON,
/// each URL that names a path, a query, a fragment or user-info is refused with 400 and
/// `{"ok": false, "error": "invalid url"}`, and nothing is sent: the other runtime receives no
/// request, and this runtime's setup writes no `runtime.toml`. Wrong behaviour caught: a probe that
/// posts to the URL's path, as it did, or that cuts the path off and probes anyway.
#[test]
fn the_probe_refuses_a_url_with_more_than_a_runtimes_origin() {
    let (project, base) = local_runtime("url-rule");
    let other = other_runtime();
    let origin = format!("http://127.0.0.1:{}", other.port);
    let own_page = [JSON, ("Origin", base.as_str())];
    let urls = [
        format!("{origin}/api/control#"),
        format!("{origin}/api/rollback"),
        format!("{origin}?probe=1"),
        format!("{origin}#"),
        format!("http://plant:secret@127.0.0.1:{}", other.port),
        format!("{base}/api/setup/apply#"),
    ];
    let answers: Vec<_> = urls
        .iter()
        .map(|url| (url, probe(&base, &own_page, &probe_body(url))))
        .collect();
    let sent: Vec<String> = other.requests.try_iter().collect();
    let set_up = project.join("runtime.toml").exists();
    let _ = std::fs::remove_dir_all(&project);
    for (url, (status, answer)) in answers {
        assert_eq!(
            (status, answer),
            (400, json!({ "ok": false, "error": "invalid url" })),
            "{url}"
        );
    }
    assert_eq!(
        sent,
        Vec::<String>::new(),
        "the other runtime got a request"
    );
    assert!(!set_up, "the probe applied this runtime's setup");
}

/// The runtime's own page, with its own `Origin`, and a program on the same computer, which sends
/// none, probe a runtime by its web origin, with or without a terminal slash: each probe sends one
/// `status` request to `/api/control` of that runtime and answers its name and state, as
/// specification 11 projects them. Wrong behaviour caught: rules that refuse the web IDE's own
/// probe or a program on loopback, or an origin rule that refuses the slash a user types.
#[test]
fn the_runtimes_own_page_and_a_program_probe_a_runtime_by_its_origin() {
    let (project, base) = local_runtime("own-page");
    let other = other_runtime();
    let origin = format!("http://127.0.0.1:{}", other.port);
    let own_page = ("Origin", base.as_str());
    let answers = [
        probe(&base, &[JSON, own_page], &probe_body(&origin)),
        probe(&base, &[JSON, own_page], &probe_body(&format!("{origin}/"))),
        probe(&base, &[JSON], &probe_body(&origin)),
    ];
    let sent: Vec<String> = other.requests.try_iter().collect();
    let _ = std::fs::remove_dir_all(&project);
    for (status, answer) in answers {
        assert_eq!(
            (status, &answer),
            (
                200,
                &json!({ "ok": true, "name": "plc-b", "state": "running" })
            ),
            "{answer}"
        );
    }
    assert_eq!(sent, vec!["POST /api/control HTTP/1.1"; 3]);
}
