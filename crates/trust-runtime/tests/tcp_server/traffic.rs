//! The traffic of a `Comm.TcpServer`'s link when a device opens a connection for each request
//! (specification 49 §8 items 2 and 3): the traffic keeps each connection's opening and end, its
//! bytes between them, while the link's records count the openings and ends that repeat.

use std::io::Write;

use trust_runtime::control::new_traffic;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::traffic::{Content, Direction, Piece};

use super::{ends_of, entry, free_port, on_free_ports, Plc};

/// What a piece holds, for comparing: an event's kind and its peer, or bytes with their direction,
/// their connection's peer and the bytes, those of pieces in a row that went the same way on the
/// same connection joined, as the network may split what it carries.
#[derive(Debug, PartialEq, Eq)]
enum Held {
    Event(Kind, String),
    Bytes(Direction, String, Vec<u8>),
}

fn held(pieces: &[Piece]) -> Vec<Held> {
    let mut held: Vec<Held> = Vec::new();
    for piece in pieces {
        match &piece.content {
            Content::Event(record) => held.push(Held::Event(record.kind, record.peer.clone())),
            Content::Bytes(bytes) => {
                let peer = bytes.ends.peer.to_string();
                match held.last_mut() {
                    Some(Held::Bytes(direction, last, joined))
                        if *direction == bytes.direction && *last == peer =>
                    {
                        joined.extend(&bytes.data);
                    }
                    _ => held.push(Held::Bytes(bytes.direction, peer, bytes.data.clone())),
                }
            }
        }
    }
    held
}

/// Catches the traffic given only the openings and ends that the link records, so that the bytes
/// of the connections it counts would read as the first one's, events at times that go back, and
/// the event store given each of them. A device connects three times within a minute, sends a
/// request of 3 bytes and leaves: the traffic holds three `connected` and three `closed`, each
/// connection's request between its own, while the link records the first `connected` and the
/// first `closed` and counts the others (§8 item 2).
#[test]
fn a_device_that_connects_for_each_request_leaves_each_connection_in_the_traffic() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        let store = new_traffic();
        plc.harness.runtime_mut().set_socket_traffic(store.clone());
        plc.listen(1, port)?;
        let mut expected = vec![Held::Event(
            Kind::Listening,
            format!("127.0.0.1, port {port}"),
        )];
        for request in 1..=3u8 {
            let mut device = plc.serve("s1", port)?;
            let peer = ends_of(&device).to_string();
            device
                .write_all(&[request; 3])
                .expect("the device's request");
            plc.scan_until("the request arrives", |plc| {
                plc.bytes("Main.rx1", 3) == [request; 3]
            });
            drop(device);
            plc.scan_until("the device left", |plc| !plc.bool("s1.Connected"));
            expected.extend([
                Held::Event(Kind::Connected, peer.clone()),
                Held::Bytes(Direction::In, peer.clone(), vec![request; 3]),
                Held::Event(Kind::Closed, peer),
            ]);
        }

        let pieces = store
            .pieces("tcp_server:Main.s1")
            .expect("the server's traffic");
        assert_eq!(held(&pieces), expected);
        let times: Vec<u64> = pieces.iter().map(|piece| piece.time_us).collect();
        assert!(
            times.windows(2).all(|pair| pair[0] <= pair[1]),
            "times in order: {times:?}"
        );
        let recorded: Vec<Kind> = plc.records("s1").iter().map(|record| record.kind).collect();
        assert_eq!(recorded, [Kind::Listening, Kind::Connected, Kind::Closed]);
        Ok(())
    });
}
