//! The warning for a socket block's literal address that the project's `runtime.toml` does not
//! allow, which the server shows at the call (specification 49 §8 item 5): from the open source,
//! with the declarations of the files its project sees and the `runtime.toml` as it is saved,
//! published to a client that does not pull diagnostics and answered to a pull, and checked again
//! when `runtime.toml` changes on disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::{FutureExt, SinkExt, StreamExt};
use tower_lsp::lsp_types::*;
use tower_lsp::{ClientSocket, LanguageServer};

use super::StLanguageServer;
use crate::test_support::{initialize_test_client, test_client_with_socket};

const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

/// A program with three TCP clients whose addresses are literals: `scale` gives
/// `10.0.0.7:4001` at its call (line 5), `spare` gives `10.0.0.5:4001` at its call (line 6), and
/// the call of `far` (line 7) gives no address, which `far`'s initial value in the global list of
/// `GLOBALS`, another file, gives: `10.0.0.9:4003`. Each call starts after four spaces.
const MAIN: &str = "PROGRAM Main
VAR
    scale : Comm.TcpClient;
    spare : Comm.TcpClient;
END_VAR
    scale(Enable := TRUE, Host := '10.0.0.7', Port := 4001);
    spare(Enable := TRUE, Host := '10.0.0.5', Port := 4001);
    far(Enable := TRUE);
END_PROGRAM
";

/// The global list that declares `far`, in a file of its own that is not open.
const GLOBALS: &str = "VAR_GLOBAL
    far : Comm.TcpClient := (Host := '10.0.0.9', Port := 4003);
END_VAR
";

/// Another program, in a file that is not open, whose client connects to `10.0.0.6:4001`: its
/// warning belongs to its own file, not to `main.st`.
const LINE: &str = "PROGRAM Line
VAR
    printer : Comm.TcpClient;
END_VAR
    printer(Enable := TRUE, Host := '10.0.0.6', Port := 4001);
END_PROGRAM
";

/// A complete `runtime.toml`, which the runtime loads, without its socket lists.
const RUNTIME_TOML: &str = "[bundle]
version = 1

[resource]
name = \"Probe\"
cycle_interval_ms = 10

[runtime.control]
endpoint = \"unix:///tmp/trust-lsp-socket-warnings.sock\"
mode = \"production\"
debug_enabled = false

[runtime.log]
level = \"info\"

[runtime.retain]
mode = \"none\"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 1000
action = \"halt\"

[runtime.fault]
policy = \"halt\"
";

/// The `runtime.toml` whose `connect` list holds `connect`.
fn runtime_toml(connect: &[&str]) -> String {
    let entries: Vec<String> = connect.iter().map(|entry| format!("\"{entry}\"")).collect();
    format!(
        "{RUNTIME_TOML}\n[runtime.sockets]\nconnect = [{}]\n",
        entries.join(", ")
    )
}

/// A new project folder with `src/comm.st`, `src/globals.st`, `src/line.st` and `src/main.st`, and
/// with `runtime.toml` as given; with the folder and the URI of `src/main.st`.
fn project(runtime_toml: Option<&str>) -> (PathBuf, Url) {
    let folder = trust_test_support::unique_temp_path("socket-warnings");
    fs::create_dir_all(folder.join("src")).expect("the project folder");
    if let Some(text) = runtime_toml {
        fs::write(folder.join("runtime.toml"), text).expect("runtime.toml");
    }
    fs::write(folder.join("src/comm.st"), COMM).expect("comm.st");
    fs::write(folder.join("src/globals.st"), GLOBALS).expect("globals.st");
    fs::write(folder.join("src/line.st"), LINE).expect("line.st");
    fs::write(folder.join("src/main.st"), MAIN).expect("main.st");
    let main = Url::from_file_path(folder.join("src/main.st")).expect("a file URI");
    (folder, main)
}

/// Indexes the project's files that are not open, as the workspace's indexing does.
fn index_the_other_files(server: &StLanguageServer, folder: &Path) {
    for (name, text) in [
        ("src/comm.st", COMM),
        ("src/globals.st", GLOBALS),
        ("src/line.st", LINE),
    ] {
        let uri = Url::from_file_path(folder.join(name)).expect("a file URI");
        server
            .state
            .index_document(uri, text.to_string())
            .expect("the file is indexed");
    }
}

fn opened(uri: &Url) -> DidOpenTextDocumentParams {
    DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: "structured-text".into(),
            version: 1,
            text: MAIN.into(),
        },
    }
}

/// The event that `runtime.toml` changed on disk.
fn runtime_toml_changed(folder: &Path) -> DidChangeWatchedFilesParams {
    DidChangeWatchedFilesParams {
        changes: vec![FileEvent {
            uri: Url::from_file_path(folder.join("runtime.toml")).expect("a file URI"),
            typ: FileChangeType::CHANGED,
        }],
    }
}

/// The message and range of each `sockets` warning of `diagnostics`, which must be warnings of
/// the server.
fn sockets(diagnostics: &[Diagnostic]) -> Vec<(String, Range)> {
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Some(NumberOrString::String("sockets".to_string())))
        .map(|diagnostic| {
            assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::WARNING));
            assert_eq!(diagnostic.source.as_deref(), Some("truST"));
            (diagnostic.message.clone(), diagnostic.range)
        })
        .collect()
}

/// The warnings of `MAIN` under `connect = ["10.0.0.5:4001"]`: `scale`'s call, the 55 characters
/// from line 5 column 4, and `far`'s call, the 19 characters from line 7 column 4, with the
/// sentences `ctl diagnose` gives (specification 49 §8 item 4); none at `spare`'s call, which the
/// list allows, and none for the call of `line.st`, which is another file's.
fn refused() -> Vec<(String, Range)> {
    vec![
        (
            "[runtime.sockets] connect does not allow 10.0.0.7:4001; add \"10.0.0.7:4001\" to it."
                .to_string(),
            Range::new(Position::new(5, 4), Position::new(5, 59)),
        ),
        (
            "[runtime.sockets] connect does not allow 10.0.0.9:4003; add \"10.0.0.9:4003\" to it."
                .to_string(),
            Range::new(Position::new(7, 4), Position::new(7, 23)),
        ),
    ]
}

/// The list that allows each address of `MAIN`.
const ALLOWS_ALL: [&str; 3] = ["10.0.0.5:4001", "10.0.0.7:4001", "10.0.0.9:4003"];

/// The `sockets` warnings of the next diagnostics that the server publishes for `uri`.
async fn next_published(socket: &mut ClientSocket, uri: &Url) -> Vec<(String, Range)> {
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
            return sockets(&params.diagnostics);
        }
    }
}

/// The full report of a pull for `uri`, after `previous`.
async fn pulled(
    server: &StLanguageServer,
    uri: &Url,
    previous: Option<String>,
) -> FullDocumentDiagnosticReport {
    let report = server
        .diagnostic(DocumentDiagnosticParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            identifier: None,
            previous_result_id: previous,
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        })
        .await
        .expect("a diagnostics answer");
    let DocumentDiagnosticReportResult::Report(DocumentDiagnosticReport::Full(full)) = report
    else {
        panic!("a full diagnostics report");
    };
    full.full_document_diagnostic_report
}

/// A client that does not pull diagnostics gets, when `main.st` opens, a warning at each call
/// whose address `runtime.toml` does not allow, `far`'s read from the global list of a file that
/// is not open; and, once `runtime.toml` allows every address and the client reports its change on
/// disk, the diagnostics again without them. Wrong behaviour caught: no warning in the editor, a
/// warning for the allowed client, the global's initial value not read because its file is not
/// open, another file's warning shown in this one, and a warning left in the editor after the list
/// allows its address.
#[tokio::test(flavor = "current_thread")]
async fn a_push_client_gets_the_socket_warnings_and_again_when_runtime_toml_changes_on_disk() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    let (folder, main) = project(Some(&runtime_toml(&["10.0.0.5:4001"])));
    index_the_other_files(&server, &folder);

    server.did_open(opened(&main)).await;
    assert_eq!(next_published(&mut socket, &main).await, refused());

    fs::write(folder.join("runtime.toml"), runtime_toml(&ALLOWS_ALL)).expect("runtime.toml");
    server
        .did_change_watched_files(runtime_toml_changed(&folder))
        .await;
    assert_eq!(next_published(&mut socket, &main).await, Vec::new());

    let _ = fs::remove_dir_all(folder);
}

/// A client that pulls diagnostics gets the warnings in the pull's report; once `runtime.toml`
/// allows every address and the client reports its change on disk, the server asks the client to
/// pull again, and the next pull, after the first report's id, gives a full report without them.
/// Wrong behaviour caught: the warnings pushed only, or published beside the pulled ones, a change
/// of `runtime.toml` the client is not told of, and a pull that answers "unchanged" while the
/// warnings changed.
#[tokio::test(flavor = "current_thread")]
async fn a_pull_client_pulls_the_socket_warnings_and_is_asked_again_when_runtime_toml_changes() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    server.state.set_diagnostic_pull_supported(true);
    server.state.set_diagnostic_refresh_supported(true);
    let (folder, main) = project(Some(&runtime_toml(&["10.0.0.5:4001"])));
    index_the_other_files(&server, &folder);

    server.did_open(opened(&main)).await;
    let first = pulled(&server, &main, None).await;
    assert_eq!(sockets(&first.items), refused());

    fs::write(folder.join("runtime.toml"), runtime_toml(&ALLOWS_ALL)).expect("runtime.toml");
    let mut changed =
        std::pin::pin!(server.did_change_watched_files(runtime_toml_changed(&folder)));
    let request = tokio::select! {
        () = &mut changed => panic!("the change ended without asking the client to pull again"),
        request = socket.next() => request.expect("the server asks the client"),
    };
    assert_eq!(request.method(), "workspace/diagnostic/refresh");
    let id = request
        .id()
        .cloned()
        .expect("a request, which waits for its answer");
    socket
        .send(tower_lsp::jsonrpc::Response::from_ok(
            id,
            serde_json::Value::Null,
        ))
        .await
        .expect("answer the request");
    tokio::time::timeout(Duration::from_secs(10), changed)
        .await
        .expect("the change ends once the client answers");

    let second = pulled(&server, &main, first.result_id).await;
    assert_eq!(sockets(&second.items), Vec::new());
    assert!(
        socket.next().now_or_never().is_none(),
        "nothing else is sent"
    );

    let _ = fs::remove_dir_all(folder);
}

/// A project without `runtime.toml` gets no socket warning, since no file names its lists: the
/// sources are those of the tests above, whose calls the empty lists would all refuse. Wrong
/// behaviour caught: a project without the file checked against empty lists.
#[tokio::test(flavor = "current_thread")]
async fn a_project_without_runtime_toml_gets_no_socket_warning() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;
    let server = StLanguageServer::new(client);
    server.state.mark_index_first_pass_done();
    let (folder, main) = project(None);
    index_the_other_files(&server, &folder);

    server.did_open(opened(&main)).await;
    assert_eq!(next_published(&mut socket, &main).await, Vec::new());

    let _ = fs::remove_dir_all(folder);
}

/// The server asks the client to report each `runtime.toml`'s changes on disk, beside the ST
/// sources' and the settings files'. Wrong behaviour caught: a `runtime.toml` whose change the
/// editor never reports, so its sources' warnings stay as they were until they are edited.
#[tokio::test(flavor = "current_thread")]
async fn the_server_asks_the_client_to_report_runtime_tomls_changes() {
    let (client, mut service, mut socket) = test_client_with_socket();
    initialize_test_client(&mut service).await;

    let mut registering = std::pin::pin!(crate::handlers::register_file_watchers(&client));
    let request = tokio::select! {
        () = &mut registering => panic!("the registration ended without asking the client"),
        request = socket.next() => request.expect("the server asks the client"),
    };
    assert_eq!(request.method(), "client/registerCapability");
    let params = request.params().cloned().expect("the request's params");
    let registration = &params["registrations"][0];
    assert_eq!(
        registration["method"], "workspace/didChangeWatchedFiles",
        "{params}"
    );
    let watched: Vec<&str> = registration["registerOptions"]["watchers"]
        .as_array()
        .expect("the watchers")
        .iter()
        .filter_map(|watcher| watcher["globPattern"].as_str())
        .collect();
    assert!(watched.contains(&"**/runtime.toml"), "{watched:?}");
    let id = request
        .id()
        .cloned()
        .expect("a request, which waits for its answer");
    socket
        .send(tower_lsp::jsonrpc::Response::from_ok(
            id,
            serde_json::Value::Null,
        ))
        .await
        .expect("answer the request");
    tokio::time::timeout(Duration::from_secs(10), registering)
        .await
        .expect("the registration ends once the client answers");
}
