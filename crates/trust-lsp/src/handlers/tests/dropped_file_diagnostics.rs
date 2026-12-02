//! The workspace diagnostic report of a file that left the analysis (specification 14 §6.2): VS
//! Code's client (vscode-languageclient 10.1.2) keeps a closed file's diagnostics from a workspace
//! report until a later report names the file again, and sends back the result id of each file it
//! holds one for. A file the analysis no longer covers therefore gets one empty report without a
//! result id, and a file it still covers gets none.

use super::*;
use tower_lsp::lsp_types::{
    DidChangeWatchedFilesParams, FileChangeType, FileEvent, PreviousResultId, Url,
    WorkspaceDiagnosticParams, WorkspaceDiagnosticReportResult, WorkspaceDocumentDiagnosticReport,
};

const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";

/// A program with an error, so that its report has diagnostics for the client to keep.
const EXTRA: &str = "PROGRAM Extra\n    Missing := 1;\nEND_PROGRAM\n";

/// The items of the workspace report asked with the client's `previous` result ids.
pub(super) fn workspace_items(
    state: &ServerState,
    previous: &[(&Url, &str)],
) -> Vec<WorkspaceDocumentDiagnosticReport> {
    let params = WorkspaceDiagnosticParams {
        identifier: None,
        previous_result_ids: previous
            .iter()
            .map(|(uri, value)| PreviousResultId {
                uri: (*uri).clone(),
                value: (*value).to_string(),
            })
            .collect(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    };
    match workspace_diagnostic(state, params).expect("a workspace report") {
        WorkspaceDiagnosticReportResult::Report(report) => report.items,
        WorkspaceDiagnosticReportResult::Partial(_) => panic!("a whole report"),
    }
}

/// The item of `items` that names `uri`.
pub(super) fn item<'a>(
    items: &'a [WorkspaceDocumentDiagnosticReport],
    uri: &Url,
) -> Option<&'a WorkspaceDocumentDiagnosticReport> {
    items.iter().find(|item| match item {
        WorkspaceDocumentDiagnosticReport::Full(full) => &full.uri == uri,
        WorkspaceDocumentDiagnosticReport::Unchanged(unchanged) => &unchanged.uri == uri,
    })
}

/// A full item's result id and its number of diagnostics; `None` for an unchanged item.
pub(super) fn full(item: &WorkspaceDocumentDiagnosticReport) -> Option<(Option<String>, usize)> {
    match item {
        WorkspaceDocumentDiagnosticReport::Full(full) => Some((
            full.full_document_diagnostic_report.result_id.clone(),
            full.full_document_diagnostic_report.items.len(),
        )),
        WorkspaceDocumentDiagnosticReport::Unchanged(_) => None,
    }
}

/// A project folder holding an empty `trust-lsp.toml` and `files`, each indexed as a closed file
/// of the folder's project; with the files' URIs in their order.
pub(super) fn project(name: &str, files: &[(&str, &str)]) -> (PathBuf, Arc<ServerState>, Vec<Url>) {
    let root = temp_dir(name);
    std::fs::write(root.join("trust-lsp.toml"), "").expect("the configuration");
    let state = Arc::new(ServerState::new());
    state.set_workspace_config(
        Url::from_directory_path(&root).expect("a folder uri"),
        ProjectConfig::load(&root),
    );
    let uris = files
        .iter()
        .map(|(file, text)| {
            let path = root.join(file);
            std::fs::write(&path, text).expect("the file");
            let uri = Url::from_file_path(&path).expect("a file uri");
            state.index_document(uri.clone(), (*text).to_string());
            uri
        })
        .collect();
    (root, state, uris)
}

#[test]
fn a_deleted_file_gets_one_empty_workspace_report_without_a_result_id() {
    // A closed file deleted on disk leaves the analysis. The next report, asked with the file's
    // result id, names it in an empty full report without a result id: its error leaves the
    // client's view, and the client stops sending the id, so the report after names it no more.
    // Catches a server that reports only the files it holds, which leaves the deleted file's error
    // in VS Code's Problems view until VS Code restarts, and an empty report with a result id,
    // which the client would send back for ever.
    let (root, state, uris) = project(
        "trust-lsp-dropped-deleted",
        &[("Main.st", MAIN), ("Extra.st", EXTRA)],
    );
    let (main, extra) = (&uris[0], &uris[1]);
    let first = workspace_items(&state, &[]);
    let (extra_id, errors) = item(&first, extra)
        .and_then(full)
        .expect("Extra.st's full report");
    let extra_id = extra_id.expect("its result id");
    assert!(errors > 0, "Extra.st's error: {first:?}");
    let (main_id, _) = item(&first, main)
        .and_then(full)
        .expect("Main.st's full report");
    let main_id = main_id.expect("its result id");

    std::fs::remove_file(root.join("Extra.st")).expect("Extra.st deleted");
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(did_change_watched_files(
            &test_client(),
            &state,
            DidChangeWatchedFilesParams {
                changes: vec![FileEvent {
                    uri: extra.clone(),
                    typ: FileChangeType::DELETED,
                }],
            },
        ));

    let second = workspace_items(&state, &[(main, &main_id), (extra, &extra_id)]);
    assert_eq!(
        item(&second, extra).and_then(full),
        Some((None, 0)),
        "the deleted Extra.st, emptied once without a result id: {second:?}"
    );
    assert!(
        item(&second, main).is_some(),
        "Main.st still reported: {second:?}"
    );
    // Asked without the id, as the client asks once the empty report cleared it.
    let third = workspace_items(&state, &[(main, &main_id)]);
    assert!(
        item(&third, extra).is_none(),
        "Extra.st named no more: {third:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_library_file_that_the_configuration_stops_naming_gets_an_empty_workspace_report() {
    // A closed library file leaves the analysis when `trust-lsp.toml` stops naming its library
    // (§7.6). The next report, asked with the file's result id, names it in an empty full report
    // without a result id. Catches a server that reports only the files it holds: VS Code would
    // keep the library file's error until it restarts.
    let root = temp_dir("trust-lsp-dropped-library");
    for (path, text) in [
        (
            "trust-lsp.toml",
            "[project]\ninclude_paths = [\"src\"]\n\n[[libraries]]\nname = \"vendor\"\npath = \"vendor\"\n",
        ),
        ("src/Main.st", MAIN),
        ("vendor/Extra.st", EXTRA),
    ] {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        std::fs::write(&file, text).expect("a file");
    }
    let state = Arc::new(ServerState::new());
    state.set_workspace_folders(vec![Url::from_directory_path(&root).expect("a folder uri")]);
    index_workspace(&test_client(), &state).await;
    let extra = state
        .documents()
        .into_iter()
        .map(|doc| doc.uri)
        .find(|uri| uri.path().ends_with("vendor/Extra.st"))
        .expect("the library's Extra.st indexed");
    let first = workspace_items(&state, &[]);
    let (id, errors) = item(&first, &extra)
        .and_then(full)
        .expect("Extra.st's full report");
    let id = id.expect("its result id");
    assert!(errors > 0, "Extra.st's error: {first:?}");

    std::fs::write(
        root.join("trust-lsp.toml"),
        "[project]\ninclude_paths = [\"src\"]\n",
    )
    .expect("trust-lsp.toml without the library");
    index_workspace(&test_client(), &state).await;
    let second = workspace_items(&state, &[(&extra, &id)]);
    assert_eq!(
        item(&second, &extra).and_then(full),
        Some((None, 0)),
        "the dropped library's Extra.st, emptied without a result id: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_document_whose_text_was_evicted_gets_no_empty_workspace_report() {
    // Under its memory budget the server evicts a closed file's text but keeps the file in the
    // analysis; the report leaves such a file out, and the client keeps its last diagnostics.
    // Catches a server that empties every file it does not report, which clears the problems of a
    // file the project still has.
    let padding = format!("(* {} *)", "A".repeat(600_000));
    let motor = format!("FUNCTION_BLOCK Motor\nEND_FUNCTION_BLOCK\n{padding}\n");
    let main =
        format!("PROGRAM Main\nVAR\n    fb : Motor;\nEND_VAR\n    fb();\nEND_PROGRAM\n{padding}\n");
    let root = temp_dir("trust-lsp-dropped-evicted");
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
    let mut uris = Vec::new();
    for (file, text) in [("Motor.st", motor), ("Main.st", main)] {
        let path = root.join(file);
        std::fs::write(&path, &text).expect("the file");
        let uri = Url::from_file_path(&path).expect("a file uri");
        state.index_document(uri.clone(), text);
        uris.push(uri);
    }
    let motor = &uris[0];
    assert!(
        state.get_document(motor).is_none(),
        "the budget evicted Motor.st's text"
    );

    let items = workspace_items(&state, &[(motor, "an earlier result")]);
    assert!(
        item(&items, motor).is_none(),
        "no report for the evicted Motor.st, so its diagnostics stay: {items:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn vs_codes_spelling_of_a_covered_files_uri_gets_no_empty_workspace_report() {
    // VS Code sends back a reported URI in its own spelling, which percent-encodes characters
    // such as parentheses that the server leaves as they are: `Project%20%282%29` for the
    // server's `Project%20(2)`. A URI matches by its decoded path, so a file and a configuration
    // of a folder named `... (2)` get no empty report. Catches a server that compares the
    // client's URIs with its own as text: it would follow each such file's full report with an
    // empty one for the same file, which VS Code applies last, so its problems would leave the
    // Problems view.
    let (root, state, uris) = project("trust-lsp-dropped-spelling (2)", &[("Main.st", EXTRA)]);
    let main = &uris[0];
    let config = Url::from_file_path(root.join("trust-lsp.toml")).expect("a file uri");
    let vscode = |uri: &Url| {
        Url::parse(&uri.as_str().replace('(', "%28").replace(')', "%29")).expect("VS Code's uri")
    };
    let (main_vscode, config_vscode) = (vscode(main), vscode(&config));
    assert!(main_vscode != *main && config_vscode != config);

    let items = workspace_items(
        &state,
        &[
            (&main_vscode, "an earlier result"),
            (&config_vscode, "an earlier result"),
        ],
    );
    assert!(
        item(&items, &main_vscode).is_none() && item(&items, &config_vscode).is_none(),
        "no empty report for VS Code's spelling of Main.st or of trust-lsp.toml: {items:?}"
    );
    let (_, errors) = item(&items, main)
        .and_then(full)
        .expect("Main.st's full report under the server's uri");
    assert!(errors > 0, "Main.st's error: {items:?}");
    assert!(
        item(&items, &config).is_some(),
        "trust-lsp.toml reported under the server's uri: {items:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(windows)]
#[test]
fn vs_codes_spelling_of_a_drive_letter_gets_no_empty_workspace_report() {
    // VS Code sends back `file:///c%3A/...` for the server's `file:///C:/...`: the drive letter
    // in lower case, its colon percent-encoded. Catches a server that matches the client's URIs by
    // text, or by a path that keeps the drive letter's case: on Windows it would empty every
    // closed file's diagnostics on each workspace report.
    let (root, state, uris) = project("trust-lsp-dropped-drive", &[("Main.st", EXTRA)]);
    let main = &uris[0];
    let (drive, rest) = main
        .as_str()
        .strip_prefix("file:///")
        .and_then(|rest| rest.split_once(':'))
        .expect("a drive letter");
    let main_vscode = Url::parse(&format!("file:///{}%3A{rest}", drive.to_ascii_lowercase()))
        .expect("VS Code's uri");
    assert_ne!(&main_vscode, main);

    let items = workspace_items(&state, &[(&main_vscode, "an earlier result")]);
    assert!(
        item(&items, &main_vscode).is_none(),
        "no empty report for VS Code's spelling of Main.st: {items:?}"
    );
    assert!(
        item(&items, main)
            .and_then(full)
            .is_some_and(|(_, errors)| errors > 0),
        "Main.st's full report under the server's uri: {items:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}
