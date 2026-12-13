//! The workspace folders that a client adds and removes while the language server runs, over the
//! protocol (specification 14 §7.6; LSP 3.17, "workspace/didChangeWorkspaceFolders"): the server
//! asks for the client's changes in its capabilities, makes an added folder a project of its own,
//! and a removed one no project any more.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tower_lsp::lsp_types::Url;

const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";

/// A program with an error, so that its workspace report has diagnostics for the client to keep.
const EXTRA: &str = "PROGRAM Extra\n    Missing := 1;\nEND_PROGRAM\n";

/// The trust-lsp binary as a language server on stdio.
struct LanguageServer {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl LanguageServer {
    /// Starts the server with the one workspace folder `folder`; its answer to `initialize`.
    fn start(folder: &Path) -> (Self, Value) {
        let mut child = Command::new(
            std::env::var_os("CARGO_BIN_EXE_trust-lsp")
                .expect("Cargo must provide trust-lsp binary while executing integration tests"),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the trust-lsp binary");
        let stdin = child.stdin.take().expect("its stdin");
        let stdout = BufReader::new(child.stdout.take().expect("its stdout"));
        let mut server = Self {
            child,
            stdin,
            stdout,
        };
        let answer = server.request(
            1,
            "initialize",
            json!({
                "processId": null,
                "rootUri": null,
                "capabilities": { "workspace": { "workspaceFolders": true } },
                "workspaceFolders": [folder_json(folder)],
            }),
        );
        server.send(&json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
        (server, answer)
    }

    fn send(&mut self, message: &Value) {
        let body = message.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("a write");
        self.stdin.flush().expect("a flush");
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Sends a request and reads until its answer, answering the server's own requests with `null`
    /// and passing over its notifications.
    fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let message = read_message(&mut self.stdout).expect("the server's answer");
            if message.get("method").is_some() {
                if let Some(request) = message.get("id") {
                    let answer = json!({ "jsonrpc": "2.0", "id": request, "result": null });
                    self.send(&answer);
                }
            } else if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }
}

impl Drop for LanguageServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_message(reader: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse().ok();
        }
    }
    let mut body = vec![0; length?];
    reader.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

/// A new folder named after `name` that holds `Main.st` with a `PROGRAM Main`.
fn folder_with_main(name: &str) -> PathBuf {
    let folder = trust_test_support::unique_temp_path(name);
    std::fs::create_dir_all(&folder).expect("the folder");
    std::fs::write(folder.join("Main.st"), MAIN).expect("its Main.st");
    folder
}

/// The workspace folder `folder` as VS Code names it: its URI without a trailing slash.
fn folder_json(folder: &Path) -> Value {
    json!({
        "uri": Url::from_file_path(folder).expect("a folder uri").to_string(),
        "name": folder.file_name().and_then(|name| name.to_str()).unwrap_or("folder"),
    })
}

/// The codes of a full diagnostic report; `None` for any other answer. The server answers a read
/// that a later change overtakes with an error (`ServerCancelled`, specification 14 §6.2.6), which
/// proves nothing, so the caller asks again.
fn full_report_codes(report: &Value) -> Option<Vec<String>> {
    let result = &report["result"];
    if result["kind"] != json!("full") {
        return None;
    }
    let items = result["items"].as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| item["code"].as_str().map(str::to_owned))
            .collect(),
    )
}

/// Asks for the diagnostics of the open document `uri` until a full report's codes satisfy
/// `settled`, for at most ten seconds; the next request id is `next_id`, which it advances.
fn diagnostics_until(
    server: &mut LanguageServer,
    next_id: &mut i64,
    uri: &str,
    what: &str,
    settled: impl Fn(&[String]) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let report = server.request(
            *next_id,
            "textDocument/diagnostic",
            json!({ "textDocument": { "uri": uri } }),
        );
        *next_id += 1;
        if full_report_codes(&report).is_some_and(|codes| settled(&codes)) {
            return;
        }
        assert!(Instant::now() < deadline, "{what}: {report}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_workspace_folder_that_the_client_adds_is_a_project_of_its_own_until_it_removes_it() {
    // Specification 14 §7.6: the workspace folders are also those that the client adds while the
    // server runs, and the root of each is a project. The server's capabilities ask for the client's
    // changes; after `workspace/didChangeWorkspaceFolders` adds a second folder, its `Main.st`,
    // opened, is judged in its own project, so its `PROGRAM Main` does not collide with the first
    // folder's. A server that does not ask for the notification, or ignores it, judges the opened
    // file in the first folder's project, as a file opened from another folder (§7.2.1), and reports
    // E104 for the second `Main` (G379). When the client removes the folder again, the file, still
    // open, is such a file once more, and the two `Main` collide: a server that keeps the removed
    // folder as a project reports no E104. The folders are named as VS Code names them.
    let first = folder_with_main("workspace-folders-first");
    let added = folder_with_main("workspace-folders-added");
    let (mut server, answer) = LanguageServer::start(&first);
    let folders = &answer["result"]["capabilities"]["workspace"]["workspaceFolders"];
    assert_eq!(folders["supported"], json!(true), "{answer}");
    assert_eq!(folders["changeNotifications"], json!(true), "{answer}");

    server.notify(
        "workspace/didChangeWorkspaceFolders",
        json!({ "event": { "added": [folder_json(&added)], "removed": [] } }),
    );
    let uri = Url::from_file_path(added.join("Main.st"))
        .expect("a file uri")
        .to_string();
    server.notify(
        "textDocument/didOpen",
        json!({ "textDocument": {
            "uri": uri, "languageId": "structured-text", "version": 1, "text": MAIN
        } }),
    );
    // The server indexes the added folder in the background; its answer settles within a moment.
    let mut next_id = 2;
    diagnostics_until(
        &mut server,
        &mut next_id,
        &uri,
        "the added folder's Main still collides with the first folder's",
        |codes| !codes.iter().any(|code| code == "E104"),
    );

    server.notify(
        "workspace/didChangeWorkspaceFolders",
        json!({ "event": { "added": [], "removed": [folder_json(&added)] } }),
    );
    diagnostics_until(
        &mut server,
        &mut next_id,
        &uri,
        "the removed folder's open Main is still judged in a project of its own",
        |codes| codes.iter().any(|code| code == "E104"),
    );
    for folder in [first, added] {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// The item of the workspace report `report` that names `uri`.
fn workspace_item<'a>(report: &'a Value, uri: &str) -> Option<&'a Value> {
    report["result"]["items"]
        .as_array()?
        .iter()
        .find(|item| item["uri"] == json!(uri))
}

/// Asks for the workspace report with the `previous` result ids until `settled` takes a value
/// from one, for at most ten seconds; the next request id is `next_id`, which it advances. A
/// report that a later change overtakes is an error (`ServerCancelled`), so the caller asks again.
fn workspace_report_until<T>(
    server: &mut LanguageServer,
    next_id: &mut i64,
    previous: &Value,
    what: &str,
    settled: impl Fn(&Value) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let report = server.request(
            *next_id,
            "workspace/diagnostic",
            json!({ "previousResultIds": previous }),
        );
        *next_id += 1;
        if let Some(value) = settled(&report) {
            return value;
        }
        assert!(Instant::now() < deadline, "{what}: {report}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_removed_workspace_folders_file_gets_one_empty_workspace_report_without_a_result_id() {
    // Specification 14 §6.2: VS Code's client keeps each file's diagnostics from a workspace
    // report until a later report names the file again, and sends back the result id of every
    // file it holds one for. When the client removes a workspace folder, the folder's closed files
    // leave the analysis (§7.6), so the next report, asked with such a file's result id, names it
    // in an empty full report without a result id: the client clears the file's error and forgets
    // the id, and the report after names the file no more. A server that reports only the files it
    // holds names it not at all, and the removed folder's errors stay in VS Code's Problems view
    // until VS Code restarts (G390). A `"resultId": null` would be sent back as a previous result
    // id, which is a string, so every later workspace report would fail.
    let first = folder_with_main("workspace-diagnostics-first");
    let added = folder_with_main("workspace-diagnostics-added");
    std::fs::write(added.join("Extra.st"), EXTRA).expect("its Extra.st");
    let extra = Url::from_file_path(added.join("Extra.st"))
        .expect("a file uri")
        .to_string();
    let (mut server, _) = LanguageServer::start(&first);
    server.notify(
        "workspace/didChangeWorkspaceFolders",
        json!({ "event": { "added": [folder_json(&added)], "removed": [] } }),
    );
    // The server indexes the added folder in the background; its report names Extra.st within a
    // moment.
    let mut next_id = 2;
    let result_id = workspace_report_until(
        &mut server,
        &mut next_id,
        &json!([]),
        "Extra.st's full report with its error",
        |report| {
            let item = workspace_item(report, &extra)?;
            let errors = item["items"]
                .as_array()
                .is_some_and(|items| !items.is_empty());
            if item["kind"] != json!("full") || !errors {
                return None;
            }
            item["resultId"].as_str().map(str::to_owned)
        },
    );

    server.notify(
        "workspace/didChangeWorkspaceFolders",
        json!({ "event": { "added": [], "removed": [folder_json(&added)] } }),
    );
    let previous = json!([{ "uri": extra, "value": result_id }]);
    let emptied = workspace_report_until(
        &mut server,
        &mut next_id,
        &previous,
        "Extra.st's empty report without a result id",
        |report| {
            let item = workspace_item(report, &extra)?;
            (item["kind"] == json!("full") && item.get("resultId").is_none()).then(|| item.clone())
        },
    );
    assert_eq!(emptied["items"], json!([]), "{emptied}");
    let report = workspace_report_until(
        &mut server,
        &mut next_id,
        &json!([]),
        "a workspace report",
        |report| report["result"]["items"].is_array().then(|| report.clone()),
    );
    assert!(
        workspace_item(&report, &extra).is_none(),
        "the client forgot Extra.st's result id: {report}"
    );
    for folder in [first, added] {
        let _ = std::fs::remove_dir_all(folder);
    }
}
