//! A router's report that a host or a network is unreachable, as the raw ICMP socket of the network
//! receives it (specification 49 §10 item 2): which attempt's connection request it answers.

use core::net::Ipv4Addr;

/// The ICMP type of a destination unreachable message (RFC 792).
const DESTINATION_UNREACHABLE: u8 = 3;
/// The IPv4 protocol numbers of ICMP and of TCP.
const ICMP: u8 = 1;
const TCP: u8 = 6;
/// The bytes of an ICMP error before the datagram it reports: type, code, checksum and four
/// unused bytes.
const ICMP_HEADER: usize = 8;
/// The shortest IPv4 header.
const IPV4_HEADER: usize = 20;
/// The bytes of the reported datagram that a router must return after its header: the ports and
/// the sequence number of a TCP segment.
const REPORTED_BYTES: usize = 8;

/// What a router reported about a TCP segment that this chip sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Unreachable {
    /// The report's code: 0 for an unreachable network, 1 for an unreachable host.
    pub(super) code: u8,
    /// The address the segment went to.
    pub(super) remote: Ipv4Addr,
    /// The port the segment went to.
    pub(super) remote_port: u16,
    /// The port the segment came from.
    pub(super) local_port: u16,
}

/// The header length in bytes of the IPv4 packet at the start of `bytes`, when it is one.
fn header_length(bytes: &[u8]) -> Option<usize> {
    let first = *bytes.first()?;
    let length = usize::from(first & 0x0f) * 4;
    (first >> 4 == 4 && length >= IPV4_HEADER && bytes.len() >= length).then_some(length)
}

/// Reads an IPv4 packet that the raw socket received: a destination unreachable report about a
/// TCP segment, whose reported header and first eight bytes it holds. None for any other packet.
pub(super) fn parse(packet: &[u8]) -> Option<Unreachable> {
    let outer = header_length(packet)?;
    if *packet.get(9)? != ICMP {
        return None;
    }
    let message = packet.get(outer..)?;
    if *message.first()? != DESTINATION_UNREACHABLE || message.len() < ICMP_HEADER {
        return None;
    }
    let code = *message.get(1)?;
    let reported = message.get(ICMP_HEADER..)?;
    let inner = header_length(reported)?;
    if *reported.get(9)? != TCP || reported.len() < inner + REPORTED_BYTES {
        return None;
    }
    let segment = reported.get(inner..)?;
    Some(Unreachable {
        code,
        remote: Ipv4Addr::new(
            *reported.get(16)?,
            *reported.get(17)?,
            *reported.get(18)?,
            *reported.get(19)?,
        ),
        local_port: u16::from_be_bytes([*segment.first()?, *segment.get(1)?]),
        remote_port: u16::from_be_bytes([*segment.get(2)?, *segment.get(3)?]),
    })
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;

    /// An ICMP destination unreachable of `code` about a TCP segment from port `from` to
    /// `192.0.2.9:to`, in an IPv4 packet from a router.
    fn report(code: u8, from: u16, to: u16) -> Vec<u8> {
        let mut inner = vec![
            0x45, 0, 0, 40, 0, 0, 0, 0, 64, TCP, 0, 0, 10, 0, 0, 2, 192, 0, 2, 9,
        ];
        inner.extend_from_slice(&from.to_be_bytes());
        inner.extend_from_slice(&to.to_be_bytes());
        inner.extend_from_slice(&[0, 0, 0, 1]);
        let mut message = vec![DESTINATION_UNREACHABLE, code, 0, 0, 0, 0, 0, 0];
        message.extend_from_slice(&inner);
        let mut packet = vec![
            0x45, 0, 0, 0, 0, 0, 0, 0, 64, ICMP, 0, 0, 10, 0, 0, 1, 10, 0, 0, 2,
        ];
        packet.extend_from_slice(&message);
        packet
    }

    /// Specification 49 §10 item 2: the report names the attempt it answers by the address and
    /// port the segment went to and the port it came from. Catches a parse that reads the router's
    /// own address, or the ports the wrong way round, which would fail another block's attempt.
    #[test]
    fn a_report_names_the_segment_it_answers() {
        let parsed = parse(&report(1, 50_000, 502)).expect("a report");
        assert_eq!(
            parsed,
            Unreachable {
                code: 1,
                remote: Ipv4Addr::new(192, 0, 2, 9),
                remote_port: 502,
                local_port: 50_000,
            }
        );
    }

    /// Catches a packet that is no report about TCP being taken for one: another ICMP message, a
    /// report about UDP, a report cut short, and bytes that are no packet.
    #[test]
    fn other_packets_are_no_report() {
        let mut echo = report(1, 50_000, 502);
        echo[20] = 8;
        assert_eq!(parse(&echo), None);
        let mut udp = report(1, 50_000, 502);
        udp[20 + ICMP_HEADER + 9] = 17;
        assert_eq!(parse(&udp), None);
        let short = report(1, 50_000, 502);
        assert_eq!(parse(&short[..short.len() - 4]), None);
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[0x60; 40]), None);
    }
}
