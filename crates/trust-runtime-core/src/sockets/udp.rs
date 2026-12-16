//! The rules that are a `Comm.UdpSocket`'s own (specification 49 §6), beside those it shares with
//! the TCP blocks ([`Client::udp`](super::client::Client::udp)): where its socket may open, what a
//! write of a datagram puts into the block, which datagrams a socket with `LocalPort` 0 takes, and
//! which sends answer a sender without an entry of `connect`. The runtime that runs the block
//! does the network work; these rules are the same on every runtime (§10 item 3).

use alloc::collections::VecDeque;
use alloc::string::String;
use core::net::{Ipv4Addr, SocketAddrV4};

use super::cause::Failure;
use super::{AddressCheck, NameCheck, SocketAllowList};

/// The most bytes one IPv4 datagram carries: an IPv4 packet's 65,535 less its own header's 20 and
/// UDP's 8 (§6 item 3).
pub const DATAGRAM_MAX: u32 = 65_507;

/// How many destinations a socket keeps that its sends reached by a host name: the newest.
const NAMED_KEPT: usize = 64;

/// How many senders a socket keeps that it took a datagram from, which its sends may answer: the
/// newest (§6 item 3).
const SENDERS_KEPT: usize = 64;

/// Where a UDP socket may open (§3 item 3, §6 item 1): its `LocalHost`, none for every interface.
/// A `LocalPort` other than 0 needs the entry of `listen` that a server's port needs. A
/// `LocalPort` of 0 needs none, but its `LocalHost` is still empty or an IPv4 address other than
/// `0.0.0.0`.
///
/// # Errors
///
/// `NotAllowed`, with the text that names the entry to add or what to give instead.
pub fn check_open(
    allow: &SocketAllowList,
    local_host: &str,
    local_port: u16,
) -> Result<Option<Ipv4Addr>, Failure> {
    if local_port != 0 {
        return allow.check_listen(local_host, local_port);
    }
    if local_host.is_empty() {
        return Ok(None);
    }
    match local_host.parse::<Ipv4Addr>() {
        Ok(address) if !address.is_unspecified() => Ok(Some(address)),
        _ => Err(Failure::not_local(local_host)),
    }
}

/// What a write puts into a UDP socket's outputs besides those of every block (§6 item 2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Delivery {
    /// `Received`: how many bytes of the datagram are in `RxBuffer`.
    pub received: u32,
    /// `Truncated`: the datagram was longer than `RxBuffer`.
    pub truncated: bool,
    /// `FromHost` and `FromPort`: where the datagram came from; none for a write without one.
    pub from: Option<SocketAddrV4>,
}

impl Delivery {
    /// The write of a datagram of `len` bytes from `from` into an `RxBuffer` of `room` bytes: what
    /// the outputs show, and how many of its bytes, from its first, go into the buffer. A datagram
    /// longer than the buffer is cut to it (§6 item 2).
    #[must_use]
    pub fn of(from: SocketAddrV4, len: usize, room: usize) -> (Self, usize) {
        let fits = len.min(room);
        let delivery = Self {
            received: u32::try_from(fits).unwrap_or(u32::MAX),
            truncated: len > room,
            from: Some(from),
        };
        (delivery, fits)
    }
}

/// The sources a UDP socket takes datagrams from (§3 item 3, §6 item 2), and the senders it
/// answers (§6 item 3), from its opening to its close.
///
/// A socket with a `LocalPort` other than 0 takes every datagram. One with `LocalPort` 0 takes
/// those from an address and port that an address or a network entry of `connect` allows, and
/// those from an address that a host-name entry's name resolved to for one of its sends, at the
/// entry's port, since no address names the name. Each datagram is checked against the lists as
/// they are.
///
/// A send to the address and port of a datagram that the socket took answers that datagram's
/// sender and needs no entry, as a TCP server answers its client.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    /// The destinations the socket's sends reached by a host name, with the name: the newest
    /// [`NAMED_KEPT`].
    named: VecDeque<(String, SocketAddrV4)>,
    /// The senders of the datagrams the socket took, each address and port once: the newest
    /// [`SENDERS_KEPT`].
    senders: VecDeque<SocketAddrV4>,
}

impl Sources {
    /// Notes that a send to `host`, which is a host name when it is no IPv4 address, reached `to`.
    pub fn sent(&mut self, host: &str, to: SocketAddrV4) {
        if host.parse::<Ipv4Addr>().is_ok() {
            return;
        }
        let name = host.to_ascii_lowercase();
        self.named
            .retain(|(kept, reached)| !(kept == &name && *reached == to));
        if self.named.len() == NAMED_KEPT {
            self.named.pop_front();
        }
        self.named.push_back((name, to));
    }

    /// Whether a socket on `local_port` takes a datagram from `from`, `allow` being the lists as
    /// they are now.
    #[must_use]
    pub fn takes(&self, allow: &SocketAllowList, local_port: u16, from: SocketAddrV4) -> bool {
        local_port != 0
            || allow.allows_address(*from.ip(), from.port())
            || self.named.iter().any(|(name, reached)| {
                *reached == from && allow.check_name(name, reached.port()) == NameCheck::Allowed
            })
    }

    /// Notes `from`, the sender of a datagram that the socket took, which a send may answer (§6
    /// item 3). `0.0.0.0`, `255.255.255.255` and a multicast address are no destination and are
    /// never kept.
    pub fn took(&mut self, from: SocketAddrV4) {
        let address = from.ip();
        if address.is_unspecified() || address.is_broadcast() || address.is_multicast() {
            return;
        }
        self.senders.retain(|kept| *kept != from);
        if self.senders.len() == SENDERS_KEPT {
            self.senders.pop_front();
        }
        self.senders.push_back(from);
    }

    /// Whether `to` is a sender that the socket keeps (§6 item 3).
    #[must_use]
    pub fn keeps(&self, to: SocketAddrV4) -> bool {
        self.senders.contains(&to)
    }

    /// The sender that a send to `host` and `port` answers, which needs no entry of `connect` (§6
    /// item 3): `host` is the IPv4 address and `port` the port of a sender that the socket keeps,
    /// and no entry lists them, `allow` being the lists as they are now. None for a name, for
    /// another port and for a sender that the socket does not keep, which `connect` decides as for
    /// any destination; none too for an address that an entry allows, which needs no answer, and
    /// for one that `connect` refuses as a broadcast address or as no destination.
    #[must_use]
    pub fn answer(&self, allow: &SocketAllowList, host: &str, port: u16) -> Option<SocketAddrV4> {
        let address = host.parse::<Ipv4Addr>().ok()?;
        let to = SocketAddrV4::new(address, port);
        (self.keeps(to) && allow.check_address(address, port) == AddressCheck::NotListed)
            .then_some(to)
    }

    /// Forgets the destinations and the senders: the socket closed, and the next one starts anew.
    pub fn clear(&mut self) {
        self.named.clear();
        self.senders.clear();
    }

    /// How many destinations and senders it keeps.
    #[must_use]
    pub fn len(&self) -> usize {
        self.named.len() + self.senders.len()
    }

    /// Whether it keeps none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.named.is_empty() && self.senders.is_empty()
    }
}

#[cfg(test)]
mod tests;
