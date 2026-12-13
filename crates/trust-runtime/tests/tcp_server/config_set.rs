//! `config.set` of `sockets.listen` over the control protocol, against a running server
//! (specification 49 §3 item 5 and §5 item 1). The real `trust-runtime` runs the program on a
//! private project copy, and `ctl` changes the list as an Admin, with the copy's token.

use std::net::TcpStream;
use std::time::Duration;

use serde_json::{json, Value};

use super::runtime_process::{ExampleRuntime, Runtime};
use super::{entry, free_port, on_free_ports, still_open, Taken};

/// How long the runtime may take to build, start, listen or refuse.
const WAIT: Duration = Duration::from_secs(30);

/// `listen` allows port 2000 only, which no free port of the test is: those come from the system's
/// range for a connection's own end. Web, discovery and the mesh are off.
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
connect = []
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

/// The project: two servers on `port` of 127.0.0.1, which try again every 200 ms.
fn project(port: u16) -> Vec<(String, String)> {
    let main = format!(
        "PROGRAM Main
VAR
    s1 : Comm.TcpServer;
    s2 : Comm.TcpServer;
    rx1 : ARRAY[0..15] OF BYTE;
    tx1 : ARRAY[0..15] OF BYTE;
    rx2 : ARRAY[0..15] OF BYTE;
    tx2 : ARRAY[0..15] OF BYTE;
END_VAR
    s1(Enable := TRUE, LocalHost := '127.0.0.1', Port := {port}, RetryTime := T#200ms,
       RxBuffer := rx1, TxBuffer := tx1);
    s2(Enable := TRUE, LocalHost := '127.0.0.1', Port := {port}, RetryTime := T#200ms,
       RxBuffer := rx2, TxBuffer := tx2);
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

/// Each block's `State` and `ErrorID`, `s1` first, as one completed scan left them; none while
/// the runtime has no scan to read.
fn blocks(runtime: &Runtime) -> Option<[(String, String); 2]> {
    let answer = runtime.control_request(json!({
        "id": 1,
        "type": "variables.read",
        "params": {"paths": ["P1.s1.State", "P1.s1.ErrorID", "P1.s2.State", "P1.s2.ErrorID"]}
    }));
    let values = answer["result"]["values"].as_array()?;
    let text = |at: usize| Some(values.get(at)?["value"].as_str()?.to_string());
    Some([(text(0)?, text(1)?), (text(2)?, text(3)?)])
}

/// Whether a block shows `state` with `cause`.
fn shows(block: &(String, String), state: &str, cause: &str) -> bool {
    block.0 == state && block.1 == cause
}

/// `ctl config-set sockets.listen <list>`, whose answer claims no restart.
fn set_listen(runtime: &Runtime, list: &Value) {
    assert_eq!(
        runtime.ctl_result(&["config-set", "sockets.listen", &list.to_string()]),
        json!({"updated": ["sockets.listen"], "restart_required": []}),
        "the list applies at once"
    );
}

/// Catches a `listen` list set over the control protocol that a running server takes only at the
/// next start or never; a narrower list that leaves the port listening for a block without a
/// client, or that closes the client of a block that has one; and a `config.set` that writes
/// `runtime.toml` (§3 item 5, §5 item 1).
#[test]
fn a_listen_list_set_over_the_control_protocol_reaches_the_running_server() {
    on_free_ports(|| {
        let port = free_port();
        let runtime = ExampleRuntime::written("tcp-server-config-set", project(port))
            .library("libraries/alarm")
            .library("libraries/comm")
            .start();
        let file = || {
            std::fs::read_to_string(runtime.project().join("runtime.toml"))
                .expect("the copy's runtime.toml")
        };
        let written = file();

        // The file's list does not allow the port: both blocks fail with `NotAllowed`.
        runtime.wait_until(WAIT, "the refusal of the file's list", || {
            blocks(&runtime).is_some_and(|both| {
                both.iter()
                    .all(|block| shows(block, "Failed", "NotAllowed"))
            })
        });

        // The list set over the control protocol allows it: the port listens at once.
        let allowed = json!([entry(port)]);
        set_listen(&runtime, &allowed);
        let mut taken = false;
        runtime.wait_until(WAIT, "the port listening", || {
            blocks(&runtime).is_some_and(|both| {
                taken = both.iter().any(|block| block.1 == "PortInUse");
                taken || both.iter().all(|block| block.0 == "Connecting")
            })
        });
        if taken {
            return Err(Taken(port));
        }
        assert_eq!(
            runtime.ctl_result(&["config-get"])["sockets.listen"],
            allowed
        );
        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("the port listens");
        runtime.wait_until(WAIT, "the first block serving the client", || {
            blocks(&runtime)
                .is_some_and(|both| both[0].0 == "Connected" && both[1].0 == "Connecting")
        });

        // A list without the port stops it listening: the block without a client fails with
        // `NotAllowed`, and the client of the other stays connected.
        set_listen(&runtime, &json!([2000]));
        runtime.wait_until(WAIT, "the port stopped", || {
            blocks(&runtime).is_some_and(|both| shows(&both[1], "Failed", "NotAllowed"))
        });
        let both = blocks(&runtime).expect("the blocks");
        assert_eq!(both[0].0, "Connected", "the served client stays connected");
        assert!(
            still_open(&mut client),
            "the client's connection stays open"
        );
        assert_eq!(file(), written, "config.set does not write runtime.toml");
        Ok(())
    });
}
