//! Rename symbol runs on the saved files through the runtime (specification 11, 6.8.1e; checklist
//! G505b): the runtime renames nothing while an open tab holds other text than its file, renames
//! the symbol in every source file of the project, open in a tab or not, and writes each file that
//! changes. Until 7 December 2026 the browser renamed with an engine of its own, which released
//! runtimes do not carry, and changed only the open tabs.

use super::*;
use std::path::Path;

/// The function block `Pump`, declared in `lib.st`.
const LIB: &str = "FUNCTION_BLOCK Pump\nVAR_INPUT\n  run : BOOL;\nEND_VAR\nEND_FUNCTION_BLOCK\n";
/// `Main` holds a `Pump`, named in line 2 at character 11 (`  feeder : ` holds 11 characters).
const MAIN: &str =
    "PROGRAM Main\nVAR\n  feeder : Pump;\nEND_VAR\nfeeder(run := TRUE);\nEND_PROGRAM\n";
/// `Other` names no `Pump`.
const OTHER: &str = "PROGRAM Other\nVAR\n  level : INT;\nEND_VAR\nlevel := 1;\nEND_PROGRAM\n";

/// A project of `LIB`, `MAIN` and `OTHER`, served with an Editor session: the base URL, the
/// project's folder and the session's token.
fn pump_project(name: &str) -> (String, PathBuf, String) {
    let project = make_project(name);
    std::fs::write(project.join("lib.st"), LIB).expect("write lib.st");
    std::fs::write(project.join("main.st"), MAIN).expect("write main.st");
    std::fs::write(project.join("other.st"), OTHER).expect("write other.st");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let (status, session) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    assert_eq!(status, 200, "{session}");
    let token = session["result"]["token"]
        .as_str()
        .expect("session token")
        .to_string();
    (base, project, token)
}

/// Renames `Pump`, at its use in `main.st`, to `new_name`, with the open tabs `unsaved`.
fn rename(base: &str, token: &str, new_name: &str, unsaved: Value) -> (u16, Value) {
    request_json(
        "POST",
        &format!("{base}/api/ide/rename"),
        Some(json!({
            "path": "main.st",
            "position": { "line": 2, "character": 11 },
            "new_name": new_name,
            "unsaved": unsaved,
        })),
        &[("X-Trust-Ide-Session", token)],
    )
}

/// The text of each of the project's three files.
fn files(project: &Path) -> [String; 3] {
    ["lib.st", "main.st", "other.st"]
        .map(|file| std::fs::read_to_string(project.join(file)).expect("read a project file"))
}

/// Renaming `Pump` to `Mixer` from its use in `main.st`, which no tab holds, changes its
/// declaration in `lib.st` and its use in `main.st`: two places, two files written, each from the
/// version 1 that the IDE gave it when it read it to version 2, sorted by path. `other.st`, which
/// names no `Pump`, is not written. Catches a rename of the open file alone (the browser engine's,
/// which left `lib.st` declaring `Pump`), an answer without the versions that the tabs need for
/// their next save, and an unsorted answer.
#[test]
fn the_rename_writes_every_file_that_names_the_symbol_open_or_not() {
    let (base, project, token) = pump_project("rename-every-file");

    let (status, answer) = rename(&base, &token, "Mixer", json!([]));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["result"],
        json!({
            "edit_count": 2,
            "changed_files": [
                { "path": "lib.st", "version": 2 },
                { "path": "main.st", "version": 2 },
            ],
        })
    );
    assert_eq!(
        files(&project),
        [
            LIB.replace("Pump", "Mixer"),
            MAIN.replace("Pump", "Mixer"),
            OTHER.to_string(),
        ]
    );

    let (status, main) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path=main.st"),
        None,
        &[("X-Trust-Ide-Session", token.as_str())],
    );
    assert_eq!(status, 200, "{main}");
    assert_eq!(main["result"]["version"], json!(2), "the tab's next save");
    assert_eq!(
        main["result"]["content"],
        json!(MAIN.replace("Pump", "Mixer"))
    );
}

/// While the open tab of `main.st` holds text that its file does not, the rename is refused with
/// 409 and the error that a task's request gets, naming the file and Rename symbol, and no file
/// changes: the rename would run on the saved `main.st`, older than the tab shows (specification
/// 11, 6.8.1e). A tab whose text is its file's does not stop it. Catches a rename that ignores the
/// unsaved tabs, so that the tab's next save is refused as a conflict with the rename's write.
#[test]
fn a_rename_while_an_open_tab_holds_unsaved_text_renames_nothing() {
    let (base, project, token) = pump_project("rename-unsaved-tab");
    let typed = format!("{MAIN}(* typed, not saved *)\n");

    let (status, answer) = rename(
        &base,
        &token,
        "Mixer",
        json!([{ "path": "main.st", "content": typed }]),
    );
    assert_eq!(status, 409, "{answer}");
    assert_eq!(
        answer["error"],
        json!(
            "1 open tab holds changes that are not saved: main.st; Rename symbol runs on the \
             saved files, so save or undo them first"
        )
    );
    assert_eq!(
        files(&project),
        [LIB.to_string(), MAIN.to_string(), OTHER.to_string()]
    );

    let (status, answer) = rename(
        &base,
        &token,
        "Mixer",
        json!([{ "path": "main.st", "content": MAIN }]),
    );
    assert_eq!(status, 200, "a tab that holds its file's text: {answer}");
    assert_eq!(files(&project)[1], MAIN.replace("Pump", "Mixer"));
}

/// A name that is reserved, or that is no IEC identifier, is refused with 400 and the reason that
/// the language service names (specification 14, 6.4.1 "Rename Conflict Safety"), and no file
/// changes. Catches the reason-less "rename failed for current symbol" that the route answered.
#[test]
fn a_refused_rename_names_the_reason_and_writes_nothing() {
    let (base, project, token) = pump_project("rename-refused");

    for (new_name, reason) in [
        ("END_IF", "`END_IF` is a reserved IEC keyword"),
        ("2pumps", "`2pumps` is not a valid IEC identifier"),
    ] {
        let (status, answer) = rename(&base, &token, new_name, json!([]));
        assert_eq!(status, 400, "{new_name}: {answer}");
        assert_eq!(answer["error"], json!(reason), "{new_name}");
    }
    assert_eq!(
        files(&project),
        [LIB.to_string(), MAIN.to_string(), OTHER.to_string()]
    );
}

/// A rename with a session that the server does not know is refused with 401 before any file of
/// the project is read, even when it names an unsaved tab of a file that does not exist: its answer
/// says nothing about the project's files (specification 11, the Web IDE's routes; checklist G482).
/// Catches a check of the unsaved tabs before the session, which answers 409 or 404.
#[test]
fn a_rename_with_an_unknown_session_learns_nothing_of_the_project_files() {
    let (base, project, _token) = pump_project("rename-no-session");

    let (status, answer) = rename(
        &base,
        "no-such-session",
        "Mixer",
        json!([{ "path": "missing.st", "content": "PROGRAM Missing\nEND_PROGRAM\n" }]),
    );
    assert_eq!(status, 401, "{answer}");
    assert_eq!(
        files(&project),
        [LIB.to_string(), MAIN.to_string(), OTHER.to_string()]
    );
}

/// A rename that would grow a file past the IDE's file limit is refused with 413 before any file is
/// written. `zz_station.st` holds exactly the limit's bytes, which a read admits, and names `Pump`
/// once, so `Mixer`, one letter longer, would make it one byte over (specification 11: "one byte
/// over returns `too_large`"). Neither it nor `lib.st` and `main.st`, whose new texts are within the
/// limit, changes (specification 14, 6.4.1: "Rename is atomic and fail-closed" and returns "no
/// partial workspace edit"). The files are written in the order of their paths, so a rename that
/// checked each file only as it wrote it would have written `lib.st` and `main.st` first. Catches
/// that partial rename.
#[test]
fn a_rename_that_would_grow_a_file_past_the_limit_writes_no_file() {
    let (base, project, token) = pump_project("rename-over-limit");
    let (status, capabilities) =
        request_json("GET", &format!("{base}/api/ide/capabilities"), None, &[]);
    assert_eq!(status, 200, "{capabilities}");
    let limit = capabilities["result"]["limits"]["max_file_bytes"]
        .as_u64()
        .expect("max_file_bytes") as usize;
    let head = "PROGRAM Station\nVAR\n  spare : Pump;\nEND_VAR\n(*";
    let tail = "*)\nEND_PROGRAM\n";
    let station = format!(
        "{head}{}{tail}",
        "x".repeat(limit - head.len() - tail.len())
    );
    assert_eq!(station.len(), limit);
    std::fs::write(project.join("zz_station.st"), &station).expect("write zz_station.st");

    let (status, answer) = rename(&base, &token, "Mixer", json!([]));
    assert_eq!(status, 413, "{answer}");
    assert_eq!(
        answer["error"],
        json!(format!(
            "rename result exceeds file limit ({} > {limit} bytes)",
            limit + 1
        ))
    );
    assert_eq!(
        files(&project),
        [LIB.to_string(), MAIN.to_string(), OTHER.to_string()]
    );
    assert_eq!(
        std::fs::read_to_string(project.join("zz_station.st")).expect("read zz_station.st"),
        station
    );
}

/// The version that the IDE gives the tab of `path` when it reads it.
fn version_of(base: &str, token: &str, path: &str) -> Value {
    let (status, file) = request_json(
        "GET",
        &format!("{base}/api/ide/file?path={path}"),
        None,
        &[("X-Trust-Ide-Session", token)],
    );
    assert_eq!(status, 200, "{file}");
    file["result"]["version"].clone()
}

/// IEC 61131-3 Ed.3 6.1.2: "The case of letters shall not be significant in identifiers", so
/// `zz_upper.st` names the function block `Pump` as `PUMP`, and `zz_mixed.st` names it once as
/// `PUMP` and once as `Pump`. Renaming it to `PUMP` changes three places: the declaration in
/// `lib.st`, the use in `main.st` and the `Pump` in `zz_mixed.st`, and writes those three files. The
/// places that already read `PUMP` stay as they are and do not count, and `zz_upper.st`, which holds
/// no other, is not written and keeps its version. Renaming it to `PUMP` once more changes no place
/// and writes no file, and no version moves. Catches a rename that wrote the files whose text it
/// left as it was, which moved their versions so that their open tabs' next saves were refused as
/// conflicts, and a count of the places that did not change, four instead of three.
#[test]
fn a_rename_writes_only_the_files_whose_text_changes() {
    let (base, project, token) = pump_project("rename-unchanged-files");
    let upper = "PROGRAM Upper\nVAR\n  spare : PUMP;\nEND_VAR\nEND_PROGRAM\n";
    let mixed = "PROGRAM Mixed\nVAR\n  first : PUMP;\n  second : Pump;\nEND_VAR\nEND_PROGRAM\n";
    std::fs::write(project.join("zz_upper.st"), upper).expect("write zz_upper.st");
    std::fs::write(project.join("zz_mixed.st"), mixed).expect("write zz_mixed.st");

    let (status, answer) = rename(&base, &token, "PUMP", json!([]));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["result"],
        json!({
            "edit_count": 3,
            "changed_files": [
                { "path": "lib.st", "version": 2 },
                { "path": "main.st", "version": 2 },
                { "path": "zz_mixed.st", "version": 2 },
            ],
        })
    );
    assert_eq!(
        std::fs::read_to_string(project.join("zz_mixed.st")).expect("read zz_mixed.st"),
        mixed.replace("Pump", "PUMP")
    );
    assert_eq!(
        std::fs::read_to_string(project.join("zz_upper.st")).expect("read zz_upper.st"),
        upper
    );
    assert_eq!(version_of(&base, &token, "zz_upper.st"), json!(1));

    let (status, answer) = rename(&base, &token, "PUMP", json!([]));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["result"],
        json!({ "edit_count": 0, "changed_files": [] })
    );
    assert_eq!(version_of(&base, &token, "main.st"), json!(2));
}

/// A rename whose write fails part of the way puts back the files that it wrote before, so that it
/// changes no file, and moves no version (specification 14, 6.4.1: "Rename is atomic and
/// fail-closed"). `zz_station.st`, which names `Pump` and is written last, is read-only, so `lib.st`
/// and `main.st` are written first and then put back. The answer is 500 and names the file whose
/// write failed. Catches a rename that stopped at the failing file and left the files before it
/// renamed, with their versions moved. A process that writes into read-only files, as root does,
/// skips the test.
#[test]
fn a_rename_whose_write_fails_puts_back_the_files_written_before() {
    let (base, project, token) = pump_project("rename-write-fails");
    let station = "PROGRAM Station\nVAR\n  spare : Pump;\nEND_VAR\nEND_PROGRAM\n";
    let station_path = project.join("zz_station.st");
    std::fs::write(&station_path, station).expect("write zz_station.st");
    let writable = std::fs::metadata(&station_path)
        .expect("zz_station.st metadata")
        .permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    std::fs::set_permissions(&station_path, read_only).expect("make zz_station.st read-only");
    if std::fs::OpenOptions::new()
        .append(true)
        .open(&station_path)
        .is_ok()
    {
        eprintln!("skipped: this process writes into read-only files");
        std::fs::set_permissions(&station_path, writable).expect("make zz_station.st writable");
        return;
    }

    let (status, answer) = rename(&base, &token, "Mixer", json!([]));
    std::fs::set_permissions(&station_path, writable).expect("make zz_station.st writable");
    assert_eq!(status, 500, "{answer}");
    let error = answer["error"].as_str().expect("error");
    assert!(
        error.starts_with("rename write failed for zz_station.st: ")
            && error.ends_with("; no file was changed"),
        "{error}"
    );
    assert_eq!(
        files(&project),
        [LIB.to_string(), MAIN.to_string(), OTHER.to_string()]
    );
    assert_eq!(
        std::fs::read_to_string(&station_path).expect("read zz_station.st"),
        station
    );
    assert_eq!(version_of(&base, &token, "main.st"), json!(1));
}

/// A rename request's body is admitted up to 1 MiB, as every JSON request's is (specification 11:
/// "JSON body admission is inclusive at the route's byte limit. The limit is 1 MiB", and "a larger
/// body returns HTTP 413 with `contract_violation`"). The bodies carry the rename and a field that
/// the route does not read, sized to one byte over 1,048,576 bytes, which renames nothing, and then
/// to exactly 1,048,576 bytes, which renames. Catches a route that read a body of any size.
#[test]
fn a_rename_body_over_1_mib_is_refused_and_renames_nothing() {
    let (base, project, token) = pump_project("rename-body-limit");
    let head = r#"{"path":"main.st","position":{"line":2,"character":11},"new_name":"Mixer","unsaved":[],"padding":""#;
    let tail = "\"}";
    let body_of = |size: usize| {
        let body = format!("{head}{}{tail}", "x".repeat(size - head.len() - tail.len()));
        assert_eq!(body.len(), size);
        body
    };
    let url = format!("{base}/api/ide/rename");
    let session = [("X-Trust-Ide-Session", token.as_str())];

    let (status, answer) = post_raw_json(&url, &body_of(1_048_577), &session);
    assert_eq!(status, 413, "{answer}");
    assert_eq!(
        answer["denial_code"],
        json!("contract_violation"),
        "{answer}"
    );
    assert_eq!(
        files(&project),
        [LIB.to_string(), MAIN.to_string(), OTHER.to_string()]
    );
    let (status, answer) = post_raw_json(&url, &body_of(1_048_576), &session);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["result"]["edit_count"], json!(2), "{answer}");
}
