//! The unchanged workspace report of a file whose URI the client spells otherwise than the server
//! (specification 14 §6.2): VS Code sends a previous result id back under its own spelling of the
//! reported URI, `file:///c%3A/...` for `file:///C:/...` and `%28` for a parenthesis, and asks for
//! a workspace report again 2 s after each answer. The id matches the file by its decoded path, so
//! an unchanged file gets an unchanged report instead of all its diagnostics again.

use super::dropped_file_diagnostics::{full, item, project, workspace_items};
use tower_lsp::lsp_types::{Url, WorkspaceDocumentDiagnosticReport};

/// A program with an error, so that its full report has diagnostics.
const ONE_ERROR: &str = "PROGRAM Main\n    Missing := 1;\nEND_PROGRAM\n";

/// The same program with a second error.
const TWO_ERRORS: &str = "PROGRAM Main\n    Missing := 1;\n    Other := 2;\nEND_PROGRAM\n";

/// `uri` as VS Code spells it, for a path without a drive letter: parentheses percent-encoded.
fn vs_code_spelling(uri: &Url) -> Url {
    Url::parse(&uri.as_str().replace('(', "%28").replace(')', "%29")).expect("VS Code's uri")
}

/// The result id of `uri`'s unchanged item, or `None` for a full item or none.
fn unchanged(items: &[WorkspaceDocumentDiagnosticReport], uri: &Url) -> Option<String> {
    match item(items, uri)? {
        WorkspaceDocumentDiagnosticReport::Unchanged(unchanged) => Some(
            unchanged
                .unchanged_document_diagnostic_report
                .result_id
                .clone(),
        ),
        WorkspaceDocumentDiagnosticReport::Full(_) => None,
    }
}

#[test]
fn an_unchanged_file_under_vs_codes_spelling_gets_an_unchanged_workspace_report() {
    // A project folder named `... (2)` holds Main.st, with an error, and trust-lsp.toml. Asked
    // with their ids under VS Code's spelling, the next report answers both unchanged. Catches a
    // lookup of the ids by the URI's text: each file would come back in full, with all its
    // diagnostics, every 2 s, and on Windows every closed file would.
    let (root, state, uris) = project(
        "trust-lsp-unchanged-spelling (2)",
        &[("Main.st", ONE_ERROR)],
    );
    let main = &uris[0];
    let config = Url::from_file_path(root.join("trust-lsp.toml")).expect("a file uri");
    let first = workspace_items(&state, &[]);
    let (main_id, errors) = item(&first, main)
        .and_then(full)
        .expect("Main.st's full report");
    let main_id = main_id.expect("its result id");
    assert!(errors > 0, "Main.st's error: {first:?}");
    let (config_id, _) = item(&first, &config)
        .and_then(full)
        .expect("trust-lsp.toml's full report");
    let config_id = config_id.expect("its result id");
    let (main_vscode, config_vscode) = (vs_code_spelling(main), vs_code_spelling(&config));
    assert!(main_vscode != *main && config_vscode != config);

    let second = workspace_items(
        &state,
        &[(&main_vscode, &main_id), (&config_vscode, &config_id)],
    );
    assert_eq!(
        unchanged(&second, main),
        Some(main_id),
        "Main.st unchanged: {second:?}"
    );
    assert_eq!(
        unchanged(&second, &config),
        Some(config_id),
        "trust-lsp.toml unchanged: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_changed_file_under_vs_codes_spelling_gets_a_full_workspace_report() {
    // Main.st gains a second error. Asked with its old id under VS Code's spelling, the next
    // report gives it in full, with a new id and both errors. Catches a lookup that finds the
    // file's id by its path and answers unchanged without comparing it.
    let (root, state, uris) = project("trust-lsp-changed-spelling (2)", &[("Main.st", ONE_ERROR)]);
    let main = &uris[0];
    let first = workspace_items(&state, &[]);
    let (old_id, old_errors) = item(&first, main)
        .and_then(full)
        .expect("Main.st's full report");
    let old_id = old_id.expect("its result id");

    std::fs::write(root.join("Main.st"), TWO_ERRORS).expect("Main.st changed");
    state.index_document(main.clone(), TWO_ERRORS.to_string());
    let second = workspace_items(&state, &[(&vs_code_spelling(main), &old_id)]);
    let (new_id, new_errors) = item(&second, main)
        .and_then(full)
        .expect("Main.st's full report, as it changed");
    assert!(
        new_id.is_some_and(|id| id != old_id) && new_errors > old_errors,
        "a new id and both errors, after {old_errors} error(s) under {old_id}: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(windows)]
#[test]
fn an_unchanged_file_under_vs_codes_drive_letter_gets_an_unchanged_workspace_report() {
    // VS Code sends back `file:///c%3A/...` for the server's `file:///C:/...`. Catches a lookup
    // by the URI's text, or by a path that keeps the drive letter's case: on Windows every closed
    // file would come back in full every 2 s.
    let (root, state, uris) = project("trust-lsp-unchanged-drive", &[("Main.st", ONE_ERROR)]);
    let main = &uris[0];
    let first = workspace_items(&state, &[]);
    let (id, _) = item(&first, main)
        .and_then(full)
        .expect("Main.st's full report");
    let id = id.expect("its result id");
    let (drive, rest) = main
        .as_str()
        .strip_prefix("file:///")
        .and_then(|rest| rest.split_once(':'))
        .expect("a drive letter");
    let main_vscode = Url::parse(&format!("file:///{}%3A{rest}", drive.to_ascii_lowercase()))
        .expect("VS Code's uri");
    assert_ne!(&main_vscode, main);

    let second = workspace_items(&state, &[(&main_vscode, &id)]);
    assert_eq!(
        unchanged(&second, main),
        Some(id),
        "Main.st unchanged: {second:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}
