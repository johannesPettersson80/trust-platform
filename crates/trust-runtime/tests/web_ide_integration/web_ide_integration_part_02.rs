use super::*;

#[test]
fn web_ide_collaborative_conflict_contract() {
    let project = make_project("conflict");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);

    let (_, s1) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    let (_, s2) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    let token_a = s1
        .get("result")
        .and_then(|v| v.get("token"))
        .and_then(Value::as_str)
        .expect("token a");
    let token_b = s2
        .get("result")
        .and_then(|v| v.get("token"))
        .and_then(Value::as_str)
        .expect("token b");

    let (_, a_open) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path=main.st"),
        None,
        &[("X-Trust-Ide-Session", token_a)],
    );
    let (_, b_open) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path=main.st"),
        None,
        &[("X-Trust-Ide-Session", token_b)],
    );

    let version_a = a_open
        .get("result")
        .and_then(|v| v.get("version"))
        .and_then(Value::as_u64)
        .expect("version a");
    let version_b = b_open
        .get("result")
        .and_then(|v| v.get("version"))
        .and_then(Value::as_u64)
        .expect("version b");
    assert_eq!(version_a, version_b);

    let (status, first_write) = request_json(
        "POST",
        &format!("{base}/api/ide/file"),
        Some(json!({
            "path": "main.st",
            "expected_version": version_a,
            "content": "PROGRAM Main\nVAR\nCounter : INT := 2;\nEND_VAR\nEND_PROGRAM\n"
        })),
        &[("X-Trust-Ide-Session", token_a)],
    );
    assert_eq!(status, 200);
    let current_version = first_write
        .get("result")
        .and_then(|v| v.get("version"))
        .and_then(Value::as_u64)
        .expect("current version");

    let (status, conflict) = request_json(
        "POST",
        &format!("{base}/api/ide/file"),
        Some(json!({
            "path": "main.st",
            "expected_version": version_b,
            "content": "PROGRAM Main\nVAR\nCounter : INT := 9;\nEND_VAR\nEND_PROGRAM\n"
        })),
        &[("X-Trust-Ide-Session", token_b)],
    );
    assert_eq!(status, 409);
    assert_eq!(
        conflict.get("current_version").and_then(Value::as_u64),
        Some(current_version)
    );

    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, "Unified Web IDE editor save contract": a save sent again with its id after its
/// answer was lost is answered 200 with the version that it wrote; without its id the same request
/// is a conflict, and an id of more than 64 bytes is refused as invalid input. Until 7 December 2026
/// (checklist G488) the route took no id, and the save sent again was a conflict.
#[test]
fn web_ide_save_sent_again_with_its_id_is_answered_with_the_version_that_it_wrote() {
    let project = make_project("save-id");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let (_, session) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    let token = session
        .get("result")
        .and_then(|v| v.get("token"))
        .and_then(Value::as_str)
        .expect("token");
    let (_, opened) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path=main.st"),
        None,
        &[("X-Trust-Ide-Session", token)],
    );
    let opened = opened
        .get("result")
        .and_then(|v| v.get("version"))
        .and_then(Value::as_u64)
        .expect("opened version");
    let text = "PROGRAM Main\nVAR\nCounter : INT := 3;\nEND_VAR\nEND_PROGRAM\n";
    let save = |body: Value| {
        request_json(
            "POST",
            &format!("{base}/api/ide/file"),
            Some(body),
            &[("X-Trust-Ide-Session", token)],
        )
    };
    let version_of = |answer: &Value| {
        answer
            .get("result")
            .and_then(|v| v.get("version"))
            .and_then(Value::as_u64)
    };

    let request = json!({
        "path": "main.st",
        "expected_version": opened,
        "save_id": "lost-answer-1",
        "content": text
    });
    let (status, written) = save(request.clone());
    assert_eq!(status, 200);
    let written = version_of(&written).expect("written version");
    let (status, again) = save(request);
    assert_eq!(status, 200, "the save sent again: {again}");
    assert_eq!(version_of(&again), Some(written));

    let (status, conflict) = save(json!({
        "path": "main.st",
        "expected_version": opened,
        "content": text
    }));
    assert_eq!(status, 409);
    assert_eq!(
        conflict.get("current_version").and_then(Value::as_u64),
        Some(written)
    );
    let (status, _) = save(json!({
        "path": "main.st",
        "expected_version": written,
        "save_id": "a".repeat(65),
        "content": text
    }));
    assert_eq!(status, 400);
    assert_eq!(
        std::fs::read_to_string(project.join("main.st")).expect("read main.st"),
        text
    );

    let _ = std::fs::remove_dir_all(project);
}

#[test]
fn web_ide_viewer_sessions_are_read_only_and_editor_sessions_can_write() {
    let project = make_project("mode");
    let state = control_state(source_fixture(), ControlMode::Production, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);

    let (_, caps) = request_json("GET", &format!("{base}/api/ide/capabilities"), None, &[]);
    assert_eq!(
        caps.get("result")
            .and_then(|v| v.get("mode"))
            .and_then(Value::as_str),
        Some("authoring")
    );

    let (_, session) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "viewer" })),
        &[],
    );
    let viewer_token = session
        .get("result")
        .and_then(|v| v.get("token"))
        .and_then(Value::as_str)
        .expect("session token");

    let (_, opened) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path=main.st"),
        None,
        &[("X-Trust-Ide-Session", viewer_token)],
    );
    assert_eq!(
        opened
            .get("result")
            .and_then(|v| v.get("read_only"))
            .and_then(Value::as_bool),
        Some(true)
    );
    let version = opened
        .get("result")
        .and_then(|v| v.get("version"))
        .and_then(Value::as_u64)
        .expect("version");

    let (status, denied) = request_json(
        "POST",
        &format!("{base}/api/ide/file"),
        Some(json!({
            "path": "main.st",
            "expected_version": version,
            "content": "PROGRAM Main\nEND_PROGRAM\n"
        })),
        &[("X-Trust-Ide-Session", viewer_token)],
    );
    assert_eq!(status, 403);
    assert!(denied
        .get("error")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("session role does not allow edits")));

    let (_, editor_session) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    let editor_token = editor_session
        .get("result")
        .and_then(|v| v.get("token"))
        .and_then(Value::as_str)
        .expect("editor token");

    let (status, written) = request_json(
        "POST",
        &format!("{base}/api/ide/file"),
        Some(json!({
            "path": "main.st",
            "expected_version": version,
            "content": "PROGRAM Main\nVAR\nCounter : INT := 7;\nEND_VAR\nEND_PROGRAM\n"
        })),
        &[("X-Trust-Ide-Session", editor_token)],
    );
    assert_eq!(status, 200);
    assert!(written
        .get("result")
        .and_then(|v| v.get("version"))
        .and_then(Value::as_u64)
        .is_some_and(|next| next > version));

    let _ = std::fs::remove_dir_all(project);
}
