//! A reader of the pcapng files that `trust-runtime ctl traffic --pcapng` saves (specification 49
//! §8 item 3), written from the format's specification (IETF draft-ietf-opsawg-pcapng: the section
//! header, interface description and enhanced packet blocks, their options, all little-endian),
//! RFC 791 (the IPv4 header) and RFC 9293 (the TCP header), each checksum checked as RFC 1071
//! sums it.

use std::net::{Ipv4Addr, SocketAddrV4};

/// The control bits of a TCP segment (RFC 9293 §3.1).
pub const FIN: u8 = 0x01;
pub const SYN: u8 = 0x02;
pub const PSH: u8 = 0x08;
pub const ACK: u8 = 0x10;

const SECTION_HEADER: u32 = 0x0A0D_0D0A;
const INTERFACE: u32 = 1;
const ENHANCED_PACKET: u32 = 6;
const BYTE_ORDER_MAGIC: u32 = 0x1A2B_3C4D;
const END_OF_OPTIONS: u16 = 0;
const COMMENT: u16 = 1;
/// `if_name` in an interface description block, `epb_flags` in an enhanced packet block.
const NAME_OR_FLAGS: u16 = 2;

/// A file of one section with one interface.
#[derive(Debug)]
pub struct Capture {
    /// The comments of the section header.
    pub comments: Vec<String>,
    pub link_type: u16,
    pub interface: String,
    pub packets: Vec<Packet>,
}

/// An enhanced packet block's packet: an IPv4 packet that carries a TCP segment.
#[derive(Debug)]
pub struct Packet {
    pub time_us: u64,
    /// The direction of `epb_flags`: inbound (`0b01`) or not.
    pub inbound: bool,
    pub comments: Vec<String>,
    pub source: SocketAddrV4,
    pub destination: SocketAddrV4,
    pub seq: u32,
    pub ack: u32,
    pub flags: u8,
    pub data: Vec<u8>,
}

/// The capture in `file`; panics, naming the fault, at a file that does not keep the format.
pub fn read(file: &[u8]) -> Capture {
    let mut blocks = blocks(file).into_iter();
    let (kind, body) = blocks.next().expect("a section header block");
    assert_eq!(
        kind, SECTION_HEADER,
        "the file starts with its section header"
    );
    assert_eq!(u32_at(body, 0), BYTE_ORDER_MAGIC, "little-endian");
    assert_eq!((u16_at(body, 4), u16_at(body, 6)), (1, 0), "version 1.0");
    let comments = texts(&options(&body[16..]), COMMENT);
    let (kind, body) = blocks.next().expect("an interface description block");
    assert_eq!(kind, INTERFACE, "the interface follows the section header");
    let link_type = u16_at(body, 0);
    let interface = texts(&options(&body[8..]), NAME_OR_FLAGS)
        .pop()
        .expect("the interface's name");
    let mut packets = Vec::new();
    for (kind, body) in blocks {
        assert_eq!(kind, ENHANCED_PACKET, "only packets after the interface");
        assert_eq!(u32_at(body, 0), 0, "the packet of the one interface");
        let time_us = (u64::from(u32_at(body, 4)) << 32) | u64::from(u32_at(body, 8));
        let captured = u32_at(body, 12) as usize;
        assert_eq!(
            u32_at(body, 16) as usize,
            captured,
            "each packet captured whole"
        );
        let ip = &body[20..20 + captured];
        let options = options(&body[20 + captured.next_multiple_of(4)..]);
        let flags = options
            .iter()
            .find(|(code, _)| *code == NAME_OR_FLAGS)
            .map(|(_, value)| u32_at(value, 0))
            .expect("the packet's direction");
        packets.push(packet(
            time_us,
            flags & 0b11 == 0b01,
            texts(&options, COMMENT),
            ip,
        ));
    }
    Capture {
        comments,
        link_type,
        interface,
        packets,
    }
}

/// Each block's type and body, the total length at its end checked against the one at its start.
fn blocks(file: &[u8]) -> Vec<(u32, &[u8])> {
    let mut blocks = Vec::new();
    let mut at = 0;
    while at < file.len() {
        let kind = u32_at(file, at);
        let total = u32_at(file, at + 4) as usize;
        assert!(
            total >= 12 && total.is_multiple_of(4),
            "a block's length: {total}"
        );
        assert_eq!(
            u32_at(file, at + total - 4),
            total as u32,
            "the block's two lengths"
        );
        blocks.push((kind, &file[at + 8..at + total - 4]));
        at += total;
    }
    assert_eq!(at, file.len(), "the file ends with a block");
    blocks
}

/// The options up to `opt_endofopt`, each code with its value.
fn options(mut bytes: &[u8]) -> Vec<(u16, &[u8])> {
    let mut options = Vec::new();
    loop {
        let code = u16_at(bytes, 0);
        let length = usize::from(u16_at(bytes, 2));
        if code == END_OF_OPTIONS {
            assert_eq!(length, 0, "opt_endofopt has no value");
            return options;
        }
        options.push((code, &bytes[4..4 + length]));
        bytes = &bytes[4 + length.next_multiple_of(4)..];
    }
}

fn texts(options: &[(u16, &[u8])], code: u16) -> Vec<String> {
    options
        .iter()
        .filter(|(option, _)| *option == code)
        .map(|(_, value)| String::from_utf8(value.to_vec()).expect("a text in UTF-8"))
        .collect()
}

/// The IPv4 packet `ip` and the TCP segment it carries, with both checksums checked.
fn packet(time_us: u64, inbound: bool, comments: Vec<String>, ip: &[u8]) -> Packet {
    assert_eq!(ip[0], 0x45, "IPv4 with a header of 20 bytes");
    assert_eq!(
        usize::from(u16::from_be_bytes([ip[2], ip[3]])),
        ip.len(),
        "the total length"
    );
    assert_eq!(ip[9], 6, "the protocol is TCP");
    assert_eq!(sum(&ip[..20]), 0xFFFF, "the IPv4 header's checksum");
    let source_ip = Ipv4Addr::new(ip[12], ip[13], ip[14], ip[15]);
    let destination_ip = Ipv4Addr::new(ip[16], ip[17], ip[18], ip[19]);
    let tcp = &ip[20..];
    assert_eq!(tcp[12] >> 4, 5, "a TCP header of 20 bytes");
    let mut pseudo = Vec::new();
    pseudo.extend_from_slice(&ip[12..20]);
    pseudo.extend_from_slice(&[0, 6]);
    pseudo.extend_from_slice(&(tcp.len() as u16).to_be_bytes());
    pseudo.extend_from_slice(tcp);
    assert_eq!(sum(&pseudo), 0xFFFF, "the TCP checksum");
    Packet {
        time_us,
        inbound,
        comments,
        source: SocketAddrV4::new(source_ip, u16::from_be_bytes([tcp[0], tcp[1]])),
        destination: SocketAddrV4::new(destination_ip, u16::from_be_bytes([tcp[2], tcp[3]])),
        seq: u32::from_be_bytes([tcp[4], tcp[5], tcp[6], tcp[7]]),
        ack: u32::from_be_bytes([tcp[8], tcp[9], tcp[10], tcp[11]]),
        flags: tcp[13],
        data: tcp[20..].to_vec(),
    }
}

/// The ones' complement sum of `bytes` as 16-bit words (RFC 1071): `0xFFFF` over a header that
/// holds its right checksum.
fn sum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = bytes
        .chunks(2)
        .map(|word| u32::from(u16::from_be_bytes([word[0], *word.get(1).unwrap_or(&0)])))
        .sum();
    while sum > 0xFFFF {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    sum as u16
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
