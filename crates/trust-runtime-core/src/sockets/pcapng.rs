//! A block's traffic as a pcapng file (specification 49 §8 item 3).
//!
//! The runtime sees bytes, not the network's packets, so the file is rebuilt from the pieces:
//! - each piece of bytes becomes a TCP segment between its connection's two ends, numbered by the
//!   bytes each way, so that Wireshark reassembles the stream and decodes the protocol in it;
//! - each event that a connection's packets show becomes those packets, with the event as the
//!   comment of the first: an opening the SYN, the SYN-ACK and the ACK, a close a FIN, a refusal
//!   or a reset an RST, an attempt without an answer its SYN alone, an attempt to a name at the
//!   address it resolved to;
//! - any other event is a comment on the next packet, or on the file's section header when none
//!   follows, and so is a record that counts repeated events, which comes when the link's wait
//!   ends, after the bytes that came meanwhile.
//!
//! A UDP socket's datagram becomes one UDP datagram between the socket's end and the datagram's
//! sender or receiver, whole, and each of its events a comment, as UDP has no opening or close.
//!
//! The file follows the pcapng specification (IETF, draft-ietf-opsawg-pcapng): a section header,
//! one interface of raw IPv4 packets (`LINKTYPE_RAW`) named after the link, whose times count
//! microseconds since 1970, and an enhanced packet block for each packet, with its direction.

use alloc::string::String;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};

use super::cause::Cause;
use super::client::{BlockKind, Ends};
use super::history::{Kind, Record};
use super::traffic::{Content, Direction, Piece};

/// The application the section header names.
const APPLICATION: &str = "truST runtime";

/// What the interface's description says of its packets.
const DESCRIPTION: &str = "rebuilt by the runtime from the bytes it read and wrote";

const SECTION_HEADER: u32 = 0x0A0D_0D0A;
const INTERFACE_DESCRIPTION: u32 = 0x0000_0001;
const ENHANCED_PACKET: u32 = 0x0000_0006;
const BYTE_ORDER_MAGIC: u32 = 0x1A2B_3C4D;
/// Raw IP packets, without a link layer's header.
const LINKTYPE_RAW: u16 = 101;

const OPT_END_OF_OPTIONS: u16 = 0;
const OPT_COMMENT: u16 = 1;
const SHB_USERAPPL: u16 = 4;
const IF_NAME: u16 = 2;
const IF_DESCRIPTION: u16 = 3;
const IF_TSRESOL: u16 = 9;
const EPB_FLAGS: u16 = 2;
/// The direction bits of `epb_flags`: the packet came in.
const INBOUND: u32 = 0b01;
/// The direction bits of `epb_flags`: the packet went out.
const OUTBOUND: u32 = 0b10;

const IP_HEADER: usize = 20;
const TCP_HEADER: usize = 20;
const UDP_HEADER: usize = 8;
/// IPv4's numbers of the protocols it carries.
const PROTOCOL_TCP: u8 = 6;
const PROTOCOL_UDP: u8 = 17;
/// The most bytes one segment carries: what an IPv4 packet holds after the two headers.
const SEGMENT: usize = 65_535 - IP_HEADER - TCP_HEADER;
/// The most bytes an option's value holds.
const OPTION_VALUE: usize = 65_535;

const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const PSH: u8 = 0x08;
const ACK: u8 = 0x10;

/// The pcapng file of the traffic `pieces` of the block whose link is `link`, oldest first.
/// `comment` gives the text of an event's comment.
#[must_use]
pub fn write(link: &str, pieces: &[Piece], comment: &dyn Fn(&Record) -> String) -> Vec<u8> {
    let kind = BlockKind::of_link(link);
    let mut file = File {
        server: kind == Some(BlockKind::TcpServer),
        udp: kind == Some(BlockKind::UdpSocket),
        packets: Vec::new(),
        waiting: Vec::new(),
        streams: Vec::new(),
        id: 0,
    };
    for piece in pieces {
        match &piece.content {
            Content::Bytes(bytes) => {
                let from = match bytes.direction {
                    Direction::Out => End::Runtime,
                    Direction::In => End::Peer,
                };
                if file.udp {
                    file.datagram(piece.time_us, bytes.ends, from, &bytes.data);
                    continue;
                }
                for data in bytes.data.chunks(SEGMENT) {
                    file.segment(piece.time_us, bytes.ends, from, PSH | ACK, data);
                }
            }
            Content::Event(record) => file.event(piece.time_us, record, comment(record)),
        }
    }
    let mut written = Vec::new();
    section_header(&mut written, &file.waiting);
    interface(&mut written, link);
    written.extend_from_slice(&file.packets);
    written
}

/// Which end of a connection sends a packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// This runtime, the block's end.
    Runtime,
    /// The block's peer.
    Peer,
}

impl End {
    const fn other(self) -> Self {
        match self {
            Self::Runtime => Self::Peer,
            Self::Peer => Self::Runtime,
        }
    }
}

/// The numbering of a connection's segments: the sequence number each end sends next.
#[derive(Debug, Clone, Copy)]
struct Stream {
    ends: Ends,
    runtime: u32,
    peer: u32,
}

impl Stream {
    fn next(&mut self, end: End) -> &mut u32 {
        match end {
            End::Runtime => &mut self.runtime,
            End::Peer => &mut self.peer,
        }
    }
}

/// The file as it is written: its packets, and what the next packet takes.
struct File {
    /// The block is a server, whose peers open its connections (§9: `tcp_server:`).
    server: bool,
    /// The block is a UDP socket, whose pieces are datagrams and whose events show no packets
    /// (§9: `udp:`).
    udp: bool,
    /// The enhanced packet blocks, in order.
    packets: Vec<u8>,
    /// The comments that wait for the next packet.
    waiting: Vec<String>,
    /// The numbering of each connection the file shows.
    streams: Vec<Stream>,
    /// The identification of the next IPv4 packet.
    id: u16,
}

impl File {
    /// Adds the packets that `record`, which happened at `time_us`, shows, with `text` as the
    /// comment of the first; without packets, the comment waits for the next packet.
    fn event(&mut self, time_us: u64, record: &Record, text: String) {
        self.waiting.push(text);
        // A record that counts repeated events comes when the link's wait ends, after the bytes
        // that came meanwhile: packets for it would be out of place, and an opening would number
        // anew a connection whose bytes the file has numbered already. UDP has no opening or close
        // to show.
        if record.repeats.is_some() || self.udp {
            return;
        }
        // An attempt to a name has its packets at the address the name resolved to. A peer the
        // record names without an address, such as a name that does not resolve or where a server
        // listens, has none.
        let Some(peer) = record
            .address
            .or_else(|| record.peer.parse::<SocketAddrV4>().ok())
        else {
            return;
        };
        let ends = Ends {
            local: record.local,
            peer,
        };
        let opener = if self.server { End::Peer } else { End::Runtime };
        match (record.kind, record.error) {
            (Kind::Connected, _) => self.open(time_us, ends, opener),
            // The block closed it, or the program's stop did.
            (Kind::Closed, None | Some(Cause::None)) => {
                self.close(time_us, ends, End::Runtime, FIN | ACK);
            }
            (Kind::Closed, Some(Cause::ClosedByPeer)) => {
                self.close(time_us, ends, End::Peer, FIN | ACK);
            }
            (Kind::Closed, Some(Cause::ConnectionLost)) => {
                self.close(time_us, ends, End::Peer, RST | ACK);
            }
            // Any other end, such as a peer that fell silent, shows no packet of its own.
            (Kind::Closed, _) => self.forget(ends),
            (Kind::Failed, Some(Cause::Refused)) if !self.server => {
                self.begin(ends);
                self.segment(time_us, ends, End::Runtime, SYN, &[]);
                self.close(time_us, ends, End::Peer, RST | ACK);
            }
            (Kind::Failed, Some(Cause::NoAnswer | Cause::Unreachable)) if !self.server => {
                self.begin(ends);
                self.segment(time_us, ends, End::Runtime, SYN, &[]);
                self.forget(ends);
            }
            (Kind::TurnedAway, _) if self.server => {
                self.open(time_us, ends, End::Peer);
                self.close(time_us, ends, End::Runtime, FIN | ACK);
            }
            _ => {}
        }
    }

    /// Adds the datagram of `data` that `from` sends at `time_us` between `ends`; the comments that
    /// wait go with it.
    fn datagram(&mut self, time_us: u64, ends: Ends, from: End, data: &[u8]) {
        let local = ends
            .local
            .unwrap_or(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
        let (source, destination, direction) = match from {
            End::Runtime => (local, ends.peer, OUTBOUND),
            End::Peer => (ends.peer, local, INBOUND),
        };
        let packet = udp_packet(source, destination, self.id, data);
        self.id = self.id.wrapping_add(1);
        let comments = core::mem::take(&mut self.waiting);
        enhanced_packet(&mut self.packets, time_us, &packet, &comments, direction);
    }

    /// Adds the handshake with which `opener` opens the connection between `ends`.
    fn open(&mut self, time_us: u64, ends: Ends, opener: End) {
        self.begin(ends);
        self.segment(time_us, ends, opener, SYN, &[]);
        self.segment(time_us, ends, opener.other(), SYN | ACK, &[]);
        self.segment(time_us, ends, opener, ACK, &[]);
    }

    /// Adds the segment, a FIN or an RST, with which `from` ends the connection between `ends`.
    fn close(&mut self, time_us: u64, ends: Ends, from: End, flags: u8) {
        self.segment(time_us, ends, from, flags, &[]);
        self.forget(ends);
    }

    /// Adds the segment that `from` sends at `time_us` on the connection between `ends`, with
    /// `flags` and `data`, numbered on from the connection's numbering; the comments that wait go
    /// with it.
    fn segment(&mut self, time_us: u64, ends: Ends, from: End, flags: u8, data: &[u8]) {
        let stream = self.stream(ends);
        let seq = *stream.next(from);
        let ack = if flags & ACK == 0 {
            0
        } else {
            *stream.next(from.other())
        };
        // A SYN and a FIN each take a number, as a byte does.
        let used = data.len() + usize::from(flags & (SYN | FIN) != 0);
        *stream.next(from) = seq.wrapping_add(u32::try_from(used).unwrap_or(u32::MAX));
        let local = ends
            .local
            .unwrap_or(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
        let (source, destination, direction) = match from {
            End::Runtime => (local, ends.peer, OUTBOUND),
            End::Peer => (ends.peer, local, INBOUND),
        };
        let packet = tcp_packet(source, destination, self.id, (seq, ack, flags), data);
        self.id = self.id.wrapping_add(1);
        let comments = core::mem::take(&mut self.waiting);
        enhanced_packet(&mut self.packets, time_us, &packet, &comments, direction);
    }

    /// The numbering of the connection between `ends`. A connection whose opening the traffic no
    /// longer holds starts at 1 each way, as after its handshake.
    fn stream(&mut self, ends: Ends) -> &mut Stream {
        let index = match self.streams.iter().position(|stream| stream.ends == ends) {
            Some(index) => index,
            None => {
                self.streams.push(Stream {
                    ends,
                    runtime: 1,
                    peer: 1,
                });
                self.streams.len() - 1
            }
        };
        &mut self.streams[index]
    }

    /// Numbers the connection between `ends` from 0 each way, before its first SYN.
    fn begin(&mut self, ends: Ends) {
        let stream = self.stream(ends);
        stream.runtime = 0;
        stream.peer = 0;
    }

    /// Ends the numbering of the connection between `ends`.
    fn forget(&mut self, ends: Ends) {
        self.streams.retain(|stream| stream.ends != ends);
    }
}

/// Appends the section header, with `comments`, the events that no packet followed.
fn section_header(file: &mut Vec<u8>, comments: &[String]) {
    let mut body = Vec::new();
    body.extend_from_slice(&BYTE_ORDER_MAGIC.to_le_bytes());
    body.extend_from_slice(&1u16.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    // The section's length is not given: -1.
    body.extend_from_slice(&u64::MAX.to_le_bytes());
    for comment in comments {
        option(&mut body, OPT_COMMENT, cut(comment).as_bytes());
    }
    option(&mut body, SHB_USERAPPL, APPLICATION.as_bytes());
    option(&mut body, OPT_END_OF_OPTIONS, &[]);
    block(file, SECTION_HEADER, &body);
}

/// Appends the interface: raw IPv4 packets of any length, named after `link`, whose times count
/// microseconds.
fn interface(file: &mut Vec<u8>, link: &str) {
    let mut body = Vec::new();
    body.extend_from_slice(&LINKTYPE_RAW.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    // No snapshot length: every packet is whole.
    body.extend_from_slice(&0u32.to_le_bytes());
    option(&mut body, IF_NAME, cut(link).as_bytes());
    option(&mut body, IF_DESCRIPTION, DESCRIPTION.as_bytes());
    // 10^-6 s.
    option(&mut body, IF_TSRESOL, &[6]);
    option(&mut body, OPT_END_OF_OPTIONS, &[]);
    block(file, INTERFACE_DESCRIPTION, &body);
}

/// Appends `packet`, which went `direction` at `time_us`, with `comments`.
fn enhanced_packet(
    file: &mut Vec<u8>,
    time_us: u64,
    packet: &[u8],
    comments: &[String],
    direction: u32,
) {
    let mut body = Vec::new();
    let length = u32::try_from(packet.len()).unwrap_or(u32::MAX);
    body.extend_from_slice(&0u32.to_le_bytes());
    body.extend_from_slice(
        &u32::try_from(time_us >> 32)
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
    body.extend_from_slice(
        &u32::try_from(time_us & 0xFFFF_FFFF)
            .unwrap_or(0)
            .to_le_bytes(),
    );
    body.extend_from_slice(&length.to_le_bytes());
    body.extend_from_slice(&length.to_le_bytes());
    body.extend_from_slice(packet);
    pad(&mut body);
    for comment in comments {
        option(&mut body, OPT_COMMENT, cut(comment).as_bytes());
    }
    option(&mut body, EPB_FLAGS, &direction.to_le_bytes());
    option(&mut body, OPT_END_OF_OPTIONS, &[]);
    block(file, ENHANCED_PACKET, &body);
}

/// Appends a block of `kind` whose body is `body`, with its total length before and after it.
fn block(file: &mut Vec<u8>, kind: u32, body: &[u8]) {
    let total = u32::try_from(body.len() + 12).unwrap_or(u32::MAX);
    file.extend_from_slice(&kind.to_le_bytes());
    file.extend_from_slice(&total.to_le_bytes());
    file.extend_from_slice(body);
    file.extend_from_slice(&total.to_le_bytes());
}

/// Appends the option `code` with `value`, padded to 32 bits.
fn option(body: &mut Vec<u8>, code: u16, value: &[u8]) {
    body.extend_from_slice(&code.to_le_bytes());
    body.extend_from_slice(&u16::try_from(value.len()).unwrap_or(u16::MAX).to_le_bytes());
    body.extend_from_slice(value);
    pad(body);
}

fn pad(body: &mut Vec<u8>) {
    while !body.len().is_multiple_of(4) {
        body.push(0);
    }
}

/// `text`, cut at a character's start to the length an option holds.
fn cut(text: &str) -> &str {
    let mut end = text.len().min(OPTION_VALUE);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// An IPv4 packet (RFC 791) that carries a TCP segment (RFC 9293) from `source` to
/// `destination`: its sequence number, its acknowledgment number and its flags, then `data`.
fn tcp_packet(
    source: SocketAddrV4,
    destination: SocketAddrV4,
    id: u16,
    (seq, ack, flags): (u32, u32, u8),
    data: &[u8],
) -> Vec<u8> {
    let length = TCP_HEADER + data.len();
    let mut packet = ip_header(source, destination, id, PROTOCOL_TCP, length);
    // The ports; the numbers; 5 words of header and the flags; the largest window without
    // scaling; the checksum, filled in below; no urgent data.
    packet.extend_from_slice(&source.port().to_be_bytes());
    packet.extend_from_slice(&destination.port().to_be_bytes());
    packet.extend_from_slice(&seq.to_be_bytes());
    packet.extend_from_slice(&ack.to_be_bytes());
    packet.extend_from_slice(&[0x50, flags, 0xFF, 0xFF, 0, 0, 0, 0]);
    packet.extend_from_slice(data);
    let segment = checksum(
        &packet[IP_HEADER..],
        pseudo(source, destination, PROTOCOL_TCP, length),
    );
    packet[IP_HEADER + 16..IP_HEADER + 18].copy_from_slice(&segment.to_be_bytes());
    packet
}

/// An IPv4 packet (RFC 791) that carries a UDP datagram (RFC 768) of `data` from `source` to
/// `destination`. A datagram's checksum that comes to 0 is sent as all ones, as 0 says that a
/// datagram has none.
fn udp_packet(source: SocketAddrV4, destination: SocketAddrV4, id: u16, data: &[u8]) -> Vec<u8> {
    let length = UDP_HEADER + data.len();
    let mut packet = ip_header(source, destination, id, PROTOCOL_UDP, length);
    // The ports; the datagram's length; the checksum, filled in below.
    packet.extend_from_slice(&source.port().to_be_bytes());
    packet.extend_from_slice(&destination.port().to_be_bytes());
    packet.extend_from_slice(&u16::try_from(length).unwrap_or(u16::MAX).to_be_bytes());
    packet.extend_from_slice(&[0, 0]);
    packet.extend_from_slice(data);
    let sum = match checksum(
        &packet[IP_HEADER..],
        pseudo(source, destination, PROTOCOL_UDP, length),
    ) {
        0 => 0xFFFF,
        sum => sum,
    };
    packet[IP_HEADER + 6..IP_HEADER + 8].copy_from_slice(&sum.to_be_bytes());
    packet
}

/// The header of an IPv4 packet from `source` to `destination` that carries `length` bytes of
/// `protocol`: version 4 and 5 words of header; the packet's length; its identification; don't
/// fragment for TCP, as its segments fit, and may fragment for UDP, as a datagram may not; 64 hops
/// to live; the protocol; its checksum; the addresses.
fn ip_header(
    source: SocketAddrV4,
    destination: SocketAddrV4,
    id: u16,
    protocol: u8,
    length: usize,
) -> Vec<u8> {
    let mut packet = Vec::with_capacity(IP_HEADER + length);
    packet.extend_from_slice(&[0x45, 0x00]);
    packet.extend_from_slice(
        &u16::try_from(IP_HEADER + length)
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    packet.extend_from_slice(&id.to_be_bytes());
    let flags = if protocol == PROTOCOL_TCP { 0x40 } else { 0x00 };
    packet.extend_from_slice(&[flags, 0x00, 64, protocol, 0, 0]);
    packet.extend_from_slice(&source.ip().octets());
    packet.extend_from_slice(&destination.ip().octets());
    let header = checksum(&packet, 0);
    packet[10..12].copy_from_slice(&header.to_be_bytes());
    packet
}

/// The sum of the pseudo-header that TCP's and UDP's checksums take: both addresses, the
/// protocol and the length of what the packet carries.
fn pseudo(source: SocketAddrV4, destination: SocketAddrV4, protocol: u8, length: usize) -> u64 {
    sum(&source.ip().octets())
        + sum(&destination.ip().octets())
        + u64::from(protocol)
        + u64::try_from(length).unwrap_or(u64::MAX)
}

/// The sum of `bytes` as 16-bit big-endian words, an odd last byte padded with zero.
fn sum(bytes: &[u8]) -> u64 {
    bytes
        .chunks(2)
        .map(|pair| {
            let high = pair.first().copied().unwrap_or(0);
            let low = pair.get(1).copied().unwrap_or(0);
            u64::from(u16::from_be_bytes([high, low]))
        })
        .sum()
}

/// The Internet checksum (RFC 1071) of `bytes`, `start` added: the ones' complement of the ones'
/// complement sum of the 16-bit words.
fn checksum(bytes: &[u8], start: u64) -> u16 {
    let mut total = start + sum(bytes);
    while total > 0xFFFF {
        total = (total & 0xFFFF) + (total >> 16);
    }
    !u16::try_from(total).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests;
