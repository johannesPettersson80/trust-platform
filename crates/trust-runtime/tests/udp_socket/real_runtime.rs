//! A `Comm.UdpSocket` in the real `trust-runtime` (specification 49 §3 item 5, §8 item 4, §9 and
//! specification 11 §6.8.1a): `ctl diagnose` names the socket's steps and cause, the fleet topology
//! lists the socket as a link of its runtime, and `config.set` of `sockets.listen` closes the
//! socket on a port the list no longer allows. The runtime runs the program on a private project
//! copy.

use std::process::Output;
use std::time::Duration;

use serde_json::{json, Value};

use super::runtime_process::{describe, ExampleRuntime, Runtime};
use super::{entry, free_port, Peer};

/// How long the runtime may take to build, start, open or refuse.
const WAIT: Duration = Duration::from_secs(30);

/// The link of the program's socket: its kind and its instance path.
const LINK: &str = "udp:P1.u";

/// The runtime's settings: the lists name the socket's port, `listen`, and the test socket's port,
/// `connect`. Web, discovery and the mesh are off.
fn runtime_toml(port: u16, peer: u16) -> String {
    format!(
        r#"[bundle]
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
subscribe = {{}}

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
connect = ["127.0.0.1:{peer}"]
listen = ["127.0.0.1:{port}"]
"#
    )
}

/// The project: a socket on `port` of this computer that sends to the test's socket on `peer`,
/// opening again every 200 ms.
fn project(port: u16, peer: u16) -> Vec<(String, String)> {
    let main = format!(
        "PROGRAM Main
VAR
    u : Comm.UdpSocket;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    u(Enable := TRUE, LocalHost := '127.0.0.1', LocalPort := {port}, RetryTime := T#200ms,
      RemoteHost := '127.0.0.1', RemotePort := {peer}, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"
    );
    [
        ("runtime.toml", runtime_toml(port, peer)),
        // The simulated driver: the program uses no I/O, and `play` needs an `io.toml`.
        (
            "io.toml",
            "[io]\ndriver = \"simulated\"\nparams = {}\n".to_string(),
        ),
        (
            "trust-lsp.toml",
            "[project]\ninclude_paths = [\"src\"]\n\n[dependencies]\n\
             Alarm = { path = \"../../libraries/alarm\", version = \"0.1.0\" }\n\
             Comm = { path = \"../../libraries/comm\", version = \"0.1.0\" }\n"
                .to_string(),
        ),
        ("src/Main.st", main),
        (
            "src/Configuration.st",
            "CONFIGURATION Cell\nTASK Cycle (INTERVAL := T#20ms, PRIORITY := 1);\n\
             PROGRAM P1 WITH Cycle : Main;\nEND_CONFIGURATION\n"
                .to_string(),
        ),
    ]
    .into_iter()
    .map(|(file, text)| (file.to_string(), text))
    .collect()
}

fn start(name: &'static str, port: u16, peer: u16) -> Runtime {
    ExampleRuntime::written(name, project(port, peer))
        .library("libraries/alarm")
        .library("libraries/comm")
        .start()
}

/// The socket's `ErrorID` and `Ready` as one completed scan left them; none while the runtime has
/// no scan to read.
fn socket(runtime: &Runtime) -> Option<(String, bool)> {
    let answer = runtime.control_request(json!({
        "id": 1,
        "type": "variables.read",
        "params": {"paths": ["P1.u.ErrorID", "P1.u.Ready"]}
    }));
    let values = answer["result"]["values"].as_array()?;
    Some((
        values.first()?["value"].as_str()?.to_string(),
        values.get(1)?["value"].as_bool()?,
    ))
}

fn ready(runtime: &Runtime) -> bool {
    socket(runtime).is_some_and(|(_, ready)| ready)
}

/// `ctl diagnose udp:P1.u`, once the connection step's line starts with `connection`, as the scans
/// last showed the block.
fn diagnosed(runtime: &Runtime, connection: &str) -> Output {
    let mut output = None;
    runtime.wait_until(WAIT, connection, || {
        let diagnosis = runtime.ctl(&["diagnose", LINK]);
        let shown = String::from_utf8_lossy(&diagnosis.stdout)
            .lines()
            .any(|line| line.starts_with(connection));
        output = Some(diagnosis);
        shown
    });
    output.expect("a diagnosis")
}

/// Catches a UDP socket diagnosed with a test connection, a `list` that leaves out one of the two
/// lists, a `port` step other than the one that says UDP has no connection, an open socket worded
/// as a connection to a peer, counters without the datagrams dropped, a cause other than the
/// socket's, and `ctl diagnose` ending with 1 for a link that works (§8 item 4): the socket is
/// open on a port of this computer and sends to the test's socket, which receives nothing.
#[test]
fn ctl_diagnose_gives_a_udp_sockets_steps_and_cause() {
    let (port, peer) = (free_port(), Peer::new());
    let runtime = start("udp-socket-diagnose", port, peer.port);
    let output = diagnosed(&runtime, "connection  ok ");
    assert_eq!(output.status.code(), Some(0), "{}", describe(&output));
    let printed = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 5, "{printed}");
    assert_eq!(
        lines[0],
        format!(
            "list        ok        0 ms  allowed by \"127.0.0.1:{port}\"; allowed by \
             \"127.0.0.1:{}\"",
            peer.port
        )
    );
    assert!(
        lines[1].starts_with("route       ok ")
            && lines[1].ends_with(" ms  127.0.0.1 from 127.0.0.1"),
        "{printed}"
    );
    assert_eq!(
        lines[2],
        "port        ok        0 ms  not tested: UDP has no connection to try"
    );
    assert!(
        lines[3].starts_with("connection  ok        0 ms  open since ")
            && lines[3].ends_with(&format!(
                " on 127.0.0.1, port {port}; 1 connection, 0 failures, 0 B in, 0 B out, 0 datagrams \
                 dropped"
            )),
        "{printed}"
    );
    assert_eq!(
        lines[4],
        format!("The socket is open on 127.0.0.1, port {port}.")
    );
    assert!(peer.hears_nothing(), "the diagnosis sent no datagram");
}

/// The ID of the runtime and the socket's endpoint in a `fleet.topology` answer, when the answer
/// lists the socket.
fn socket_endpoint(response: &Value) -> Option<(String, Value)> {
    response["result"]["hosts"]
        .as_array()?
        .iter()
        .filter_map(|host| host["runtimes"].as_array())
        .flatten()
        .find_map(|runtime| {
            let endpoint = runtime["endpoints"]
                .as_array()?
                .iter()
                .find(|endpoint| endpoint["params"]["link"] == LINK)?;
            Some((
                runtime["runtime_id"].as_str()?.to_string(),
                endpoint.clone(),
            ))
        })
}

/// Catches a runtime that does not list its UDP socket, lists it under another kind, protocol,
/// role or address, leaves out the datagrams it dropped, or drops the socket when the program
/// stops (specification 11 §6.8.1a): the socket is open, then the program stops.
#[test]
fn the_runtime_lists_a_udp_socket_as_a_peer_and_after_a_stop_lists_it_stopped() {
    let (port, peer) = (free_port(), Peer::new());
    let runtime = start("udp-socket-topology", port, peer.port);
    let topology = || runtime.control_request(json!({"id": 1, "type": "fleet.topology"}));
    let mut open = None;
    runtime.wait_until(WAIT, "the socket connected in the topology", || {
        open =
            socket_endpoint(&topology()).filter(|(_, endpoint)| endpoint["health"] == "connected");
        open.is_some()
    });
    let (runtime_id, endpoint) = open.expect("the open socket");
    let address = format!("127.0.0.1:{port}");
    assert_eq!(endpoint["id"], format!("endpoint:{runtime_id}:{LINK}"));
    assert_eq!(
        [
            &endpoint["kind"],
            &endpoint["protocol"],
            &endpoint["role"],
            &endpoint["name"],
            &endpoint["address"],
        ],
        [
            &json!("peer"),
            &json!("udp"),
            &json!("peer"),
            &json!("P1.u"),
            &json!(address),
        ]
    );
    let detail = endpoint["detail"].as_str().expect("a detail");
    assert!(
        detail.starts_with(&format!("127.0.0.1, port {port}, open ")),
        "the Detail says where the socket receives: {endpoint}"
    );
    // The link's counters (§8 item 7): the socket opened once, failed never, dropped nothing and
    // carried nothing, so no time of a last piece.
    assert_eq!(
        endpoint["live"],
        json!({"connections": 1, "failures": 0, "dropped": 0, "bytes_in": 0, "bytes_out": 0}),
        "{endpoint}"
    );

    runtime.ctl_ok(&["shutdown"]);
    runtime.wait_until(WAIT, "the stop of the program", || {
        runtime.ctl_ok(&["status"]).contains("state=stopped")
    });
    let (_, stopped) = socket_endpoint(&topology()).expect("the socket is still listed");
    assert_eq!(
        [&stopped["health"], &stopped["detail"], &stopped["address"]],
        [
            &json!("stopped"),
            &json!("the program stopped"),
            &json!(address)
        ]
    );
}

/// `ctl config-set sockets.listen <list>`, whose answer claims no restart.
fn set_listen(runtime: &Runtime, list: &Value) {
    assert_eq!(
        runtime.ctl_result(&["config-set", "sockets.listen", &list.to_string()]),
        json!({"updated": ["sockets.listen"], "restart_required": []}),
        "the list applies at once"
    );
}

/// Catches a `config.get` that does not show the file's lists, a list that the runtime stores but
/// never hands to the open socket, a socket a list change leaves open on a port the list no longer
/// allows, one that is not opened again once the list allows the port, and a `config.set` that
/// writes `runtime.toml` (§3 item 5, §6 item 1).
#[test]
fn a_listen_list_set_over_the_control_protocol_closes_and_opens_the_socket() {
    let (port, peer) = (free_port(), Peer::new());
    let runtime = start("udp-socket-config-set", port, peer.port);
    let file = || {
        std::fs::read_to_string(runtime.project().join("runtime.toml"))
            .expect("the copy's runtime.toml")
    };
    let written = file();
    let config = runtime.ctl_result(&["config-get"]);
    assert_eq!(
        config["sockets.listen"],
        json!([entry(port)]),
        "the file's list"
    );
    assert_eq!(config["sockets.connect"], json!([entry(peer.port)]));
    runtime.wait_until(WAIT, "the socket open", || ready(&runtime));

    set_listen(&runtime, &json!([2000]));
    runtime.wait_until(WAIT, "the refusal of the new list", || {
        socket(&runtime).is_some_and(|(cause, ready)| cause == "NotAllowed" && !ready)
    });

    set_listen(&runtime, &json!([entry(port)]));
    runtime.wait_until(WAIT, "the socket open again", || ready(&runtime));
    assert_eq!(file(), written, "config.set does not write runtime.toml");
}
