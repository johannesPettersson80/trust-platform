//! The agent's online change and the bindings of the runtime's HMI (specification 34, "Online
//! change as a request"; specification 39 §16.4 item 6). `runtime.reload` and
//! `runtime.compile_reload` send the rebuilt program with `bytecode.reload`, and
//! `accept_broken_bindings: true` when the agent accepts the bindings that it breaks. A scripted
//! control endpoint answers as a runtime that serves an HMI answers. The tests build the program
//! with the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use serde_json::{json, Value};

use super::*;

/// The binding of the runtime's HMI that the program breaks, as a runtime's reply lists it.
fn broken_level() -> Value {
    json!([{
        "file": "hmi/pages/overview.toml",
        "line": 11,
        "message": "\"Main.Level\" is not a variable of the program",
    }])
}

/// The refusal of an online change that breaks `broken_level`, as specification 39 §16.4 item 6
/// writes it.
const REFUSAL: &str = "the online change would break bindings of the active HMI: hmi/pages/overview.toml:11: \"Main.Level\" is not a variable of the program; accept the broken bindings to change the program, then deploy the HMI updated for it";

/// A control endpoint that answers the request of each connection with the next of `replies`,
/// with the request's id, and records the requests (specification 11 §6.8.1).
fn scripted_endpoint(replies: Vec<Value>) -> (String, Arc<Mutex<Vec<Value>>>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the control endpoint");
    let endpoint = format!("tcp://{}", listener.local_addr().expect("its address"));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&requests);
    let server = std::thread::spawn(move || {
        for mut reply in replies {
            let (stream, _) = listener.accept().expect("accept the agent's connection");
            let mut reader = BufReader::new(stream.try_clone().expect("clone the stream"));
            let mut line = String::new();
            reader.read_line(&mut line).expect("read the request");
            let request: Value = serde_json::from_str(&line).expect("a JSON request");
            reply["id"] = request["id"].clone();
            captured.lock().expect("the request log").push(request);
            let mut writer = stream;
            writer
                .write_all(format!("{reply}\n").as_bytes())
                .and_then(|()| writer.flush())
                .expect("write the reply");
        }
    });
    (endpoint, requests, server)
}

/// A project whose program `Main` has `Level`, in a new folder of the workspace `label`.
fn project(label: &str) -> PathBuf {
    let root = trust_test_support::unique_temp_path(&format!("trust-dev-agent-reload-{label}"));
    fs::create_dir_all(root.join("src")).expect("the project's sources");
    fs::write(
        root.join("src/Main.st"),
        "PROGRAM Main\nVAR\n    Level : REAL;\nEND_VAR\nEND_PROGRAM\n",
    )
    .expect("Main.st");
    fs::write(
        root.join("src/Configuration.st"),
        "CONFIGURATION Config\n    RESOURCE Res ON PLC\n        TASK MainTask (INTERVAL := T#100ms, PRIORITY := 1);\n        PROGRAM P1 WITH MainTask : Main;\n    END_RESOURCE\nEND_CONFIGURATION\n",
    )
    .expect("Configuration.st");
    root.canonicalize().expect("the project's folder")
}

/// The agent's answer to the JSON-RPC request `id` of `method` with `params`.
fn call(agent: &mut AgentServer, id: u64, method: &str, params: Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
    serde_json::to_value(agent.handle_line(&line)).expect("a JSON answer")
}

#[test]
fn reload_sends_the_acceptance_of_broken_bindings_only_when_asked_and_returns_them() {
    // Specification 34 and 39 §16.4 item 6: without `accept_broken_bindings` the agent sends the
    // program alone, and the runtime's refusal, which names the binding, is the method's error, or
    // for `runtime.compile_reload` its reload's failure; with `accept_broken_bindings: true` both
    // `runtime.reload` and `runtime.compile_reload` send it, and the reload's result lists the
    // bindings that the change broke. Wrong behaviour: the param is dropped on the way, so the
    // runtime refuses the change again; either method accepts without being asked, so a program
    // that breaks the HMI changes unseen; or the agent hides which bindings broke.
    let root = project("accept");
    let (endpoint, requests, server) = scripted_endpoint(vec![
        json!({"ok": false, "error": REFUSAL, "error_code": "hmi_bindings_broken", "result": {"broken": broken_level()}}),
        json!({"ok": true, "result": {"status": "reloaded", "broken": broken_level()}}),
        json!({"ok": true, "result": {"status": "reloaded", "broken": broken_level()}}),
        json!({"ok": false, "error": REFUSAL, "error_code": "hmi_bindings_broken", "result": {"broken": broken_level()}}),
    ]);
    let mut agent = AgentServer::new(root.clone());
    let target = json!({"endpoint": endpoint, "token": "agent-reload-token"});
    let accepting = || {
        let mut params = target.clone();
        params["accept_broken_bindings"] = json!(true);
        params
    };
    // Each call builds the program again, and an image's header holds its build time in Unix
    // seconds and a checksum over it, so two builds differ when they fall in different seconds.
    // Each request is compared with the image that its own call left on disk, read as soon as the
    // call has answered: the endpoint records a request before it replies.
    let image_on_disk = || {
        use base64::Engine as _;
        let image =
            fs::read(root.join(trust_runtime::native::PROGRAM_IMAGE_FILE)).expect("the image");
        json!(base64::engine::general_purpose::STANDARD.encode(image))
    };
    let mut built = Vec::new();

    let refused = call(&mut agent, 1, "runtime.reload", target.clone());
    built.push(image_on_disk());
    assert!(
        refused["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains(REFUSAL)),
        "the runtime's refusal is the error: {refused:#}"
    );

    let reloaded = call(&mut agent, 2, "runtime.reload", accepting());
    built.push(image_on_disk());
    assert_eq!(
        reloaded["result"]["reload"]["result"],
        json!({"status": "reloaded", "broken": broken_level()}),
        "{reloaded:#}"
    );

    let looped = call(&mut agent, 3, "runtime.compile_reload", accepting());
    built.push(image_on_disk());
    assert_eq!(looped["result"]["runtimeStatus"], json!("ok"), "{looped:#}");
    assert_eq!(
        looped["result"]["reload"]["result"]["broken"],
        broken_level()
    );

    // Without the param, `runtime.compile_reload` reports the refusal as its reload's failure.
    let refused_loop = call(&mut agent, 4, "runtime.compile_reload", target.clone());
    built.push(image_on_disk());
    assert_eq!(
        refused_loop["result"]["runtimeStatus"],
        json!("error"),
        "{refused_loop:#}"
    );
    assert!(
        refused_loop["result"]["runtimeMessage"]
            .as_str()
            .is_some_and(
                |message| message.starts_with("Reload failed: ") && message.contains(REFUSAL)
            ),
        "{refused_loop:#}"
    );

    server.join().expect("the endpoint answered four requests");
    let sent: Vec<(Value, Value)> = requests
        .lock()
        .expect("the request log")
        .iter()
        .map(|request| {
            (
                request["type"].clone(),
                request["params"]["accept_broken_bindings"].clone(),
            )
        })
        .collect();
    assert_eq!(
        sent,
        [
            (json!("bytecode.reload"), Value::Null),
            (json!("bytecode.reload"), json!(true)),
            (json!("bytecode.reload"), json!(true)),
            (json!("bytecode.reload"), Value::Null),
        ]
    );
    let carried: Vec<Value> = requests
        .lock()
        .expect("the request log")
        .iter()
        .map(|request| request["params"]["bytes"].clone())
        .collect();
    assert_eq!(
        carried, built,
        "each request carries the program that its own call rebuilt"
    );
    let _ = fs::remove_dir_all(&root);
}
