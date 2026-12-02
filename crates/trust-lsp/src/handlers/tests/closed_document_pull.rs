//! A diagnostic pull for a document the server holds no text for (specification 14 §7.2.1). VS
//! Code pulls a closing document's diagnostics once more and sends that pull before `didClose`, but
//! the server takes it after the close when the pull waits for the first index pass. A file from
//! outside every project folder left the analysis at its close, so the pull must not read it back.

use super::*;
use tower_lsp::lsp_types::{
    DocumentDiagnosticParams, DocumentDiagnosticReport, DocumentDiagnosticReportResult,
    TextDocumentIdentifier, Url,
};

/// A program with an error, so that its pulled report has diagnostics.
const ONE_ERROR: &str = "PROGRAM Main\n    Missing := 1;\nEND_PROGRAM\n";

/// The number of diagnostics in `uri`'s pulled full report.
fn pulled_diagnostics(state: &ServerState, uri: &Url) -> usize {
    let result = document_diagnostic(
        state,
        DocumentDiagnosticParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            identifier: None,
            previous_result_id: None,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    );
    match result {
        DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(full)) => {
            full.full_document_diagnostic_report.items.len()
        }
        other => panic!("{uri}: a full report, got {other:?}"),
    }
}

/// A server whose one workspace folder is the project `root`, with the default configuration.
fn workspace(root: &std::path::Path) -> ServerState {
    let state = ServerState::new();
    state.set_workspace_config(
        Url::from_file_path(root).expect("a folder uri"),
        ProjectConfig::from_contents(root, Some(root.join("trust-lsp.toml")), ""),
    );
    state
}

#[test]
fn a_pull_after_the_close_of_a_file_outside_every_project_folder_reads_nothing() {
    // The file, with an error, is pulled while open, then closed and pulled again. Catches the
    // pull that read the closed file back from disk: it came back into the analysis, closed, and
    // its declarations and problems stayed there, as before G160.
    let root = temp_dir("trust-lsp-pull-project");
    let elsewhere = temp_dir("trust-lsp-pull-elsewhere");
    let path = elsewhere.join("Scratch.st");
    std::fs::write(&path, ONE_ERROR).expect("the file outside");
    let uri = Url::from_file_path(&path).expect("a file uri");
    for state in [workspace(&root), ServerState::new()] {
        state.open_document(uri.clone(), 1, ONE_ERROR.to_string());
        assert!(pulled_diagnostics(&state, &uri) > 0, "its error while open");
        state.close_document(&uri);

        assert_eq!(
            pulled_diagnostics(&state, &uri),
            0,
            "an empty report after the close"
        );
        assert!(
            state.get_document(&uri).is_none(),
            "the pull read the closed file back into the analysis"
        );
    }
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(elsewhere);
}

#[test]
fn a_pull_for_a_project_file_without_its_text_reads_it_from_disk() {
    // A project file the server holds no text for (not indexed yet, or its text evicted under the
    // memory budget) is read from disk and reported. Catches a pull that answers every document
    // without text with an empty report, which would hide a project file's errors.
    let root = temp_dir("trust-lsp-pull-unread");
    let path = root.join("Main.st");
    std::fs::write(&path, ONE_ERROR).expect("the project file");
    let uri = Url::from_file_path(&path).expect("a file uri");
    let state = workspace(&root);
    assert!(state.get_document(&uri).is_none(), "not indexed yet");

    assert!(
        pulled_diagnostics(&state, &uri) > 0,
        "its error, read from disk"
    );
    assert!(state.get_document(&uri).is_some(), "now in the analysis");
    let _ = std::fs::remove_dir_all(root);
}
