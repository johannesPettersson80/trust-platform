//! What a program's socket blocks may reach (specification 49 §3): the `connect` and `listen` lists
//! of `[runtime.sockets]`, or of a chip's deployment record, and the checks that a block's address
//! passes before the runtime connects, sends or listens. Anything the lists do not allow is
//! refused, and an empty list allows nothing (§3 item 4).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::net::Ipv4Addr;
use core::str::FromStr;

use self::cause::Failure;

pub mod buffer;
pub mod cause;
pub mod client;
pub mod codesys;
pub mod diagnose;
pub mod history;
pub mod pcapng;
pub mod server;
pub mod traffic;
pub mod udp;

/// The host of a `connect` entry (§3 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectHost {
    /// One IPv4 address.
    Address(Ipv4Addr),
    /// The addresses of a network.
    Network {
        /// The network's first address, as the entry writes it.
        first: Ipv4Addr,
        /// The prefix length, 0 to 32.
        prefix: u8,
    },
    /// A host name, in lower case and without a final dot.
    Name(String),
}

/// One entry of `connect`: a host and a port (§3 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectEntry {
    /// The host the entry allows.
    pub host: ConnectHost,
    /// The port the entry allows, 1 to 65,535.
    pub port: u16,
}

/// One entry of `listen`: a local port, on every interface or on one (§3 item 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListenEntry {
    /// The address of the one interface the entry allows; none for every interface.
    pub address: Option<Ipv4Addr>,
    /// The port, 1 to 65,535.
    pub port: u16,
}

/// Why an entry is refused when the lists are read (§3 items 1, 3 and 4); the text says what to
/// write instead.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EntryError {
    /// The entry has no `:<port>`.
    #[error("write it as <host>:<port>")]
    MissingPort,
    /// The port is not a number from 1 to 65,535.
    #[error("the port must be a number from 1 to 65535")]
    BadPort,
    /// The host is an IPv6 address, which the lists do not take yet (§13).
    #[error("the host must be an IPv4 address or a host name; IPv6 is not supported")]
    NotIpv4,
    /// A network's prefix length is not a number from 0 to 32.
    #[error("the prefix length must be a number from 0 to 32")]
    BadPrefix,
    /// A network is written with an address other than its first.
    #[error("write the network with its first address, {0}/{1}")]
    NotFirstAddress(Ipv4Addr, u8),
    /// The host is neither an IPv4 address, nor a network, nor a host name.
    #[error("the host must be an IPv4 address, a network such as 10.0.1.0/24, or a host name")]
    BadHost,
    /// The host is `0.0.0.0`, or the network of that one address, which is no address a block
    /// can reach.
    #[error("0.0.0.0 is no address to reach; write 0.0.0.0/0 to allow every address")]
    Unspecified,
    /// The host is `255.255.255.255/32`, a network of the one address no network allows.
    #[error("a network allows no broadcast; write 255.255.255.255 without /32 to allow it")]
    BroadcastNetwork,
    /// The host is a multicast address or a network of them, which are refused until multicast is
    /// specified (§13).
    #[error("multicast addresses are not supported")]
    Multicast,
    /// A `listen` entry is neither a port nor `<IPv4 address>:<port>`.
    #[error("write a port as a number, or a port on one interface as <IPv4 address>:<port>")]
    BadListen,
    /// A `listen` entry's address cannot be an interface's own: `0.0.0.0`, a broadcast or a
    /// multicast address.
    #[error(
        "the address must be one of the computer's own; write the port alone to allow it on every interface"
    )]
    NotAnInterface,
}

impl FromStr for ConnectEntry {
    type Err = EntryError;

    /// Reads `<host>:<port>`, whose host is an IPv4 address, a network or a host name (§3 item 1).
    fn from_str(text: &str) -> Result<Self, EntryError> {
        let (host, port) = text.rsplit_once(':').ok_or(EntryError::MissingPort)?;
        if host.contains(':') || host.starts_with('[') {
            return Err(EntryError::NotIpv4);
        }
        let port = parse_port(port)?;
        Ok(Self {
            host: parse_host(host)?,
            port,
        })
    }
}

impl fmt::Display for ConnectEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.host {
            ConnectHost::Address(address) => write!(f, "{address}:{}", self.port),
            ConnectHost::Network { first, prefix } => write!(f, "{first}/{prefix}:{}", self.port),
            ConnectHost::Name(name) => write!(f, "{name}:{}", self.port),
        }
    }
}

impl ListenEntry {
    /// The entry that allows `port` on every interface, as `listen` writes it: a number (§3 item 3).
    pub fn every_interface(port: i64) -> Result<Self, EntryError> {
        match u16::try_from(port) {
            Ok(port) if port >= 1 => Ok(Self {
                address: None,
                port,
            }),
            _ => Err(EntryError::BadPort),
        }
    }
}

impl FromStr for ListenEntry {
    type Err = EntryError;

    /// Reads `<IPv4 address>:<port>`, which allows the port on that interface only (§3 item 3).
    fn from_str(text: &str) -> Result<Self, EntryError> {
        let (address, port) = text.rsplit_once(':').ok_or(EntryError::BadListen)?;
        let address: Ipv4Addr = address.parse().map_err(|_| EntryError::BadListen)?;
        if !is_destination(address) || address.is_broadcast() {
            return Err(EntryError::NotAnInterface);
        }
        Ok(Self {
            address: Some(address),
            port: parse_port(port)?,
        })
    }
}

impl fmt::Display for ListenEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.address {
            Some(address) => write!(f, "{address}:{}", self.port),
            None => write!(f, "{}", self.port),
        }
    }
}

/// How a host name fares against `connect` (§3 item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCheck {
    /// A name entry allows the name at this port, whatever addresses it resolves to.
    Allowed,
    /// No name entry allows it, but an address or a network entry names the port: the name is
    /// resolved, and only the addresses that such an entry allows are reached.
    Resolve,
    /// Nothing can allow it, so it is refused without being resolved.
    Refused,
}

/// How an address fares against `connect` (§3 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressCheck {
    /// An entry allows it.
    Allowed,
    /// No entry names it.
    NotListed,
    /// It is `255.255.255.255`, or the broadcast address of a network an entry names, and no
    /// address entry names it.
    Broadcast,
    /// It is `0.0.0.0` or a multicast address, which no entry allows.
    NoDestination,
}

/// What a program's blocks may reach: the `connect` and `listen` lists (§3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SocketAllowList {
    connect: Vec<ConnectEntry>,
    listen: Vec<ListenEntry>,
}

impl SocketAllowList {
    /// The lists as `runtime.toml` or the deployment record gives them.
    pub fn new(connect: Vec<ConnectEntry>, listen: Vec<ListenEntry>) -> Self {
        Self { connect, listen }
    }

    /// The `connect` entries, in their order.
    pub fn connect(&self) -> &[ConnectEntry] {
        &self.connect
    }

    /// The `listen` entries, in their order.
    pub fn listen(&self) -> &[ListenEntry] {
        &self.listen
    }

    /// How `name`, a block's `Host` that is no IPv4 address, fares at `port`: name entries are
    /// checked first, letters in any case (§3 items 1 and 2). A text that is no host name is
    /// refused.
    pub fn check_name(&self, name: &str, port: u16) -> NameCheck {
        if host_name(name).is_err() {
            return NameCheck::Refused;
        }
        if self.name_entry(name, port).is_some() {
            return NameCheck::Allowed;
        }
        let resolve = self
            .connect
            .iter()
            .any(|entry| entry.port == port && !matches!(entry.host, ConnectHost::Name(_)));
        if resolve {
            NameCheck::Resolve
        } else {
            NameCheck::Refused
        }
    }

    /// The first entry of `connect` that names `name`, a block's `Host` that is no IPv4 address,
    /// at `port`, letters in any case (§3 items 1 and 2); none for a text that is no host name.
    /// A diagnosis gives it as the entry that allows the name (§8 item 4).
    pub fn name_entry(&self, name: &str, port: u16) -> Option<&ConnectEntry> {
        let name = host_name(name).ok()?;
        self.connect.iter().find(|entry| {
            entry.port == port
                && matches!(&entry.host, ConnectHost::Name(allowed) if allowed.eq_ignore_ascii_case(name))
        })
    }

    /// Whether a block may reach `address` at `port` when it gives the address itself, or a name
    /// that [`check_name`](Self::check_name) answered [`NameCheck::Resolve`] for and that resolved
    /// to it (§3 item 1):
    /// - an address entry allows the address it names, a broadcast address included;
    /// - a network entry allows the addresses in it, but `255.255.255.255` and, when it has four
    ///   addresses or more, its own last address, which is its broadcast address;
    /// - a multicast address, and `0.0.0.0`, which is no destination, are never allowed.
    pub fn allows_address(&self, address: Ipv4Addr, port: u16) -> bool {
        self.check_address(address, port) == AddressCheck::Allowed
    }

    /// How `address` fares at `port`, by the rules of [`allows_address`](Self::allows_address),
    /// and why it is refused, which the refusal's text says (§7).
    pub fn check_address(&self, address: Ipv4Addr, port: u16) -> AddressCheck {
        self.address_entry(address, port)
            .map_or_else(|refusal| refusal, |_| AddressCheck::Allowed)
    }

    /// The first entry of `connect` that allows a block to reach `address` at `port`, by the rules
    /// of [`allows_address`](Self::allows_address). A diagnosis gives it as the entry that allows
    /// the address (§8 item 4).
    ///
    /// # Errors
    ///
    /// Why no entry allows it, as [`check_address`](Self::check_address) answers it:
    /// `NotListed`, `Broadcast` or `NoDestination`.
    pub fn address_entry(
        &self,
        address: Ipv4Addr,
        port: u16,
    ) -> Result<&ConnectEntry, AddressCheck> {
        if !is_destination(address) {
            return Err(AddressCheck::NoDestination);
        }
        let mut broadcast = address.is_broadcast();
        for entry in self.connect.iter().filter(|entry| entry.port == port) {
            match entry.host {
                ConnectHost::Address(allowed) if allowed == address => return Ok(entry),
                ConnectHost::Network { first, prefix } if in_network(address, first, prefix) => {
                    if address.is_broadcast()
                        || (prefix <= 30 && address == last_address(first, prefix))
                    {
                        broadcast = true;
                    } else {
                        return Ok(entry);
                    }
                }
                ConnectHost::Address(_) | ConnectHost::Network { .. } | ConnectHost::Name(_) => {}
            }
        }
        Err(if broadcast {
            AddressCheck::Broadcast
        } else {
            AddressCheck::NotListed
        })
    }

    /// Whether a block may reach `address`, which a name resolved to, at `port`, as `check`, the
    /// answer of [`check_name`](Self::check_name) for the name at `port`, found the name. A name
    /// entry allows any address but a multicast one, `0.0.0.0` and `255.255.255.255`, since a
    /// broadcast goes only to an address an address entry names; and an address or a network
    /// entry allows what it allows for the address itself.
    pub fn allows_resolved(&self, check: NameCheck, address: Ipv4Addr, port: u16) -> bool {
        match check {
            NameCheck::Allowed => name_entry_reaches(address) || self.allows_address(address, port),
            NameCheck::Resolve => self.allows_address(address, port),
            NameCheck::Refused => false,
        }
    }

    /// The entry of `connect` that allows a block to reach `address`, which `name` resolved to, at
    /// `port`, by the rules of [`allows_resolved`](Self::allows_resolved), `check` being the
    /// answer of [`check_name`](Self::check_name) for the name: the name's entry, or else the
    /// first that allows the address itself. A diagnosis gives it for each address (§8 item 4).
    pub fn resolved_entry(
        &self,
        check: NameCheck,
        name: &str,
        address: Ipv4Addr,
        port: u16,
    ) -> Option<&ConnectEntry> {
        match check {
            NameCheck::Allowed => match self.name_entry(name, port) {
                Some(entry) if name_entry_reaches(address) => Some(entry),
                _ => self.address_entry(address, port).ok(),
            },
            NameCheck::Resolve => self.address_entry(address, port).ok(),
            NameCheck::Refused => None,
        }
    }

    /// Whether a block may listen or receive on `port` on the interface with address `local`, or
    /// on every interface without one (§3 item 3). A port entry allows the port on every
    /// interface; an entry `<address>:<port>` only on the interface the block names by it.
    pub fn allows_listen(&self, local: Option<Ipv4Addr>, port: u16) -> bool {
        self.listen_entry(local, port).is_some()
    }

    /// The first entry of `listen` that allows `port` on the interface with address `local`, or
    /// on every interface without one, by the rules of [`allows_listen`](Self::allows_listen). A
    /// diagnosis gives it as the entry that allows a server's port (§8 item 4).
    pub fn listen_entry(&self, local: Option<Ipv4Addr>, port: u16) -> Option<&ListenEntry> {
        self.listen
            .iter()
            .find(|entry| entry.port == port && (entry.address.is_none() || entry.address == local))
    }

    /// Whether a server may listen on `local_host` and `port`: the address it listens on, none
    /// for every interface, or why not (§3 item 3, §5 item 1). `local_host` is the block's
    /// `LocalHost` without the spaces around it: empty for every interface, or an IPv4 address of
    /// the computer. Any other text, a name among them, is no entry of `listen`, and `0.0.0.0`
    /// is no address of the computer.
    ///
    /// # Errors
    ///
    /// `NotAllowed`, with the text that names the entry to add or, for `0.0.0.0`, what to give
    /// instead.
    pub fn check_listen(&self, local_host: &str, port: u16) -> Result<Option<Ipv4Addr>, Failure> {
        let local = if local_host.is_empty() {
            None
        } else {
            match local_host.parse::<Ipv4Addr>() {
                Ok(address) if address.is_unspecified() => {
                    return Err(Failure::unspecified_local_host());
                }
                Ok(address) => Some(address),
                Err(_) => return Err(Failure::not_in_listen(local_host, port)),
            }
        };
        if self.allows_listen(local, port) {
            Ok(local)
        } else {
            Err(Failure::not_in_listen(local_host, port))
        }
    }
}

fn parse_port(text: &str) -> Result<u16, EntryError> {
    // `u16::from_str` takes a leading `+`; a port is digits only.
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(EntryError::BadPort);
    }
    match text.parse::<u16>() {
        Ok(port) if port >= 1 => Ok(port),
        _ => Err(EntryError::BadPort),
    }
}

fn parse_host(text: &str) -> Result<ConnectHost, EntryError> {
    if let Some((address, prefix)) = text.split_once('/') {
        let address: Ipv4Addr = address.parse().map_err(|_| EntryError::BadHost)?;
        if prefix.is_empty() || !prefix.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(EntryError::BadPrefix);
        }
        let prefix = match prefix.parse::<u8>() {
            Ok(prefix) if prefix <= 32 => prefix,
            _ => return Err(EntryError::BadPrefix),
        };
        let first = Ipv4Addr::from_bits(address.to_bits() & mask(prefix));
        // 224.0.0.0/4 holds every multicast address: a network inside it allows nothing.
        if prefix >= 4 && first.is_multicast() {
            return Err(EntryError::Multicast);
        }
        if first != address {
            return Err(EntryError::NotFirstAddress(first, prefix));
        }
        // A network of one address that no network allows would allow nothing.
        if prefix == 32 && first.is_unspecified() {
            return Err(EntryError::Unspecified);
        }
        if prefix == 32 && first.is_broadcast() {
            return Err(EntryError::BroadcastNetwork);
        }
        return Ok(ConnectHost::Network { first, prefix });
    }
    if let Ok(address) = text.parse::<Ipv4Addr>() {
        return match address {
            address if address.is_unspecified() => Err(EntryError::Unspecified),
            address if address.is_multicast() => Err(EntryError::Multicast),
            address => Ok(ConnectHost::Address(address)),
        };
    }
    host_name(text).map(|name| ConnectHost::Name(name.to_ascii_lowercase()))
}

/// `text` as a host name, without a final dot: labels of letters, digits, hyphens and underscores,
/// none longer than 63 characters or starting or ending with a hyphen, at most 253 characters in
/// all, and a last label that is not all digits, so that a mistyped address such as `10.0.0.256`
/// is no name.
fn host_name(text: &str) -> Result<&str, EntryError> {
    let name = text.strip_suffix('.').unwrap_or(text);
    let label_ok = |label: &str| {
        (1..=63).contains(&label.len())
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    let last_all_digits = name
        .rsplit('.')
        .next()
        .is_some_and(|label| label.bytes().all(|byte| byte.is_ascii_digit()));
    if name.is_empty() || name.len() > 253 || !name.split('.').all(label_ok) || last_all_digits {
        return Err(EntryError::BadHost);
    }
    Ok(name)
}

/// An address a connection or a datagram can go to: neither multicast, which is refused until it
/// is specified (§13), nor `0.0.0.0`.
fn is_destination(address: Ipv4Addr) -> bool {
    !address.is_multicast() && !address.is_unspecified()
}

/// Whether a name entry lets a block reach `address`, which the name resolved to: any address
/// but a multicast one, `0.0.0.0` and `255.255.255.255`, since a broadcast goes only to an address
/// an address entry names (§3 item 1).
fn name_entry_reaches(address: Ipv4Addr) -> bool {
    is_destination(address) && !address.is_broadcast()
}

/// The network mask of `prefix`; a prefix past 32, which no entry read from text has, counts as 32.
fn mask(prefix: u8) -> u32 {
    u32::MAX
        .checked_shl(32u32.saturating_sub(u32::from(prefix)))
        .unwrap_or(0)
}

fn in_network(address: Ipv4Addr, first: Ipv4Addr, prefix: u8) -> bool {
    address.to_bits() & mask(prefix) == first.to_bits() & mask(prefix)
}

fn last_address(first: Ipv4Addr, prefix: u8) -> Ipv4Addr {
    Ipv4Addr::from_bits(first.to_bits() | !mask(prefix))
}

#[cfg(test)]
mod tests;
