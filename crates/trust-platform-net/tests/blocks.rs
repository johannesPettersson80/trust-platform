//! The sockets of a program's TCP blocks on a chip's network, against a peer on the other end of a
//! cable (specification 49 §3 to §5, §8 and §10 item 2): the attempts, the failures and their
//! causes, the keep-alive, the pool of sockets and the clients a server serves and turns away.
//! Each expected value is worked out from the specification, not from what the code returns.

mod support;

use std::time::Duration;

use support::{cable, End};
use trust_platform_net::smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use trust_platform_net::smoltcp::socket::{tcp, udp};
use trust_platform_net::smoltcp::time::Instant;
use trust_platform_net::smoltcp::wire::{
    EthernetAddress, HardwareAddress, IpAddress, IpCidr, Ipv4Address, Ipv4Cidr,
};
use trust_platform_net::{Addressing, BlockLink, BlockSockets, Network, NetworkSettings};
use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::link::{Happened, Timing};
use trust_runtime_core::sockets::traffic::Direction;
use trust_runtime_core::sockets::{ListenEntry, SocketAllowList};

const CHIP: Ipv4Address = Ipv4Address::new(10, 0, 0, 2);
const PEER: Ipv4Address = Ipv4Address::new(10, 0, 0, 1);
const MODBUS: u16 = 502;
const BLOCK_TRAFFIC: (usize, usize) = (512, 8);

/// The chip's network and a peer on the cable, which listens where a test says.
struct Bench {
    chip: Network,
    chip_end: End,
    peer: Interface,
    peer_end: End,
    sockets: SocketSet<'static>,
    now_us: u64,
    /// The cable drops what the chip sends: a peer that fell silent, or a bench that drops the
    /// chip's packets.
    deaf: bool,
    /// The peer answers a connection request with a router's report of this code.
    report: Option<u8>,
}

impl Bench {
    fn new(dns: Vec<Ipv4Address>, gateway: Option<Ipv4Address>) -> Self {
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
        }
    }

    fn plain() -> Self {
        Self::new(Vec::new(), None)
    }

    /// A socket of the peer that listens on `port`.
    fn listen(&mut self, port: u16) -> SocketHandle {
        let mut socket = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; 4_096]),
            tcp::SocketBuffer::new(vec![0; 4_096]),
        );
        socket.listen(port).expect("the peer listens");
        self.sockets.add(socket)
    }

    /// A socket of the peer that connects to the chip's `port` from `local`.
    fn connect(&mut self, local: u16, port: u16) -> SocketHandle {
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

    fn socket(&mut self, handle: SocketHandle) -> &mut tcp::Socket<'static> {
        self.sockets.get_mut::<tcp::Socket>(handle)
    }

    /// Runs both ends for `steps` milliseconds.
    fn run(&mut self, steps: u64) {
        for _ in 0..steps {
            self.now_us += 1_000;
            self.chip.poll(self.now_us, &mut self.chip_end);
            if self.deaf {
                self.peer_end.retain_arrived(|_| false);
            }
            if let Some(code) = self.report {
                self.peer_end
                    .retain_arrived(|frame| match report_for(frame, code) {
                        Some(report) => {
                            self.peer_end.inject(report);
                            false
                        }
                        None => true,
                    });
            }
            let now = Instant::from_micros(i64::try_from(self.now_us).expect("small"));
            let _ = self.peer.poll(now, &mut self.peer_end, &mut self.sockets);
        }
    }

    fn millis(&self) -> u64 {
        self.now_us / 1_000
    }
}

/// The sum of the 16-bit words of `data`, folded, complemented (RFC 1071).
fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0_u32;
    for pair in data.chunks(2) {
        sum += u32::from(u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]));
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !u16::try_from(sum).expect("folded")
}

/// A router's destination unreachable report of `code` about the TCP connection request `frame`,
/// as an Ethernet frame to the chip; none for any other frame.
fn report_for(frame: &[u8], code: u8) -> Option<Vec<u8>> {
    let syn = frame.len() >= 14 + 20 + 20
        && frame[12..14] == [0x08, 0x00]
        && frame[14 + 9] == 6
        && frame[14 + 20 + 13] & 0x12 == 0x02;
    if !syn {
        return None;
    }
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
    Some(out)
}

/// The answer to the DNS query `query` (RFC 1035 §4.1): the same id and question, with one A record
/// of `address` for the question's name.
fn dns_answer(query: &[u8], address: Ipv4Address) -> Vec<u8> {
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
fn timing(timeout_ms: u64, retry_ms: u64, keep_alive_s: u64) -> Timing {
    Timing::new(
        Duration::from_millis(timeout_ms),
        format!("T#{timeout_ms}ms"),
        Duration::from_millis(retry_ms),
        Duration::from_secs(keep_alive_s),
    )
}

/// The lists `connect` and `listen`, each entry as `runtime.toml` writes it.
fn allow(connect: &[&str], listen: &[&str]) -> SocketAllowList {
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

/// A pool of `pool` sockets of a device that has `device`, whose blocks may reach and serve what
/// `connect` and `listen` allow.
fn pool(
    bench: &mut Bench,
    (sockets, device): (usize, usize),
    lists: SocketAllowList,
) -> BlockSockets {
    let sockets = bench.chip.block_sockets(sockets, device, BLOCK_TRAFFIC);
    sockets.set_allow(lists);
    sockets
}

/// The events of what the link did since the scan last took it, in order; its bytes and the
/// clients turned away are not among them.
fn events(link: &BlockLink) -> Vec<Event> {
    link.take_happened()
        .into_iter()
        .filter_map(|happened| match happened {
            Happened::Event(event, _) => Some(event),
            Happened::Bytes(..) | Happened::TurnedAway(..) | Happened::Dropped(..) => None,
        })
        .collect()
}

/// The cause and the text of the failures among `events`, in order.
fn failures(events: &[Event]) -> Vec<(Cause, String)> {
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

fn cause_and_text(failure: &Failure) -> (Cause, String) {
    (failure.cause(), failure.text().to_string())
}

/// §4 and §8 item 2: a client connects to the address its list allows, and the events say so; what
/// it sends reaches the peer and says `Sent`, what the peer sends reaches the block, and both ways
/// are in its traffic and its counters; a peer that closes ends the connection with `ClosedByPeer`.
/// Catches a connection that drops bytes either way, a counter that misses a direction, and a peer's
/// close taken for anything but `ClosedByPeer`.
#[test]
fn a_client_carries_bytes_both_ways_until_the_peer_closes() {
    let mut bench = Bench::plain();
    let listener = bench.listen(MODBUS);
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
    let link = sockets.link(timing(3_000, 1_000, 30));
    link.connect("10.0.0.1", MODBUS, timing(3_000, 1_000, 30));
    bench.run(100);
    let opened = events(&link);
    assert_eq!(opened.len(), 1, "{opened:?}");
    let Event::Connected(ends) = &opened[0] else {
        panic!("not connected: {opened:?}");
    };
    assert_eq!(ends.peer.ip(), &PEER);
    assert_eq!(ends.peer.port(), MODBUS);
    assert_eq!(ends.local.map(|local| *local.ip()), Some(CHIP));
    assert!(link.is_open());

    // What happened is kept in order, bytes and events together, until the scan takes it.
    let mut seen = Vec::new();
    link.send(1, b"hello".to_vec());
    bench.run(30);
    seen.extend(link.take_happened());
    let mut buffer = [0_u8; 64];
    let read = bench
        .socket(listener)
        .recv_slice(&mut buffer)
        .expect("bytes");
    assert_eq!(&buffer[..read], b"hello");

    bench
        .socket(listener)
        .send_slice(b"world!")
        .expect("the peer sends");
    bench.run(30);
    let mut got = Vec::new();
    let taken = link.receive(100, |bytes| {
        got.extend_from_slice(bytes);
        true
    });
    assert_eq!((taken, got.as_slice()), (6, b"world!".as_slice()));
    seen.extend(link.take_happened());
    let carried = link.carried();
    assert_eq!((carried.bytes_out, carried.bytes_in), (5, 6));
    let shape: Vec<String> = seen
        .iter()
        .map(|happened| match happened {
            Happened::Event(event, _) => format!("{event:?}"),
            Happened::Bytes(bytes, _) => format!("{:?} {:?}", bytes.direction, bytes.data),
            Happened::TurnedAway(..) => "turned away".to_string(),
            Happened::Dropped(..) => "dropped".to_string(),
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            format!("{:?} {:?}", Direction::Out, b"hello".to_vec()),
            "Sent(1)".to_string(),
            format!("{:?} {:?}", Direction::In, b"world!".to_vec()),
        ]
    );

    bench.socket(listener).close();
    bench.run(50);
    let ended = events(&link);
    assert_eq!(
        failures(&ended),
        vec![cause_and_text(&Failure::closed_by_peer("10.0.0.1", MODBUS))]
    );
    assert!(!link.is_open());
}

/// §4 item 1, §7: a host with nothing listening answers the request with a reset, and the attempt
/// fails with `Refused`; the next attempt comes `RetryTime` after it, not before. Catches a refusal
/// reported as no answer, and attempts that follow each other without the wait.
#[test]
fn a_refused_attempt_is_repeated_after_the_retry_time() {
    let mut bench = Bench::plain();
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
    let link = sockets.link(timing(3_000, 1_000, 30));
    link.connect("10.0.0.1", MODBUS, timing(3_000, 1_000, 30));
    bench.run(200);
    let first = events(&link);
    assert_eq!(
        failures(&first),
        vec![cause_and_text(&Failure::refused("10.0.0.1", MODBUS))]
    );
    bench.run(600);
    assert!(events(&link).is_empty(), "no attempt before the retry time");
    bench.run(400);
    assert_eq!(
        failures(&events(&link)),
        vec![cause_and_text(&Failure::refused("10.0.0.1", MODBUS))]
    );
}

/// §3 item 1: an address that `connect` does not list is not tried: the attempt fails with
/// `NotAllowed` and no request leaves the chip. Catches a list that is read after the request.
#[test]
fn an_address_that_the_list_does_not_allow_is_not_tried() {
    let mut bench = Bench::plain();
    let listener = bench.listen(MODBUS);
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.9:502"], &[]));
    let link = sockets.link(timing(3_000, 1_000, 30));
    link.connect("10.0.0.1", MODBUS, timing(3_000, 1_000, 30));
    bench.run(100);
    assert_eq!(
        failures(&events(&link)),
        vec![cause_and_text(&Failure::not_in_connect("10.0.0.1", MODBUS))]
    );
    assert!(!bench.socket(listener).is_active(), "no request arrived");
}

/// §4 item 1: a peer that answers nothing leaves the attempt without an answer within `Timeout`:
/// `NoAnswer` after 300 ms, not before. Catches an attempt that waits for the stack's own give-up,
/// or one that ends early.
#[test]
fn a_peer_that_answers_nothing_gives_no_answer_at_the_timeout() {
    let mut bench = Bench::plain();
    bench.deaf = true;
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
    let link = sockets.link(timing(300, 1_000, 30));
    link.connect("10.0.0.1", MODBUS, timing(300, 1_000, 30));
    bench.run(290);
    assert!(events(&link).is_empty(), "still waiting at 290 ms");
    bench.run(30);
    assert_eq!(
        failures(&events(&link)),
        vec![cause_and_text(&Failure::no_answer(
            "10.0.0.1", MODBUS, "T#300ms"
        ))]
    );
}

/// §10 item 2: a router's report that the host is unreachable fails the attempt it names with
/// `Unreachable`, `no route to <host>` for code 1 and `network unreachable for <host>` for code 0,
/// long before `Timeout`. Catches a report that is not read, one that fails another block's
/// attempt, and a code that gives the other text.
#[test]
fn a_routers_report_fails_the_attempt_it_names() {
    for (code, expected) in [
        (1_u8, Failure::no_route("10.0.0.1")),
        (0, Failure::network_unreachable("10.0.0.1")),
    ] {
        let mut bench = Bench::plain();
        bench.report = Some(code);
        let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
        let link = sockets.link(timing(3_000, 1_000, 30));
        link.connect("10.0.0.1", MODBUS, timing(3_000, 1_000, 30));
        bench.run(200);
        assert_eq!(
            failures(&events(&link)),
            vec![cause_and_text(&expected)],
            "code {code} at {} ms",
            bench.millis()
        );
    }
}

/// §10 item 2: an address that no route reaches fails at once, `network unreachable`, without a
/// request. Catches an attempt that sends to a destination off the chip's network without a
/// gateway and waits for `Timeout`.
#[test]
fn an_address_that_no_route_reaches_fails_at_once() {
    let mut bench = Bench::plain();
    let sockets = pool(&mut bench, (1, 4), allow(&["192.0.2.77:502"], &[]));
    let link = sockets.link(timing(3_000, 1_000, 30));
    link.connect("192.0.2.77", MODBUS, timing(3_000, 1_000, 30));
    bench.run(20);
    assert_eq!(
        failures(&events(&link)),
        vec![cause_and_text(&Failure::network_unreachable("192.0.2.77"))]
    );
}

/// §8 item 6: a peer that goes silent after the connection opened is lost as `PeerSilent` within
/// `KeepAlive` plus 15 s of the last packet it sent, and not before `KeepAlive`: with 10 s the
/// silence is 25 s. Catches a chip that never notices a peer whose packets stop, one that waits for
/// the stack's default, and a text that gives another number of seconds.
#[test]
fn a_peer_that_falls_silent_is_lost_within_the_keep_alive_and_15_seconds() {
    let mut bench = Bench::plain();
    let listener = bench.listen(MODBUS);
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
    let link = sockets.link(timing(3_000, 1_000, 10));
    link.connect("10.0.0.1", MODBUS, timing(3_000, 1_000, 10));
    bench.run(100);
    assert!(link.is_open());
    assert!(bench.socket(listener).is_active());
    let _ = events(&link);
    // The bench drops the chip's packets from now on, so that the peer sends nothing more.
    bench.deaf = true;
    let silent_since = bench.millis();
    let mut ended = Vec::new();
    while ended.is_empty() && bench.millis() < silent_since + 40_000 {
        bench.run(100);
        ended = events(&link);
    }
    let elapsed = bench.millis() - silent_since;
    assert_eq!(
        failures(&ended),
        vec![cause_and_text(&Failure::peer_silent(
            "10.0.0.1", MODBUS, 25
        ))]
    );
    assert!(
        (10_000..=25_200).contains(&elapsed),
        "lost after {elapsed} ms: not before the keep-alive, and by KeepAlive + 15 s"
    );
}

/// §7: a peer that resets the connection ends it with `ConnectionLost`, not with `PeerSilent`.
/// Catches a reset that waits for the silence, and one taken for a close.
#[test]
fn a_reset_connection_is_lost_at_once() {
    let mut bench = Bench::plain();
    let listener = bench.listen(MODBUS);
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
    let link = sockets.link(timing(3_000, 1_000, 30));
    link.connect("10.0.0.1", MODBUS, timing(3_000, 1_000, 30));
    bench.run(100);
    let _ = events(&link);
    bench.socket(listener).abort();
    bench.run(50);
    let ended = failures(&events(&link));
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(ended[0].0, Cause::ConnectionLost);
    assert!(ended[0].1.starts_with("connection lost to 10.0.0.1:502"));
}

/// §3 item 2, §10 item 2: a name that an entry allows is looked up with the chip's name server and
/// connected to at the address it answers; a name that no entry allows is refused without a query;
/// and a name server that answers nothing gives `CannotResolve` within `Timeout`. Catches a name
/// that is connected to unresolved, a refused name that still asks the server, and a lookup that
/// waits past the attempt's `Timeout`.
#[test]
fn a_name_is_looked_up_only_when_an_entry_can_allow_it() {
    let mut bench = Bench::new(vec![PEER], None);
    let listener = bench.listen(MODBUS);
    let resolver = bench.sockets.add(udp::Socket::new(
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 1024]),
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 1024]),
    ));
    bench
        .sockets
        .get_mut::<udp::Socket>(resolver)
        .bind(53)
        .expect("the name server binds");
    let sockets = pool(
        &mut bench,
        (2, 4),
        allow(&["plc7.plant.local:502", "10.0.0.1:503"], &[]),
    );
    let named = sockets.link(timing(1_000, 1_000, 30));
    let refused = sockets.link(timing(1_000, 1_000, 30));
    named.connect("plc7.plant.local", MODBUS, timing(1_000, 1_000, 30));
    refused.connect("other.plant.local", MODBUS, timing(1_000, 1_000, 30));
    let mut queries = 0;
    for _ in 0..100 {
        bench.run(1);
        let socket = bench.sockets.get_mut::<udp::Socket>(resolver);
        let Ok((query, meta)) = socket.recv() else {
            continue;
        };
        queries += 1;
        let (query, endpoint) = (query.to_vec(), meta.endpoint);
        socket
            .send_slice(&dns_answer(&query, PEER), endpoint)
            .expect("the answer goes out");
    }
    assert_eq!(queries, 1, "one query, for the name an entry allows");
    assert!(named.is_open(), "{:?}", events(&named));
    assert!(bench.socket(listener).is_active());
    assert_eq!(
        failures(&events(&refused)),
        vec![cause_and_text(&Failure::not_in_connect(
            "other.plant.local",
            MODBUS
        ))]
    );
    // A name server that answers nothing: the lookup fails within the attempt's `Timeout`.
    let mut bench_two = Bench::new(vec![PEER], None);
    let sockets_two = pool(
        &mut bench_two,
        (1, 4),
        allow(&["plc7.plant.local:502"], &[]),
    );
    let waiting = sockets_two.link(timing(400, 1_000, 30));
    waiting.connect("plc7.plant.local", MODBUS, timing(400, 1_000, 30));
    bench_two.run(390);
    assert!(events(&waiting).is_empty(), "still waiting at 390 ms");
    bench_two.run(30);
    assert_eq!(
        failures(&events(&waiting)),
        vec![cause_and_text(&Failure::cannot_resolve_within(
            "plc7.plant.local",
            "T#400ms"
        ))]
    );
}

/// §10 item 2: a pool with one socket serves one enabled block; the other finds none and reports
/// `NoFreeSocket` with the device's number, and connects once the first block gives its socket back.
/// Catches a pool that lends one socket to two blocks, a block that waits silently, and a socket
/// that is not freed when its block is switched off.
#[test]
fn a_block_that_finds_no_socket_reports_it_and_connects_when_one_is_free() {
    let mut bench = Bench::plain();
    let accepted = bench.listen(MODBUS);
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
    let first = sockets.link(timing(3_000, 500, 30));
    let second = sockets.link(timing(3_000, 500, 30));
    first.connect("10.0.0.1", MODBUS, timing(3_000, 500, 30));
    second.connect("10.0.0.1", MODBUS, timing(3_000, 500, 30));
    bench.run(100);
    assert!(first.is_open());
    assert_eq!(
        failures(&events(&second)),
        vec![cause_and_text(&Failure::no_free_socket(4))]
    );
    let _ = first.close();
    // The peer ends its side too, so that the chip's socket is free at once, and listens again for
    // the block that waits.
    bench.socket(accepted).close();
    let _next = bench.listen(MODBUS);
    bench.run(1_200);
    assert!(second.is_open(), "{:?}", events(&second));
}

/// §5 and §10 item 2: two server blocks on one port serve two clients, the first block the first
/// client, and a third client is accepted and closed at once, recorded in the first block's link as
/// turned away; when a client leaves, its block serves the next one. Catches a port that serves one
/// client only, a third client left open or not recorded, and a block that does not listen again.
#[test]
fn two_servers_on_one_port_serve_two_clients_and_turn_the_third_away() {
    let mut bench = Bench::plain();
    let sockets = pool(&mut bench, (3, 4), allow(&[], &["2000"]));
    let first = sockets.link(timing(3_000, 1_000, 30));
    let second = sockets.link(timing(3_000, 1_000, 30));
    first.listen("", 2000, timing(3_000, 1_000, 30));
    second.listen("", 2000, timing(3_000, 1_000, 30));
    bench.run(50);
    assert_eq!(events(&first), vec![Event::Listening]);
    assert_eq!(events(&second), vec![Event::Listening]);

    let one = bench.connect(40_001, 2000);
    bench.run(100);
    let two = bench.connect(40_002, 2000);
    bench.run(100);
    let served = |link: &BlockLink| {
        events(link)
            .into_iter()
            .filter_map(|event| match event {
                Event::Connected(ends) => Some(ends.peer.port()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(served(&first), vec![40_001]);
    assert_eq!(served(&second), vec![40_002]);

    let three = bench.connect(40_003, 2000);
    bench.run(200);
    let recorded: Vec<u16> = first
        .take_happened()
        .into_iter()
        .filter_map(|happened| match happened {
            Happened::TurnedAway(ends, _) => Some(ends.peer.port()),
            _ => None,
        })
        .collect();
    assert_eq!(recorded, vec![40_003], "the first block records it");
    assert!(
        second
            .take_happened()
            .iter()
            .all(|happened| !matches!(happened, Happened::TurnedAway(..))),
        "the second does not"
    );
    assert!(!bench.socket(three).may_recv(), "closed at once");
    assert!(bench.socket(one).is_active() && bench.socket(two).is_active());

    // The first client leaves: its block serves the next client.
    bench.socket(one).close();
    bench.run(300);
    let _ = bench.connect(40_004, 2000);
    bench.run(300);
    let after = events(&first);
    assert!(
        after.iter().any(|event| matches!(event, Event::Ended(failure, _) if failure.cause() == Cause::ClosedByPeer)),
        "{after:?}"
    );
    assert!(
        after
            .iter()
            .any(|event| matches!(event, Event::Connected(ends) if ends.peer.port() == 40_004)),
        "{after:?}"
    );
}

/// §8 item 3, §10 item 3: a block of the C6 keeps 512 bytes in 8 pieces; what waits for the scan
/// never holds more, and nothing that waits is dropped: a peer that sends 1,500 bytes at once is
/// read over several scans, whole and in order. Catches a read that overruns the bytes the traffic
/// keeps, and bytes lost between the scans.
#[test]
fn what_waits_for_the_scan_stays_within_the_traffic_the_chip_keeps() {
    let mut bench = Bench::plain();
    let listener = bench.listen(MODBUS);
    let sockets = pool(&mut bench, (1, 4), allow(&["10.0.0.1:502"], &[]));
    let link = sockets.link(timing(3_000, 1_000, 30));
    link.connect("10.0.0.1", MODBUS, timing(3_000, 1_000, 30));
    bench.run(100);
    let _ = events(&link);
    let sent: Vec<u8> = (0..1_500_u32)
        .map(|index| u8::try_from(index % 251).expect("a byte"))
        .collect();
    let mut offered = 0;
    let mut got = Vec::new();
    for _ in 0..400 {
        if offered < sent.len() {
            let written = bench
                .socket(listener)
                .send_slice(&sent[offered..])
                .unwrap_or(0);
            offered += written;
        }
        bench.run(5);
        let waiting: usize = link.take_happened().iter().map(Happened::byte_count).sum();
        assert!(waiting <= 512, "{waiting} bytes waited for one scan");
        link.receive(2_048, |bytes| {
            got.extend_from_slice(bytes);
            true
        });
        if got.len() == sent.len() {
            break;
        }
    }
    assert_eq!(got, sent);
}
