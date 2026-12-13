//! A project folder made while the language server runs forms when one of its files opens, also
//! when no file watcher reports its config file (specification 14 §7.6): over the protocol, the
//! trust-lsp binary here gets no watcher event at all.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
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
    next_id: i64,
}

impl LanguageServer {
    /// Starts the server with the one workspace folder `folder`.
    fn start(folder: &Path) -> Self {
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
            next_id: 1,
        };
        let folder = json!({
            "uri": Url::from_directory_path(folder).expect("a folder uri").to_string(),
            "name": "workspace",
        });
        server.request(
            "initialize",
            json!({
                "processId": null,
                "rootUri": null,
                "capabilities": {},
                "workspaceFolders": [folder],
            }),
        );
        server.notify("initialized", json!({}));
        server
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
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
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

    /// Opens the file at `path` with `text`.
    fn open(&mut self, path: &Path, text: &str) -> String {
        let uri = Url::from_file_path(path).expect("a file uri").to_string();
        self.notify(
            "textDocument/didOpen",
            json!({ "textDocument": {
                "uri": uri, "languageId": "structured-text", "version": 1, "text": text
            } }),
        );
        uri
    }

    /// The codes of the diagnostics that a pull for `uri` answers in a full report; `None` for any
    /// other answer. The server answers a read that a later change overtakes with an error
    /// (`ServerCancelled`, specification 14 §6.2.6), which proves nothing, so the caller asks again.
    fn codes(&mut self, uri: &str) -> Option<Vec<String>> {
        let report = self.request(
            "textDocument/diagnostic",
            json!({ "textDocument": { "uri": uri } }),
        );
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

#[test]
fn a_project_folder_made_while_the_server_runs_forms_when_one_of_its_files_opens() {
    // Specification 14 §7.6: every folder below a workspace folder that holds a config file is a
    // project, so a `PROGRAM Main` there does not collide with the workspace folder's own. The
    // folder is made after the server's first index pass, as a copied example is, and the client
    // sends no `workspace/didChangeWatchedFiles`, as a file watcher that missed the config file
    // sends none: the open alone must form the project, so that the opened `Main`'s E104 goes.
    // Catches a server that forms projects only at its start and from watcher events (W54: the
    // snippet test's folder stayed in the root project for 30 s).
    let root = trust_test_support::unique_temp_path("unseen-project");
    std::fs::create_dir_all(&root).expect("the workspace folder");
    std::fs::write(root.join("Main.st"), MAIN).expect("its Main.st");
    let mut server = LanguageServer::start(&root);
    // The pull of an open file waits for the first index pass.
    let root_main = server.open(&root.join("Main.st"), MAIN);
    let _ = server.codes(&root_main);

    let folder = root.join("snippets").join("expanded");
    std::fs::create_dir_all(&folder).expect("the project folder");
    std::fs::write(folder.join("trust-lsp.toml"), "[project]\n").expect("its config file");
    std::fs::write(folder.join("Expanded.st"), MAIN).expect("its source");
    let uri = server.open(&folder.join("Expanded.st"), MAIN);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let codes = server.codes(&uri);
        if codes
            .as_ref()
            .is_some_and(|codes| !codes.iter().any(|code| code == "E104"))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the project folder made after the start never formed: {codes:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(server);
    let _ = std::fs::remove_dir_all(root);
}
