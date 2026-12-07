//! The web IDE's tasks run on the saved files (specification 11, "Unified Web IDE task contract"):
//! Build, Validate, Test and Deploy start no task while an open tab that the browser sends as
//! unsaved holds other text than its file. The comparison itself is tested beside it, in
//! `web/ide/task_sources/tests.rs`; these tests prove that each route takes the tabs.

use super::*;

/// `main.st` as `make_project` writes it.
const MAIN: &str = "PROGRAM Main\nVAR\nCounter : INT := 1;\nEND_VAR\nEND_PROGRAM\n";

/// The contract's refusal while the tab of `main.st` holds other text than the file.
const REFUSAL: &str = "1 open tab holds changes that are not saved: main.st; the task runs on the \
                       saved files, so save or undo them first";

/// An Editor session on the server at `base`.
fn editor_session(base: &str) -> String {
    let (status, body) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    assert_eq!(status, 200, "{body}");
    body["result"]["token"]
        .as_str()
        .expect("a session token")
        .to_string()
}

/// A runtime that never answers, and its web origin: a port that the test holds with a listener
/// that accepts nothing, so that no other program takes the port while a deployment may try it
/// (specification 22). Keep the listener until the test ends.
fn silent_runtime() -> (std::net::TcpListener, String) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("its address").port();
    (listener, format!("127.0.0.1:{port}"))
}

#[test]
fn each_task_starts_no_task_while_a_tab_holds_other_text_than_its_file() {
    // A save that failed left an edit of `main.st` in its tab only, and the browser sends the tab
    // with the request: Build, Validate, Test and Deploy are each refused with 409, the file named,
    // before a task starts. Wrong behaviour: a route that drops `unsaved` and runs its task on the
    // older saved file.
    let project = make_project("task-unsaved");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let editor = editor_session(&base);
    let headers = [("X-Trust-Ide-Session", editor.as_str())];
    let edited = json!([{ "path": "main.st", "content": "PROGRAM Main\nEND_PROGRAM\n" }]);
    let (_runtime, target) = silent_runtime();

    for (route, body) in [
        ("build", json!({ "unsaved": edited })),
        ("validate", json!({ "unsaved": edited })),
        ("test", json!({ "unsaved": edited })),
        ("deploy", json!({ "target": target, "unsaved": edited })),
    ] {
        let (status, answer) = request_json(
            "POST",
            &format!("{base}/api/ide/{route}"),
            Some(body),
            &headers,
        );
        assert_eq!(status, 409, "{route}: {answer}");
        assert_eq!(answer["error"], json!(REFUSAL), "{route}");
    }
    // The server numbers its tasks from 1: none was started.
    let (status, answer) =
        request_json("GET", &format!("{base}/api/ide/task?id=1"), None, &headers);
    assert_eq!(status, 404, "{answer}");
    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn a_deployment_starts_while_its_tab_holds_the_files_text() {
    // A tab that the browser still sends as unsaved, but whose text the file holds, stops nothing:
    // the deployment's task starts, and ends later because no runtime answers at its address.
    // Wrong behaviour: refusing every tab sent as unsaved, which no save could clear.
    let project = make_project("task-unsaved-same");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let editor = editor_session(&base);
    let headers = [("X-Trust-Ide-Session", editor.as_str())];
    let (_runtime, target) = silent_runtime();

    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/deploy"),
        Some(json!({
            "target": target,
            "unsaved": [{ "path": "main.st", "content": MAIN }],
        })),
        &headers,
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"]["kind"], json!("deploy"), "{answer}");
    assert_eq!(answer["result"]["job_id"], json!(1), "{answer}");
    let _ = std::fs::remove_dir_all(project);
}
