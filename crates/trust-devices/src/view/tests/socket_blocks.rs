//! The program's socket blocks as connections (specification 25 §5.13 with specification 11
//! §6.8.1a, "Program socket blocks", and specification 49 §8 item 7 and §9).

use serde_json::{json, Value};

use super::peers::{connection, endpoint_of, filtered, pairs, peer_view, plain, topology_of};
use crate::texts::connections::protocol_name;
use crate::view::types::{Connection, DevicesView, Mark, Tone};

/// When bytes last went in and out in the example of specification 11 §6.8.1a, in microseconds
/// since 1970.
const LAST_IN_US: u64 = 1_797_156_942_123_456;
const LAST_OUT_US: u64 = 1_797_156_941_987_654;

/// The issue that a refused link raises (specification 25 §5.5, a lost device).
const ISSUE: &str = "The other side refuses the connection";
const FAILED_DETAIL: &str = "10.0.0.5:44818, attempt 37, next in 4 s";
/// A refusal's `LastError` (specification 49 §7: `connection refused by <host>:<port>`, the
/// protocol port 44818 names, and the operating system's code), its cause and what to check.
const LAST_ERROR: &str = "connection refused by 10.0.0.5:44818 (EtherNet/IP) (os error 111)";
const REFUSED_CHECK: &str =
    "nothing listens on that port of the host: whether the device's server \
     for that protocol is switched on, and whether the port is right";
/// The latest error of the client of the stopped program, as its last scan showed it: its peer
/// closed the connection (§7's table, `ClosedByPeer`).
const STOPPED_ERROR: &str = "closed by 10.0.0.9:9100";
const CLOSED_CHECK: &str =
    "the peer's own log: its limit of connections, a request it refused, an idle timeout";

/// The endpoint of the socket block at `path` of `Line runtime`, as the runtime reports it: kind
/// `client` and role `client` for a `TcpClient` (protocol `tcp`), kind `service` and role `server`
/// for a `TcpServer` (protocol `tcp_server`), its link's name in `params`, and in `live` its link's
/// `counters` and, while it has one, its latest error: its `LastError`, its cause and what to check.
fn block(
    protocol: &str,
    path: &str,
    health: &str,
    detail: &str,
    counters: Value,
    error: Option<[&str; 3]>,
) -> Value {
    let link = format!("{protocol}:{path}");
    let mut endpoint = endpoint_of(
        &format!("endpoint:runtime-a:{link}"),
        protocol,
        path,
        health,
        detail,
    );
    let (kind, role) = match protocol {
        "tcp" => ("client", "client"),
        "udp" => ("peer", "peer"),
        _ => ("service", "server"),
    };
    endpoint["kind"] = json!(kind);
    endpoint["role"] = json!(role);
    endpoint["owned"] = json!(false);
    endpoint["params"] = json!({ "link": link });
    endpoint["live"] = counters;
    if let Some([last_error, cause, check]) = error {
        endpoint["live"]["last_error"] = json!(last_error);
        endpoint["live"]["cause"] = json!(cause);
        endpoint["live"]["check"] = json!(check);
    }
    endpoint
}

/// A client whose link is `Failed` after 37 failed attempts, never connected; a server that waits
/// for a client after serving 3, whose bytes went in and out at the times of specification 11
/// §6.8.1a's example; a client switched off; and a client of a stopped program, which keeps its
/// latest error and its counters: one connection, which its peer closed.
fn blocks() -> Value {
    topology_of(
        vec![
            block(
                "tcp",
                "Main.Logix.Client",
                "error",
                FAILED_DETAIL,
                json!({ "connections": 0, "failures": 37, "bytes_in": 0, "bytes_out": 0 }),
                Some([LAST_ERROR, "Refused", REFUSED_CHECK]),
            ),
            block(
                "tcp_server",
                "Main.Hmi.Server",
                "connecting",
                "listening on every interface, port 2000",
                json!({
                    "connections": 3,
                    "failures": 0,
                    "bytes_in": 1_200_512,
                    "bytes_out": 380_226,
                    "last_in_us": LAST_IN_US,
                    "last_out_us": LAST_OUT_US
                }),
                None,
            ),
            block(
                "tcp",
                "Main.Scale.Client",
                "disabled",
                "switched off",
                json!({ "connections": 0, "failures": 0, "bytes_in": 0, "bytes_out": 0 }),
                None,
            ),
            block(
                "tcp",
                "Main.Printer.Client",
                "stopped",
                "the program stopped",
                json!({
                    "connections": 1,
                    "failures": 1,
                    "bytes_in": 512,
                    "bytes_out": 64,
                    "last_in_us": LAST_IN_US,
                    "last_out_us": LAST_OUT_US
                }),
                Some([STOPPED_ERROR, "ClosedByPeer", CLOSED_CHECK]),
            ),
        ],
        Vec::new(),
        Vec::new(),
    )
}

/// The labels and values of the first section of `block`'s inspector.
fn rows(block: &Connection) -> Vec<(&str, &str)> {
    pairs(&block.inspector.sections[0])
}

/// The issues of the blocks in `view`, each its severity word and its text.
fn issues(view: &DevicesView) -> Vec<(String, String)> {
    view.issues
        .groups
        .iter()
        .filter(|group| group.item_name.starts_with("Main."))
        .flat_map(|group| &group.issues)
        .map(|issue| (issue.severity_word.clone(), issue.text.clone()))
        .collect()
}

#[test]
fn a_socket_block_is_a_tcp_connection_in_its_links_state() {
    // Specification 25 §5.5 and §5.13: a socket block is a connection of the kind `TCP` or
    // `TCP server`, named after its instance path; its state is its link's. Its panel shows the runtime, then the link's counters (specification 49 §8
    // item 7) in the units of §9 (1,200,512 bytes are 12 tenths of a MB, below 10, so `1.2 MB`;
    // 380,226 are 380 kB, rounded down), how long ago bytes went each way, once some did, the
    // attempts that failed, once one did, and last the name by which `Comm.Link` finds it. A failed
    // link is the only issue of the four blocks: a stopped block raises none. A server that waits
    // for a client is `Connecting`, in the neutral tone. It is no draft, has no settings and offers no Test. Catches the raw words `tcp` and
    // `tcp server`, a missing link name, counters left out, bytes in other units, a clock time that
    // nobody can compare, a time before bytes went that way, a stopped block raised as an issue, and a Test or form on a block.
    assert_eq!(protocol_name("tcp"), "TCP");
    assert_eq!(protocol_name("tcp_server"), "TCP server");
    let view = peer_view(blocks(), None, plain());

    let client = connection(&view, "Main.Logix.Client");
    assert_eq!(
        (client.protocol_name.as_str(), client.dot),
        ("TCP", Tone::Error)
    );
    assert_eq!(
        rows(client),
        [
            ("Runtime", "Line runtime"),
            ("Received", "0 B"),
            ("Sent", "0 B"),
            ("Failed attempts", "37"),
            ("Name for Comm.Link", "tcp:Main.Logix.Client"),
        ]
    );
    assert_eq!(client.marks, Vec::new(), "a block is no draft");
    assert!(
        client
            .inspector
            .primary
            .iter()
            .all(|action| !action.label.starts_with("Test")),
        "a block has no settings and no Test: {:?}",
        client.inspector.primary
    );
    assert_eq!(
        issues(&view),
        [("Fault".to_owned(), ISSUE.to_owned())],
        "only the failed block raises an issue"
    );

    let server = connection(&view, "Main.Hmi.Server");
    assert_eq!(
        (server.protocol_name.as_str(), server.dot),
        ("TCP server", Tone::Neutral),
        "a server that waits for a client is no fault"
    );
    assert_eq!(
        rows(server),
        [
            ("Runtime", "Line runtime"),
            ("Received", "1.2 MB"),
            ("Last received", "0 s ago"),
            ("Sent", "380 kB"),
            ("Last sent", "0 s ago"),
            ("Name for Comm.Link", "tcp_server:Main.Hmi.Server"),
        ],
        "no failed attempts without one"
    );

    let switched_off = connection(&view, "Main.Scale.Client");
    assert_eq!(switched_off.marks, [Mark::Disabled]);
    assert_eq!(switched_off.state.word, "Switched off");
}

/// What went wrong before is no fact of a link that works; its events keep it. Catches a connection
/// that reads as in trouble because it failed an hour ago.
#[test]
fn a_link_that_works_does_not_count_its_earlier_failures() {
    let after = |health: &str| {
        let counters = json!({ "connections": 1, "failures": 3, "bytes_in": 10, "bytes_out": 20 });
        let scale = block("tcp", "Main.Scale", health, "", counters, None);
        let view = peer_view(
            topology_of(vec![scale], Vec::new(), Vec::new()),
            None,
            plain(),
        );
        let shown = rows(connection(&view, "Main.Scale"));
        shown.iter().any(|(label, _)| *label == "Failed attempts")
    };
    assert!(!after("connected"));
    assert!(after("error"));
}

#[test]
fn a_udp_socket_is_a_peer_that_shows_the_datagrams_it_dropped() {
    // Specification 25 §5.5 and §5.13: a UDP socket is a connection of the kind `UDP`, whose panel shows
    // its link's counters (specification 49 §8 item 7) with the messages it dropped. Catches the raw
    // word `udp`, and the dropped messages left out or counted as failures.
    assert_eq!(protocol_name("udp"), "UDP");
    let view = peer_view(
        topology_of(
            vec![block(
                "udp",
                "Main.Tank.Asker",
                "connected",
                "127.0.0.1, port 4001, open 5 s, 120 B in, 40 B out, 3 datagrams dropped",
                json!({
                    "connections": 1,
                    "failures": 0,
                    "dropped": 3,
                    "bytes_in": 120,
                    "bytes_out": 40,
                    "last_in_us": LAST_IN_US,
                    "last_out_us": LAST_OUT_US
                }),
                None,
            )],
            Vec::new(),
            Vec::new(),
        ),
        None,
        plain(),
    );
    let socket = connection(&view, "Main.Tank.Asker");
    assert_eq!(socket.protocol_name, "UDP");
    assert_eq!(
        rows(socket),
        [
            ("Runtime", "Line runtime"),
            ("Received", "120 B"),
            ("Last received", "0 s ago"),
            ("Sent", "40 B"),
            ("Last sent", "0 s ago"),
            ("Dropped messages", "3"),
            ("Name for Comm.Link", "udp:Main.Tank.Asker"),
        ]
    );
}

#[test]
fn a_stopped_programs_block_keeps_its_error_and_counters() {
    // Specification 25 §5.13: once the program stops, a block reads `Stopped` with the detail
    // `the program stopped`, in the neutral tone, and keeps its rows: its latest error
    // as the program's last scan left it, and its counters as the stop left them (specification
    // 11 §6.8.1a). Catches a stopped block's error or counters hidden, and a stopped block drawn
    // as a fault.
    let view = peer_view(blocks(), None, plain());
    let stopped = connection(&view, "Main.Printer.Client");
    assert_eq!(stopped.dot, Tone::Neutral);
    assert_eq!(
        rows(stopped),
        [
            ("Runtime", "Line runtime"),
            ("Received", "512 B"),
            ("Last received", "0 s ago"),
            ("Sent", "64 B"),
            ("Last sent", "0 s ago"),
            ("Failed attempts", "1"),
            ("Name for Comm.Link", "tcp:Main.Printer.Client"),
        ]
    );
}

#[test]
fn a_server_that_waits_for_a_client_needs_no_attention() {
    // Specification 25 §5.13 and §5.5: hiding the socket blocks reports the hidden problems; of
    // the four blocks only the failed client needs attention and is an error, since a server that
    // waits for a client is Connecting, and a block switched off or of a stopped program is no
    // problem. Catches Connecting counted as a problem, which would report every listening server.
    let view = peer_view(blocks(), None, filtered(&["tcp", "tcp_server"]));
    let lines: Vec<_> = (view.filter.lines.iter())
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        ["4 connections hidden.", "1 hidden item needs attention."]
    );
}

/// The endpoint of a socket that a CODESYS program opened through the `SysSocket` layer, in the block
/// `slot` of its table (specification 11 §6.8.1a).
fn of_the_library(protocol: &str, slot: &str, address: &str, health: &str, live: Value) -> Value {
    let mut endpoint = block(protocol, slot, health, "", live, None);
    endpoint["address"] = json!(address);
    endpoint["params"]["library"] = json!("SysSocket");
    endpoint
}

/// Specification 25 §5.4: a card has the name that the user gave, and what the device is when there
/// is none. The place of a socket in the library's table is nobody's name. Catches a card called
/// `SysSocket.Tcp[1]`, an address that the card shows twice, a socket that the program closed
/// counted as a problem, and a switched off block said to be turned off in the project.
#[test]
fn a_socket_of_a_codesys_program_is_named_by_what_it_reaches() {
    let counters = json!({ "connections": 1, "failures": 0, "bytes_in": 0, "bytes_out": 0 });
    let served = json!({
        "connections": 2, "failures": 0, "bytes_in": 0, "bytes_out": 0,
        "clients": [
            { "address": "10.0.0.9:51234", "link": "tcp_server:SysSocket.Srv[2]" },
            { "address": "10.0.0.8:40022", "link": "tcp_server:SysSocket.Srv[4]" }
        ]
    });
    let topology = topology_of(
        vec![
            of_the_library(
                "tcp",
                "SysSocket.Tcp[1]",
                "10.0.0.5:44818",
                "connected",
                counters.clone(),
            ),
            of_the_library(
                "tcp",
                "SysSocket.Tcp[2]",
                "10.0.0.6:44818",
                "closed",
                counters.clone(),
            ),
            of_the_library(
                "tcp_server",
                "SysSocket.Srv[2]",
                "0.0.0.0:2000",
                "connected",
                served,
            ),
            block(
                "tcp",
                "Main.Scale.Client",
                "disabled",
                "switched off",
                counters,
                None,
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    let view = peer_view(topology, None, plain());
    let sockets: Vec<&Connection> = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.connections)
        .collect();
    let said: Vec<(&str, &str, &str, &str)> = sockets
        .iter()
        .map(|socket| {
            (
                socket.name.as_str(),
                socket.inspector.title.as_str(),
                socket.state.word.as_str(),
                socket.inspector.about.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            (
                "TCP connection 10.0.0.5:44818",
                "TCP connection",
                "Connected",
                ""
            ),
            (
                "TCP connection 10.0.0.6:44818",
                "TCP connection",
                "Closed",
                "The program has closed it."
            ),
            ("TCP server 0.0.0.0:2000", "TCP server", "On", ""),
            (
                "Main.Scale.Client",
                "Main.Scale.Client",
                "Switched off",
                "The program has switched it off."
            ),
        ]
    );
    assert_eq!(view.issues.groups.len(), 0);
    assert!(rows(sockets[0]).contains(&("Library", "SysSocket")));
    assert!(rows(sockets[2]).contains(&("Clients", "10.0.0.9:51234, 10.0.0.8:40022")));
}
