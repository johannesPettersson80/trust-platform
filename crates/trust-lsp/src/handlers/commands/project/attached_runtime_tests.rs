//! The runtime that a debug session attached to (specification 25 §6.8).

use super::*;

/// A workspace folder's path on this platform.
#[cfg(windows)]
const FOLDER: &str = r"C:\workspace";
/// A workspace folder's path on this platform.
#[cfg(not(windows))]
const FOLDER: &str = "/workspace";

/// The endpoint kept for the document `name` of [`FOLDER`].
fn attached_for(state: &ServerState, name: &str) -> Option<String> {
    state
        .simulator_controls()
        .attached()
        .for_document(&std::path::Path::new(FOLDER).join(name))
        .map(|runtime| runtime.endpoint)
}

#[test]
fn a_session_s_endpoint_is_kept_for_its_folder_until_the_session_ends() {
    // Specification 25 §6.8: the extension names the session's folder and the endpoint it
    // attached to, trimmed here, and the folder with `endpoint: null` when the session ends.
    // Catches an endpoint kept past its session's end, one kept for a document outside the
    // folder, and the answer of a command that records nothing.
    let state = ServerState::new();
    let answered = answer(
        &state,
        json!({ "folder": FOLDER, "session": "s1", "endpoint": " tcp://127.0.0.1:43210 " }),
    )
    .expect("answer");
    assert_eq!(answered, json!({ "ok": true }));
    assert_eq!(
        attached_for(&state, "main.st"),
        Some("tcp://127.0.0.1:43210".to_owned())
    );
    let elsewhere = if cfg!(windows) {
        r"D:\other\main.st"
    } else {
        "/other/main.st"
    };
    assert_eq!(
        state
            .simulator_controls()
            .attached()
            .for_document(std::path::Path::new(elsewhere)),
        None
    );
    answer(
        &state,
        json!({ "folder": FOLDER, "session": "s1", "endpoint": null }),
    )
    .expect("answer");
    assert_eq!(attached_for(&state, "main.st"), None);
}

#[test]
fn an_endpoint_that_is_not_a_control_endpoint_is_refused() {
    // Specification 11 §6.8.0a and 6.8.0b: a control endpoint is one that the one control client
    // reaches, `tcp://`, `tls://` or `serial://` with an address, or `unix://` with a path on
    // Unix. Catches an endpoint kept that no inline-value fetch could reach.
    let state = ServerState::new();
    for endpoint in [
        "http://plc:8080",
        "tls://plc.example",
        "tcp://garbage",
        "tcp://:9901",
        "tls://[]:9901",
    ] {
        let refused = answer(
            &state,
            json!({ "folder": FOLDER, "session": "s1", "endpoint": endpoint }),
        )
        .expect_err(endpoint);
        assert!(refused.contains("is not a control endpoint"), "{refused}");
        assert_eq!(attached_for(&state, "main.st"), None, "{endpoint}");
    }
    let blank = answer(
        &state,
        json!({ "folder": FOLDER, "session": " ", "endpoint": "tcp://127.0.0.1:43210" }),
    )
    .expect_err("refused");
    assert!(blank.contains("names no session"), "{blank}");
}

#[test]
fn a_tls_endpoint_by_host_name_is_recorded() {
    // Specification 11, 6.8.0b "One control client": no tool refuses an endpoint kind that the
    // client reaches. A debug session attached to a runtime that an install over SSH recorded as
    // `tls://<computer>:<port>`, the computer by its name, is recorded, so that its inline values are
    // fetched as the debugger reaches it. Wrong behaviour: the runtime's parser, which takes only a
    // numeric address for the endpoint it listens on, refusing the session's endpoint.
    let state = ServerState::new();
    answer(
        &state,
        json!({ "folder": FOLDER, "session": "s1", "endpoint": "tls://plc.example:9901" }),
    )
    .expect("recorded");
    assert_eq!(
        attached_for(&state, "main.st").as_deref(),
        Some("tls://plc.example:9901")
    );
}

#[cfg(unix)]
#[test]
fn a_relative_unix_socket_is_recorded_as_the_runtime_reads_it() {
    // Specification 11 §6.8.0a: a project's `unix://` endpoint may name its socket relative to the
    // project, as the runtime reads it. Wrong behaviour: the session of such a runtime refused, so
    // that its inline values are never fetched.
    let state = ServerState::new();
    answer(
        &state,
        json!({ "folder": FOLDER, "session": "s1", "endpoint": "unix://run/control.sock" }),
    )
    .expect("recorded");
    assert_eq!(
        attached_for(&state, "main.st").as_deref(),
        Some("unix://run/control.sock")
    );
}
