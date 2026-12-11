//! The project's settings file, `trust-lsp.toml` by any of its names, is a configuration document
//! (specification 14 §6.6.12): the server never reads it as Structured Text, and it gives the
//! file's links and configuration warnings from the file's text as it is open, pulled, or published
//! to a client that does not pull them, again when the files on disk change.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use tower_lsp::lsp_types::*;
use tower_lsp::{ClientSocket, LanguageServer};

use super::StLanguageServer;
use crate::state::uri_to_path;
use crate::test_support::{initialize_test_client, test_client, test_client_with_socket};

/// The settings file as it is saved: valid, with the project's sources in `src`.
const SAVED: &str = "[project]\ninclude_paths = [\"src\"]\n";

/// The settings file as it is open: it also names a standard-library profile that does not exist,
/// which `C002` reports.
const OPEN: &str = "[project]\ninclude_paths = [\"src\"]\nstdlib = \"everything\"\n";

/// A new project folder holding the settings file `name`, as `SAVED`, and an empty `src`; with the
/// file's URI.
fn project(name: &str) -> (PathBuf, Url) {
    let folder = trust_test_support::unique_temp_path("settings-file");
    fs::create_dir_all(folder.join("src")).expect("the project folder");
    let path = folder.join(name);
    fs::write(&path, SAVED).expect("the settings file");
    (folder, Url::from_file_path(&path).expect("a file URI"))
}

fn opened(uri: &Url, text: &str) -> DidOpenTextDocumentParams {
    DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: "toml".into(),
            version: 1,
            text: text.into(),
        },
    }
}

/// The client's change of line 2 of the open `uri`, which `SAVED` leaves empty, to `text`.
fn line_2_typed(uri: &Url, text: &str) -> DidChangeTextDocumentParams {
    DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(Range::new(Position::new(2, 0), Position::new(2, 0))),
            range_length: None,
            text: text.into(),
        }],
    }
}

fn closed(uri: &Url) -> DidCloseTextDocumentParams {
    DidCloseTextDocumentParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
    }
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.code {
            Some(NumberOrString::String(code)) => code.clone(),
            Some(NumberOrString::Number(code)) => code.to_string(),
            None => String::new(),
        })
        .collect()
}

/// The codes of the next diagnostics that the server publishes for `uri`.
async fn next_published(socket: &mut ClientSocket, uri: &Url) -> Vec<String> {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("the server publishes within 10 s")
            .expect("the client's socket stays open");
        if message.method() != "textDocument/publishDiagnostics" {
            continue;
        }
        let params: PublishDiagnosticsParams = serde_json::from_value(
            message
                .params()
                .cloned()
                .expect("the notification's params"),
        )
        .expect("publishDiagnostics params");
        if params.uri == *uri {
            return codes(&params.diagnostics);
        }
    }
}

/// An open `.trust-lsp.toml` is kept apart from the sources, as every configuration document is,
/// and the server still answers its links and its pulled warnings, from its text as it is open:
/// `C002` for the profile that only the open text names, and the link of its `include_paths`
/// entry. Wrong behaviour caught: the file read as Structured Text, or, once it is a configuration
/// document, its links and warnings lost or read from the saved file.
#[tokio::test]
async fn an_open_settings_file_gives_its_links_and_warnings_from_its_open_text() {
    let server = StLanguageServer::new(test_client());
    server.state.mark_index_first_pass_done();
    let (folder, settings) = project(".trust-lsp.toml");
    server.did_open(opened(&settings, OPEN)).await;

    assert!(server.state.get_document(&settings).is_none());
    assert!(server.state.ensure_document(&settings).is_none());
    let report = server
        .diagnostic(DocumentDiagnosticParams {
            text_document: TextDocumentIdentifier {
                uri: settings.clone(),
            },
            identifier: None,
            previous_result_id: None,
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a diagnostics answer");
    let DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(full)) = report
    else {
        panic!("a full diagnostics report");
    };
    assert_eq!(codes(&full.full_document_diagnostic_report.items), ["C002"]);

    let links = server
        .document_link(DocumentLinkParams {
            text_document: TextDocumentIdentifier {
                uri: settings.clone(),
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a links answer")
        .expect("the settings file's links");
    let targets: Vec<(u32, PathBuf)> = links
        .iter()
        .filter_map(|link| {
            let target = uri_to_path(link.target.as_ref()?)?;
            Some((link.range.start.line, target))
        })
        .collect();
    let src = fs::canonicalize(folder.join("src")).expect("the sources folder");
    assert!(
        targets.iter().any(|(line, target)| *line == 1
            && fs::canonicalize(target).is_ok_and(|target| target == src)),
        "the include path's link to {src:?}: {targets:?}"
    );
}

/// A client that does not pull diagnostics gets the settings file's warnings when it opens and
/// each time it changes, from its text as it is open, and an empty list when it closes. Wrong
/// behaviour caught: the warnings lost for such a client once the file no longer opens as a
/// source, read from the saved file, or left in its editor after the close.
#[tokio::test(flavor = "current_thread")]
async fn a_push_client_gets_the_settings_files_warnings_while_it_is_open() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    let (_, settings) = project("trust-lsp.toml");

    server.did_open(opened(&settings, SAVED)).await;
    assert_eq!(
        next_published(&mut socket, &settings).await,
        Vec::<String>::new()
    );
    server
        .did_change(line_2_typed(&settings, "stdlib = \"everything\"\n"))
        .await;
    assert_eq!(next_published(&mut socket, &settings).await, ["C002"]);
    server.did_close(closed(&settings)).await;
    assert_eq!(
        next_published(&mut socket, &settings).await,
        Vec::<String>::new()
    );
}

/// A client that does not pull diagnostics gets an open settings file's warnings again when files
/// change on disk, which they also rest on: `L001` while the package folder that the file names is
/// missing, none once the folder is created. Wrong behaviour caught: a warning left in the editor
/// after its cause is gone, until the user next types in the settings file.
#[tokio::test(flavor = "current_thread")]
async fn a_push_client_gets_the_settings_files_warnings_again_when_files_change_on_disk() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    let (folder, settings) = project("trust-lsp.toml");

    let text = "[dependencies]\nMyLib = { path = \"lib\" }\n";
    server.did_open(opened(&settings, text)).await;
    assert_eq!(next_published(&mut socket, &settings).await, ["L001"]);
    let source = folder.join("lib").join("Lib.st");
    fs::create_dir_all(folder.join("lib")).expect("the package folder");
    fs::write(&source, "FUNCTION Lib : INT\nLib := 1;\nEND_FUNCTION\n").expect("its source");
    server
        .did_change_watched_files(DidChangeWatchedFilesParams {
            changes: vec![FileEvent {
                uri: Url::from_file_path(&source).expect("a file URI"),
                typ: FileChangeType::CREATED,
            }],
        })
        .await;
    assert_eq!(
        next_published(&mut socket, &settings).await,
        Vec::<String>::new()
    );
}

/// Runs the server's handling of a notification about the settings file, which must not wait on
/// the client: the test's client answers no request, so a server that waits on it fails the test
/// within 10 s instead of hanging it.
async fn handled(notification: impl std::future::Future<Output = ()>) {
    tokio::time::timeout(Duration::from_secs(10), notification)
        .await
        .expect("the server handles the notification without waiting on the client");
}

/// A client that pulls diagnostics is published nothing for the settings file, whose warnings it
/// pulls, when the file opens, changes or closes, and the server waits on the client for none of
/// them. Wrong behaviour caught: the warnings published at each change, which VS Code shows beside
/// the workspace report's, and which load the file's dependencies at each keystroke, or the file
/// handled as a source, whose changes ask the client to pull again.
#[tokio::test(flavor = "current_thread")]
async fn a_pull_client_is_published_nothing_for_the_settings_file() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    server.state.set_diagnostic_pull_supported(true);
    server.state.set_diagnostic_refresh_supported(true);
    let (_, settings) = project("trustlsp.toml");

    handled(server.did_open(opened(&settings, SAVED))).await;
    assert!(socket.next().now_or_never().is_none(), "sent on open");
    handled(server.did_change(line_2_typed(&settings, "stdlib = \"everything\"\n"))).await;
    assert!(socket.next().now_or_never().is_none(), "sent on change");
    handled(server.did_close(closed(&settings))).await;
    assert!(socket.next().now_or_never().is_none(), "sent on close");
}
