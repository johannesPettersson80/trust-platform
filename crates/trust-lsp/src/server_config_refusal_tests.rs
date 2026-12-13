//! The runtime's refusal of an open `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` or
//! `opcua_client.toml`, which the server gives while the file is typed (specification 14 §6.6.12;
//! specification 25 §12.3): published to a client that does not pull diagnostics, as the settings
//! file's warnings are, and answered to a pull.

use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use tower_lsp::lsp_types::*;
use tower_lsp::{ClientSocket, LanguageServer};

use super::StLanguageServer;
use crate::test_support::{initialize_test_client, test_client_with_socket};

/// An `io.toml` that the runtime takes: one loopback driver.
const TAKEN: &str = "[[io.drivers]]\nname = \"loopback\"\n";

fn uri(name: &str) -> Url {
    Url::parse(&format!("file:///plant/{name}")).expect("a file URI")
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

/// The client's change, to version `version`, of the text between `from` and `to` on line 1, such
/// as the driver's name in `TAKEN`, to `name`.
fn name_typed(
    uri: &Url,
    version: i32,
    (from, to): (u32, u32),
    name: &str,
) -> DidChangeTextDocumentParams {
    DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri.clone(),
            version,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(Range::new(Position::new(1, from), Position::new(1, to))),
            range_length: None,
            text: name.into(),
        }],
    }
}

fn closed(uri: &Url) -> DidCloseTextDocumentParams {
    DidCloseTextDocumentParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
    }
}

/// The code, message and range of each diagnostic.
type Found = Vec<(String, String, Range)>;

/// The code, message and range of each of `diagnostics`.
fn found(diagnostics: &[Diagnostic]) -> Found {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let code = match &diagnostic.code {
                Some(NumberOrString::String(code)) => code.clone(),
                other => format!("{other:?}"),
            };
            (code, diagnostic.message.clone(), diagnostic.range)
        })
        .collect()
}

/// The next diagnostics that the server publishes for `uri`.
async fn next_published(socket: &mut ClientSocket, uri: &Url) -> Found {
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
            return found(&params.diagnostics);
        }
    }
}

/// Runs the server's handling of a notification, which must not wait on the client: the test's
/// client answers no request, so a server that waits on it fails the test within 10 s instead of
/// hanging it.
async fn handled(notification: impl std::future::Future<Output = ()>) {
    tokio::time::timeout(Duration::from_secs(10), notification)
        .await
        .expect("the server handles the notification without waiting on the client");
}

/// The runtime's refusal of the driver's empty name: on its `name`, line 1.
fn empty_name() -> Found {
    vec![(
        "config.io".into(),
        "io.drivers[0].name must not be empty".into(),
        Range::new(Position::new(1, 0), Position::new(1, 4)),
    )]
}

/// A client that does not pull diagnostics gets the runtime's refusal of an open `io.toml` when it
/// opens and each time it changes, from its text as it is open, and an empty list once the runtime
/// takes the text again and when it closes. Wrong behaviour caught: the refusal shown only after
/// Compile, read from the saved file, or left in the editor after the fix or the close.
#[tokio::test(flavor = "current_thread")]
async fn a_push_client_gets_the_runtimes_refusal_while_the_file_is_open() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    let io = uri("io.toml");

    handled(server.did_open(opened(&io, TAKEN))).await;
    assert_eq!(next_published(&mut socket, &io).await, Found::new());
    handled(server.did_change(name_typed(&io, 2, (8, 16), ""))).await;
    assert_eq!(next_published(&mut socket, &io).await, empty_name());
    handled(server.did_change(name_typed(&io, 3, (8, 8), "loopback"))).await;
    assert_eq!(next_published(&mut socket, &io).await, Found::new());
    handled(server.did_close(closed(&io))).await;
    assert_eq!(next_published(&mut socket, &io).await, Found::new());
}

/// A client that pulls diagnostics is published nothing for an open `io.toml`, and a pull answers
/// the runtime's refusal of its text. Wrong behaviour caught: the refusal published beside the
/// pulled one, or a pull that answers nothing.
#[tokio::test(flavor = "current_thread")]
async fn a_pull_client_pulls_the_runtimes_refusal() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    server.state.set_diagnostic_pull_supported(true);
    server.state.set_diagnostic_refresh_supported(true);
    let io = uri("io.toml");

    handled(server.did_open(opened(&io, "[[io.drivers]]\nname = \"\"\n"))).await;
    assert!(socket.next().now_or_never().is_none(), "sent on open");
    let report = server
        .diagnostic(DocumentDiagnosticParams {
            text_document: TextDocumentIdentifier { uri: io.clone() },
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
    assert_eq!(
        found(&full.full_document_diagnostic_report.items),
        empty_name()
    );
    handled(server.did_close(closed(&io))).await;
    assert!(socket.next().now_or_never().is_none(), "sent on close");
}

/// A configuration document that the runtime does not check and whose settings name no variable
/// of the program, `fleet.toml`, gets nothing published when it opens. Wrong behaviour caught: an
/// empty list published for every configuration document, which clears another tool's diagnostics
/// of the file.
#[tokio::test(flavor = "current_thread")]
async fn a_file_whose_diagnostics_the_server_does_not_give_gets_nothing() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    let fleet = uri("fleet.toml");

    handled(server.did_open(opened(&fleet, "[fleet]\nname = 1\n"))).await;
    assert!(socket.next().now_or_never().is_none(), "sent on open");
}

/// A client that does not pull diagnostics gets the refusal of an open `simulation.toml` that the
/// simulation makes when it starts, which Compile now makes too (specification 14 §6.6.12,
/// specification 25 §12.3, specification 11 §6.8.1c): `seed = -1`, which is neither a whole number
/// nor `"random"` (specification 46 §3.1), on the value, line 1 from column 7 to 9, with the code
/// `config.simulation`; an empty list once the seed is 1, and when the file closes. Wrong
/// behaviour caught: a file that Start refuses shown without an error while it is typed, or the
/// error left in the editor after the fix or the close.
#[tokio::test(flavor = "current_thread")]
async fn a_push_client_gets_the_simulations_refusal_of_a_simulation_toml() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    let simulation = uri("simulation.toml");

    handled(server.did_open(opened(&simulation, "[simulation]\nseed = -1\n"))).await;
    assert_eq!(
        next_published(&mut socket, &simulation).await,
        vec![(
            "config.simulation".into(),
            "simulation.seed must be an integer from 0 to 18446744073709551615 or 'random'".into(),
            Range::new(Position::new(1, 7), Position::new(1, 9)),
        )]
    );
    handled(server.did_change(name_typed(&simulation, 2, (7, 9), "1"))).await;
    assert_eq!(next_published(&mut socket, &simulation).await, Found::new());
    handled(server.did_close(closed(&simulation))).await;
    assert_eq!(next_published(&mut socket, &simulation).await, Found::new());
}
