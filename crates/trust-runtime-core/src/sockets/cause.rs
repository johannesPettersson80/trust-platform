//! Why a socket block failed, and the words it says so in (specification 49 §7): the causes that
//! `Comm.SocketError` names, and the text of each, which the block's `LastError` and its link's
//! latest error give.

use alloc::format;
use alloc::string::String;
use core::net::{Ipv4Addr, SocketAddrV4};

/// The longest text a block's `LastError` holds (§7 item 3).
pub const TEXT_LENGTH: usize = 120;

/// What ends a text cut before the operating system's code (§7 item 3).
const CUT: &str = "...";

/// A cause, as `Comm.SocketError` names it (§7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// No error.
    None,
    /// `[runtime.sockets]` does not allow the address or the port (§3).
    NotAllowed,
    /// The host name does not resolve.
    CannotResolve,
    /// Nothing listens on the port.
    Refused,
    /// No answer within `Timeout`.
    NoAnswer,
    /// No route to the host, or its network is unreachable.
    Unreachable,
    /// The peer closed the connection.
    ClosedByPeer,
    /// The peer, or a device between, reset the connection.
    ConnectionLost,
    /// The peer answered no keep-alive probe, or acknowledged nothing.
    PeerSilent,
    /// Another socket holds the local port.
    PortInUse,
    /// The operating system refuses the local port.
    PortDenied,
    /// A send was asked for while the previous one was busy.
    SendBusy,
    /// A send was asked for without an open connection.
    NotConnected,
    /// `TxLength` exceeds `TxBuffer`.
    TxLengthTooLarge,
    /// A datagram larger than UDP carries.
    DatagramTooLarge,
    /// `Enable` went FALSE, or `Host` or `Port` changed, during a send.
    Aborted,
    /// A buffer is out of reach (§4 item 5).
    NoBuffer,
    /// A chip has no free socket for the block (§10).
    NoFreeSocket,
    /// A chip serves no network (§10).
    NoNetwork,
    /// Anything else the operating system reports.
    Other,
}

impl Cause {
    /// Its value in `Comm.SocketError`.
    #[must_use]
    pub const fn value(self) -> i64 {
        match self {
            Self::None => 0,
            Self::NotAllowed => 1,
            Self::CannotResolve => 2,
            Self::Refused => 3,
            Self::NoAnswer => 4,
            Self::Unreachable => 5,
            Self::ClosedByPeer => 6,
            Self::ConnectionLost => 7,
            Self::PeerSilent => 8,
            Self::PortInUse => 9,
            Self::PortDenied => 10,
            Self::SendBusy => 11,
            Self::NotConnected => 12,
            Self::TxLengthTooLarge => 13,
            Self::DatagramTooLarge => 14,
            Self::Aborted => 15,
            Self::NoBuffer => 16,
            Self::NoFreeSocket => 17,
            Self::NoNetwork => 18,
            Self::Other => 19,
        }
    }

    /// Its name in `Comm.SocketError`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::NotAllowed => "NotAllowed",
            Self::CannotResolve => "CannotResolve",
            Self::Refused => "Refused",
            Self::NoAnswer => "NoAnswer",
            Self::Unreachable => "Unreachable",
            Self::ClosedByPeer => "ClosedByPeer",
            Self::ConnectionLost => "ConnectionLost",
            Self::PeerSilent => "PeerSilent",
            Self::PortInUse => "PortInUse",
            Self::PortDenied => "PortDenied",
            Self::SendBusy => "SendBusy",
            Self::NotConnected => "NotConnected",
            Self::TxLengthTooLarge => "TxLengthTooLarge",
            Self::DatagramTooLarge => "DatagramTooLarge",
            Self::Aborted => "Aborted",
            Self::NoBuffer => "NoBuffer",
            Self::NoFreeSocket => "NoFreeSocket",
            Self::NoNetwork => "NoNetwork",
            Self::Other => "Other",
        }
    }

    /// What to check, which the link's latest error gives beside its text (§7); empty for `None`.
    #[must_use]
    pub const fn check(self) -> &'static str {
        match self {
            Self::None => "",
            Self::NotAllowed => {
                "the entry to add to runtime.toml, which the text names; for an address no entry \
                 allows, the block's Host"
            }
            Self::CannotResolve => {
                "the name's spelling; the DNS servers that the computer or the chip uses"
            }
            Self::Refused => {
                "nothing listens on that port of the host: whether the device's server for that \
                 protocol is switched on, and whether the port is right"
            }
            Self::NoAnswer => {
                "whether the host is on and the address right; a firewall that drops the connection"
            }
            Self::Unreachable => {
                "the network of the computer or the chip: the cable or the Wi-Fi, the address and \
                 network mask, the gateway"
            }
            Self::ClosedByPeer => {
                "the peer's own log: its limit of connections, a request it refused, an idle timeout"
            }
            Self::ConnectionLost => {
                "the peer, or a device between, reset the connection (a firewall's idle timeout, a \
                 restarted peer)"
            }
            Self::PeerSilent => "the cable, a switch or the peer went down",
            Self::PortInUse => "another program, or another socket of this one, holds that local port",
            Self::PortDenied => {
                "the operating system's rights: on Linux a port below 1024 needs the right to bind it"
            }
            Self::SendBusy => "the program waits for Done before the next rising edge of Send",
            Self::NotConnected => "the program sends only while Connected (Ready for UDP)",
            Self::TxLengthTooLarge => "TxLength, or the size of TxBuffer",
            Self::DatagramTooLarge => {
                "the message's size: UDP carries at most 65,507 bytes in one datagram"
            }
            Self::Aborted => {
                "the program waits for Done or Error before it switches the block off or changes \
                 its address"
            }
            Self::NoBuffer => {
                "pass a variable that keeps its value between the scans: one of a program, of a \
                 function block instance or of a global list"
            }
            Self::NoFreeSocket => "fewer blocks open at once on that chip, or a chip with more",
            Self::NoNetwork => "the chip's device.toml",
            Self::Other => "the operating system's reason, which the text gives",
        }
    }
}

/// The protocol a well-known port names, which a text gives after the port (§7 item 1).
#[must_use]
pub const fn protocol(port: u16) -> Option<&'static str> {
    match port {
        102 => Some("S7 communication"),
        502 => Some("Modbus TCP"),
        2222 => Some("EtherNet/IP I/O"),
        4840 => Some("OPC UA"),
        1883 | 8883 => Some("MQTT"),
        11740 => Some("CODESYS"),
        44818 => Some("EtherNet/IP"),
        48898 => Some("ADS"),
        _ => None,
    }
}

/// `<host>:<port>`, with the protocol a well-known port names after it (§7 item 1).
#[must_use]
pub fn peer(host: &str, port: u16) -> String {
    match protocol(port) {
        Some(protocol) => format!("{host}:{port} ({protocol})"),
        None => format!("{host}:{port}"),
    }
}

/// Where a server listens, for a text: `every interface, port <port>` when `local_host` is empty,
/// else `<local_host>, port <port>`, with the protocol a well-known port names after the port (§5
/// item 1, §7 item 1).
#[must_use]
pub fn listening_on(local_host: &str, port: u16) -> String {
    if local_host.is_empty() {
        format!("every interface, port {}", port_named(port))
    } else {
        format!("{local_host}, port {}", port_named(port))
    }
}

/// `port`, with the protocol a well-known port names after it (§7 item 1).
#[must_use]
pub fn port_named(port: u16) -> String {
    match protocol(port) {
        Some(protocol) => format!("{port} ({protocol})"),
        None => format!("{port}"),
    }
}

/// Which of a block's buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferName {
    /// `RxBuffer`.
    Rx,
    /// `TxBuffer`.
    Tx,
}

/// A failure of a socket block: its cause and its text, cut to [`TEXT_LENGTH`] characters, and for
/// a failed attempt the address it tried last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    cause: Cause,
    text: String,
    address: Option<SocketAddrV4>,
}

impl Failure {
    /// A failure of `cause` that `text` words, cut to [`TEXT_LENGTH`] characters (§7 item 3).
    #[must_use]
    pub fn new(cause: Cause, text: &str) -> Self {
        Self {
            cause,
            text: text.chars().take(TEXT_LENGTH).collect(),
            address: None,
        }
    }

    /// Its cause.
    #[must_use]
    pub const fn cause(&self) -> Cause {
        self.cause
    }

    /// Its text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The address and port that the failed attempt tried last, whose failure this is; none when
    /// it tried no address, as when its name did not resolve (§8 item 2).
    #[must_use]
    pub const fn address(&self) -> Option<SocketAddrV4> {
        self.address
    }

    /// The same failure, of an attempt that tried `address` last.
    #[must_use]
    pub fn at(self, address: SocketAddrV4) -> Self {
        Self {
            address: Some(address),
            ..self
        }
    }

    /// The same failure, its text ending with the operating system's own code, as a computer's
    /// texts of the causes the operating system reported end (§7 item 2). The code stays whole: a
    /// text too long for both is cut before it, with `...` (§7 item 3).
    #[must_use]
    pub fn with_os_code(self, code: i32) -> Self {
        let end = format!(" (os error {code})");
        let room = TEXT_LENGTH - end.chars().count();
        let text = if self.text.chars().count() <= room {
            format!("{}{end}", self.text)
        } else {
            let head: String = self.text.chars().take(room - CUT.len()).collect();
            format!("{head}{CUT}{end}")
        };
        Self { text, ..self }
    }

    /// `connect` allows no entry for the host and the port.
    #[must_use]
    pub fn not_in_connect(host: &str, port: u16) -> Self {
        Self::new(
            Cause::NotAllowed,
            &format!(
                "not allowed: {} is not in [runtime.sockets] connect",
                peer(host, port)
            ),
        )
    }

    /// `listen` allows no entry for a server's `LocalHost`, empty for every interface, and port
    /// (§3 item 3, §5 item 1).
    #[must_use]
    pub fn not_in_listen(local_host: &str, port: u16) -> Self {
        let place = if local_host.is_empty() {
            format!("port {}", port_named(port))
        } else {
            peer(local_host, port)
        };
        Self::new(
            Cause::NotAllowed,
            &format!("not allowed: {place} is not in [runtime.sockets] listen"),
        )
    }

    /// What the `text` of [`Failure::not_in_connect`] or [`Failure::not_in_listen`] asks for: the
    /// list of `[runtime.sockets]`, `connect` or `listen`, and the entry that allows it. `None` for
    /// every other text, and for one whose end was cut (§7 item 3).
    #[must_use]
    pub fn missing_entry(text: &str) -> Option<(&'static str, &str)> {
        let refused = text.strip_prefix("not allowed: ")?;
        let (list, place) = ["connect", "listen"].into_iter().find_map(|list| {
            let place = refused.strip_suffix(list)?;
            Some((list, place.strip_suffix(" is not in [runtime.sockets] ")?))
        })?;
        // A well-known port has its protocol's name behind it: `port 102 (S7 communication)`.
        let place = place.strip_prefix("port ").unwrap_or(place);
        place.split(' ').next().map(|entry| (list, entry))
    }

    /// A server's `LocalHost` `0.0.0.0`, which is no address of the computer (§5 item 1).
    #[must_use]
    pub fn unspecified_local_host() -> Self {
        Self::not_local("0.0.0.0")
    }

    /// A `LocalHost` that is no address of the computer: `0.0.0.0`, or for a UDP socket with
    /// `LocalPort` 0, which needs no entry of `listen`, a text that is no IPv4 address (§5 item 1,
    /// §6 item 1).
    #[must_use]
    pub fn not_local(local_host: &str) -> Self {
        Self::new(
            Cause::NotAllowed,
            &format!(
                "not allowed: LocalHost {local_host} is no address of this computer; leave \
                 LocalHost empty for every interface"
            ),
        )
    }

    /// Another socket holds the local `port`.
    #[must_use]
    pub fn port_in_use(port: u16) -> Self {
        Self::new(
            Cause::PortInUse,
            &format!("port {} is in use", port_named(port)),
        )
    }

    /// The operating system refuses the local `port` to the runtime.
    #[must_use]
    pub fn port_denied(port: u16) -> Self {
        Self::new(
            Cause::PortDenied,
            &format!(
                "port {} is refused by the operating system",
                port_named(port)
            ),
        )
    }

    /// A broadcast address that no entry names.
    #[must_use]
    pub fn broadcast(address: Ipv4Addr) -> Self {
        Self::new(
            Cause::NotAllowed,
            &format!(
                "not allowed: {address} is a broadcast address; name it in [runtime.sockets] connect"
            ),
        )
    }

    /// `0.0.0.0` or a multicast address, which no entry allows (§3 item 1).
    #[must_use]
    pub fn no_destination(address: Ipv4Addr) -> Self {
        Self::new(
            Cause::NotAllowed,
            &format!("not allowed: {address} is no address to reach"),
        )
    }

    /// The name resolves to no address.
    #[must_use]
    pub fn cannot_resolve(host: &str) -> Self {
        Self::new(Cause::CannotResolve, &format!("cannot resolve {host}"))
    }

    /// The name did not resolve within `timeout`, the block's `Timeout` as a `TIME` literal: the
    /// name servers did not answer in time.
    #[must_use]
    pub fn cannot_resolve_within(host: &str, timeout: &str) -> Self {
        Self::new(
            Cause::CannotResolve,
            &format!("cannot resolve {host} within {timeout}"),
        )
    }

    /// Nothing listens on the port.
    #[must_use]
    pub fn refused(host: &str, port: u16) -> Self {
        Self::new(
            Cause::Refused,
            &format!("connection refused by {}", peer(host, port)),
        )
    }

    /// The attempt had no answer within `timeout`, the block's `Timeout` as a `TIME` literal.
    #[must_use]
    pub fn no_answer(host: &str, port: u16, timeout: &str) -> Self {
        Self::new(
            Cause::NoAnswer,
            &format!("no answer from {} within {timeout}", peer(host, port)),
        )
    }

    /// No route leads to the host.
    #[must_use]
    pub fn no_route(host: &str) -> Self {
        Self::new(Cause::Unreachable, &format!("no route to {host}"))
    }

    /// The host's network is unreachable.
    #[must_use]
    pub fn network_unreachable(host: &str) -> Self {
        Self::new(
            Cause::Unreachable,
            &format!("network unreachable for {host}"),
        )
    }

    /// The peer closed the connection.
    #[must_use]
    pub fn closed_by_peer(host: &str, port: u16) -> Self {
        Self::new(
            Cause::ClosedByPeer,
            &format!("closed by {}", peer(host, port)),
        )
    }

    /// The connection was reset, for `reason`.
    #[must_use]
    pub fn connection_lost(host: &str, port: u16, reason: &str) -> Self {
        Self::new(
            Cause::ConnectionLost,
            &format!("connection lost to {}: {reason}", peer(host, port)),
        )
    }

    /// The peer answered nothing for `seconds`: neither the keep-alive's probes nor the bytes it was
    /// sent (§8 item 6).
    #[must_use]
    pub fn peer_silent(host: &str, port: u16, seconds: u64) -> Self {
        Self::new(
            Cause::PeerSilent,
            &format!("{} answered nothing for {seconds} s", peer(host, port)),
        )
    }

    /// A send asked for while the previous one is busy.
    #[must_use]
    pub fn send_busy() -> Self {
        Self::new(Cause::SendBusy, "send refused: the previous send is busy")
    }

    /// A send asked for without an open connection.
    #[must_use]
    pub fn not_connected() -> Self {
        Self::new(Cause::NotConnected, "send refused: not connected")
    }

    /// `TxLength` exceeds the `buffer` bytes of `TxBuffer`.
    #[must_use]
    pub fn tx_length_too_large(length: u32, buffer: usize) -> Self {
        Self::new(
            Cause::TxLengthTooLarge,
            &format!("send refused: TxLength {length} exceeds TxBuffer ({buffer} bytes)"),
        )
    }

    /// A UDP socket's `TxLength` of `length` bytes, more than one IPv4 datagram carries (§6 item 3).
    #[must_use]
    pub fn datagram_too_large(length: u32) -> Self {
        Self::new(
            Cause::DatagramTooLarge,
            &format!("send refused: {length} bytes exceed a datagram (65,507)"),
        )
    }

    /// `Enable` went FALSE during a send.
    #[must_use]
    pub fn aborted_by_enable() -> Self {
        Self::new(Cause::Aborted, "send aborted: Enable went FALSE")
    }

    /// `Host` or `Port` changed during a send.
    #[must_use]
    pub fn aborted_by_address() -> Self {
        Self::new(Cause::Aborted, "send aborted: Host or Port changed")
    }

    /// A server's `LocalHost` or `Port` changed during a send (§5 item 2).
    #[must_use]
    pub fn aborted_by_local_address() -> Self {
        Self::new(Cause::Aborted, "send aborted: LocalHost or Port changed")
    }

    /// A UDP socket's `LocalHost` or `LocalPort` changed during a send (§6 item 1).
    #[must_use]
    pub fn aborted_by_local_port() -> Self {
        Self::new(
            Cause::Aborted,
            "send aborted: LocalHost or LocalPort changed",
        )
    }

    /// A buffer out of reach, for `why` (§4 item 5).
    #[must_use]
    pub fn no_buffer(buffer: BufferName, why: &str) -> Self {
        let name = match buffer {
            BufferName::Rx => "RxBuffer",
            BufferName::Tx => "TxBuffer",
        };
        Self::new(Cause::NoBuffer, &format!("no {name}: {why}"))
    }

    /// What failed, `what`, for the operating system's `reason`.
    #[must_use]
    pub fn other(what: &str, reason: &str) -> Self {
        Self::new(Cause::Other, &format!("{what}: {reason}"))
    }
}

#[cfg(test)]
mod tests;
