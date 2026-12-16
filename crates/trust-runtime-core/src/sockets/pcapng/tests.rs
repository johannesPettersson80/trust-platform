//! The pcapng file of a block's traffic (specification 49 §8 item 3), read back by a reader written
//! here from the pcapng specification (IETF draft-ietf-opsawg-pcapng: the block structure, the
//! options, the section header, the interface description and the enhanced packet block), RFC 791
//! (IPv4), RFC 9293 (TCP) and RFC 1071 (the checksum). Each expected value is worked out by hand
//! from §8 item 3: a SYN and a FIN take a number each, as each byte does, and each segment
//! acknowledges what the other end sent.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};

use super::write;
use crate::sockets::cause::Cause;
use crate::sockets::client::Ends;
use crate::sockets::history::{Kind, Record};
use crate::sockets::traffic::{Bytes, Content, Direction, Piece};

const CLIENT: &str = "tcp:Main.Client";
const RUNTIME: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312);
const PEER: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 502);
const ENDS: Ends = Ends {
    local: Some(RUNTIME),
    peer: PEER,
};
/// The runtime's end of an attempt, which the record does not give.
const UNKNOWN: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0);
const UP: (SocketAddrV4, SocketAddrV4) = (RUNTIME, PEER);
const DOWN: (SocketAddrV4, SocketAddrV4) = (PEER, RUNTIME);
const OUT: bool = true;
const IN: bool = false;

fn record(kind: Kind, local: Option<SocketAddrV4>, peer: &str, error: Option<Cause>) -> Record {
    Record {
        link: CLIENT.to_string(),
        kind,
        local,
        peer: peer.to_string(),
        address: None,
        error,
        text: None,
        attempts: None,
        down_ms: None,
        open_ms: None,
        carried: None,
        repeats: None,
    }
}

fn event(seq: u64, time_us: u64, record: Record) -> Piece {
    Piece {
        seq,
        time_us,
        content: Content::Event(record),
    }
}

fn bytes(seq: u64, time_us: u64, direction: Direction, ends: Ends, data: &[u8]) -> Piece {
    Piece {
        seq,
        time_us,
        content: Content::Bytes(Bytes {
            direction,
            cycle: seq,
            ends,
            data: data.to_vec(),
            datagram: false,
        }),
    }
}

/// The comment these tests give an event: its kind and its peer.
fn comment(record: &Record) -> String {
    format!("{} {}", record.kind.name(), record.peer)
}

fn file(link: &str, pieces: &[Piece]) -> Vec<u8> {
    write(link, pieces, &comment)
}

// The reader.

fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn length(value: u32) -> usize {
    usize::try_from(value).expect("a length")
}

/// A block: its type and its body, between the two copies of its total length.
struct Block {
    kind: u32,
    body: Vec<u8>,
}

/// The file's blocks. Each total length is a multiple of 4, the same at both ends of its block,
/// and the blocks fill the file.
fn blocks(file: &[u8]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut at = 0;
    while at < file.len() {
        let total = length(le32(file, at + 4));
        assert!(
            total.is_multiple_of(4) && total >= 12,
            "a block of {total} bytes"
        );
        assert_eq!(
            length(le32(file, at + total - 4)),
            total,
            "the trailing length"
        );
        blocks.push(Block {
            kind: le32(file, at),
            body: file[at + 8..at + total - 4].to_vec(),
        });
        at += total;
    }
    assert_eq!(at, file.len(), "the blocks fill the file");
    blocks
}

/// The options up to `opt_endofopt`, each value without its padding; nothing follows the end.
fn options(mut bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut options = Vec::new();
    loop {
        let code = le16(bytes, 0);
        let length = usize::from(le16(bytes, 2));
        if code == 0 {
            assert_eq!((length, bytes.len()), (0, 4), "opt_endofopt ends the block");
            return options;
        }
        options.push((code, bytes[4..4 + length].to_vec()));
        bytes = &bytes[4 + length.next_multiple_of(4)..];
    }
}

fn texts(options: &[(u16, Vec<u8>)], code: u16) -> Vec<String> {
    options
        .iter()
        .filter(|(each, _)| *each == code)
        .map(|(_, value)| String::from_utf8(value.clone()).expect("UTF-8"))
        .collect()
}

/// The section header.
#[derive(Debug, PartialEq, Eq)]
struct Section {
    version: (u16, u16),
    length: u64,
    comments: Vec<String>,
    application: Vec<String>,
}

/// The interface.
#[derive(Debug, PartialEq, Eq)]
struct Interface {
    link_type: u16,
    snap_length: u32,
    name: Vec<String>,
    description: Vec<String>,
    resolution: Vec<Vec<u8>>,
}

/// A packet: its block's time, direction and comments, and its TCP segment.
#[derive(Debug, PartialEq, Eq)]
struct Packet {
    time_us: u64,
    outbound: bool,
    from: SocketAddrV4,
    to: SocketAddrV4,
    flags: String,
    seq: u32,
    ack: u32,
    data: Vec<u8>,
    comments: Vec<String>,
}

/// A packet as a test expects it, without data or comments.
fn expect(
    time_us: u64,
    outbound: bool,
    (from, to): (SocketAddrV4, SocketAddrV4),
    flags: &str,
    (seq, ack): (u32, u32),
) -> Packet {
    Packet {
        time_us,
        outbound,
        from,
        to,
        flags: flags.to_string(),
        seq,
        ack,
        data: Vec::new(),
        comments: Vec::new(),
    }
}

impl Packet {
    fn carrying(mut self, data: &[u8]) -> Self {
        self.data = data.to_vec();
        self
    }

    fn noted(mut self, comment: &str) -> Self {
        self.comments.push(comment.to_string());
        self
    }
}

/// The ones' complement sum of `bytes` as 16-bit words with `start`, the carries added back at
/// each step (RFC 1071). A header whose checksum is right sums to 0xFFFF.
fn ones_complement_sum(bytes: &[u8], start: u32) -> u32 {
    let mut total = start;
    for word in bytes.chunks(2) {
        let low = word.get(1).copied().unwrap_or(0);
        total += u32::from(u16::from_be_bytes([word[0], low]));
        total = (total & 0xFFFF) + (total >> 16);
    }
    total
}

fn flag_names(flags: u8) -> String {
    let names = [
        (0x02, "SYN"),
        (0x01, "FIN"),
        (0x04, "RST"),
        (0x08, "PSH"),
        (0x10, "ACK"),
    ];
    let set: Vec<&str> = names
        .iter()
        .filter(|(bit, _)| flags & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    set.join(" ")
}

/// An enhanced packet block's packet, checked as RFC 791 and RFC 9293 lay it out.
fn packet(body: &[u8]) -> Packet {
    assert_eq!(le32(body, 0), 0, "the only interface");
    let time_us = (u64::from(le32(body, 4)) << 32) | u64::from(le32(body, 8));
    let captured = length(le32(body, 12));
    assert_eq!(
        length(le32(body, 16)),
        captured,
        "the whole packet was kept"
    );
    let ip = &body[20..20 + captured];
    let options = options(&body[20 + captured.next_multiple_of(4)..]);
    assert_eq!(ip[0], 0x45, "IPv4, 5 words of header");
    assert_eq!(usize::from(be16(ip, 2)), captured, "the packet's length");
    assert_eq!(be16(ip, 6), 0x4000, "don't fragment");
    assert_eq!((ip[8], ip[9]), (64, 6), "64 hops, TCP");
    assert_eq!(
        ones_complement_sum(&ip[..20], 0),
        0xFFFF,
        "the IPv4 checksum"
    );
    let from = Ipv4Addr::new(ip[12], ip[13], ip[14], ip[15]);
    let to = Ipv4Addr::new(ip[16], ip[17], ip[18], ip[19]);
    let tcp = &ip[20..];
    assert_eq!(tcp[12], 0x50, "5 words of TCP header");
    let pseudo = ones_complement_sum(&ip[12..20], 6 + u32::try_from(tcp.len()).expect("short"));
    assert_eq!(ones_complement_sum(tcp, pseudo), 0xFFFF, "the TCP checksum");
    let direction: Vec<u32> = options
        .iter()
        .filter(|(code, _)| *code == 2)
        .map(|(_, value)| le32(value, 0))
        .collect();
    assert!(
        direction == [1] || direction == [2],
        "epb_flags with a direction"
    );
    Packet {
        time_us,
        outbound: direction == [2],
        from: SocketAddrV4::new(from, be16(tcp, 0)),
        to: SocketAddrV4::new(to, be16(tcp, 2)),
        flags: flag_names(tcp[13]),
        seq: be32(tcp, 4),
        ack: be32(tcp, 8),
        data: tcp[20..].to_vec(),
        comments: texts(&options, 1),
    }
}

/// The file's section header, its interface and its packets.
fn read(file: &[u8]) -> (Section, Interface, Vec<Packet>) {
    let blocks = blocks(file);
    assert!(blocks.len() >= 2, "a section header and an interface");
    assert_eq!(blocks[0].kind, 0x0A0D_0D0A, "the section header first");
    let header = &blocks[0].body;
    assert_eq!(le32(header, 0), 0x1A2B_3C4D, "the byte-order magic");
    let options_of_header = options(&header[16..]);
    let section = Section {
        version: (le16(header, 4), le16(header, 6)),
        length: u64::from(le32(header, 8)) | (u64::from(le32(header, 12)) << 32),
        comments: texts(&options_of_header, 1),
        application: texts(&options_of_header, 4),
    };
    assert_eq!(blocks[1].kind, 1, "the interface description");
    let description = &blocks[1].body;
    let options_of_interface = options(&description[8..]);
    let interface = Interface {
        link_type: le16(description, 0),
        snap_length: le32(description, 4),
        name: texts(&options_of_interface, 2),
        description: texts(&options_of_interface, 3),
        resolution: options_of_interface
            .iter()
            .filter(|(code, _)| *code == 9)
            .map(|(_, value)| value.clone())
            .collect(),
    };
    let packets = blocks[2..]
        .iter()
        .map(|block| {
            assert_eq!(block.kind, 6, "an enhanced packet block");
            packet(&block.body)
        })
        .collect();
    (section, interface, packets)
}

fn packets(link: &str, pieces: &[Piece]) -> Vec<Packet> {
    read(&file(link, pieces)).2
}

/// Catches segments numbered other than by the bytes each way, a wrong acknowledgment, a missing
/// handshake or FIN, a direction turned round, or the event's comment on another packet: a client
/// connects, sends 4 bytes, receives 2 and closes the connection itself.
#[test]
fn a_client_s_connection_is_its_handshake_its_segments_and_its_fin() {
    let pieces = [
        event(
            1,
            1_000,
            record(Kind::Connected, Some(RUNTIME), "10.0.0.5:502", None),
        ),
        bytes(2, 2_000, Direction::Out, ENDS, &[1, 2, 3, 4]),
        bytes(3, 3_000, Direction::In, ENDS, &[0x0A, 0x0B]),
        event(
            4,
            4_000,
            record(Kind::Closed, Some(RUNTIME), "10.0.0.5:502", None),
        ),
    ];
    assert_eq!(
        packets(CLIENT, &pieces),
        [
            expect(1_000, OUT, UP, "SYN", (0, 0)).noted("connected 10.0.0.5:502"),
            expect(1_000, IN, DOWN, "SYN ACK", (0, 1)),
            expect(1_000, OUT, UP, "ACK", (1, 1)),
            expect(2_000, OUT, UP, "PSH ACK", (1, 1)).carrying(&[1, 2, 3, 4]),
            expect(3_000, IN, DOWN, "PSH ACK", (1, 5)).carrying(&[0x0A, 0x0B]),
            expect(4_000, OUT, UP, "FIN ACK", (5, 3)).noted("closed 10.0.0.5:502"),
        ]
    );
}

/// Catches a header laid out other than RFC 791 and RFC 9293 say, or a wrong checksum: the first
/// SYN, from 10.0.0.2 port 50312 (0xC488) to 10.0.0.5 port 502 (0x01F6). The IPv4 checksum is
/// the complement of 0x4500 + 0x0028 + 0x4000 + 0x4006 + 0x0A00 + 0x0002 + 0x0A00 + 0x0005 =
/// 0xD935, so 0x26CA. The TCP checksum is the complement of the pseudo-header's 0x0A00 + 0x0002 +
/// 0x0A00 + 0x0005 + 6 + 20 = 0x1421 and the segment's 0xC488 + 0x01F6 + 0x5002 + 0xFFFF =
/// 0x2167F, together 0x22AA0, folded 0x2AA2, so 0xD55D.
#[test]
fn the_first_syn_is_the_ipv4_packet_worked_out_by_hand() {
    let pieces = [event(
        1,
        1_000,
        record(Kind::Connected, Some(RUNTIME), "10.0.0.5:502", None),
    )];
    let blocks = blocks(&file(CLIENT, &pieces));
    let syn = &blocks[2].body[20..60];
    assert_eq!(
        syn,
        [
            0x45, 0x00, 0x00, 0x28, 0x00, 0x00, 0x40, 0x00, 0x40, 0x06, 0x26, 0xCA, 10, 0, 0, 2,
            10, 0, 0, 5, //
            0xC4, 0x88, 0x01, 0xF6, 0, 0, 0, 0, 0, 0, 0, 0, 0x50, 0x02, 0xFF, 0xFF, 0xD5, 0x5D,
            0x00, 0x00,
        ]
    );
}

/// Catches a file Wireshark cannot open as one section of raw IPv4 packets, an interface not
/// named after the link, or a time not in microseconds: 1,797,156,942,123,456 µs is 418,433 ×
/// 2^32 + 891,556,288.
#[test]
fn the_file_is_one_section_with_a_raw_ipv4_interface_named_after_the_link() {
    let pieces = [bytes(
        1,
        1_797_156_942_123_456,
        Direction::Out,
        ENDS,
        &[0x57],
    )];
    let file = file(CLIENT, &pieces);
    let (section, interface, packets) = read(&file);
    assert_eq!(
        section,
        Section {
            version: (1, 0),
            length: u64::MAX,
            comments: Vec::new(),
            application: vec!["truST runtime".to_string()],
        }
    );
    assert_eq!(
        interface,
        Interface {
            link_type: 101,
            snap_length: 0,
            name: vec![CLIENT.to_string()],
            description: vec!["rebuilt by the runtime from the bytes it read and wrote".to_string()],
            resolution: vec![vec![6]],
        }
    );
    let blocks = blocks(&file);
    assert_eq!(
        (le32(&blocks[2].body, 4), le32(&blocks[2].body, 8)),
        (418_433, 891_556_288)
    );
    assert_eq!(packets[0].time_us, 1_797_156_942_123_456);
}

/// Catches a server whose own end opens its connections, or a turned-away client without the
/// connection the server's port took and closed (§5 item 1): the server's peers send the SYN, and
/// an event before them waits for their first packet.
#[test]
fn a_server_s_peers_open_and_a_turned_away_client_is_closed_by_the_server() {
    let server = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 2_000);
    let client = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 9), 40_000);
    let other = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 11), 40_001);
    let served = Ends {
        local: Some(server),
        peer: client,
    };
    let pieces = [
        event(
            1,
            10,
            record(Kind::Listening, None, "every interface, port 2000", None),
        ),
        event(
            2,
            20,
            record(Kind::Connected, Some(server), "10.0.0.9:40000", None),
        ),
        bytes(3, 30, Direction::In, served, &[7]),
        event(
            4,
            40,
            record(Kind::TurnedAway, Some(server), "10.0.0.11:40001", None),
        ),
    ];
    assert_eq!(
        packets("tcp_server:Main.Server", &pieces),
        [
            expect(20, IN, (client, server), "SYN", (0, 0))
                .noted("listening every interface, port 2000")
                .noted("connected 10.0.0.9:40000"),
            expect(20, OUT, (server, client), "SYN ACK", (0, 1)),
            expect(20, IN, (client, server), "ACK", (1, 1)),
            expect(30, IN, (client, server), "PSH ACK", (1, 1)).carrying(&[7]),
            expect(40, IN, (other, server), "SYN", (0, 0)).noted("turned_away 10.0.0.11:40001"),
            expect(40, OUT, (server, other), "SYN ACK", (0, 1)),
            expect(40, IN, (other, server), "ACK", (1, 1)),
            expect(40, OUT, (server, other), "FIN ACK", (1, 1)),
        ]
    );
}

/// Catches a refusal without its RST, an attempt without an answer that shows one, or a name that
/// does not resolve shown as packets: the attempt's own end is unknown, and the comment of an
/// event without packets goes with the next packet.
#[test]
fn a_refused_attempt_is_a_syn_and_an_rst_and_one_without_an_answer_its_syn() {
    let pieces = [
        event(
            1,
            100,
            record(Kind::Failed, None, "10.0.0.5:502", Some(Cause::Refused)),
        ),
        event(
            2,
            200,
            record(Kind::Failed, None, "10.0.0.5:502", Some(Cause::NoAnswer)),
        ),
        event(
            3,
            300,
            record(
                Kind::Failed,
                None,
                "scale.plant:4001",
                Some(Cause::CannotResolve),
            ),
        ),
        event(
            4,
            400,
            record(Kind::Connected, Some(RUNTIME), "10.0.0.5:502", None),
        ),
    ];
    assert_eq!(
        packets(CLIENT, &pieces),
        [
            expect(100, OUT, (UNKNOWN, PEER), "SYN", (0, 0)).noted("failed 10.0.0.5:502"),
            expect(100, IN, (PEER, UNKNOWN), "RST ACK", (0, 1)),
            expect(200, OUT, (UNKNOWN, PEER), "SYN", (0, 0)).noted("failed 10.0.0.5:502"),
            expect(400, OUT, UP, "SYN", (0, 0))
                .noted("failed scale.plant:4001")
                .noted("connected 10.0.0.5:502"),
            expect(400, IN, DOWN, "SYN ACK", (0, 1)),
            expect(400, OUT, UP, "ACK", (1, 1)),
        ]
    );
}

/// Catches an attempt to a name shown without packets although its record gives the address the
/// name resolved to (§8 item 2), or shown at its `peer`, which is no address: the scale's name
/// resolved to 10.0.0.5, which refused port 502.
#[test]
fn a_refused_attempt_to_a_name_is_shown_at_the_address_it_tried() {
    let refused = Record {
        address: Some(PEER),
        ..record(Kind::Failed, None, "scale.plant:502", Some(Cause::Refused))
    };
    assert_eq!(
        packets(CLIENT, &[event(1, 100, refused)]),
        [
            expect(100, OUT, (UNKNOWN, PEER), "SYN", (0, 0)).noted("failed scale.plant:502"),
            expect(100, IN, (PEER, UNKNOWN), "RST ACK", (0, 1)),
        ]
    );
}

/// Catches the peer's close or reset sent from the runtime's end, or a reset numbered as if it
/// took a number: the peer closes one connection after sending a byte, and resets the next.
#[test]
fn the_peer_s_close_is_its_fin_and_a_reset_its_rst() {
    let second = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_313);
    let pieces = [
        bytes(1, 1, Direction::In, ENDS, &[1]),
        event(
            2,
            2,
            record(
                Kind::Closed,
                Some(RUNTIME),
                "10.0.0.5:502",
                Some(Cause::ClosedByPeer),
            ),
        ),
        event(
            3,
            3,
            record(Kind::Connected, Some(second), "10.0.0.5:502", None),
        ),
        event(
            4,
            4,
            record(
                Kind::Closed,
                Some(second),
                "10.0.0.5:502",
                Some(Cause::ConnectionLost),
            ),
        ),
    ];
    assert_eq!(
        packets(CLIENT, &pieces),
        [
            expect(1, IN, DOWN, "PSH ACK", (1, 1)).carrying(&[1]),
            expect(2, IN, DOWN, "FIN ACK", (2, 1)).noted("closed 10.0.0.5:502"),
            expect(3, OUT, (second, PEER), "SYN", (0, 0)).noted("connected 10.0.0.5:502"),
            expect(3, IN, (PEER, second), "SYN ACK", (0, 1)),
            expect(3, OUT, (second, PEER), "ACK", (1, 1)),
            expect(4, IN, (PEER, second), "RST ACK", (1, 1)).noted("closed 10.0.0.5:502"),
        ]
    );
}

/// Catches an event that no packet follows lost from the file, or a packet made up for an end the
/// network did not show: a peer that fell silent ends the traffic, so its comment goes on the
/// section header.
#[test]
fn an_end_that_no_packet_shows_is_a_comment_on_the_section_header_when_none_follows() {
    let pieces = [
        bytes(1, 1, Direction::Out, ENDS, &[9, 9]),
        event(
            2,
            2,
            record(
                Kind::Closed,
                Some(RUNTIME),
                "10.0.0.5:502",
                Some(Cause::PeerSilent),
            ),
        ),
    ];
    let (section, _, packets) = read(&file(CLIENT, &pieces));
    assert_eq!(
        packets,
        [expect(1, OUT, UP, "PSH ACK", (1, 1)).carrying(&[9, 9])]
    );
    assert_eq!(section.comments, ["closed 10.0.0.5:502"]);
}

/// Catches a record that counts repeated events shown as packets: it comes when the link's wait
/// ends, after the bytes of the connection it counts, so its handshake would number that
/// connection anew from 0 and give its next bytes numbers its first bytes had. The link gives the
/// traffic each opening instead of such a record (§8 item 3), but the file holds to the rule for
/// every record that counts: here the second connection's opening is not in the pieces, so its
/// bytes are numbered from 1 each way, and the counted opening, which comes after its first bytes,
/// is a comment on its next segment.
#[test]
fn a_counted_opening_is_a_comment_and_its_connection_is_numbered_on() {
    let second = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_313);
    let again = Ends {
        local: Some(second),
        peer: PEER,
    };
    let counted = Record {
        repeats: Some(1),
        ..record(Kind::Connected, Some(second), "10.0.0.5:502", None)
    };
    let pieces = [
        event(
            1,
            1,
            record(Kind::Connected, Some(RUNTIME), "10.0.0.5:502", None),
        ),
        event(
            2,
            2,
            record(Kind::Closed, Some(RUNTIME), "10.0.0.5:502", None),
        ),
        bytes(3, 3, Direction::Out, again, &[1, 2]),
        bytes(4, 4, Direction::In, again, &[3, 4, 5]),
        event(5, 5, counted),
        bytes(6, 6, Direction::Out, again, &[6]),
    ];
    assert_eq!(
        packets(CLIENT, &pieces),
        [
            expect(1, OUT, UP, "SYN", (0, 0)).noted("connected 10.0.0.5:502"),
            expect(1, IN, DOWN, "SYN ACK", (0, 1)),
            expect(1, OUT, UP, "ACK", (1, 1)),
            expect(2, OUT, UP, "FIN ACK", (1, 1)).noted("closed 10.0.0.5:502"),
            expect(3, OUT, (second, PEER), "PSH ACK", (1, 1)).carrying(&[1, 2]),
            expect(4, IN, (PEER, second), "PSH ACK", (1, 3)).carrying(&[3, 4, 5]),
            expect(6, OUT, (second, PEER), "PSH ACK", (3, 4))
                .carrying(&[6])
                .noted("connected 10.0.0.5:502"),
        ]
    );
}

/// Catches a record that counts repeated attempts shown as packets: the refused attempts it
/// counts came during the link's wait, before it, so a SYN and an RST in its place would stand for
/// none of them. It is a comment, here on the section header, as no packet follows.
#[test]
fn counted_refused_attempts_are_a_comment_and_show_no_packet() {
    let counted = Record {
        repeats: Some(5),
        ..record(Kind::Failed, None, "10.0.0.5:502", Some(Cause::Refused))
    };
    let (section, _, packets) = read(&file(CLIENT, &[event(1, 1, counted)]));
    assert_eq!(packets, Vec::<Packet>::new());
    assert_eq!(section.comments, ["failed 10.0.0.5:502"]);
}

/// Catches two connections numbered as one, or bytes whose opening was displaced numbered from
/// anything but 1 each way, as after a handshake.
#[test]
fn each_connection_is_numbered_apart_from_1_when_its_opening_was_displaced() {
    let second = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_313);
    let other = Ends {
        local: Some(second),
        peer: PEER,
    };
    let pieces = [
        bytes(1, 1, Direction::In, ENDS, &[1, 2, 3]),
        bytes(2, 2, Direction::Out, ENDS, &[4]),
        event(
            3,
            3,
            record(Kind::Connected, Some(second), "10.0.0.5:502", None),
        ),
        bytes(4, 4, Direction::Out, other, &[5, 6]),
        bytes(5, 5, Direction::In, ENDS, &[7]),
    ];
    assert_eq!(
        packets(CLIENT, &pieces),
        [
            expect(1, IN, DOWN, "PSH ACK", (1, 1)).carrying(&[1, 2, 3]),
            expect(2, OUT, UP, "PSH ACK", (1, 4)).carrying(&[4]),
            expect(3, OUT, (second, PEER), "SYN", (0, 0)).noted("connected 10.0.0.5:502"),
            expect(3, IN, (PEER, second), "SYN ACK", (0, 1)),
            expect(3, OUT, (second, PEER), "ACK", (1, 1)),
            expect(4, OUT, (second, PEER), "PSH ACK", (1, 1)).carrying(&[5, 6]),
            expect(5, IN, DOWN, "PSH ACK", (4, 2)).carrying(&[7]),
        ]
    );
}

/// Catches a piece longer than an IPv4 packet holds written as one packet: 70,000 bytes are a
/// segment of 65,495 (65,535 less two headers of 20) and one of 4,505, numbered on.
#[test]
fn a_piece_longer_than_a_packet_holds_is_split_into_segments_numbered_on() {
    let data: Vec<u8> = (0..70_000u32).map(|n| (n % 251) as u8).collect();
    let pieces = [bytes(1, 7, Direction::Out, ENDS, &data)];
    assert_eq!(
        packets(CLIENT, &pieces),
        [
            expect(7, OUT, UP, "PSH ACK", (1, 1)).carrying(&data[..65_495]),
            expect(7, OUT, UP, "PSH ACK", (65_496, 1)).carrying(&data[65_495..]),
        ]
    );
}

#[path = "udp_tests.rs"]
mod udp;
