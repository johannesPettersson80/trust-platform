//! The computers source of the one search (specification 11, "Computers"): the Linux computers
//! that truST's runtime can be installed on over SSH. It finds them in three ways, which all end
//! in the same find:
//!
//! - A board on a USB cable that gives this computer a network: the network interfaces of
//!   `/sys/class/net` whose device is a USB device. The board's address is the other host address
//!   of the interface's `/30` or `/31` network, the board's own link. An interface in a larger
//!   network, such as a USB Ethernet adapter on an office network, or without an IPv4 address is
//!   no board's link: nothing is reported for it and nothing behind it is probed.
//! - mDNS: every `_ssh._tcp.local.` service that is announced until the search ends.
//! - On request, the hosts and the subnet of the request's targets and the other end of each
//!   board's USB network: a TCP connection that reads the SSH server's identification line
//!   (RFC 4253 §4.2).
//!
//! The source never signs in and sends nothing: a probe connects, reads the line that an SSH
//! server sends first, waits for it at most two seconds, and closes. It probes nothing but the
//! targets of the request and the boards' own USB networks. Only Linux has the USB networks
//! below; on macOS and Windows that part finds nothing and reports no error.

use std::fs;
use std::io::{ErrorKind, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mdns_sd::ResolvedService;
use serde_json::json;

use crate::connectors::DiscoveryConfidence;

use super::super::model::{
    ComputerIdentity, ComputerVia, DeviceKey, Identity, ProtocolFind, SourceId,
};
use super::super::runner::SourceSink;
use super::catalog::{KNOWN_ADDRESS_PROBE, SUBNET_PROBE};
use super::find::{host_part, now_ms};
use super::probe::{self, PARALLEL_PROBES};
use super::scope::{ipv4_targets_for_cidr, socket_target};
use super::serial::text;
use super::SourceContext;

/// The mDNS service type that SSH servers announce.
const SSH_SERVICE_TYPE: &str = "_ssh._tcp.local.";
/// The port of an SSH server, which a host of the request's targets may name another one for.
const SSH_PORT: u16 = 22;
/// How long a probe waits for the identification line after it has connected (specification 11,
/// "Computers").
const IDENTIFICATION_WAIT: Duration = Duration::from_secs(2);
/// The longest identification line, its CR LF included (RFC 4253 §4.2).
const MAX_IDENTIFICATION_BYTES: usize = 255;
/// The most bytes a probe reads before it takes the server for no SSH server: RFC 4253 §4.2 lets
/// a server send other lines before its identification and gives them no limit of their own.
const MAX_BYTES_READ: usize = 16 * 1024;
/// Linux's folder of the network interfaces, below the root that the source reads.
const NET_CLASS: &str = "sys/class/net";
/// What a board is called whose USB device keeps neither a product nor a maker string.
const UNNAMED_BOARD: &str = "USB network device";
/// How a result that a USB network gave is found.
const USB_NETWORK_SOURCE: &str = "usb_network";
/// How a result that an `_ssh._tcp.local.` announcement gave is found.
const MDNS_SOURCE: &str = "mdns";
/// How a result that an SSH identification line gave is found.
const PROBE_SOURCE: &str = "ssh_identification";

/// A network interface of this computer whose device is a USB device: the network that a board on
/// a USB cable gives this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UsbNetwork {
    /// The interface, such as `usb0` or `enx0a1b2c3d4e5f`.
    interface: String,
    /// The board's name: the product string of its USB device, else its maker string.
    name: String,
    /// The USB device's serial number, which a board's networks share.
    serial: Option<String>,
    /// Where the USB device sits in the USB tree (`001-2`), which a board without a serial number
    /// shares between its networks.
    location: String,
}

/// An IPv4 address of this computer on one of its network interfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HostAddress {
    interface: String,
    address: Ipv4Addr,
    prefix_len: u8,
}

/// A computer that the source reports.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Computer {
    /// The mDNS host name without `.local.`, the board's product name, or the host that a probe
    /// names.
    name: String,
    /// The address that SSH is asked at.
    address: IpAddr,
    /// The other addresses that an announcement names; they are the same computer.
    other_addresses: Vec<IpAddr>,
    /// The port of its SSH server.
    port: u16,
    /// How it was found.
    via: ComputerVia,
    /// The USB network of a board.
    usb: Option<UsbNetwork>,
}

impl Computer {
    /// The computer that a probe of `authority` found at `socket`.
    fn probed(authority: &str, socket: SocketAddr) -> Self {
        Self {
            name: host_part(authority).to_owned(),
            address: socket.ip(),
            other_addresses: Vec::new(),
            port: socket.port(),
            via: ComputerVia::Probe,
            usb: None,
        }
    }

    /// The address and port that SSH is asked at, as the `ssh` parameter writes them. The same
    /// endpoint found twice is one result.
    fn endpoint(&self) -> String {
        SocketAddr::new(self.address, self.port).to_string()
    }

    /// What the computer shares with the other results of its device: each of its addresses, and
    /// the USB device of a board, so that the two networks of one board are one device.
    fn device_keys(&self) -> Vec<DeviceKey> {
        let mut keys: Vec<DeviceKey> = std::iter::once(&self.address)
            .chain(&self.other_addresses)
            .map(|address| DeviceKey::Address(address.to_string()))
            .collect();
        if let Some(network) = &self.usb {
            keys.push(match &network.serial {
                Some(serial) => DeviceKey::UsbSerial(serial.clone()),
                None => DeviceKey::Local(format!("usb-port:{}", network.location)),
            });
        }
        keys
    }

    /// The result of this computer, seen at `seen_ms`. A computer whose SSH identification line
    /// `ssh` was read is `confirmed`; one that only an announcement or a USB network names is
    /// `likely` (specification 11, "Confidence").
    fn find(&self, ssh: Option<String>, seen_ms: u64) -> ProtocolFind {
        let confidence = if ssh.is_some() {
            DiscoveryConfidence::Confirmed
        } else {
            DiscoveryConfidence::Likely
        };
        let identity = Identity::Computer(ComputerIdentity {
            name: self.name.clone(),
            address: self.address.to_string(),
            ssh,
            via: self.via,
        });
        let endpoint = self.endpoint();
        ProtocolFind::new(
            SourceId::Computer,
            source_word(self.via),
            confidence,
            identity,
            json!({ "ssh": endpoint }),
            seen_ms,
        )
        .keyed(endpoint, self.device_keys())
    }
}

/// How a result of `via` is found, as its `source` names it.
fn source_word(via: ComputerVia) -> &'static str {
    match via {
        ComputerVia::UsbNetwork => USB_NETWORK_SOURCE,
        ComputerVia::Mdns => MDNS_SOURCE,
        ComputerVia::Probe => PROBE_SOURCE,
    }
}

/// The computers source: the USB networks and the targets on a thread of their own, and the
/// `_ssh._tcp.local.` announcements until the search ends.
pub(super) fn search(context: &SourceContext, sink: &SourceSink) {
    let (targets, warnings) = target_asks(context);
    std::thread::scope(|threads| {
        let asked = std::thread::Builder::new()
            .name("search-computer".to_owned())
            .spawn_scoped(threads, || {
                ask_servers(&targets, &warnings, sink);
                sink.only_listens();
            });
        if let Err(error) = asked {
            sink.warn(format!("The SSH probes could not start: {error}."));
        }
        browse_announcements(sink);
    });
}

// ---- the USB network of a board ----

/// The boards whose USB networks are below `root` (the folder that holds `sys`), by interface name.
/// A USB network whose address cannot be told (see `board_address`) is no board's link and gives
/// none. `read_host_addresses` reads this computer's interface addresses, and is not called when
/// there is no USB network.
fn boards(root: &Path, read_host_addresses: impl FnOnce() -> Vec<HostAddress>) -> Vec<Computer> {
    let networks = usb_networks(root);
    if networks.is_empty() {
        return Vec::new();
    }
    let host = read_host_addresses();
    networks
        .into_iter()
        .filter_map(|network| {
            let address = board_address(&network, &host)?;
            Some(Computer {
                name: network.name.clone(),
                address: IpAddr::V4(address),
                other_addresses: Vec::new(),
                port: SSH_PORT,
                via: ComputerVia::UsbNetwork,
                usb: Some(network),
            })
        })
        .collect()
}

/// The network interfaces below `root` whose `device` link leads to a USB device, by interface
/// name. The interface's `device` is a USB interface, whose parent folder is the USB device: the
/// folder that holds `idVendor`. Any other device, such as a PCI card, has none.
fn usb_networks(root: &Path) -> Vec<UsbNetwork> {
    let Ok(interfaces) = fs::read_dir(root.join(NET_CLASS)) else {
        return Vec::new();
    };
    let mut networks: Vec<UsbNetwork> = interfaces
        .filter_map(Result::ok)
        .filter_map(|entry| usb_network(&entry.path()))
        .collect();
    networks.sort_by(|left, right| left.interface.cmp(&right.interface));
    networks
}

/// The USB network of one interface folder of `/sys/class/net`, when its device is a USB device.
fn usb_network(interface: &Path) -> Option<UsbNetwork> {
    let behind = fs::canonicalize(interface.join("device")).ok()?;
    let device = [Some(behind.as_path()), behind.parent()]
        .into_iter()
        .flatten()
        .find(|folder| folder.join("idVendor").is_file())?;
    Some(UsbNetwork {
        interface: interface.file_name()?.to_string_lossy().into_owned(),
        name: attribute(device, "product")
            .or_else(|| attribute(device, "manufacturer"))
            .unwrap_or_else(|| UNNAMED_BOARD.to_owned()),
        serial: attribute(device, "serial"),
        location: usb_location(&device.file_name()?.to_string_lossy()),
    })
}

/// Where a USB device sits in the USB tree, written as the USB source writes it, so that a board
/// without a serial number is one device with its USB listing: sysfs names bus 1, port chain 1.4
/// `1-1.4`, and the USB source `001-1.4`.
fn usb_location(sysfs_name: &str) -> String {
    let Some((bus, ports)) = sysfs_name.split_once('-') else {
        return sysfs_name.to_owned();
    };
    bus.parse::<u32>()
        .map_or_else(|_| sysfs_name.to_owned(), |bus| format!("{bus:03}-{ports}"))
}

/// A sysfs attribute as the operating system keeps it, without the white space around it; `None`
/// when the file is missing or empty. The USB source reads the same strings, never one that a
/// device would have to be asked for.
fn attribute(folder: &Path, name: &str) -> Option<String> {
    text(fs::read_to_string(folder.join(name)).ok())
}

/// The address of the board behind `network`: the other host address of the network that this
/// computer's own address on the interface is in, when that network holds two hosts. `None` for an
/// interface in a larger network, such as a USB Ethernet adapter on an office network, and for one
/// without an IPv4 address: such a network is probed only when the user names it.
fn board_address(network: &UsbNetwork, host: &[HostAddress]) -> Option<Ipv4Addr> {
    host.iter()
        .filter(|own| own.interface == network.interface)
        .find_map(|own| other_host(own.address, own.prefix_len))
}

/// The other host address of the network of `address`, when it holds exactly two hosts: a `/30`
/// has its second and third address (RFC 950), and a `/31` both (RFC 3021).
fn other_host(address: Ipv4Addr, prefix_len: u8) -> Option<Ipv4Addr> {
    let own = u32::from(address);
    match prefix_len {
        31 => Some(Ipv4Addr::from(own ^ 1)),
        30 if matches!(own & 3, 1 | 2) => Some(Ipv4Addr::from(own ^ 3)),
        _ => None,
    }
}

/// This computer's IPv4 addresses, as the operating system lists them.
fn host_addresses(sink: &SourceSink) -> Vec<HostAddress> {
    let interfaces = match if_addrs::get_if_addrs() {
        Ok(interfaces) => interfaces,
        Err(error) => {
            sink.warn(format!(
                "The network interfaces could not be read: {error}."
            ));
            return Vec::new();
        }
    };
    interfaces
        .into_iter()
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(address) => Some(HostAddress {
                interface: interface.name,
                address: address.ip,
                prefix_len: address.prefixlen,
            }),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect()
}

/// The boards below `root`, each to be asked for its SSH identification.
fn board_asks(root: &Path, read_host_addresses: impl FnOnce() -> Vec<HostAddress>) -> Vec<Ask> {
    boards(root, read_host_addresses)
        .into_iter()
        .map(Ask::Board)
        .collect()
}

// ---- the SSH identification ----

/// One SSH server to ask for its identification line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ask {
    /// The other end of a board's USB network: the board is a computer whether or not its SSH
    /// server answers.
    Board(Computer),
    /// A host of the request's targets, `host` or `host:port`, or an address of its subnet: a
    /// computer only when its SSH server answers with an identification.
    Host {
        authority: String,
        connect: Duration,
    },
}

impl Ask {
    /// Asks the server, and reports what it is.
    fn run(&self, sink: &SourceSink) {
        match self {
            Self::Board(board) => {
                let socket = SocketAddr::new(board.address, board.port);
                let ssh = read_identification(socket, KNOWN_ADDRESS_PROBE, sink.remaining());
                sink.found(board.find(ssh, now_ms()));
            }
            Self::Host { authority, connect } => match socket_target(authority, SSH_PORT, "SSH") {
                Ok(socket) => {
                    if let Some(ssh) = read_identification(socket, *connect, sink.remaining()) {
                        sink.found(Computer::probed(authority, socket).find(Some(ssh), now_ms()));
                    }
                }
                Err(error) => sink.warn(format!("{authority}: {error}")),
            },
        }
    }
}

/// The hosts and the subnet of the request's targets, which are asked and nothing else; and the
/// warning of a subnet that cannot be expanded. A host that the request names waits as long as a
/// known address of the other sources does, and a host of the subnet as long as their subnet
/// hosts do.
fn target_asks(context: &SourceContext) -> (Vec<Ask>, Vec<String>) {
    let mut asks: Vec<Ask> = context
        .hosts
        .iter()
        .map(|host| Ask::Host {
            authority: host.clone(),
            connect: KNOWN_ADDRESS_PROBE,
        })
        .collect();
    let mut warnings = Vec::new();
    if let Some(cidr) = &context.cidr {
        match ipv4_targets_for_cidr(cidr) {
            Ok(addresses) => asks.extend(addresses.into_iter().map(|address| Ask::Host {
                authority: address.to_string(),
                connect: SUBNET_PROBE,
            })),
            Err(error) => warnings.push(format!("{cidr}: {error}")),
        }
    }
    (asks, warnings)
}

/// The boards' USB networks and the `targets`, asked for their identification until none is left
/// or the search ends. `warnings` are what the targets could not be expanded to.
fn ask_servers(targets: &[Ask], warnings: &[String], sink: &SourceSink) {
    for warning in warnings {
        sink.warn(warning.as_str());
    }
    let mut asks = if cfg!(target_os = "linux") {
        board_asks(Path::new("/"), || host_addresses(sink))
    } else {
        Vec::new()
    };
    asks.extend_from_slice(targets);
    ask_all(&asks, sink);
}

/// Asks every server, many at the same time, each until its identification line, its wait or the
/// end of the search.
fn ask_all(asks: &[Ask], sink: &SourceSink) {
    let next = AtomicUsize::new(0);
    let ask_next = || {
        while !sink.ended() {
            let Some(ask) = asks.get(next.fetch_add(1, Ordering::Relaxed)) else {
                return;
            };
            ask.run(sink);
        }
    };
    std::thread::scope(|threads| {
        for _ in 1..PARALLEL_PROBES.min(asks.len()) {
            let spawned = std::thread::Builder::new()
                .name("search-computer".to_owned())
                .spawn_scoped(threads, ask_next);
            if spawned.is_err() {
                break;
            }
        }
        ask_next();
    });
}

/// What the SSH server of the computer at `authority`, `host` or `host:port`, says of itself before
/// anybody signs in, such as `SSH-2.0-OpenSSH_9.2p1 Debian-2`. The line is read and the connection
/// closed; nothing is sent. `None` when no SSH server answers there.
#[must_use]
pub fn ssh_identification(authority: &str) -> Option<String> {
    let socket = socket_target(authority, SSH_PORT, "SSH").ok()?;
    read_identification(
        socket,
        KNOWN_ADDRESS_PROBE,
        KNOWN_ADDRESS_PROBE + IDENTIFICATION_WAIT,
    )
}

/// The SSH identification line of the server at `target`: it connects within `connect`, reads what
/// the server sends first, waits for the line at most `IDENTIFICATION_WAIT`, and closes, all within
/// `left`. It writes nothing. `None` when the server does not answer in time or sends no
/// identification.
fn read_identification(target: SocketAddr, connect: Duration, left: Duration) -> Option<String> {
    let end = Instant::now() + left;
    let mut stream = probe::connect(target, connect.min(left))?;
    let give_up = end.min(Instant::now() + IDENTIFICATION_WAIT);
    let mut received: Vec<u8> = Vec::new();
    let mut chunk = [0_u8; 512];
    loop {
        match identification_in(&received) {
            Received::Identification(line) => return Some(line),
            Received::NotSsh => return None,
            Received::Waiting => {}
        }
        let left = give_up.saturating_duration_since(Instant::now());
        if left.is_zero() || received.len() > MAX_BYTES_READ {
            return None;
        }
        stream.set_read_timeout(Some(left)).ok()?;
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(count) => received.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// What the bytes that a server has sent say about its identification.
#[derive(Debug, PartialEq, Eq)]
enum Received {
    /// The server's identification line, without its CR LF.
    Identification(String),
    /// The server sent no identification, and will not send one that fits.
    NotSsh,
    /// The line is not complete yet.
    Waiting,
}

/// The identification in `received` (RFC 4253 §4.2): the first line that starts `SSH-`, which ends
/// in CR LF, has at most 255 bytes with them, and is printable US-ASCII. A line before it that does
/// not start `SSH-` is skipped. A line that is not complete yet is waited for; one that already
/// cannot fit is no identification.
fn identification_in(received: &[u8]) -> Received {
    let mut rest = received;
    while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
        let line = &rest[..end];
        if line.starts_with(b"SSH-") {
            return identification(line);
        }
        rest = &rest[end + 1..];
    }
    if rest.starts_with(b"SSH-") && rest.len() >= MAX_IDENTIFICATION_BYTES {
        return Received::NotSsh;
    }
    Received::Waiting
}

/// The identification of a line that starts `SSH-` and ended in LF, which `line` leaves out: it
/// must end in CR, and its text may not be longer than the limit leaves room for.
fn identification(line: &[u8]) -> Received {
    let Some(text) = line.strip_suffix(b"\r") else {
        return Received::NotSsh;
    };
    let printable = text.iter().all(|byte| (0x20..=0x7E).contains(byte));
    if text.len() + 2 > MAX_IDENTIFICATION_BYTES || !printable {
        return Received::NotSsh;
    }
    String::from_utf8(text.to_vec()).map_or(Received::NotSsh, Received::Identification)
}

// ---- the `_ssh._tcp.local.` announcements ----

/// One `_ssh._tcp.local.` service as a browse hands it over: the host it names, its addresses and
/// its port. The rules below work on this, so that a test can state an announcement literally.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SshAnnouncement {
    /// The host name that the service announces, such as `raspberrypi.local.`.
    host: String,
    /// The addresses it announces.
    addresses: Vec<IpAddr>,
    /// The port of its SSH server.
    port: u16,
}

impl SshAnnouncement {
    /// The announcement of one service that resolved in a browse.
    fn of(service: &ResolvedService) -> Self {
        Self {
            host: service.get_hostname().to_owned(),
            addresses: service
                .get_addresses()
                .iter()
                .map(|address| address.to_ip_addr())
                .collect(),
            port: service.get_port(),
        }
    }
}

/// Browses `_ssh._tcp.local.` until the search ends, and reports every service that resolves.
fn browse_announcements(sink: &SourceSink) {
    let browsed =
        crate::discovery::browse_services(SSH_SERVICE_TYPE, &|| sink.ended(), &mut |service| {
            if sink.ended() {
                return;
            }
            if let Some(find) = announced(&SshAnnouncement::of(service), now_ms()) {
                sink.found(find);
            }
        });
    if let Err(error) = browsed {
        sink.warn(error);
    }
}

/// The result of one announced SSH server, seen at `seen_ms`: named by its host name without
/// `.local.`, at its lowest IPv4 address, or its lowest IPv6 address that is not link-local when it
/// announces no IPv4 one, so that a server is always asked at one address that this computer can
/// connect to. A link-local address (`fe80::/10`, RFC 4291 §2.5.6) reaches the computer only
/// through the interface it belongs to, which an SSH target does not name: it still names the
/// device, but SSH is never asked there. A service that announces no other address is no computer
/// to connect to, as one that announces no address. The announcement is not probed.
fn announced(announcement: &SshAnnouncement, seen_ms: u64) -> Option<ProtocolFind> {
    let mut addresses = announcement.addresses.clone();
    addresses.sort_unstable();
    addresses.dedup();
    let target = addresses
        .iter()
        .position(|address| !is_link_local(address))?;
    let address = addresses.remove(target);
    let computer = Computer {
        name: host_name(&announcement.host),
        address,
        other_addresses: addresses,
        port: announcement.port,
        via: ComputerVia::Mdns,
        usb: None,
    };
    Some(computer.find(None, seen_ms))
}

/// An IPv6 unicast link-local address, `fe80::/10` (RFC 4291 §2.5.6). IPv4's link-local addresses
/// (`169.254.0.0/16`) are routed without naming an interface, so they are not.
fn is_link_local(address: &IpAddr) -> bool {
    match address {
        IpAddr::V4(_) => false,
        IpAddr::V6(address) => address.is_unicast_link_local(),
    }
}

/// The host name of an announcement without its trailing dot and its `.local` domain:
/// `raspberrypi.local.` is `raspberrypi`.
fn host_name(host: &str) -> String {
    let host = host.trim_end_matches('.');
    let domain_start = host
        .len()
        .checked_sub(".local".len())
        .filter(|start| host.is_char_boundary(*start));
    match domain_start {
        Some(start) if host[start..].eq_ignore_ascii_case(".local") => host[..start].to_owned(),
        _ => host.to_owned(),
    }
}

#[cfg(test)]
#[path = "computer_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "computer_usb_tests.rs"]
mod usb_tests;
