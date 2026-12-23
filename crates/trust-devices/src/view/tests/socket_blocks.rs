//! The program's socket blocks as connections (specification 25 §5.13 with specification 11
//! §6.8.1a, "Program socket blocks", and specification 49 §8 item 7 and §9).

use serde_json::{json, Value};

use super::peers::{connection, endpoint_of, filtered, pairs, peer_view, plain, topology_of};
use crate::texts::connections::protocol_name;
use crate::view::types::{Connection, DevicesView, Look, Mark, Tone};

/// When bytes last went in and out in the example of specification 11 §6.8.1a, in microseconds
/// since 1970, and as ISO 8601 in UTC with microseconds.
const LAST_IN_US: u64 = 1_797_156_942_123_456;
const LAST_IN: &str = "2026-12-13T10:15:42.123456Z";
const LAST_OUT_US: u64 = 1_797_156_941_987_654;
const LAST_OUT: &str = "2026-12-13T10:15:41.987654Z";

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
    // Specification 25 §5.13: a socket block is a connection of the type `TCP client` or
    // `TCP server`, named after its instance path, with the role word CLIENT or SERVER; its state
    // is its link's, its detail the link's Detail; its inspector shows Protocol, Role and State
    // (the word and the detail joined by ` · `, §5.2), then Link and, while the block has one,
    // Last error, Cause and What to check, as the runtime gives them (specification 49 §7), then
    // the link's counters (§8 item 7): Connections, Failures, Bytes in the units of the Detail
    // (§9: 1,200,512 bytes are 12 tenths of a MB, below 10, so `1.2 MB`; 380,226 are 380 kB,
    // rounded down), and Last in and Last out in UTC with microseconds, once bytes went that way,
    // each time on the whole width so that it is not broken. A failed link is `Error`, a fault of
    // the issues list reading `<name>: <detail>` (§5.11), the only issue of the four blocks: a
    // stopped block raises none. A server that waits for a client is `Connecting`, which the
    // runtime observes, so it is drawn solid in the neutral tone. It is no draft, has no settings
    // and offers no Test. Catches the raw words `tcp` and `tcp server`, a missing link name,
    // error, cause or what to check, counters left out, bytes in other units, raw times, a time
    // shown before bytes went that way or in the narrow column of values, a waiting server drawn
    // dashed as if nothing proved it, a stopped block raised as an issue, and a Test or form on a
    // block.
    assert_eq!(protocol_name("tcp"), "TCP client");
    assert_eq!(protocol_name("tcp_server"), "TCP server");
    let view = peer_view(blocks(), None, plain());

    let client = connection(&view, "Main.Logix.Client");
    assert_eq!(
        (
            client.protocol_name.as_str(),
            client.role_word.as_str(),
            client.dot,
            client.look
        ),
        ("TCP client", "CLIENT", Tone::Error, Look::Normal)
    );
    assert_eq!(
        rows(client),
        [
            ("Link", "tcp:Main.Logix.Client"),
            ("Last error", LAST_ERROR),
            ("Cause", "Refused"),
            ("What to check", REFUSED_CHECK),
            ("Connections", "0"),
            ("Failures", "37"),
            ("Bytes", "0 B in, 0 B out"),
        ]
    );
    assert_eq!(client.marks, Vec::new(), "a block is no draft");
    assert!(
        client.inspector.edit.is_none()
            && client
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
        (
            server.protocol_name.as_str(),
            server.role_word.as_str(),
            server.dot,
            server.look
        ),
        ("TCP server", "SERVER", Tone::Neutral, Look::Normal),
        "a server that waits for a client is Connecting, which the runtime observes: solid, neutral"
    );
    assert_eq!(
        rows(server),
        [
            ("Link", "tcp_server:Main.Hmi.Server"),
            ("Connections", "3"),
            ("Failures", "0"),
            ("Bytes", "1.2 MB in, 380 kB out"),
            ("Last in", LAST_IN),
            ("Last out", LAST_OUT),
        ],
        "no Last error without one"
    );
    let wide: Vec<&str> = server.inspector.sections[0]
        .rows
        .iter()
        .filter(|row| row.wide)
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(
        wide,
        ["Last in", "Last out"],
        "only the times take the whole width"
    );

    let switched_off = connection(&view, "Main.Scale.Client");
    assert_eq!(
        (switched_off.marks.as_slice(), switched_off.look),
        (&[Mark::Disabled][..], Look::Pending)
    );
    assert_eq!(switched_off.state.word, "Turned off");
}

#[test]
fn a_udp_socket_is_a_peer_that_shows_the_datagrams_it_dropped() {
    // Specification 25 §5.13: a UDP socket is a connection of the type `UDP socket` with the role
    // word PEER, whose inspector shows its link's counters (specification 49 §8 item 7) with
    // `Dropped`, the datagrams it dropped, between `Bytes` and the times. Catches the raw word
    // `udp`, a role other than PEER, and the dropped datagrams left out or counted as failures.
    assert_eq!(protocol_name("udp"), "UDP socket");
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
    assert_eq!(
        (socket.protocol_name.as_str(), socket.role_word.as_str()),
        ("UDP socket", "PEER")
    );
    assert_eq!(
        rows(socket),
        [
            ("Link", "udp:Main.Tank.Asker"),
            ("Connections", "1"),
            ("Failures", "0"),
            ("Bytes", "120 B in, 40 B out"),
            ("Dropped", "3"),
            ("Last in", LAST_IN),
            ("Last out", LAST_OUT),
        ]
    );
}

#[test]
fn a_stopped_programs_block_keeps_its_error_and_counters() {
    // Specification 25 §5.13: once the program stops, a block reads `Stopped` with the detail
    // `the program stopped`, drawn solid in the neutral tone, and keeps its rows: its latest error
    // as the program's last scan left it, and its counters as the stop left them (specification
    // 11 §6.8.1a). Catches a stopped block's error or counters hidden, and a stopped block drawn
    // as a fault or as pending.
    let view = peer_view(blocks(), None, plain());
    let stopped = connection(&view, "Main.Printer.Client");
    assert_eq!((stopped.dot, stopped.look), (Tone::Neutral, Look::Normal));
    assert_eq!(
        rows(stopped),
        [
            ("Link", "tcp:Main.Printer.Client"),
            ("Last error", STOPPED_ERROR),
            ("Cause", "ClosedByPeer"),
            ("What to check", CLOSED_CHECK),
            ("Connections", "1"),
            ("Failures", "1"),
            ("Bytes", "512 B in, 64 B out"),
            ("Last in", LAST_IN),
            ("Last out", LAST_OUT),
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
    let filter = &view.filter;
    assert_eq!(
        (
            filter.hidden_connections,
            filter.hidden_attention,
            filter.hidden_errors,
            filter.hidden_warnings
        ),
        (4, 1, 1, 0)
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
                "Turned off",
                "The program has switched it off."
            ),
        ]
    );
    assert_eq!(view.issues.groups.len(), 0);
    assert!(rows(sockets[0]).contains(&("Library", "SysSocket")));
    assert!(rows(sockets[2]).contains(&("Clients", "10.0.0.9:51234, 10.0.0.8:40022")));
}
