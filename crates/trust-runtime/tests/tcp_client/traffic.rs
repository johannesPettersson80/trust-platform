//! The traffic of a `Comm.TcpClient`'s link (specification 49 §8 item 3): the bytes each way in
//! the order they went, with their cycles, the connection's events in their place, and the
//! traffic that stays after the program stops. The first test runs the program in the test's own
//! runtime and reads the store it keeps the traffic in; the second runs the real `trust-runtime`
//! and reads the traffic with `ctl traffic`.

use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

use serde_json::json;
use trust_runtime::control::{new_traffic, SharedTraffic};
use trust_runtime::value::Value;
use trust_runtime_core::sockets::client::Ends;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::traffic::{Content, Direction, Piece};

use super::pcapng::{self, ACK, FIN, PSH, SYN};
use super::runtime_process::{ExampleRuntime, Runtime};
use super::{echo, entry, Plc, Server};

/// The kept traffic of the test program's client, oldest first, read part by part.
fn traffic(store: &SharedTraffic) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut after = None;
    loop {
        let part = store
            .part("tcp:Main.c", after)
            .expect("the client's traffic");
        if part.pieces.is_empty() {
            return pieces;
        }
        after = Some(part.next);
        pieces.extend(part.pieces);
    }
}

/// What a piece holds, for comparing: an event's kind, or bytes with their direction, those of
/// pieces in a row that went the same way joined, as the network may split what it carries.
#[derive(Debug, PartialEq, Eq)]
enum Held {
    Event(Kind),
    Bytes(Direction, Vec<u8>),
}

fn held(pieces: &[Piece]) -> Vec<Held> {
    let mut held: Vec<Held> = Vec::new();
    for piece in pieces {
        match &piece.content {
            Content::Event(record) => held.push(Held::Event(record.kind)),
            Content::Bytes(bytes) => match held.last_mut() {
                Some(Held::Bytes(last, joined)) if *last == bytes.direction => {
                    joined.extend(&bytes.data);
                }
                _ => held.push(Held::Bytes(bytes.direction, bytes.data.clone())),
            },
        }
    }
    held
}

/// Catches bytes missing from the traffic or out of order, a direction turned round, the
/// connection's events not in their place among the bytes, times that go back, and cycles that
/// are not the scans' (§8 item 3): the client connects to an echo server, sends 4 bytes, receives
/// them back and is switched off.
#[test]
fn the_traffic_holds_the_bytes_each_way_in_order_between_the_connections_events() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    let store = new_traffic();
    plc.harness.runtime_mut().set_socket_traffic(store.clone());
    plc.connect(server.port);
    // Every piece from now on belongs to this scan or a later one.
    let first_cycle = plc.harness.runtime().cycle_counter();
    plc.set("tx_length", Value::UDInt(4));
    plc.set("send", Value::Bool(true));
    let (bytes, _) = plc.receive("Main.rx", 4);
    assert_eq!(bytes, [1, 2, 3, 4]);
    // Every piece until now belongs to this scan or an earlier one.
    let last_cycle = plc.harness.runtime().cycle_counter();
    plc.set("enable", Value::Bool(false));
    plc.scan_until("closed", |plc| !plc.bool("c.Connected"));
    plc.scan();

    let pieces = traffic(&store);
    assert_eq!(
        held(&pieces),
        [
            Held::Event(Kind::Connected),
            Held::Bytes(Direction::Out, vec![1, 2, 3, 4]),
            Held::Bytes(Direction::In, vec![1, 2, 3, 4]),
            Held::Event(Kind::Closed),
        ]
    );
    let times: Vec<u64> = pieces.iter().map(|piece| piece.time_us).collect();
    assert!(
        times.windows(2).all(|pair| pair[0] <= pair[1]),
        "times in order: {times:?}"
    );
    let cycles: Vec<u64> = pieces
        .iter()
        .filter_map(|piece| match &piece.content {
            Content::Bytes(bytes) => Some(bytes.cycle),
            Content::Event(_) => None,
        })
        .collect();
    assert!(
        cycles.windows(2).all(|pair| pair[0] <= pair[1])
            && cycles
                .iter()
                .all(|cycle| (first_cycle..=last_cycle).contains(cycle)),
        "the cycles {cycles:?} are those of scans {first_cycle} to {last_cycle}"
    );
    // Each piece of bytes went on the connection that `connected` names: this runtime's address
    // and port, and the echo server's (§8 item 3), between which the pcapng file puts its packets.
    let Some(Content::Event(opened)) = pieces.first().map(|piece| &piece.content) else {
        panic!("the traffic starts with `connected`: {pieces:?}");
    };
    let ends: Vec<Ends> = pieces
        .iter()
        .filter_map(|piece| match &piece.content {
            Content::Bytes(bytes) => Some(bytes.ends),
            Content::Event(_) => None,
        })
        .collect();
    let expected = Ends {
        local: opened.local,
        peer: SocketAddrV4::new(Ipv4Addr::LOCALHOST, server.port),
    };
    assert_eq!(opened.peer, expected.peer.to_string());
    assert!(expected
        .local
        .is_some_and(|local| local.port() != server.port));
    assert!(
        ends.iter().all(|piece| *piece == expected),
        "every piece went between {expected:?}: {ends:?}"
    );
}

/// How long the runtime may take to build, start, connect and exchange.
const WAIT: Duration = Duration::from_secs(30);

/// The project: a client that connects to the test's echo server on `port` and, once connected,
/// sends `ABCD`.
fn project(port: u16) -> Vec<(String, String)> {
    let main = format!(
        "PROGRAM Main
VAR
    c : Comm.TcpClient;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE := [16#41, 16#42, 16#43, 16#44, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
END_VAR
    c(Enable := TRUE, Host := '127.0.0.1', Port := {port}, TxLength := 4, Send := c.Connected,
      RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"
    );
    let mut files = super::events::project(port);
    let source = files
        .iter_mut()
        .find(|(file, _)| file == "src/Main.st")
        .expect("the program's file");
    source.1 = main;
    files
}

/// Catches a runtime that does not keep its blocks' traffic where `comm.traffic` reads it, that
/// drops it when the program stops, or a stop that does not add the connection's `closed` after
/// its last bytes (§8 item 3), `ctl traffic` lines in another form, a capture that does not hold
/// the connection as it went ([`capture_holds_the_connection`]), and counters that do not follow
/// the traffic ([`counts_follow_the_traffic`]): the client of the program instance `P1` sends
/// `ABCD` to the echo server, receives it back, and the program stops.
#[test]
fn the_running_runtime_keeps_the_traffic_after_the_program_stops() {
    let server = Server::start(echo);
    let runtime = ExampleRuntime::written("tcp-client-traffic", project(server.port))
        .library("libraries/alarm")
        .library("libraries/comm")
        .start();
    let echoed = " in 4 41 42 43 44 |ABCD|";
    runtime.wait_until(WAIT, "the echo in the traffic", || {
        runtime.ctl_ok(&["traffic", "tcp:P1.c"]).contains(echoed)
    });
    runtime.ctl_ok(&["shutdown"]);
    // `shutdown` answers `stopping`; the stop closes the connection, which adds its `closed`, before
    // the state reads `stopped` (specification 34 STATE-08).
    runtime.wait_until(WAIT, "the stop of the program", || {
        runtime.ctl_ok(&["status"]).contains("state=stopped")
    });
    let printed = runtime.ctl_ok(&["traffic", "tcp:P1.c"]);
    let lines: Vec<&str> = printed.lines().collect();
    let place = |what: &str| {
        lines
            .iter()
            .position(|line| line.contains(what))
            .unwrap_or_else(|| panic!("no line with {what} in:\n{printed}"))
    };
    let connected = place(r#""event":"connected""#);
    let sent = place(" out 4 41 42 43 44 |ABCD|");
    let received = place(echoed);
    let closed = place(r#""event":"closed""#);
    assert_eq!(connected, 0, "the connection's opening first:\n{printed}");
    assert!(
        connected < sent && sent < received && received < closed,
        "connected, sent, received, closed in order:\n{printed}"
    );
    assert_eq!(closed, lines.len() - 1, "the close last:\n{printed}");
    // Each line starts with its number and its time in UTC with microseconds.
    for line in &lines {
        let mut fields = line.split(' ');
        let number = fields.next().unwrap_or_default();
        let time = fields.next().unwrap_or_default();
        assert!(number.parse::<u64>().is_ok(), "a number: {line}");
        assert!(
            time.len() == 27 && time.ends_with('Z') && time.as_bytes()[19] == b'.',
            "a UTC time with microseconds: {line}"
        );
    }
    counts_follow_the_traffic(&runtime);
    capture_holds_the_connection(&runtime, server.port);
}

/// Catches counters that miss the connection, count the program's stop as a failure, or count
/// other bytes or times than the traffic's pieces (§8 item 7), as a stop does that keeps counters
/// the topology took up to half a second before it, here before the bytes went: after `ABCD`
/// went out once, on the rising edge of `Send` (§4 item 4), came back and the program stopped,
/// the topology gives the client 1 connection, no failure and 4 bytes each way, and as the times
/// when bytes last went in and out those of the traffic's pieces each way, which `comm.traffic`
/// gives.
fn counts_follow_the_traffic(runtime: &Runtime) {
    let traffic = runtime.control_request(json!({
        "id": 2,
        "type": "comm.traffic",
        "params": { "link": "tcp:P1.c" }
    }));
    let time_of = |direction: &str| {
        traffic["result"]["pieces"]
            .as_array()
            .and_then(|pieces| {
                pieces
                    .iter()
                    .rev()
                    .find(|piece| piece["direction"] == direction)
            })
            .map(|piece| piece["time_us"].clone())
            .unwrap_or_else(|| panic!("a piece {direction}: {traffic}"))
    };
    let topology = runtime.control_request(json!({"id": 3, "type": "fleet.topology"}));
    let (_, endpoint) = super::topology::client_endpoint(&topology).expect("the client is listed");
    assert_eq!(
        endpoint["live"],
        json!({
            "connections": 1,
            "failures": 0,
            "bytes_in": 4,
            "bytes_out": 4,
            "last_in_us": time_of("in"),
            "last_out_us": time_of("out")
        }),
        "{endpoint}"
    );
}

/// Catches a capture that `ctl traffic --pcapng` saves otherwise than the connection went (§8
/// item 3): its opening from the client's own end with the event as the first packet's comment,
/// `ABCD` out from sequence number 1, the echo in acknowledging the bytes sent, numbers that do
/// not count each byte once, the stop's FIN from the client's end after every byte with the event
/// as its comment, packets between other ends, times in another unit than microseconds, or a file
/// of another length than `ctl` reports.
fn capture_holds_the_connection(runtime: &Runtime, port: u16) {
    let file = runtime.project().join("tcp-client.pcapng");
    let path = file.to_str().expect("a path in UTF-8");
    let saved = runtime.ctl_ok(&["traffic", "tcp:P1.c", "--pcapng", path]);
    let bytes = std::fs::read(&file).expect("the saved capture");
    assert_eq!(
        saved.trim(),
        format!(
            "saved the traffic of tcp:P1.c to {path}, {} bytes",
            bytes.len()
        )
    );
    let capture = pcapng::read(&bytes);
    assert_eq!(
        (capture.link_type, capture.interface.as_str()),
        (101, "tcp:P1.c"),
        "raw IPv4 on an interface named after the link"
    );
    assert!(
        capture.comments.is_empty(),
        "each event shows its packets, so none waits for the section header: {:?}",
        capture.comments
    );
    let packets = &capture.packets;
    let server = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    let client = packets[0].source;
    assert_eq!(*client.ip(), Ipv4Addr::LOCALHOST);
    let opening: Vec<_> = packets[..3]
        .iter()
        .map(|packet| {
            (
                packet.flags,
                packet.source,
                packet.seq,
                packet.ack,
                packet.inbound,
            )
        })
        .collect();
    assert_eq!(
        opening,
        [
            (SYN, client, 0, 0, false),
            (SYN | ACK, server, 0, 1, true),
            (ACK, client, 1, 1, false),
        ],
        "the handshake, the client first"
    );
    assert!(
        packets[0].comments[0].contains(r#""event":"connected""#),
        "the opening's event: {:?}",
        packets[0].comments
    );
    let (mut sent, mut received) = (0, 0);
    let (last, exchanged) = packets[3..].split_last().expect("the close");
    for packet in exchanged {
        let from_client = packet.source == client;
        assert_eq!(packet.flags, PSH | ACK, "{packet:?}");
        assert_eq!(
            (packet.destination, packet.inbound),
            if from_client {
                (server, false)
            } else {
                (client, true)
            },
            "{packet:?}"
        );
        let (own, other) = if from_client {
            (&mut sent, received)
        } else {
            (&mut received, sent)
        };
        assert_eq!(
            (packet.seq, packet.ack),
            (1 + *own, 1 + other),
            "{packet:?}"
        );
        if *own == 0 {
            assert_eq!(packet.data, b"ABCD", "the first bytes each way: {packet:?}");
        }
        *own += u32::try_from(packet.data.len()).expect("a packet's length");
    }
    assert!(
        sent >= 4 && received >= 4,
        "the echo, both ways: {sent} {received}"
    );
    assert_eq!(
        (last.flags, last.source, last.seq, last.ack),
        (FIN | ACK, client, 1 + sent, 1 + received),
        "the stop's FIN from the client after every byte"
    );
    assert!(
        last.comments[0].contains(r#""event":"closed""#),
        "the close's event: {:?}",
        last.comments
    );
    // 2026-01-01 and 2100-01-01 in microseconds since 1970: 20,454 and 47,482 days.
    let this_century = 1_767_225_600_000_000..4_102_444_800_000_000;
    assert!(
        packets
            .iter()
            .all(|packet| this_century.contains(&packet.time_us)),
        "each time in microseconds since 1970: {packets:?}"
    );
}
