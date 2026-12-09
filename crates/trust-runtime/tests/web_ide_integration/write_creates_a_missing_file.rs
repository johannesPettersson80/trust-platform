//! A write of `POST /api/ide/file` names the version of the file that its caller read, or `null`
//! when the caller found no file there: the write then creates the file, and what is there makes
//! it a conflict, never a write over it (specification 11, 6.8.1e).
//! The Web IDE's Settings tab writes `simulation.toml` so. Until 8 December 2026 (checklist G490)
//! the route took only a version, so Settings created the file through `/api/ide/fs/create`, and
//! when that create found a file there, Settings wrote its own text over the file.

use super::*;

const SIMULATION: &str = "[simulation]\nenabled = true\nseed = 7\n";
const OTHER_WRITER: &str = "# made by another writer\n[simulation]\nenabled = false\n";

/// The token of a session with `role` on the server at `base`.
fn session(base: &str, role: &str) -> String {
    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": role })),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    answer["result"]["token"]
        .as_str()
        .expect("session token")
        .to_string()
}

/// The status and answer of a write with `body`.
fn write(base: &str, token: &str, body: Value) -> (u16, Value) {
    request_json(
        "POST",
        &format!("{base}/api/ide/file"),
        Some(body),
        &[("X-Trust-Ide-Session", token)],
    )
}

/// The status and answer of a read of the file `path`.
fn read(base: &str, token: &str, path: &str) -> (u16, Value) {
    request_json(
        "GET",
        &format!("{base}/api/ide/file?path={path}"),
        None,
        &[("X-Trust-Ide-Session", token)],
    )
}

/// A server on a project of its own, in a mode that lets the IDE write.
fn server(name: &str) -> (PathBuf, String) {
    let project = make_project(name);
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    (project, base)
}

/// Specification 11, 6.8.1e: "A caller that found no file sends `null`: the write creates the
/// file". The created file holds the write's text, and its version is 1, the version that a read of
/// a file the IDE has never seen gives. Catches a route that refuses `null` (the version was a
/// required number) and a create that writes another text.
#[test]
fn a_write_with_a_null_version_creates_the_file_that_is_not_there() {
    let (project, base) = server("write-creates");
    let token = session(&base, "editor");
    assert!(!project.join("simulation.toml").exists());

    let (status, answer) = write(
        &base,
        &token,
        json!({ "path": "simulation.toml", "expected_version": null, "content": SIMULATION }),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"]["path"], "simulation.toml");
    assert_eq!(answer["result"]["version"], 1);
    assert_eq!(
        std::fs::read_to_string(project.join("simulation.toml")).expect("read the created file"),
        SIMULATION
    );
    let (status, file) = read(&base, &token, "simulation.toml");
    assert_eq!(status, 200, "{file}");
    assert_eq!(file["result"]["content"], SIMULATION);
    assert_eq!(file["result"]["version"], 1);
    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: with `null`, "What is there is never written over: the write is
/// refused as a conflict, which names the file's current version where the IDE can read the file".
/// The file was made by another writer after the caller found none; the IDE has never read it, so
/// its version is 1, and a write with that version then passes. Catches a create that writes over
/// the file, as Settings' fallback did (checklist G490), and a conflict that names no version.
#[test]
fn a_write_with_a_null_version_never_writes_over_a_file_that_is_there() {
    let (project, base) = server("write-keeps-file");
    let token = session(&base, "editor");
    std::fs::write(project.join("simulation.toml"), OTHER_WRITER).expect("another writer");

    let (status, answer) = write(
        &base,
        &token,
        json!({ "path": "simulation.toml", "expected_version": null, "content": SIMULATION }),
    );
    assert_eq!(status, 409, "{answer}");
    assert_eq!(answer["current_version"], 1, "{answer}");
    assert_eq!(
        std::fs::read_to_string(project.join("simulation.toml")).expect("read the file"),
        OTHER_WRITER
    );

    let (status, answer) = write(
        &base,
        &token,
        json!({ "path": "simulation.toml", "expected_version": 1, "content": SIMULATION }),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"]["version"], 2);
    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: "The version is required". A write that names no version is refused
/// as malformed and creates nothing. Catches a missing version taken as `null`, which would create a
/// file wherever a caller forgot its version.
#[test]
fn a_write_that_names_no_version_is_refused_and_creates_nothing() {
    let (project, base) = server("write-needs-version");
    let token = session(&base, "editor");

    let (status, answer) = write(
        &base,
        &token,
        json!({ "path": "forgotten.toml", "content": SIMULATION }),
    );
    assert_eq!(status, 400, "{answer}");
    assert!(!project.join("forgotten.toml").exists());
    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: a Viewer session is read-only, so its write with `null` creates no
/// file, and one that finds a file there is refused as a Viewer's, not as a conflict. Catches a
/// create that skips the session's role.
#[test]
fn a_viewer_session_creates_no_file_with_a_null_version() {
    let (project, base) = server("write-viewer");
    let token = session(&base, "viewer");

    let (status, answer) = write(
        &base,
        &token,
        json!({ "path": "simulation.toml", "expected_version": null, "content": SIMULATION }),
    );
    assert_eq!(status, 403, "{answer}");
    assert!(!project.join("simulation.toml").exists());

    let (status, answer) = write(
        &base,
        &token,
        json!({ "path": "main.st", "expected_version": null, "content": "PROGRAM Main\nEND_PROGRAM\n" }),
    );
    assert_eq!(status, 403, "{answer}");
    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: with `null`, the conflict names "no version for a folder or a file
/// over the IDE's limit". A folder and a file over the limit at the path are each refused so, and
/// stay as they were. Catches a create that answers the folder's `not_found` (404) or the large file's
/// `too_large` (413), as if nothing were there, and one that names a version it never read.
#[test]
fn a_write_with_a_null_version_over_what_the_ide_cannot_read_is_a_conflict() {
    let (project, base) = server("write-unreadable");
    let token = session(&base, "editor");
    std::fs::create_dir(project.join("simulation.toml")).expect("a folder at the path");
    let large = "x".repeat(max_file_bytes(&base) + 1);
    std::fs::write(project.join("large.toml"), &large).expect("a file over the limit");

    for path in ["simulation.toml", "large.toml"] {
        let (status, answer) = write(
            &base,
            &token,
            json!({ "path": path, "expected_version": null, "content": SIMULATION }),
        );
        assert_eq!(status, 409, "{path}: {answer}");
        assert_eq!(answer["current_version"], Value::Null, "{path}: {answer}");
    }
    assert!(project.join("simulation.toml").is_dir());
    assert_eq!(
        std::fs::read_to_string(project.join("large.toml")).expect("read large.toml"),
        large
    );
    let _ = std::fs::remove_dir_all(project);
}

/// Specification 11, 6.8.1e: "A write with `null` takes no save id": a caller whose create got
/// no answer reads the file. The write is refused as malformed and creates nothing. Catches a
/// create that takes the id and, sent again after a lost answer, refuses its own file as a
/// conflict where a write with a version would be answered as written.
#[test]
fn a_write_with_a_null_version_takes_no_save_id() {
    let (project, base) = server("write-create-save-id");
    let token = session(&base, "editor");

    let (status, answer) = write(
        &base,
        &token,
        json!({
            "path": "simulation.toml",
            "expected_version": null,
            "save_id": "settings-1",
            "content": SIMULATION,
        }),
    );
    assert_eq!(status, 400, "{answer}");
    assert!(!project.join("simulation.toml").exists());
    let _ = std::fs::remove_dir_all(project);
}

/// The IDE's file limit, which the server advertises.
fn max_file_bytes(base: &str) -> usize {
    let (status, capabilities) =
        request_json("GET", &format!("{base}/api/ide/capabilities"), None, &[]);
    assert_eq!(status, 200, "{capabilities}");
    capabilities["result"]["limits"]["max_file_bytes"]
        .as_u64()
        .expect("max_file_bytes") as usize
}
