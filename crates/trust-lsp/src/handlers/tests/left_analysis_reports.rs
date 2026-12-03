//! The workspace report of a file that leaves the analysis at its close or while it is open
//! (specification 14 §6.2). VS Code's client (vscode-languageclient 10.1.2) forgets a document's
//! result id when the document closes and keeps its diagnostics for a workspace report to replace,
//! so it supplies no id for such a file. The next report names the file with an empty report whose
//! result id is `left-analysis`, and the report after, asked with that id, without one.

use super::dropped_file_diagnostics::{full, item, project, workspace_items};
use super::*;
use tower_lsp::lsp_types::{
    DidChangeWatchedFilesParams, FileChangeType, FileEvent, Url, WorkspaceDocumentDiagnosticReport,
};

const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";

/// A program with an error, so that its report has diagnostics for the client to keep.
const SCRATCH: &str = "PROGRAM Scratch\n    Missing := 1;\nEND_PROGRAM\n";

/// The result id of a file's empty report as it leaves the analysis (§6.2).
const LEFT: &str = "left-analysis";

/// Marks `state`'s client as a pull-diagnostic client, as VS Code is.
fn pull_client(state: &ServerState) {
    state.set_diagnostic_pull_supported(true);
    state.set_diagnostic_refresh_supported(true);
}

/// How many of `items` name `uri`.
fn named(items: &[WorkspaceDocumentDiagnosticReport], uri: &Url) -> usize {
    items
        .iter()
        .filter(|item| match item {
            WorkspaceDocumentDiagnosticReport::Full(full) => &full.uri == uri,
            WorkspaceDocumentDiagnosticReport::Unchanged(unchanged) => &unchanged.uri == uri,
        })
        .count()
}

/// A file with an error in a folder outside the project, with its URI.
fn file_outside(name: &str) -> (PathBuf, Url) {
    let elsewhere = temp_dir(name);
    let path = elsewhere.join("Scratch.st");
    std::fs::write(&path, SCRATCH).expect("the file outside");
    (elsewhere, Url::from_file_path(&path).expect("a file uri"))
}

#[test]
fn a_closed_file_from_outside_every_project_folder_gets_an_empty_report_with_a_result_id() {
    // An open file from outside the project, with an error, is reported, then closed, and leaves
    // the analysis (§7.2.1). Asked without its id, as VS Code asks after the close, the next
    // report names it empty with the result id `left-analysis`; asked with that id, the report
    // after names it empty without one, and the next names it no more. Catches the old server,
    // which never named the file again, so its error stayed in the Problems view.
    let (root, state, _) = project("trust-lsp-left-loose", &[("Main.st", MAIN)]);
    pull_client(&state);
    let (elsewhere, scratch) = file_outside("trust-lsp-left-loose-elsewhere");
    state.open_document(scratch.clone(), 1, SCRATCH.to_string());
    let first = workspace_items(&state, &[]);
    let (_, errors) = item(&first, &scratch)
        .and_then(full)
        .expect("the open file's report");
    assert!(errors > 0, "its error: {first:?}");
    state.close_document(&scratch);

    let second = workspace_items(&state, &[]);
    assert_eq!(
        item(&second, &scratch).and_then(full),
        Some((Some(LEFT.to_string()), 0)),
        "emptied with the result id `left-analysis`: {second:?}"
    );
    let third = workspace_items(&state, &[(&scratch, LEFT)]);
    assert_eq!(
        item(&third, &scratch).and_then(full),
        Some((None, 0)),
        "emptied without a result id: {third:?}"
    );
    assert_eq!(named(&third, &scratch), 1, "named once: {third:?}");
    let fourth = workspace_items(&state, &[]);
    assert!(
        item(&fourth, &scratch).is_none(),
        "named no more: {fourth:?}"
    );
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(elsewhere);
}

#[test]
fn an_open_file_gone_from_disk_gets_an_empty_report_once_closed() {
    // A project file with an error is open and reported. Its file goes from disk, as when VS
    // Code's explorer renames or deletes an open file, and VS Code closes the document before its
    // watcher reports the change: the close finds no file and the document leaves the analysis.
    // Asked without its id, the next report names it empty with the result id `left-analysis`.
    // Catches the old server, which never named it again, so the old name's error stayed.
    let (root, state, uris) = project(
        "trust-lsp-left-gone",
        &[("Main.st", MAIN), ("Scratch.st", SCRATCH)],
    );
    pull_client(&state);
    let scratch = &uris[1];
    state.open_document(scratch.clone(), 1, SCRATCH.to_string());
    let first = workspace_items(&state, &[]);
    assert!(
        item(&first, scratch)
            .and_then(full)
            .is_some_and(|(_, errors)| errors > 0),
        "the open file's error: {first:?}"
    );
    std::fs::rename(root.join("Scratch.st"), root.join("Renamed.st")).expect("Scratch.st renamed");
    state.close_document(scratch);

    let second = workspace_items(&state, &[]);
    assert_eq!(
        item(&second, scratch).and_then(full),
        Some((Some(LEFT.to_string()), 0)),
        "emptied with the result id `left-analysis`: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_file_deleted_right_after_its_close_gets_an_empty_report() {
    // A project file with an error is open and reported, then closed while its file is still on
    // disk, so it stays in the analysis, and VS Code forgets its result id. Before the next report
    // the file is deleted and the watcher reports it. Asked without its id, the next report names
    // it empty with the result id `left-analysis`. Catches a record kept only at a close: the
    // client holds no id for the file yet, so its error would stay.
    let (root, state, uris) = project(
        "trust-lsp-left-deleted",
        &[("Main.st", MAIN), ("Scratch.st", SCRATCH)],
    );
    pull_client(&state);
    let scratch = &uris[1];
    state.open_document(scratch.clone(), 1, SCRATCH.to_string());
    let first = workspace_items(&state, &[]);
    assert!(
        item(&first, scratch)
            .and_then(full)
            .is_some_and(|(_, errors)| errors > 0),
        "the open file's error: {first:?}"
    );
    state.close_document(scratch);
    assert!(state.get_document(scratch).is_some(), "kept from disk");
    std::fs::remove_file(root.join("Scratch.st")).expect("Scratch.st deleted");
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(did_change_watched_files(
            &test_client(),
            &state,
            DidChangeWatchedFilesParams {
                changes: vec![FileEvent {
                    uri: scratch.clone(),
                    typ: FileChangeType::DELETED,
                }],
            },
        ));

    let second = workspace_items(&state, &[]);
    assert_eq!(
        item(&second, scratch).and_then(full),
        Some((Some(LEFT.to_string()), 0)),
        "emptied with the result id `left-analysis`: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_file_whose_id_the_client_still_holds_is_named_once() {
    // A client that kept the closed file's result id sends it back: the report names the file once,
    // empty and without a result id, as for any file that left. Catches a report that names the
    // file twice, the second time with `left-analysis`, which the client would apply last and
    // send back for one more round.
    let (root, state, _) = project("trust-lsp-left-held-id", &[("Main.st", MAIN)]);
    pull_client(&state);
    let (elsewhere, scratch) = file_outside("trust-lsp-left-held-id-elsewhere");
    state.open_document(scratch.clone(), 1, SCRATCH.to_string());
    let first = workspace_items(&state, &[]);
    let (id, _) = item(&first, &scratch)
        .and_then(full)
        .expect("the open file's report");
    let id = id.expect("its result id");
    state.close_document(&scratch);

    let second = workspace_items(&state, &[(&scratch, &id)]);
    assert_eq!(named(&second, &scratch), 1, "named once: {second:?}");
    assert_eq!(
        item(&second, &scratch).and_then(full),
        Some((None, 0)),
        "emptied without a result id: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(elsewhere);
}

#[test]
fn a_file_back_in_the_analysis_before_the_next_report_gets_no_empty_report() {
    // A reported project file is deleted and comes back (indexed again, as after a checkout), and
    // the memory budget evicts its text, so the report leaves it out. It gets no empty report, and
    // the client keeps its diagnostics. Catches a report that empties every file that left,
    // whether or not the analysis covers it again.
    let padding = format!("(* {} *)", "A".repeat(600_000));
    let motor = format!("FUNCTION_BLOCK Motor\nEND_FUNCTION_BLOCK\n{padding}\n");
    let main =
        format!("PROGRAM Main\nVAR\n    fb : Motor;\nEND_VAR\n    fb();\nEND_PROGRAM\n{padding}\n");
    let root = temp_dir("trust-lsp-left-back");
    std::fs::write(
        root.join("trust-lsp.toml"),
        "[indexing]\nmemory_budget_mb = 1\nevict_to_percent = 75\n",
    )
    .expect("the configuration");
    let state = ServerState::new();
    state.set_workspace_config(
        Url::from_directory_path(&root).expect("a folder uri"),
        ProjectConfig::load(&root),
    );
    pull_client(&state);
    let file = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::write(&path, text).expect("the file");
        Url::from_file_path(&path).expect("a file uri")
    };
    let motor_uri = file("Motor.st", &motor);
    state.index_document(motor_uri.clone(), motor.clone());
    let first = workspace_items(&state, &[]);
    assert!(item(&first, &motor_uri).is_some(), "Motor.st reported");
    assert!(state.remove_document(&motor_uri).is_some(), "Motor.st left");
    state.index_document(motor_uri.clone(), motor);
    let main_uri = file("Main.st", &main);
    state.index_document(main_uri, main);
    assert!(
        state.get_document(&motor_uri).is_none(),
        "the budget evicted Motor.st's text"
    );

    let second = workspace_items(&state, &[]);
    assert!(
        item(&second, &motor_uri).is_none(),
        "no report for Motor.st, back in the analysis: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_push_client_keeps_no_record_of_files_that_left() {
    // A push client never asks for a workspace report, so nothing would ever take a record from
    // the server's list. Catches a record kept for every client, which grows for the session.
    let (root, state, _) = project("trust-lsp-left-push", &[("Main.st", MAIN)]);
    let (elsewhere, scratch) = file_outside("trust-lsp-left-push-elsewhere");
    state.open_document(scratch.clone(), 1, SCRATCH.to_string());
    let _ = workspace_items(&state, &[]);
    state.close_document(&scratch);
    assert!(state.left_analysis().is_empty(), "no record kept");
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(elsewhere);
}
