//! A UDP socket's pcapng file (specification 49 §8 item 3), read back by a reader written here
//! from RFC 791 (IPv4) and RFC 768 (UDP), beside the pcapng reader of the TCP tests. Each
//! expected value is worked out by hand from §8 item 3: each datagram is one UDP datagram between
//! the socket's end and its peer, and each event a comment, as UDP has no opening or close.

use super::*;

const SOCKET: &str = "udp:Main.Sensor";
/// Where the socket receives: every interface, the port the network chose.
const LOCAL: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 50_312);
/// The transmitter the socket asks.
const SENSOR: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 7), 5005);
const TO_SENSOR: Ends = Ends {
    local: Some(LOCAL),
    peer: SENSOR,
};

/// The piece of a datagram that went `direction` between `ends` at `time_us`.
fn bytes(seq: u64, time_us: u64, direction: Direction, ends: Ends, data: &[u8]) -> Piece {
    Piece {
        seq,
        time_us,
        content: Content::Bytes(Bytes {
            direction,
            cycle: seq,
            ends,
            data: data.to_vec(),
            datagram: true,
        }),
    }
}

/// A datagram: its block's time, direction and comments, its addresses and its bytes.
#[derive(Debug, PartialEq, Eq)]
struct Datagram {
    time_us: u64,
    outbound: bool,
    from: SocketAddrV4,
    to: SocketAddrV4,
    data: Vec<u8>,
    comments: Vec<String>,
}

fn datagram(time_us: u64, outbound: bool, (from, to): (SocketAddrV4, SocketAddrV4)) -> Datagram {
    Datagram {
        time_us,
        outbound,
        from,
        to,
        data: Vec::new(),
        comments: Vec::new(),
    }
}

/// An enhanced packet block's packet, checked as RFC 791 and RFC 768 lay it out: an IPv4 packet
/// that may be fragmented, carrying UDP, whose two checksums are right.
fn read_datagram(body: &[u8]) -> Datagram {
    let time_us = (u64::from(le32(body, 4)) << 32) | u64::from(le32(body, 8));
    let captured = length(le32(body, 12));
    assert_eq!(length(le32(body, 16)), captured, "the whole packet");
    let ip = &body[20..20 + captured];
    let options = options(&body[20 + captured.next_multiple_of(4)..]);
    assert_eq!(ip[0], 0x45, "IPv4, 5 words of header");
    assert_eq!(usize::from(be16(ip, 2)), captured, "the packet's length");
    assert_eq!(be16(ip, 6), 0, "a datagram may be fragmented");
    assert_eq!((ip[8], ip[9]), (64, 17), "64 hops, UDP");
    assert_eq!(
        ones_complement_sum(&ip[..20], 0),
        0xFFFF,
        "the IPv4 checksum"
    );
    let udp = &ip[20..];
    let udp_length = u32::try_from(udp.len()).expect("short");
    assert_eq!(u32::from(be16(udp, 4)), udp_length, "the datagram's length");
    assert_ne!(be16(udp, 6), 0, "a checksum is given");
    let pseudo = ones_complement_sum(&ip[12..20], 17 + udp_length);
    assert_eq!(ones_complement_sum(udp, pseudo), 0xFFFF, "the UDP checksum");
    let direction: Vec<u32> = options
        .iter()
        .filter(|(code, _)| *code == 2)
        .map(|(_, value)| le32(value, 0))
        .collect();
    Datagram {
        time_us,
        outbound: direction == [2],
        from: SocketAddrV4::new(Ipv4Addr::new(ip[12], ip[13], ip[14], ip[15]), be16(udp, 0)),
        to: SocketAddrV4::new(Ipv4Addr::new(ip[16], ip[17], ip[18], ip[19]), be16(udp, 2)),
        data: udp[8..].to_vec(),
        comments: texts(&options, 1),
    }
}

/// The section header's comments and the file's datagrams.
fn read_udp(file: &[u8]) -> (Vec<String>, Vec<Datagram>) {
    let blocks = blocks(file);
    let section = texts(&options(&blocks[0].body[16..]), 1);
    let datagrams = blocks[2..]
        .iter()
        .map(|block| {
            assert_eq!(block.kind, 6, "an enhanced packet block");
            read_datagram(&block.body)
        })
        .collect();
    (section, datagrams)
}

fn udp_record(kind: Kind, local: Option<SocketAddrV4>, peer: &str) -> Record {
    Record {
        link: SOCKET.to_string(),
        ..record(kind, local, peer, None)
    }
}

/// Catches a UDP socket's datagrams written as TCP segments, a direction turned round, a wrong
/// checksum, an empty datagram left out, or packets made up for its events, which UDP does not
/// have: the socket opens, asks the transmitter, gets its reading and an empty datagram, and drops
/// a datagram from a stranger, whose record no packet follows.
#[test]
fn a_udp_sockets_datagrams_are_udp_datagrams_and_its_events_comments() {
    let pieces = [
        event(
            1,
            1_000,
            udp_record(Kind::Connected, Some(LOCAL), "every interface, port 50312"),
        ),
        bytes(2, 2_000, Direction::Out, TO_SENSOR, b"LEVEL?"),
        bytes(3, 3_000, Direction::In, TO_SENSOR, b"21.5"),
        bytes(4, 4_000, Direction::In, TO_SENSOR, &[]),
        event(
            5,
            5_000,
            udp_record(Kind::TurnedAway, Some(LOCAL), "10.0.1.8:5005"),
        ),
    ];
    let (section, datagrams) = read_udp(&file(SOCKET, &pieces));
    assert_eq!(section, ["turned_away 10.0.1.8:5005"]);
    let up = (LOCAL, SENSOR);
    let down = (SENSOR, LOCAL);
    assert_eq!(
        datagrams,
        [
            Datagram {
                data: b"LEVEL?".to_vec(),
                comments: vec!["connected every interface, port 50312".to_string()],
                ..datagram(2_000, OUT, up)
            },
            Datagram {
                data: b"21.5".to_vec(),
                ..datagram(3_000, IN, down)
            },
            datagram(4_000, IN, down),
        ]
    );
}

/// Catches a datagram of 65,507 bytes, the most UDP carries over IPv4, split or cut, or written
/// with a length that does not fit an IPv4 packet's 16 bits.
#[test]
fn the_largest_datagram_is_one_packet() {
    let data: Vec<u8> = (0..65_507u32)
        .map(|at| u8::try_from(at % 251).expect("a byte"))
        .collect();
    let pieces = [bytes(1, 7, Direction::Out, TO_SENSOR, &data)];
    let (_, datagrams) = read_udp(&file(SOCKET, &pieces));
    assert_eq!(datagrams.len(), 1);
    assert_eq!(datagrams[0].data, data);
}
