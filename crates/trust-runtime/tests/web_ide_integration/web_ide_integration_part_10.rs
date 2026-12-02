//! The web IDE's deploy route (specification 11, "Unified Web IDE deploy contract"): who may start
//! a deployment, one deployment at a time, and the standalone IDE server, which runs no program to
//! deploy to. The deployments themselves run against the real runtime, in
//! `computer_stopped_keeps_runtime_up`.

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
fn a_second_deployment_is_refused_while_one_runs() {
    // The IDE server runs one deployment at a time: a request while one runs is refused with 409,
    // naming the running task, and starts nothing; once it has ended, a deployment starts again.
    // Wrong behaviour: two deployments whose steps interleave, so that one user's program is
    // stopped, replaced and restarted by the other's.
    //
    // The first deployment goes to a runtime that takes the connection and does not answer, so its
    // first step waits, up to its 5-second timeout, while the second request comes. The listener
    // lives to the end of the test, so that its port stays this test's.
    let silent =
        std::net::TcpListener::bind("127.0.0.1:0").expect("bind a runtime that never answers");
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
