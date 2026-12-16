//! The traffic of a `Comm.UdpSocket`'s link (specification 49 §8 item 3): each datagram is a piece
//! with the address and port it came from or went to, an empty one too, between the events of the
//! link, and the pcapng capture holds them as UDP packets between those ports.

use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::pcapng;
use trust_runtime_core::sockets::traffic::{Content, Direction, Piece};

use super::{entry, free_port, on_free_ports, Peer, Plc, LINK};

/// What a piece holds, for comparing: an event's kind and its peer, or a datagram with its
/// direction, its peer and its bytes.
#[derive(Debug, PartialEq, Eq)]
enum Held {
    Event(Kind, String),
    Datagram(Direction, String, Vec<u8>),
}

fn held(pieces: &[Piece]) -> Vec<Held> {
    pieces
        .iter()
        .map(|piece| match &piece.content {
            Content::Event(record) => Held::Event(record.kind, record.peer.clone()),
            Content::Bytes(bytes) => {
                assert!(bytes.datagram, "a UDP socket's piece is a datagram");
                Held::Datagram(
                    bytes.direction,
                    bytes.ends.peer.to_string(),
                    bytes.data.clone(),
                )
            }
        })
        .collect()
}

/// Catches a datagram that the traffic keeps without its peer, joins with the one before it, or
/// leaves out because it is empty, a piece out of order among the link's events, and a capture
/// whose packets go between other ports: the socket takes 3 bytes and an empty datagram from the
/// test's socket and sends 2 bytes to it. The traffic holds `connected`, the two datagrams in, and
/// the datagram out, each with the test socket's address and port; the capture holds a UDP
/// header from the test's port to the socket's, and one back (§8 item 3).
#[test]
fn the_traffic_holds_each_datagram_with_its_peer_and_the_capture_takes_them_as_udp() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let mut plc = Plc::new(&[peer.entry()], &[entry(port)]);
        plc.open(port)?;
        let peer_text = format!("127.0.0.1:{}", peer.port);

        peer.send_to(port, &[4, 5, 6]);
        plc.scan_until("the datagram arrives", |plc| plc.count("u.Received") == 3);
        peer.send_to(port, &[]);
        plc.scan_until("the empty datagram shows", |plc| {
            plc.port("u.FromPort") != 0 && plc.count("u.Received") == 0
        });
        plc.set("remote_port", Value::UInt(peer.port));
        plc.set("tx_length", Value::UDInt(2));
        plc.set("send", Value::Bool(true));
        plc.scan_until("the send is done", |plc| plc.bool("u.Done"));
        assert_eq!(peer.receive().0, [1, 2]);

        let pieces = plc.traffic.pieces(LINK).expect("the socket's traffic");
        assert_eq!(
            held(&pieces),
            [
                Held::Event(Kind::Connected, format!("127.0.0.1, port {port}")),
                Held::Datagram(Direction::In, peer_text.clone(), vec![4, 5, 6]),
                Held::Datagram(Direction::In, peer_text.clone(), Vec::new()),
                Held::Datagram(Direction::Out, peer_text, vec![1, 2]),
            ]
        );
        let times: Vec<u64> = pieces.iter().map(|piece| piece.time_us).collect();
        assert!(
            times.windows(2).all(|pair| pair[0] <= pair[1]),
            "times in order: {times:?}"
        );

        let file = pcapng::write(LINK, &pieces, &|record| record.kind.name().to_string());
        let headers = |from: u16, to: u16| {
            let wanted = [from.to_be_bytes(), to.to_be_bytes()].concat();
            file.windows(4).filter(|window| *window == wanted).count()
        };
        assert!(
            headers(peer.port, port) >= 2,
            "datagrams from the test's port to the socket's"
        );
        assert!(headers(port, peer.port) >= 1, "the datagram back");
        Ok(())
    });
}
