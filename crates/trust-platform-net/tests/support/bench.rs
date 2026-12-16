//! The chip's network and a peer on the other end of a cable, which the tests of the socket blocks
//! share: the peer's sockets, the time that both ends run on, and the faults the cable and the
//! peer can make (a deaf cable, a router's report). Each test crate takes the helpers it uses.
#![allow(
    dead_code,
    reason = "each test crate of the blocks uses some of the helpers"
)]

use std::time::Duration;

use trust_platform_net::smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use trust_platform_net::smoltcp::socket::{tcp, udp};
use trust_platform_net::smoltcp::time::Instant;
use trust_platform_net::smoltcp::wire::{
    EthernetAddress, HardwareAddress, IpAddress, IpCidr, Ipv4Address, Ipv4Cidr,
};
use trust_platform_net::{Addressing, BlockLink, BlockSockets, Network, NetworkSettings, Pool};
use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::link::{Happened, Timing};
use trust_runtime_core::sockets::{ListenEntry, SocketAllowList};

use super::{cable, End};

pub const CHIP: Ipv4Address = Ipv4Address::new(10, 0, 0, 2);
pub const PEER: Ipv4Address = Ipv4Address::new(10, 0, 0, 1);
pub const MODBUS: u16 = 502;
pub const BLOCK_TRAFFIC: (usize, usize) = (512, 8);

/// The chip's network and a peer on the cable, which listens where a test says.
pub struct Bench {
    pub chip: Network,
    pub chip_end: End,
    pub peer: Interface,
    pub peer_end: End,
    pub sockets: SocketSet<'static>,
    pub now_us: u64,
    /// The cable drops what the chip sends: a peer that fell silent, or a bench that drops the
    /// chip's packets.
    pub deaf: bool,
    /// The peer answers a connection request with a router's report of this code.
    pub report: Option<u8>,
    /// The peer answers a datagram with a router's report of this code, and delivers it as well.
    pub udp_report: Option<u8>,
}

impl Bench {
    pub fn new(dns: Vec<Ipv4Address>, gateway: Option<Ipv4Address>) -> Self {
        let (mut chip_end, mut peer_end) = cable();
        let settings = NetworkSettings {
            mac: [0x02, 0, 0, 0, 0, 0x02],
            addressing: Addressing::Fixed {
                address: Ipv4Cidr::new(CHIP, 24),
                gateway,
                dns,
            },
            host_name: "bench".to_string(),
            control_port: None,
            identity: None,
            time_server: None,
        };
        let mut chip = Network::new(settings, &mut chip_end, 7, 0);
        chip.set_link(true);
        let mut config = Config::new(HardwareAddress::Ethernet(EthernetAddress([
            0x02, 0, 0, 0, 0, 0x01,
        ])));
        config.random_seed = 2;
        let mut peer = Interface::new(config, &mut peer_end, Instant::from_micros(0));
        peer.update_ip_addrs(|addresses| {
            addresses
                .push(IpCidr::new(IpAddress::Ipv4(PEER), 24))
                .expect("room for the address");
        });
        Self {
            chip,
            chip_end,
            peer,
            peer_end,
            sockets: SocketSet::new(Vec::new()),
            now_us: 0,
            deaf: false,
            report: None,
            udp_report: None,
        }
    }

    pub fn plain() -> Self {
        Self::new(Vec::new(), None)
    }

    /// A socket of the peer that listens on `port`.
    pub fn listen(&mut self, port: u16) -> SocketHandle {
        let mut socket = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; 4_096]),
            tcp::SocketBuffer::new(vec![0; 4_096]),
        );
        socket.listen(port).expect("the peer listens");
        self.sockets.add(socket)
    }

    /// A socket of the peer that connects to the chip's `port` from `local`.
    pub fn connect(&mut self, local: u16, port: u16) -> SocketHandle {
        let mut socket = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; 4_096]),
            tcp::SocketBuffer::new(vec![0; 4_096]),
        );
        let context = self.peer.context();
        socket
            .connect(context, (CHIP, port), local)
            .expect("the peer connects");
        self.sockets.add(socket)
    }

    pub fn socket(&mut self, handle: SocketHandle) -> &mut tcp::Socket<'static> {
        self.sockets.get_mut::<tcp::Socket>(handle)
    }

    /// Runs both ends for `steps` milliseconds.
    pub fn run(&mut self, steps: u64) {
        for _ in 0..steps {
            self.now_us += 1_000;
            self.chip.poll(self.now_us, &mut self.chip_end);
            if self.deaf {
                self.peer_end.retain_arrived(|_| false);
            }
            if let Some(code) = self.report {
                self.peer_end.retain_arrived(|frame| {
                    if !is_connection_request(frame) {
                        return true;
                    }
                    self.peer_end.inject(report_of(frame, code));
                    false
                });
            }
            if let Some(code) = self.udp_report {
                self.peer_end.retain_arrived(|frame| {
                    if is_datagram(frame) {
                        self.peer_end.inject(report_of(frame, code));
                    }
                    true
                });
            }
            let now = Instant::from_micros(i64::try_from(self.now_us).expect("small"));
            let _ = self.peer.poll(now, &mut self.peer_end, &mut self.sockets);
        }
    }

    pub fn millis(&self) -> u64 {
        self.now_us / 1_000
    }
}

/// The sum of the 16-bit words of `data`, folded, complemented (RFC 1071).
pub fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0_u32;
    for pair in data.chunks(2) {
        sum += u32::from(u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]));
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !u16::try_from(sum).expect("folded")
}

/// Whether `frame` is an Ethernet frame that carries a TCP connection request: a SYN without ACK.
pub fn is_connection_request(frame: &[u8]) -> bool {
    frame.len() >= 14 + 20 + 20
        && frame[12..14] == [0x08, 0x00]
        && frame[14 + 9] == 6
        && frame[14 + 20 + 13] & 0x12 == 0x02
}

/// Whether `frame` is an Ethernet frame that carries a UDP datagram.
pub fn is_datagram(frame: &[u8]) -> bool {
    frame.len() >= 14 + 20 + 8 && frame[12..14] == [0x08, 0x00] && frame[14 + 9] == 17
}

/// A router's destination unreachable report of `code` about the TCP or UDP packet `frame`, which
/// holds the packet's IPv4 header and the first eight bytes after it, as an Ethernet frame to the
/// chip.
pub fn report_of(frame: &[u8], code: u8) -> Vec<u8> {
    let mut icmp = vec![3, code, 0, 0, 0, 0, 0, 0];
    icmp.extend_from_slice(&frame[14..14 + 28]);
    let sum = checksum(&icmp);
    icmp[2..4].copy_from_slice(&sum.to_be_bytes());
    let mut ip = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 64, 1, 0, 0];
    ip.extend_from_slice(&PEER.octets());
    ip.extend_from_slice(&CHIP.octets());
    let total = u16::try_from(20 + icmp.len()).expect("small");
    ip[2..4].copy_from_slice(&total.to_be_bytes());
    let sum = checksum(&ip);
    ip[10..12].copy_from_slice(&sum.to_be_bytes());
    let mut out = Vec::new();
    out.extend_from_slice(&frame[6..12]);
    out.extend_from_slice(&frame[0..6]);
    out.extend_from_slice(&[0x08, 0x00]);
    out.extend(ip);
    out.extend(icmp);
    out
}

/// The answer to the DNS query `query` (RFC 1035 §4.1): the same id and question, with one A record
/// of `address` for the question's name.
pub fn dns_answer(query: &[u8], address: Ipv4Address) -> Vec<u8> {
    let mut end = 12;
    while query[end] != 0 {
        end += 1 + usize::from(query[end]);
    }
    end += 1 + 4;
    let mut answer = Vec::new();
    answer.extend_from_slice(&query[..2]);
    answer.extend_from_slice(&[0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0]);
    answer.extend_from_slice(&query[12..end]);
    answer.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
    answer.extend_from_slice(&address.octets());
    answer
}

/// A timing with `Timeout` and `RetryTime` in milliseconds and `KeepAlive` in seconds.
pub fn timing(timeout_ms: u64, retry_ms: u64, keep_alive_s: u64) -> Timing {
    Timing::new(
        Duration::from_millis(timeout_ms),
        format!("T#{timeout_ms}ms"),
        Duration::from_millis(retry_ms),
        Duration::from_secs(keep_alive_s),
    )
}

/// The lists `connect` and `listen`, each entry as `runtime.toml` writes it.
pub fn allow(connect: &[&str], listen: &[&str]) -> SocketAllowList {
    SocketAllowList::new(
        connect
            .iter()
            .map(|entry| entry.parse().expect("an entry"))
            .collect(),
        listen
            .iter()
            .map(|entry| match entry.parse::<u16>() {
                Ok(port) => ListenEntry::every_interface(i64::from(port)).expect("a port"),
                Err(_) => entry.parse().expect("an entry"),
            })
            .collect(),
    )
}

/// A pool of `sockets` TCP sockets of a device that has `device` for blocks, whose blocks may reach
/// and serve what `connect` and `listen` allow.
pub fn pool(
    bench: &mut Bench,
    (sockets, device): (usize, usize),
    lists: SocketAllowList,
) -> BlockSockets {
    let pool = Pool {
        tcp: sockets,
        udp: 0,
    };
    pool_of(bench, pool, device, lists)
}

/// The events of what the link did since the scan last took it, in order; its bytes and the
/// clients turned away are not among them.
pub fn events(link: &BlockLink) -> Vec<Event> {
    link.take_happened()
        .into_iter()
        .filter_map(|happened| match happened {
            Happened::Event(event, _) => Some(event),
            Happened::Bytes(..) | Happened::TurnedAway(..) | Happened::Dropped(..) => None,
        })
        .collect()
}

/// The cause and the text of the failures among `events`, in order.
pub fn failures(events: &[Event]) -> Vec<(Cause, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Failed(failure) | Event::Ended(failure, _) => {
                Some((failure.cause(), failure.text().to_string()))
            }
            _ => None,
        })
        .collect()
}

pub fn cause_and_text(failure: &Failure) -> (Cause, String) {
    (failure.cause(), failure.text().to_string())
}

/// A peer's UDP socket bound to `port`, whose buffers hold 8 datagrams of at most 1,500 bytes.
pub fn udp_socket(bench: &mut Bench, port: u16) -> SocketHandle {
    let mut socket = udp::Socket::new(
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 8], vec![0; 12_000]),
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 8], vec![0; 12_000]),
    );
    socket.bind(port).expect("the peer binds");
    bench.sockets.add(socket)
}

/// A pool of the sockets `pool` of a device that has `device` for blocks, whose blocks may reach
/// and serve what `lists` allow.
pub fn pool_of(
    bench: &mut Bench,
    pool: Pool,
    device: usize,
    lists: SocketAllowList,
) -> BlockSockets {
    let sockets = bench.chip.block_sockets(pool, device, BLOCK_TRAFFIC);
    sockets.set_allow(lists);
    sockets
}
