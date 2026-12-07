//! The Web IDE takes its diagnostics, hover, completion, highlights, definitions and references from
//! the runtime's analysis of the project (specification 11, checklist G505). Until 7 December 2026
//! the browser asked an engine of its own, which released runtimes do not carry, so a released IDE
//! had none of them; and that engine knew only the files open in tabs.

use super::*;

/// `counter` is declared in line 2 and written, then read, in line 5.
const PROGRAM: &str = "PROGRAM Main\nVAR\n  counter : INT;\n  other : INT;\nEND_VAR\ncounter := counter + other;\nEND_PROGRAM\n";

/// The token of an Editor session on the server at `base`.
fn editor_token(base: &str) -> String {
    let (status, session) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    assert_eq!(status, 200, "{session}");
    session["result"]["token"]
        .as_str()
        .expect("session token")
        .to_string()
}

/// The range from `start` to `end`, each a zero-based line and character.
fn range(start: (u32, u32), end: (u32, u32)) -> Value {
    json!({
        "start": { "line": start.0, "character": start.1 },
        "end": { "line": end.0, "character": end.1 },
    })
}

/// Document highlights of `counter` at the start of line 5: its declaration (line 2, characters 2
/// to 9), the assignment's target (line 5, 0 to 7) and the read on its right (line 5, 11 to 18), in
/// the order of the text. Specification 14 §6.3.2: "Document highlights mark the writes as writes
/// and the rest as reads", and an assignment's target is a write. Catches a missing route, the
/// places of another symbol, a write marked as a read, and highlights out of the text's order.
#[test]
fn the_runtime_highlights_a_symbol_in_the_open_file_and_marks_its_writes() {
    let project = make_project("analysis-highlight");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let token = editor_token(&base);
    let request = json!({
        "path": "main.st",
        "content": PROGRAM,
        "position": { "line": 5, "character": 0 },
    });

    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/document-highlight"),
        Some(request.clone()),
        &[("X-Trust-Ide-Session", token.as_str())],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["result"],
        json!([
            { "range": range((2, 2), (2, 9)), "kind": "read" },
            { "range": range((5, 0), (5, 7)), "kind": "write" },
            { "range": range((5, 11), (5, 18)), "kind": "read" },
        ]),
    );

    // Without a session the route tells nothing of the project.
    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/document-highlight"),
        Some(request),
        &[],
    );
    assert_eq!(status, 401, "{answer}");
    let _ = std::fs::remove_dir_all(project);
}

/// The references of `counter`, its declaration included, name their file and whether each writes
/// the symbol (specification 14 §6.3.2), which the IDE's References list shows as `[write]`.
/// Catches references without their write mark, or with the mark on the wrong place.
#[test]
fn the_runtime_names_each_reference_s_file_and_whether_it_writes_the_symbol() {
    let project = make_project("analysis-references");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let token = editor_token(&base);

    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/references"),
        Some(json!({
            "path": "main.st",
            "content": PROGRAM,
            "position": { "line": 5, "character": 0 },
            "include_declaration": true,
        })),
        &[("X-Trust-Ide-Session", token.as_str())],
    );
    assert_eq!(status, 200, "{answer}");
    let mut references = answer["result"].as_array().expect("references").clone();
    references.sort_by_key(|reference| {
        (
            reference["range"]["start"]["line"].as_u64(),
            reference["range"]["start"]["character"].as_u64(),
        )
    });
    assert_eq!(
        Value::Array(references),
        json!([
            { "path": "main.st", "range": range((2, 2), (2, 9)), "is_write": false },
            { "path": "main.st", "range": range((5, 0), (5, 7)), "is_write": true },
            { "path": "main.st", "range": range((5, 11), (5, 18)), "is_write": false },
        ]),
    );
    let _ = std::fs::remove_dir_all(project);
}

/// Go to definition of the type `Pump`, which `lib.st` declares in its first line, from `main.st`:
/// the answer names `lib.st`, a file that the request does not carry, so the runtime's analysis read
/// it from the project (specification 14 §6.3.1: types go to their type definition). Catches an
/// analysis of the requested file alone, which finds no definition.
#[test]
fn the_runtime_finds_a_definition_in_a_file_that_the_request_does_not_carry() {
    let project = make_project("analysis-definition");
    std::fs::write(
        project.join("lib.st"),
        "FUNCTION_BLOCK Pump\nVAR_INPUT\n  run : BOOL;\nEND_VAR\nEND_FUNCTION_BLOCK\n",
    )
    .expect("write lib.st");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let token = editor_token(&base);

    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/definition"),
        Some(json!({
            "path": "main.st",
            "content": "PROGRAM Main\nVAR\n  pump : Pump;\nEND_VAR\nEND_PROGRAM\n",
            "position": { "line": 2, "character": 10 },
        })),
        &[("X-Trust-Ide-Session", token.as_str())],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"]["path"], json!("lib.st"), "{answer}");
    assert_eq!(
        answer["result"]["range"]["start"]["line"],
        json!(0),
        "{answer}"
    );
    let _ = std::fs::remove_dir_all(project);
}

/// The analysis requests of a tab carry its unsaved text, and its next save carries the version that
/// it read: the runtime takes that save. Specification 11: "the caller supplies the expected version,
/// a successful write increments it, and a stale expected version returns a conflict"; an analysis
/// request writes nothing. Each route in turn, the first four through the session's analysis, the
/// last two through an analysis of the whole project. Catches a route that records the request's
/// text as the file's, which moved the version, so that the save was refused as a conflict (409).
#[test]
fn a_save_after_analysis_requests_with_unsaved_text_carries_the_version_that_it_read() {
    let project = make_project("analysis-save-version");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let token = editor_token(&base);
    let session = [("X-Trust-Ide-Session", token.as_str())];
    let (status, opened) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path=main.st"),
        None,
        &session,
    );
    assert_eq!(status, 200, "{opened}");
    let read = opened["result"]["version"].as_u64().expect("version");

    let routes = [
        "diagnostics",
        "hover",
        "completion",
        "document-highlight",
        "definition",
        "references",
    ];
    for (index, route) in routes.into_iter().enumerate() {
        // The version that the tab holds: the one that it read, moved by each save before.
        let version = read + index as u64;
        // The tab's unsaved text: the program and a comment of its own, so `counter` stays in place.
        let unsaved = format!("{PROGRAM}(* unsaved {index} *)\n");
        let mut request = json!({ "path": "main.st", "content": unsaved });
        if route != "diagnostics" {
            request["position"] = json!({ "line": 5, "character": 0 });
        }
        let (status, answer) = request_json(
            "POST",
            &format!("{base}/api/ide/{route}"),
            Some(request),
            &session,
        );
        assert_eq!(status, 200, "{route}: {answer}");

        let (status, saved) = request_json(
            "POST",
            &format!("{base}/api/ide/file"),
            Some(json!({ "path": "main.st", "expected_version": version, "content": unsaved })),
            &session,
        );
        assert_eq!(status, 200, "the save after {route}: {saved}");
        assert_eq!(
            saved["result"]["version"].as_u64(),
            Some(version + 1),
            "the save after {route}: {saved}"
        );
    }
    let _ = std::fs::remove_dir_all(project);
}

/// The analysis of a file takes the project's other files as saved, whatever text an earlier request
/// carried for one of them (specification 11: the runtime analyses the request's text "with the other
/// source files of the project as they are saved"). `lib.st` declares `Pump` with the input `run`,
/// which `main.st` sets in line 4. A request for `lib.st` whose unsaved text renames the input
/// leaves the diagnostics of `main.st` as they were; once that text is saved, they name the call.
/// Catches an analysis that keeps a request's text as the file's for later requests, one that
/// analyses an earlier request's text of the same file, and, through the save, an analysis of
/// `main.st` that does not read `lib.st` at all.
#[test]
fn the_analysis_of_a_file_takes_the_other_files_as_saved() {
    let project = make_project("analysis-other-files-saved");
    let library = "FUNCTION_BLOCK Pump\nVAR_INPUT\n  run : BOOL;\nEND_VAR\nEND_FUNCTION_BLOCK\n";
    let renamed = library.replace("run :", "start :");
    let program = "PROGRAM Main\nVAR\n  pump : Pump;\nEND_VAR\npump(run := TRUE);\nEND_PROGRAM\n";
    std::fs::write(project.join("lib.st"), library).expect("write lib.st");
    std::fs::write(project.join("main.st"), program).expect("write main.st");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let token = editor_token(&base);
    let session = [("X-Trust-Ide-Session", token.as_str())];
    let diagnostics = |path: &str, content: &str| {
        let (status, answer) = request_json(
            "POST",
            &format!("{base}/api/ide/diagnostics"),
            Some(json!({ "path": path, "content": content })),
            &session,
        );
        assert_eq!(status, 200, "{path}: {answer}");
        answer["result"].clone()
    };

    // Whether the diagnostics name the call in line 4.
    let names_the_call = |answer: &Value| {
        answer
            .as_array()
            .expect("diagnostics")
            .iter()
            .any(|item| item["range"]["start"]["line"] == json!(4))
    };

    let as_saved = diagnostics("main.st", program);
    assert!(!names_the_call(&as_saved), "{as_saved}");
    // The request's own text is the one analysed: an input that `lib.st` does not declare.
    let unknown_input = diagnostics("main.st", &program.replace("run :=", "start :="));
    assert!(names_the_call(&unknown_input), "{unknown_input}");
    diagnostics("lib.st", &renamed);
    assert_eq!(diagnostics("main.st", program), as_saved);

    let (status, opened) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path=lib.st"),
        None,
        &session,
    );
    assert_eq!(status, 200, "{opened}");
    let (status, saved) = request_json(
        "POST",
        &format!("{base}/api/ide/file"),
        Some(json!({
            "path": "lib.st",
            "expected_version": opened["result"]["version"],
            "content": renamed,
        })),
        &session,
    );
    assert_eq!(status, 200, "{saved}");
    // Saved, the renamed input leaves `run` in line 4 unknown.
    let after_save = diagnostics("main.st", program);
    assert!(names_the_call(&after_save), "{after_save}");
    let _ = std::fs::remove_dir_all(project);
}

/// Completion ranks first the names that begin with the text typed before the cursor, and takes
/// that text from the request (specification 11: the runtime analyses the request's text). The
/// saved `main.st` holds `END_PROGRAM` in that line. Catches a ranking by the saved text, which
/// put the entries that begin with `END` first.
#[test]
fn completion_ranks_by_the_text_typed_in_the_request() {
    let project = make_project("analysis-completion-typed");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let token = editor_token(&base);

    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/completion"),
        Some(json!({
            "path": "main.st",
            "content": "PROGRAM Main\nVAR\n  counter : INT;\nEND_VAR\ncou\nEND_PROGRAM\n",
            "position": { "line": 4, "character": 3 },
            "limit": 20,
        })),
        &[("X-Trust-Ide-Session", token.as_str())],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"][0]["label"], json!("counter"), "{answer}");
    let _ = std::fs::remove_dir_all(project);
}
