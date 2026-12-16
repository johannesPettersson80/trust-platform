//! The rules that are a `Comm.UdpSocket`'s own (specification 49 §6), beside those it shares with
//! the TCP blocks ([`Client::udp`](super::client::Client::udp)): where its socket may open, what a
//! write of a datagram puts into the block, and which datagrams a socket with `LocalPort` 0
//! takes. The runtime that runs the block does the network work; these rules are the same on
//! every runtime (§10 item 3).

use alloc::collections::VecDeque;
use alloc::string::String;
use core::net::{Ipv4Addr, SocketAddrV4};

use super::cause::Failure;
use super::{NameCheck, SocketAllowList};

/// The most bytes one IPv4 datagram carries: an IPv4 packet's 65,535 less its own header's 20 and
/// UDP's 8 (§6 item 3).
pub const DATAGRAM_MAX: u32 = 65_507;

/// How many destinations a socket keeps that its sends reached by a host name: the newest.
const NAMED_KEPT: usize = 64;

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

/// The sources a UDP socket takes datagrams from (§3 item 3, §6 item 2). A socket with a
/// `LocalPort` other than 0 takes every datagram. One with `LocalPort` 0 takes those from an
/// address and port that an address or a network entry of `connect` allows, and those from an
/// address that a host-name entry's name resolved to for one of its sends, at the entry's port,
/// since no address names the name. Each datagram is checked against the lists as they are.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    /// The destinations the socket's sends reached by a host name, with the name: the newest
    /// [`NAMED_KEPT`].
    named: VecDeque<(String, SocketAddrV4)>,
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

    /// Forgets the destinations: the socket closed, and the next one starts anew.
    pub fn clear(&mut self) {
        self.named.clear();
    }

    /// How many destinations it keeps.
    #[must_use]
    pub fn len(&self) -> usize {
        self.named.len()
    }

    /// Whether it keeps none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.named.is_empty()
    }
}

#[cfg(test)]
mod tests;
