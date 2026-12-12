//! `config.set` of `sockets.connect` over the control protocol, against a running client
//! (specification 49 §3 item 5). The real `trust-runtime` runs the program on a private project
//! copy, and `ctl` changes the list as an Admin, with the copy's token.

use std::time::Duration;

use serde_json::json;

use super::runtime_process::{hold_for, ExampleRuntime, Runtime};
use super::{entry, hold, Server};

/// How long the runtime may take to build, start, connect or refuse.
const WAIT: Duration = Duration::from_secs(30);

/// Lists that do not allow the test's server: `connect` names another host. Web, discovery and
/// the mesh are off.
const RUNTIME_TOML: &str = r#"[bundle]
version = 1

[resource]
name = "Cpu"
cycle_interval_ms = 20

[runtime.control]
mode = "production"
debug_enabled = false

[runtime.web]
enabled = false
listen = "127.0.0.1:0"
auth = "local"
tls = false

[runtime.discovery]
enabled = false

[runtime.mesh]
enabled = false
listen = "127.0.0.1:0"
tls = false
publish = []
subscribe = {}

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"

[runtime.sockets]
connect = ["10.0.0.5:44818"]
listen = [2000]
"#;

/// The simulated driver: the program uses no I/O, and `play` needs an `io.toml`.
const IO_TOML: &str = "[io]\ndriver = \"simulated\"\nparams = {}\n";

/// The package setup of the Comm library's guide.
const TRUST_LSP_TOML: &str = r#"[project]
include_paths = ["src"]

[dependencies]
Alarm = { path = "../../libraries/alarm", version = "0.1.0" }
Comm = { path = "../../libraries/comm", version = "0.1.0" }
"#;

const CONFIGURATION: &str = "CONFIGURATION Cell
TASK Cycle (INTERVAL := T#20ms, PRIORITY := 1);
PROGRAM P1 WITH Cycle : Main;
END_CONFIGURATION
";

/// The project: a client that connects to the test's server on `port`, trying again every
/// 200 ms.
fn project(port: u16) -> Vec<(String, String)> {
    let main = format!(
        "PROGRAM Main
VAR
    c : Comm.TcpClient;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    c(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RetryTime := T#200ms,
      RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"
    );
    [
        ("runtime.toml", RUNTIME_TOML.to_string()),
        ("io.toml", IO_TOML.to_string()),
        ("trust-lsp.toml", TRUST_LSP_TOML.to_string()),
        ("src/Main.st", main),
        ("src/Configuration.st", CONFIGURATION.to_string()),
    ]
    .into_iter()
    .map(|(file, text)| (file.to_string(), text))
    .collect()
}

/// The client's `ErrorID` and `Connected` as one completed scan left them; none while the
/// runtime has no scan to read.
fn client(runtime: &Runtime) -> Option<(String, bool)> {
    let answer = runtime.control_request(json!({
        "id": 1,
        "type": "variables.read",
        "params": {"paths": ["P1.c.ErrorID", "P1.c.Connected"]}
    }));
    let values = answer["result"]["values"].as_array()?;
    Some((
        values.first()?["value"].as_str()?.to_string(),
        values.get(1)?["value"].as_bool()?,
    ))
}

/// The client's attempt was refused, and it is not connected: a run that ended connected does not
/// count.
fn refused(runtime: &Runtime) -> bool {
    client(runtime).is_some_and(|(cause, connected)| cause == "NotAllowed" && !connected)
}

fn connected(runtime: &Runtime) -> bool {
    client(runtime).is_some_and(|(_, connected)| connected)
}

/// `ctl config-set sockets.connect <list>`, whose answer claims no restart.
fn set_connect(runtime: &Runtime, list: &serde_json::Value) {
    assert_eq!(
        runtime.ctl_result(&["config-set", "sockets.connect", &list.to_string()]),
        json!({"updated": ["sockets.connect"], "restart_required": []}),
        "the list applies at once"
    );
}

/// Catches a `config.get` that does not show the file's lists at start; a list that the runtime
/// stores but never hands to the scan, or that a block takes only at the next start; a change of
/// one list that drops the other; a list change that closes an open connection; a `config.set`
/// that writes `runtime.toml`; and a list that outlives a restart of the stopped program, which
/// reads the file's lists again (§3 item 5).
#[test]
fn a_list_set_over_the_control_protocol_reaches_the_running_client() {
    let server = Server::start(hold);
    let runtime = ExampleRuntime::written("tcp-client-config-set", project(server.port))
        .library("libraries/alarm")
        .library("libraries/comm")
        .start();
    let file = || {
        std::fs::read_to_string(runtime.project().join("runtime.toml"))
            .expect("the copy's runtime.toml")
    };
    let written = file();
    let from_file = json!(["10.0.0.5:44818"]);
    let config = runtime.ctl_result(&["config-get"]);
    assert_eq!(
        config["sockets.connect"], from_file,
        "the file's list at start"
    );
    assert_eq!(
        config["sockets.listen"],
        json!([2000]),
        "the file's list at start"
    );
    runtime.wait_until(WAIT, "the refusal of the file's list", || refused(&runtime));

    let allowed = json!([entry(server.port)]);
    set_connect(&runtime, &allowed);
    runtime.wait_until(WAIT, "the client connected", || connected(&runtime));
    assert_eq!(server.connections(), 1);
    let config = runtime.ctl_result(&["config-get"]);
    assert_eq!(config["sockets.connect"], allowed);
    assert_eq!(
        config["sockets.listen"],
        json!([2000]),
        "the other list stays"
    );
    assert_eq!(file(), written, "config.set does not write runtime.toml");

    // A list without the server leaves the open connection open: five retry periods pass.
    set_connect(&runtime, &from_file);
    hold_for(Duration::from_secs(1));
    assert!(connected(&runtime), "the open connection stays open");
    assert_eq!(server.ended(), 0, "the server's connection stays open");

    // The running list allows the server again, the file's does not. A restart of the stopped
    // program reads the file.
    set_connect(&runtime, &allowed);
    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(WAIT, "the stopped state", || {
        runtime.status().state == "stopped"
    });
    runtime.ctl_ok(&["restart", "cold"]);
    runtime.wait_until(WAIT, "the running state", || {
        runtime.status().state == "running"
    });
    runtime.wait_until(WAIT, "the refusal of the file's list", || refused(&runtime));
    assert_eq!(server.connections(), 1, "the client did not connect again");
    assert_eq!(
        runtime.ctl_result(&["config-get"])["sockets.connect"],
        from_file
    );
}
