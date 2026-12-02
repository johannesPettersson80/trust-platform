//! The web IDE's sync status (specification 11, "Unified Web IDE program sync contract"). Each
//! SHA-256 below was worked out with `sha256sum` from the text beside it. The hash of the sources is
//! that of specification 44 §5.2: the SHA-256 of each label, a zero byte, its text and a zero byte,
//! in the order of the labels.

use serde_json::{json, Value};

use super::*;

/// `src/Main.st` as the program in these tests was built from it, 25 bytes.
const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";
/// The SHA-256 of [`MAIN`].
const MAIN_SHA256: &str = "6fb69762e1887a3fd70c0f12396e4f570bc2a54bcff2979629a35aa5d780aa6c";
/// `src/Pump.st` as the program in these tests was built from it, 25 bytes.
const PUMP: &str = "PROGRAM Pump\nEND_PROGRAM\n";
/// The SHA-256 of [`PUMP`].
const PUMP_SHA256: &str = "f5c1cf48b81f8011fbb41be1a5637de623ebe6db681d532c8ec44dc8fb973e67";
/// `src/Main.st` edited since the build, 56 bytes.
const EDITED: &str = "PROGRAM Main\nVAR\n    Counter : INT;\nEND_VAR\nEND_PROGRAM\n";
/// A file the program in these tests was not built from.
const VALVE: &str = "PROGRAM Valve\nEND_PROGRAM\n";
/// The hash of the sources `src/Main.st` as [`MAIN`] and `src/Pump.st` as [`PUMP`]: the SHA-256 of
/// `src/Main.st\0PROGRAM Main\nEND_PROGRAM\n\0src/Pump.st\0PROGRAM Pump\nEND_PROGRAM\n\0`.
const SOURCES: &str = "d5bc9b87caecd449777c1e061105ab1d1552b261181a29e6dc3d18afca29e960";

/// The folder of a project holding `files`, each a path under the folder and its text.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = trust_test_support::unique_temp_path(&format!("trust-runtime-web-ide-sync-{name}"));
    for (path, text) in files {
        write(&root, path, text);
    }
    root
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("a file in a folder")).expect("create the folder");
    std::fs::write(path, text).expect("write the file");
}

/// The `program.sources` result of the program built from `src/Main.st` as [`MAIN`] and
/// `src/Pump.st` as [`PUMP`]: with the SHA-256 of each file's text when `texts`, and otherwise with
/// `null` for each file, as an image that holds no texts names them (specification 34 §11.2).
fn program(texts: bool) -> Value {
    let sha256 = |digest: &str| if texts { json!(digest) } else { Value::Null };
    json!({"program": {
        "source_sha256": SOURCES,
        "files": [
            {"label": "src/Main.st", "sha256": sha256(MAIN_SHA256)},
            {"label": "src/Pump.st", "sha256": sha256(PUMP_SHA256)},
        ],
    }})
}

fn request(program_sources: Value, unsaved: Value) -> IdeSyncRequest {
    serde_json::from_value(json!({"program_sources": program_sources, "unsaved": unsaved}))
        .expect("a sync request")
}

/// The sync status of the project in `root` with `program_sources`, with the open tabs' `unsaved`
/// texts, through a Viewer session.
fn status(root: &Path, program_sources: Value, unsaved: Value) -> Value {
    let state = WebIdeState::new(Some(root.to_path_buf()));
    let session = state
        .create_session(IdeRole::Viewer)
        .expect("a viewer session");
    let status = state
        .sync_status(&session.token, request(program_sources, unsaved))
        .expect("a sync status");
    serde_json::to_value(status).expect("the status is JSON")
}

fn in_sync() -> Value {
    json!({"state": "in_sync", "changed": [], "complete": true})
}

#[test]
fn the_project_is_in_sync_when_its_sources_hash_to_the_programs_source_sha256() {
    // In sync when the hash of the project's sources, as its build labels them, is the program's
    // `source_sha256`, also for a program that holds no texts, as a chip's does by default. Wrong
    // behaviour: comparing the files one by one, which cannot tell a program without texts, or
    // labelling the files otherwise than the build does, which no hash would match.
    let root = project("in-sync", &[("src/Main.st", MAIN), ("src/Pump.st", PUMP)]);
    for texts in [true, false] {
        assert_eq!(
            status(&root, program(texts), json!([])),
            in_sync(),
            "texts: {texts}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_edited_an_added_and_a_deleted_file_are_each_named_sorted_by_path() {
    // `src/Main.st` edited, `src/Valve.st` added and `src/Pump.st` deleted since the build: each is
    // named with its change, sorted by path. Wrong behaviour: a modified state without its files, a
    // deleted file missed because only the project's files are walked, or an added one missed
    // because only the program's are.
    let root = project(
        "modified",
        &[("src/Main.st", EDITED), ("src/Valve.st", VALVE)],
    );
    assert_eq!(
        status(&root, program(true), json!([])),
        json!({
            "state": "modified",
            "changed": [
                {"path": "src/Main.st", "change": "modified"},
                {"path": "src/Pump.st", "change": "removed"},
                {"path": "src/Valve.st", "change": "added"},
            ],
            "complete": true,
        })
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_open_tabs_unsaved_text_takes_the_place_of_its_saved_file() {
    // The saved files are the program's, but a tab holds an unsaved edit of `src/Main.st`:
    // modified. Then the saved file is the edit and the tab holds the program's text: in sync.
    // Wrong behaviour: the unsaved texts ignored, or a tab's text counted beside its saved file.
    let root = project("unsaved", &[("src/Main.st", MAIN), ("src/Pump.st", PUMP)]);
    assert_eq!(
        status(
            &root,
            program(true),
            json!([{"path": "src/Main.st", "content": EDITED}])
        ),
        json!({
            "state": "modified",
            "changed": [{"path": "src/Main.st", "change": "modified"}],
            "complete": true,
        })
    );
    write(&root, "src/Main.st", EDITED);
    assert_eq!(
        status(
            &root,
            program(true),
            json!([{"path": "src/Main.st", "content": MAIN}])
        ),
        in_sync()
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_file_outside_the_builds_sources_and_its_unsaved_tab_change_nothing() {
    // `notes.st` lies outside `src`, so the build compiles no such file (specification 44 §5.3):
    // neither the saved file nor its tab's unsaved text counts. Wrong behaviour: every `.st` file of
    // the project counted, or the tab's text counted as a source the program lacks.
    let root = project(
        "outside",
        &[
            ("src/Main.st", MAIN),
            ("src/Pump.st", PUMP),
            ("notes.st", VALVE),
        ],
    );
    assert_eq!(
        status(
            &root,
            program(true),
            json!([{"path": "notes.st", "content": EDITED}])
        ),
        in_sync()
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_file_whose_text_the_program_does_not_hold_cannot_be_named() {
    // A program without texts was built from other sources: the added `src/Valve.st` is named, but
    // `src/Main.st`, which both hold, cannot be compared, so the list is incomplete. Wrong
    // behaviour: `src/Main.st` named as modified, or left out of a list that claims to be complete,
    // neither of which the program can tell.
    let root = project(
        "no-texts",
        &[
            ("src/Main.st", EDITED),
            ("src/Pump.st", PUMP),
            ("src/Valve.st", VALVE),
        ],
    );
    assert_eq!(
        status(&root, program(false), json!([])),
        json!({
            "state": "modified",
            "changed": [{"path": "src/Valve.st", "change": "added"}],
            "complete": false,
        })
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_runtime_without_a_program_is_not_deployed_and_one_that_did_not_answer_is_unknown() {
    // `{"program": null}` is a runtime that holds no program; a `null` result is a runtime that did
    // not answer `program.sources`, such as one of an older version. Wrong behaviour: both shown as
    // not deployed, as the badge did for every program not deployed from the same browser session.
    let root = project("no-program", &[("src/Main.st", MAIN)]);
    assert_eq!(
        status(&root, json!({"program": null}), json!([])),
        json!({"state": "not_deployed", "changed": [], "complete": true})
    );
    assert_eq!(
        status(&root, Value::Null, json!([])),
        json!({"state": "unknown", "changed": [], "complete": true})
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_unsaved_text_longer_than_a_file_may_be_is_refused() {
    // Specification 11: a file whose length equals the limit is admitted and one byte over returns
    // `too_large`; an unsaved text is held to the same limit. Wrong behaviour: an unbounded text
    // read and hashed, or a text at the limit refused.
    let root = project("too-large", &[("src/Main.st", MAIN), ("src/Pump.st", PUMP)]);
    let state = WebIdeState::new(Some(root.clone()));
    let session = state
        .create_session(IdeRole::Viewer)
        .expect("a viewer session");
    let at_limit = "x".repeat(MAX_FILE_BYTES);
    let answer = state.sync_status(
        &session.token,
        request(
            program(true),
            json!([{"path": "src/Main.st", "content": at_limit}]),
        ),
    );
    assert!(answer.is_ok(), "{answer:?}");
    let over = "x".repeat(MAX_FILE_BYTES + 1);
    let error = state
        .sync_status(
            &session.token,
            request(
                program(true),
                json!([{"path": "src/Main.st", "content": over}]),
            ),
        )
        .expect_err("a text over the limit is refused");
    assert_eq!(error.kind(), IdeErrorKind::TooLarge);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_sync_status_needs_a_live_session() {
    // Every IDE route needs the session token that `POST /api/ide/session` issues. Wrong behaviour:
    // the project's files compared for a request without one.
    let root = project("session", &[("src/Main.st", MAIN), ("src/Pump.st", PUMP)]);
    let state = WebIdeState::new(Some(root.clone()));
    let error = state
        .sync_status("no-such-session", request(program(true), json!([])))
        .expect_err("an unknown session is refused");
    assert_eq!(error.kind(), IdeErrorKind::Unauthorized);
    let _ = std::fs::remove_dir_all(root);
}
