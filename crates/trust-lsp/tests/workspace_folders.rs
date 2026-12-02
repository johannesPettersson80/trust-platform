//! The workspace folders that a client adds while the language server runs, over the protocol
//! (specification 14 §7.6; LSP 3.17, "workspace/didChangeWorkspaceFolders"): the server asks for the
//! client's changes in its capabilities and makes an added folder a project of its own.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tower_lsp::lsp_types::Url;

const MAIN: &str = "PROGRAM Main\nEND_PROGRAM\n";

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

/// The workspace folder `folder` as a client names it.
fn folder_json(folder: &Path) -> Value {
    json!({
        "uri": Url::from_directory_path(folder).expect("a folder uri").to_string(),
        "name": folder.file_name().and_then(|name| name.to_str()).unwrap_or("folder"),
    })
}

#[test]
fn a_workspace_folder_that_the_client_adds_is_a_project_of_its_own() {
    // Specification 14 §7.6: the workspace folders are also those that the client adds while the
    // server runs, and the root of each is a project. The server's capabilities ask for the client's
    // changes; after `workspace/didChangeWorkspaceFolders` adds a second folder, its `Main.st`,
    // opened, is judged in its own project, so its `PROGRAM Main` does not collide with the first
    // folder's. A server that does not ask for the notification, or ignores it, judges the opened
    // file in the first folder's project, as a file opened from another folder (§7.2.1), and reports
    // E104 for the second `Main` (G379).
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
    let deadline = Instant::now() + Duration::from_secs(10);
    for id in 2.. {
        let report = server.request(
            id,
            "textDocument/diagnostic",
            json!({ "textDocument": { "uri": uri } }),
        );
        let codes: Vec<String> = report["result"]["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["code"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if !codes.iter().any(|code| code == "E104") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the added folder's Main still collides with the first folder's: {codes:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    for folder in [first, added] {
        let _ = std::fs::remove_dir_all(folder);
    }
}
