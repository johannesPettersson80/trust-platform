//! Specification 49 §8 item 4 for a `Comm.UdpSocket`: every expected result and cause is worked
//! out by hand from the item's words and the §7 texts, on a network the test sets up, which
//! fails the test when the diagnosis asks it for a test connection. Each test names the wrong
//! behaviour it catches.

use super::*;

/// A UDP socket on `local_host` and `local_port` that sends to `remote`, open since [`SINCE_US`]
/// where it receives, at `port_open`, the 5 s of its sends' resolution as its time.
fn socket(local_host: &str, local_port: u16, remote: Option<(&str, u16)>, port_open: u16) -> Block {
    let open = SocketAddrV4::new(
        local_host.parse().unwrap_or(Ipv4Addr::UNSPECIFIED),
        port_open,
    );
    Block {
        kind: BlockKind::UdpSocket,
        target: Some((local_host.to_string(), local_port)),
        remote: remote.map(|(host, port)| (host.to_string(), port)),
        answers: false,
        state: Some(LinkState::Connected),
        detail: String::new(),
        last_error: String::new(),
        timeout_ms: 5_000,
        timeout: "T#5s".to_string(),
        keep_alive: None,
        open: Some((open, SINCE_US)),
        counts: Counts {
            connections: 1,
            ..Counts::default()
        },
    }
}

/// The counters of an open socket that has carried nothing.
const NOTHING_YET: &str = "1 connection, 0 failures, 0 B in, 0 B out, 0 datagrams dropped";

/// Catches a test connection made for a UDP socket, which has none, a `list` that leaves out
/// either list, an open socket worded as a connection to a peer, or counters without the dropped
/// datagrams.
#[test]
fn an_open_socket_is_routed_and_not_tested() {
    let mut network = Network::default().route("10.0.1.7", "10.0.1.2");
    let block = Block {
        counts: Counts {
            connections: 1,
            bytes_in: 120,
            bytes_out: 40,
            last_in_us: Some(SINCE_US + 2_000_000),
            last_out_us: Some(SINCE_US + 1_000_000),
            ..Counts::default()
        },
        ..socket("", 5005, Some(("10.0.1.7", 5005)), 5005)
    };
    let report = diagnose(
        &block,
        &lists(&["10.0.1.0/24:5005"], &["5005"]),
        &mut network,
    );
    assert_eq!(
        steps(&report),
        vec![
            step(
                "list",
                true,
                0,
                "allowed by 5005; allowed by \"10.0.1.0/24:5005\""
            ),
            step("route", true, 0, "10.0.1.7 from 10.0.1.2"),
            step("port", true, 0, "not tested: UDP has no connection to try"),
            step(
                "connection",
                true,
                0,
                "open since 2026-12-13T10:15:42.123456Z on every interface, port 5005, last in \
                 2026-12-13T10:15:44.123456Z, last out 2026-12-13T10:15:43.123456Z; 1 \
                 connection, 0 failures, 120 B in, 40 B out, 0 datagrams dropped"
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The socket is open on every interface, port 5005."
    );
    assert_eq!(network.asked, ["route 10.0.1.7"]);
}

/// Catches a named `RemoteHost` not resolved within the socket's 5 s, a `list` that gives the
/// entries of only one list, or an open socket on one address worded as on every interface.
#[test]
fn a_named_remote_host_is_resolved_and_both_lists_are_given() {
    let mut network = Network::default()
        .resolves("sensor.plant.local", &["10.0.1.7"], 3)
        .route("10.0.1.7", "10.0.1.2");
    let block = socket(
        "192.168.10.5",
        5005,
        Some(("sensor.plant.local", 5005)),
        5005,
    );
    let report = diagnose(
        &block,
        &lists(&["10.0.1.0/24:5005"], &["192.168.10.5:5005"]),
        &mut network,
    );
    assert_eq!(
        steps(&report),
        vec![
            step("name", true, 3, "sensor.plant.local resolves to 10.0.1.7"),
            step(
                "list",
                true,
                0,
                "allowed by \"192.168.10.5:5005\"; 10.0.1.7 allowed by \"10.0.1.0/24:5005\""
            ),
            step("route", true, 0, "10.0.1.7 from 10.0.1.2"),
            step("port", true, 0, "not tested: UDP has no connection to try"),
            step(
                "connection",
                true,
                0,
                &format!(
                    "open since 2026-12-13T10:15:42.123456Z on 192.168.10.5, port 5005; \
                     {NOTHING_YET}"
                )
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "The socket is open on 192.168.10.5, port 5005."
    );
    assert_eq!(
        network.asked,
        [
            "resolve sensor.plant.local:5005 within 5000",
            "route 10.0.1.7"
        ]
    );
}

/// Catches a socket with `LocalPort` 0 asked for an entry of `listen`, which it needs not, or a
/// `RemoteHost` that `connect` does not allow given another cause than the entry to add, or
/// routed although no entry allows it (§3 item 3, §6 item 3).
#[test]
fn local_port_0_needs_no_entry_but_its_remote_host_does() {
    let mut network = Network::default();
    let block = socket("", 0, Some(("10.0.1.9", 5006)), 50_312);
    let report = diagnose(&block, &lists(&["10.0.1.7:5006"], &[]), &mut network);
    assert_eq!(
        steps(&report),
        vec![
            step(
                "list",
                false,
                0,
                "LocalPort 0 needs no entry; not allowed: 10.0.1.9:5006 is not in \
                 [runtime.sockets] connect"
            ),
            step(
                "connection",
                true,
                0,
                &format!(
                    "open since 2026-12-13T10:15:42.123456Z on every interface, port 50312; \
                     {NOTHING_YET}"
                )
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "[runtime.sockets] connect does not allow 10.0.1.9:5006; add \"10.0.1.9:5006\" to it."
    );
    assert!(network.asked.is_empty(), "{:?}", network.asked);
}

/// Catches a port `listen` does not allow blamed on another step or given without the entry to
/// add, a socket that is not open worded as a TCP connection, or network steps run after the
/// refusal.
#[test]
fn a_port_listen_does_not_allow_names_the_entry_to_add() {
    let mut network = Network::default();
    let refusal = "not allowed: port 5005 is not in [runtime.sockets] listen";
    let block = Block {
        state: Some(LinkState::Failed),
        detail: "every interface, port 5005, attempt 3, next in 4 s".into(),
        last_error: refusal.into(),
        open: None,
        counts: Counts {
            failures: 3,
            ..Counts::default()
        },
        ..socket("", 5005, Some(("10.0.1.7", 5005)), 5005)
    };
    let report = diagnose(&block, &lists(&["10.0.1.7:5005"], &[]), &mut network);
    assert_eq!(
        steps(&report),
        vec![
            step(
                "list",
                false,
                0,
                &format!("{refusal}; allowed by \"10.0.1.7:5005\"")
            ),
            step(
                "connection",
                false,
                0,
                &format!(
                    "Failed · every interface, port 5005, attempt 3, next in 4 s; {refusal}; 0 \
                     connections, 3 failures, 0 B in, 0 B out, 0 datagrams dropped"
                )
            ),
        ]
    );
    assert_eq!(
        report.cause,
        "[runtime.sockets] listen does not allow port 5005; add 5005 to it."
    );
    assert!(network.asked.is_empty(), "{:?}", network.asked);
}

/// Catches a `LocalHost` of `0.0.0.0` taken with `LocalPort` 0, which needs no entry but an
/// address of the computer, or its refusal not given as a sentence (§6 item 1).
#[test]
fn an_unspecified_local_host_is_refused_with_local_port_0() {
    let mut network = Network::default();
    let refusal = "not allowed: LocalHost 0.0.0.0 is no address of this computer; leave \
                   LocalHost empty for every interface";
    let block = Block {
        state: Some(LinkState::Failed),
        detail: "0.0.0.0, port 0, attempt 1, next in 4 s".into(),
        last_error: refusal.into(),
        open: None,
        counts: Counts {
            failures: 1,
            ..Counts::default()
        },
        ..socket("0.0.0.0", 0, None, 0)
    };
    let report = diagnose(&block, &lists(&[], &[]), &mut network);
    assert_eq!(steps(&report)[0], step("list", false, 0, refusal));
    assert_eq!(
        report.cause,
        "Not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost empty \
         for every interface."
    );
}

/// Catches a socket without a `RemoteHost` given a `name` or a `route`, or a socket that is not
/// open yet blamed on a test connection, which UDP does not have.
#[test]
fn a_socket_that_is_not_open_yet_says_so() {
    let mut network = Network::default();
    let block = Block {
        state: Some(LinkState::Connecting),
        detail: "every interface, port 5005".into(),
        open: None,
        counts: Counts::default(),
        ..socket("", 5005, None, 5005)
    };
    let report = diagnose(&block, &lists(&[], &["5005"]), &mut network);
    assert_eq!(
        steps(&report),
        vec![
            step("list", true, 0, "allowed by 5005"),
            step("port", true, 0, "not tested: UDP has no connection to try"),
            step(
                "connection",
                false,
                0,
                "Connecting · every interface, port 5005; 0 connections, 0 failures, 0 B in, 0 B \
                 out, 0 datagrams dropped"
            ),
        ]
    );
    assert_eq!(report.cause, "The socket is not open yet.");
    assert!(network.asked.is_empty(), "{:?}", network.asked);
}

/// Catches a socket whose `RemoteHost` and `RemotePort` answer a sender it keeps given the
/// refusal of `connect`, which its sends do not meet, not routed to that sender, or the answer
/// given for a socket that keeps no such sender (§6 item 3).
#[test]
fn an_answer_to_a_sender_the_socket_keeps_needs_no_entry() {
    let allow = lists(&["127.0.0.1:4002"], &["127.0.0.1:4002"]);
    let mut network = Network::default().route("127.0.0.1", "127.0.0.1");
    let block = Block {
        answers: true,
        ..socket("127.0.0.1", 4002, Some(("127.0.0.1", 61234)), 4002)
    };
    let report = diagnose(&block, &allow, &mut network);
    assert_eq!(
        steps(&report),
        vec![
            step(
                "list",
                true,
                0,
                "allowed by \"127.0.0.1:4002\"; answers 127.0.0.1:61234, which sent a datagram"
            ),
            step("route", true, 0, "127.0.0.1 from 127.0.0.1"),
            step("port", true, 0, "not tested: UDP has no connection to try"),
            step(
                "connection",
                true,
                0,
                &format!(
                    "open since 2026-12-13T10:15:42.123456Z on 127.0.0.1, port 4002; \
                     {NOTHING_YET}"
                )
            ),
        ]
    );
    assert_eq!(report.cause, "The socket is open on 127.0.0.1, port 4002.");
    assert_eq!(network.asked, ["route 127.0.0.1"]);

    // The socket keeps no such sender: its sends need the entry.
    let mut network = Network::default();
    let block = socket("127.0.0.1", 4002, Some(("127.0.0.1", 61234)), 4002);
    let report = diagnose(&block, &allow, &mut network);
    assert_eq!(
        steps(&report)[0],
        step(
            "list",
            false,
            0,
            "allowed by \"127.0.0.1:4002\"; not allowed: 127.0.0.1:61234 is not in \
             [runtime.sockets] connect"
        )
    );
    assert!(network.asked.is_empty(), "{:?}", network.asked);
}
