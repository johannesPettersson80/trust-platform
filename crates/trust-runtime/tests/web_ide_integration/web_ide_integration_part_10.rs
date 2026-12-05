//! The web IDE's deploy route (specification 11, "Unified Web IDE deploy contract"): who may start
//! a deployment, one deployment at a time, the standalone IDE server, which runs no program to
//! deploy to, and the other runtime's address, which the deployment and the Online panel's control
//! proxy take only as a web origin. The deployments themselves run against the real runtime, in
//! `computer_stopped_keeps_runtime_up`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;

use super::*;

/// A session of `role` on the server at `base`, opened with `headers`.
fn session(base: &str, role: &str, headers: &[(&str, &str)]) -> String {
    let (status, body) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": role })),
        headers,
    );
    assert_eq!(status, 200, "{body}");
    body["result"]["token"]
        .as_str()
        .expect("a session token")
        .to_string()
}

/// The standalone IDE server of `trust-runtime ide serve` for `project_root`.
fn start_standalone_ide_server(state: Arc<ControlState>, project_root: PathBuf) -> String {
    let config = WebConfig {
        enabled: true,
        listen: SmolStr::new("127.0.0.1:0"),
        auth: WebAuthMode::Local,
        tls: false,
        hmi: Default::default(),
    };
    let server = trust_runtime::web::start_web_server_with_mode(
        &config,
        state,
        Some(Arc::new(trust_runtime::discovery::DiscoveryState::new())),
        None,
        Some(project_root),
        None,
        trust_runtime::web::WebServerMode::StandaloneIde,
    )
    .expect("start the standalone IDE server");
    let base = format!("http://{}", server.listen);
    wait_for_server(&base);
    base
}

#[test]
fn a_deployment_needs_the_admin_access_and_an_editor_session() {
    // The route needs the web interface's Admin access, as `POST /api/deploy` does, and an Editor
    // session. Wrong behaviour: a client without the access token, without a session or with a
    // Viewer session starting a deployment, which stops the runtime's program.
    let project = make_project("deploy-access");
    let state = control_state(source_fixture(), ControlMode::Debug, Some("secret-token"));
    let base = start_test_server(state, project.clone(), WebAuthMode::Token);
    let url = format!("{base}/api/ide/deploy");
    let body = json!({ "target": null });

    let (status, answer) = request_json("POST", &url, Some(body.clone()), &[]);
    assert_eq!(status, 401, "{answer}");
    assert_eq!(answer["error"], json!("unauthorized"));

    let token = ("X-Trust-Token", "secret-token");
    let (status, answer) = request_json("POST", &url, Some(body.clone()), &[token]);
    assert_eq!(status, 401, "{answer}");
    assert_eq!(answer["error"], json!("missing X-Trust-Ide-Session"));

    let viewer = session(&base, "viewer", &[token]);
    let (status, answer) = request_json(
        "POST",
        &url,
        Some(body),
        &[token, ("X-Trust-Ide-Session", viewer.as_str())],
    );
    assert_eq!(status, 403, "{answer}");
    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn the_standalone_ide_server_refuses_a_deployment_to_itself() {
    // `trust-runtime ide serve` runs no program, so a deployment to the server itself is refused
    // with 409 before a task starts. Wrong behaviour: a task that builds the project and installs
    // it into the folder of a server that cannot run it.
    let project = make_project("deploy-standalone");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_standalone_ide_server(state, project.clone());
    let editor = session(&base, "editor", &[]);
    let headers = [("X-Trust-Ide-Session", editor.as_str())];

    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/deploy"),
        Some(json!({ "target": null })),
        &headers,
    );
    assert_eq!(status, 409, "{answer}");
    assert_eq!(
        answer["error"],
        json!("this IDE server runs no program: connect the Online panel to a runtime to deploy to it")
    );
    // The server numbers its tasks from 1: no task was started.
    let (status, answer) =
        request_json("GET", &format!("{base}/api/ide/task?id=1"), None, &headers);
    assert_eq!(status, 404, "{answer}");
    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn a_deployment_whose_accept_broken_bindings_is_not_true_or_false_is_refused() {
    // Specification 11, "Unified Web IDE deploy contract": `accept_broken_bindings` is `true` or
    // `false`, and any other value is refused with 400 before a task starts. Wrong behaviour: a
    // value such as "yes" taken for an acceptance, or for none, so that a client's mistake decides
    // whether bindings of the runtime's HMI may break.
    let project = make_project("deploy-accept-value");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_standalone_ide_server(state, project.clone());
    let editor = session(&base, "editor", &[]);
    let headers = [("X-Trust-Ide-Session", editor.as_str())];

    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/deploy"),
        Some(json!({ "target": null, "accept_broken_bindings": "yes" })),
        &headers,
    );
    assert_eq!(status, 400, "{answer}");
    assert_eq!(answer["ok"], json!(false), "{answer}");
    // The server numbers its tasks from 1: no task was started.
    let (status, answer) =
        request_json("GET", &format!("{base}/api/ide/task?id=1"), None, &headers);
    assert_eq!(status, 404, "{answer}");
    let _ = std::fs::remove_dir_all(project);
}

/// A stand-in for another runtime at `http://127.0.0.1:<port>`, whose thread keeps its listener,
/// answers every request with a running status and reports the request line of each.
struct OtherRuntime {
    port: u16,
    requests: mpsc::Receiver<String>,
}

/// Starts an [`OtherRuntime`].
fn other_runtime() -> OtherRuntime {
    const STATUS: &str = r#"{"ok":true,"result":{"plc_name":"plc-b","state":"running"}}"#;
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the other runtime");
    let port = listener.local_addr().expect("its address").port();
    let (sender, requests) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let Some(request_line) = read_request(&stream) else {
                continue;
            };
            // The line is reported before the answer, so the proxy's answer comes after it.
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

/// Targets that name more than a runtime's web origin, `http://127.0.0.1:<port>` of the other
/// runtime at `origin` or this runtime at `base`: a path, a query, a fragment, user-info, a path
/// after `host:port`, and this runtime's own setup route behind a fragment that the request drops.
fn targets_beyond_an_origin(origin: &str, base: &str) -> Vec<String> {
    let host_port = origin.trim_start_matches("http://");
    vec![
        format!("{origin}/api/control#"),
        format!("{origin}/api/rollback"),
        format!("{origin}?probe=1"),
        format!("{origin}#"),
        format!("http://plant:secret@{host_port}"),
        format!("{host_port}/api/rollback"),
        format!("{base}/api/setup/apply#"),
    ]
}

#[test]
fn the_control_proxy_takes_only_a_runtimes_web_origin() {
    // Specification 11, "Unified Web IDE deploy contract": `/api/control/proxy` takes the other
    // runtime's web origin, `host:port` or an `http(s)://` URL of a host and a port with at most one
    // terminal slash. Each target in `targets_beyond_an_origin` is refused with 400 and
    // `{"ok": false, "error": "invalid target"}`, the other runtime receives nothing and this
    // runtime's setup writes no `runtime.toml`; `host:port` and the origin with a slash each send
    // the control request to that runtime's `/api/control`. Wrong behaviour caught: the proxy as it
    // was (G427b), which appended `/api/control` to the target as given and so posted to the
    // target's path, to `/` behind a fragment, or to this runtime's setup.
    let project = make_project("proxy-target");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let other = other_runtime();
    let origin = format!("http://127.0.0.1:{}", other.port);
    let proxy = |target: &str| {
        request_json(
            "POST",
            &format!("{base}/api/control/proxy"),
            Some(json!({ "target": target, "control_request": { "id": 1, "type": "status" } })),
            &[],
        )
    };
    let refused: Vec<_> = targets_beyond_an_origin(&origin, &base)
        .into_iter()
        .map(|target| {
            let answer = proxy(&target);
            (target, answer)
        })
        .collect();
    let sent_for_refused: Vec<String> = other.requests.try_iter().collect();
    let set_up = project.join("runtime.toml").exists();
    let admitted = [
        proxy(&format!("127.0.0.1:{}", other.port)).0,
        proxy(&format!("{origin}/")).0,
    ];
    let sent_for_admitted: Vec<String> = other.requests.try_iter().collect();
    let _ = std::fs::remove_dir_all(&project);
    for (target, answer) in refused {
        assert_eq!(
            answer,
            (400, json!({ "ok": false, "error": "invalid target" })),
            "{target}"
        );
    }
    assert_eq!(
        (sent_for_refused, set_up),
        (Vec::<String>::new(), false),
        "requests sent for refused targets, and whether setup wrote runtime.toml"
    );
    assert_eq!(admitted, [200, 200]);
    assert_eq!(sent_for_admitted, vec!["POST /api/control HTTP/1.1"; 2]);
}

#[test]
fn a_deployment_to_another_runtime_takes_only_its_web_origin() {
    // Specification 11, "Unified Web IDE deploy contract": the deployment's `target` is the other
    // runtime's web origin, as the control proxy's is. Each target in `targets_beyond_an_origin`
    // is refused with 400 and `{"ok": false, "error": "invalid target"}` before a task starts: the
    // server, which numbers its tasks from 1, has no task 1, and the other runtime receives
    // nothing. Wrong behaviour caught: the deployment as it was (G427b), which started a task that
    // posted to the target's path.
    let project = make_project("deploy-target");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let editor = session(&base, "editor", &[]);
    let headers = [("X-Trust-Ide-Session", editor.as_str())];
    let other = other_runtime();
    let origin = format!("http://127.0.0.1:{}", other.port);
    let answers: Vec<_> = targets_beyond_an_origin(&origin, &base)
        .into_iter()
        .map(|target| {
            let answer = request_json(
                "POST",
                &format!("{base}/api/ide/deploy"),
                Some(json!({ "target": target })),
                &headers,
            );
            (target, answer)
        })
        .collect();
    let (task, _) = request_json("GET", &format!("{base}/api/ide/task?id=1"), None, &headers);
    let sent: Vec<String> = other.requests.try_iter().collect();
    let _ = std::fs::remove_dir_all(&project);
    for (target, answer) in answers {
        assert_eq!(
            answer,
            (400, json!({ "ok": false, "error": "invalid target" })),
            "{target}"
        );
    }
    assert_eq!(
        (task, sent),
        (404, Vec::<String>::new()),
        "task 1's status, and the requests the other runtime received"
    );
}

#[test]
fn a_second_deployment_is_refused_while_one_runs() {
    // The IDE server runs one deployment at a time: a request while one runs is refused with 409,
    // naming the running task, and starts nothing; once it has ended, a deployment starts again.
    // Wrong behaviour: two deployments whose steps interleave, so that one user's program is
    // stopped, replaced and restarted by the other's.
    //
    // The first deployment goes to a runtime that takes the connection and does not answer, so its
    // first step waits, up to its 5-second timeout, while the second request comes. The listener
    // lives to the end of the test, so that its port stays this test's.
    let silent = TcpListener::bind("127.0.0.1:0").expect("bind a runtime that never answers");
    let target = format!(
        "127.0.0.1:{}",
        silent.local_addr().expect("its address").port()
    );
    let project = make_project("deploy-one-at-a-time");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let editor = session(&base, "editor", &[]);
    let headers = [("X-Trust-Ide-Session", editor.as_str())];
    let url = format!("{base}/api/ide/deploy");
    let body = json!({ "target": target });

    let (status, first) = request_json("POST", &url, Some(body.clone()), &headers);
    assert_eq!(status, 200, "{first}");
    let first_id = first["result"]["job_id"]
        .as_u64()
        .expect("the task's number");
    let (status, second) = request_json("POST", &url, Some(body.clone()), &headers);
    assert_eq!(status, 409, "{second}");
    assert_eq!(
        second["error"],
        json!(format!(
            "deployment #{first_id} is running: deploy again when it has ended"
        ))
    );
    let (status, _) = request_json(
        "GET",
        &format!("{base}/api/ide/task?id={}", first_id + 1),
        None,
        &headers,
    );
    assert_eq!(status, 404, "the refused request started a task");

    // Closing the first deployment's connection unanswered ends it; then a new one starts.
    let (connection, _) = silent.accept().expect("the first deployment's connection");
    drop(connection);
    let ended = (0..200).any(|_| {
        let (_, task) = request_json(
            "GET",
            &format!("{base}/api/ide/task?id={first_id}"),
            None,
            &headers,
        );
        let done = task["result"]["status"] == json!("completed");
        if !done {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        done
    });
    assert!(ended, "the first deployment did not end");
    let (status, third) = request_json("POST", &url, Some(body), &headers);
    assert_eq!(status, 200, "{third}");
    assert_eq!(third["result"]["job_id"], json!(first_id + 1));
    let _ = std::fs::remove_dir_all(project);
}
