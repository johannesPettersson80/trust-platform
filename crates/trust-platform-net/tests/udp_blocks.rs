//! The sockets of a program's `Comm.UdpSocket` blocks on a chip's network, against a peer on the
//! other end of a cable (specification 49 §3, §6, §8 and §10 item 2): the opening, the datagrams
//! both ways, the port the network chooses, the datagrams that a socket with `LocalPort` 0 may not
//! take, the size of a datagram, the pool of typed sockets and a name for a send. Each expected
//! value is worked out from the specification, not from what the code returns.

mod support;

use std::net::SocketAddrV4;

use support::bench::{
    allow, cause_and_text, dns_answer, events, failures, pool_of, timing, udp_socket, Bench, CHIP,
    PEER,
};
use trust_platform_net::smoltcp::iface::SocketHandle;
use trust_platform_net::smoltcp::socket::udp;
use trust_platform_net::smoltcp::wire::{IpAddress, IpEndpoint};
use trust_platform_net::{BlockSockets, Pool, UdpBlockLink};
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::link::Happened;
use trust_runtime_core::sockets::traffic::Direction;

/// The device's sockets for blocks, which the text of `NoFreeSocket` gives.
const DEVICE: usize = 4;

/// The peer's own port, where the tests' sends go.
const PEER_PORT: u16 = 4002;

/// The chip's own port, where its socket receives.
const CHIP_PORT: u16 = 4001;

/// An address and port of the peer's stack, which are IPv4 on this cable.
fn v4(endpoint: IpEndpoint) -> Option<SocketAddrV4> {
    match endpoint.addr {
        IpAddress::Ipv4(address) => Some(SocketAddrV4::new(address, endpoint.port)),
        #[allow(
            unreachable_patterns,
            reason = "another crate of a build may enable smoltcp's IPv6"
        )]
        _ => None,
    }
}

/// The datagram the peer's socket `handle` received, its bytes and the address it came from.
fn received(bench: &mut Bench, handle: SocketHandle) -> Option<(Vec<u8>, SocketAddrV4)> {
    let socket = bench.sockets.get_mut::<udp::Socket>(handle);
    let mut buffer = [0_u8; 2_048];
    let (length, meta) = socket.recv_slice(&mut buffer).ok()?;
    Some((buffer[..length].to_vec(), v4(meta.endpoint)?))
}

/// The peer sends `data` from its socket `handle` to the chip's `port`.
fn send_to_chip(bench: &mut Bench, handle: SocketHandle, port: u16, data: &[u8]) {
    let to = IpEndpoint::new(IpAddress::Ipv4(CHIP), port);
    bench
        .sockets
        .get_mut::<udp::Socket>(handle)
        .send_slice(data, to)
        .expect("the peer sends");
}

/// What the link did, in order, as short texts.
fn shape(happened: &[Happened]) -> Vec<String> {
    happened
        .iter()
        .map(|happened| match happened {
            Happened::Event(event, _) => format!("{event:?}"),
            Happened::Bytes(bytes, _) => format!(
                "{:?} {:?} {} datagram={}",
                bytes.direction, bytes.data, bytes.ends.peer, bytes.datagram
            ),
            Happened::TurnedAway(..) => "turned away".to_string(),
            Happened::Dropped(ends, _) => format!("dropped from {}", ends.peer),
        })
        .collect()
}

/// The events of what the UDP link did since the scan last took it, in order; its datagrams are not
/// among them.
fn udp_events(link: &UdpBlockLink) -> Vec<Event> {
    link.take_happened()
        .into_iter()
        .filter_map(|happened| match happened {
            Happened::Event(event, _) => Some(event),
            _ => None,
        })
        .collect()
}

/// A pool of one UDP socket whose block may send to the peer's `PEER_PORT` and receive on
/// `CHIP_PORT`, and the block's link.
fn one_socket(bench: &mut Bench) -> (BlockSockets, UdpBlockLink) {
    let sockets = pool_of(
        bench,
        Pool { tcp: 0, udp: 1 },
        DEVICE,
        allow(&["10.0.0.1:4002"], &["4001"]),
    );
    let link = sockets.udp_link(timing(3_000, 500, 30));
    (sockets, link)
}

/// §6 items 1 to 3 and §8 items 2 and 3: the socket opens where the block says, one event records
/// where it receives, a send is one datagram that reaches the peer from that port and says `Sent`,
/// and what the peer sends back reaches the block with the address it came from; both ways are in
/// the traffic and in the counters. Catches a socket that opens on another port, a datagram that is
/// split, merged or sent from another port, a reply that is delivered without its sender, and a
/// counter that misses a direction.
#[test]
fn a_udp_socket_opens_where_the_block_says_and_carries_datagrams_both_ways() {
    let mut bench = Bench::plain();
    let peer = udp_socket(&mut bench, PEER_PORT);
    let (_sockets, link) = one_socket(&mut bench);
    link.open("", CHIP_PORT, timing(3_000, 500, 30));
    bench.run(20);
    assert!(link.is_open());
    assert_eq!(
        shape(&link.take_happened()),
        vec!["Opened(0.0.0.0:4001)".to_string()]
    );

    link.send_to(1, b"ping".to_vec(), "10.0.0.1".into(), PEER_PORT);
    bench.run(30);
    assert_eq!(
        received(&mut bench, peer),
        Some((b"ping".to_vec(), SocketAddrV4::new(CHIP, CHIP_PORT)))
    );
    assert_eq!(
        shape(&link.take_happened()),
        vec![
            format!(
                "{:?} {:?} 10.0.0.1:4002 datagram=true",
                Direction::Out,
                b"ping".to_vec()
            ),
            "Sent(1)".to_string(),
        ]
    );

    send_to_chip(&mut bench, peer, CHIP_PORT, b"pong!");
    bench.run(30);
    let mut got = None;
    let taken = link.receive_datagram(|from, data| {
        got = Some((from, data.to_vec()));
        true
    });
    assert!(taken);
    assert_eq!(
        got,
        Some((SocketAddrV4::new(PEER, PEER_PORT), b"pong!".to_vec()))
    );
    assert!(
        !link.receive_datagram(|_, _| true),
        "the datagram was taken once"
    );
    assert_eq!(
        shape(&link.take_happened()),
        vec![format!(
            "{:?} {:?} 10.0.0.1:4002 datagram=true",
            Direction::In,
            b"pong!".to_vec()
        )]
    );
    let carried = link.carried();
    assert_eq!((carried.bytes_out, carried.bytes_in), (4, 5));
}

/// §6 item 1: with `LocalPort` 0 the network chooses the port, from the dynamic ports (49,152 and
/// above), and the event gives it; no entry of `listen` is needed; a datagram goes out from that
/// port. Catches a socket that stays on port 0, one that takes a port below the dynamic ports, and
/// an event that gives another port than the one the peer sees.
#[test]
fn a_port_of_zero_is_a_dynamic_port_that_the_event_gives() {
    let mut bench = Bench::plain();
    let peer = udp_socket(&mut bench, PEER_PORT);
    let sockets = pool_of(
        &mut bench,
        Pool { tcp: 0, udp: 1 },
        DEVICE,
        allow(&["10.0.0.1:4002"], &[]),
    );
    let link = sockets.udp_link(timing(3_000, 500, 30));
    link.open("", 0, timing(3_000, 500, 30));
    bench.run(20);
    let opened = udp_events(&link);
    let [Event::Opened(local)] = opened.as_slice() else {
        panic!("one event that opened the socket: {opened:?}");
    };
    assert!(local.port() >= 49_152, "dynamic port: {local}");
    assert!(local.ip().is_unspecified());

    link.send_to(1, b"x".to_vec(), "10.0.0.1".into(), PEER_PORT);
    bench.run(30);
    assert_eq!(
        received(&mut bench, peer),
        Some((b"x".to_vec(), SocketAddrV4::new(CHIP, local.port())))
    );
}

/// §6 item 2: a socket with `LocalPort` 0 takes only datagrams from a host and port that `connect`
/// allows; one from elsewhere is dropped before the block sees it, the link records it as dropped
/// and its bytes are not counted. Catches a socket that delivers whatever arrives, and a drop that
/// goes unrecorded.
#[test]
fn a_socket_of_port_zero_drops_the_datagrams_that_connect_does_not_allow() {
    let mut bench = Bench::plain();
    let allowed = udp_socket(&mut bench, PEER_PORT);
    let other = udp_socket(&mut bench, 4003);
    let sockets = pool_of(
        &mut bench,
        Pool { tcp: 0, udp: 1 },
        DEVICE,
        allow(&["10.0.0.1:4002"], &[]),
    );
    let link = sockets.udp_link(timing(3_000, 500, 30));
    link.open("", 0, timing(3_000, 500, 30));
    bench.run(20);
    let opened = udp_events(&link);
    let [Event::Opened(local)] = opened.as_slice() else {
        panic!("one event that opened the socket: {opened:?}");
    };
    let port = local.port();

    send_to_chip(&mut bench, other, port, b"stray");
    bench.run(30);
    assert!(
        !link.receive_datagram(|_, _| true),
        "a datagram from port 4003 is not taken"
    );
    assert_eq!(
        shape(&link.take_happened()),
        vec!["dropped from 10.0.0.1:4003".to_string()]
    );

    send_to_chip(&mut bench, allowed, port, b"ok");
    bench.run(30);
    let mut got = Vec::new();
    assert!(link.receive_datagram(|from, data| {
        got.push((from, data.to_vec()));
        true
    }));
    assert_eq!(
        got,
        vec![(SocketAddrV4::new(PEER, PEER_PORT), b"ok".to_vec())]
    );
    assert_eq!(link.carried().bytes_in, 2, "only the datagram taken counts");
}

/// §6 item 3 and §10 item 3: a datagram holds at most 1,472 bytes, what one Ethernet frame carries
/// without fragmenting; one of 1,472 bytes reaches the peer whole, and one of 1,473 fails as `Other`
/// with `send to 10.0.0.1:4002: Message too long`, sends nothing, counts nothing and leaves the
/// socket open. Catches a chip that fragments (the chip's network does not), one that cuts the
/// datagram to fit, and a refusal that closes the socket.
#[test]
fn a_datagram_of_1473_bytes_fails_as_message_too_long_and_one_of_1472_goes() {
    let mut bench = Bench::plain();
    let peer = udp_socket(&mut bench, PEER_PORT);
    let (_sockets, link) = one_socket(&mut bench);
    link.open("", CHIP_PORT, timing(3_000, 500, 30));
    bench.run(20);
    let _ = link.take_happened();

    link.send_to(1, vec![7; 1_473], "10.0.0.1".into(), PEER_PORT);
    bench.run(30);
    let happened = link.take_happened();
    let [Happened::Event(Event::SendFailed(1, failure), _)] = happened.as_slice() else {
        panic!("one failed send and no datagram: {happened:?}");
    };
    assert_eq!(
        cause_and_text(failure),
        cause_and_text(&Failure::other("send to 10.0.0.1:4002", "Message too long"))
    );
    assert_eq!(received(&mut bench, peer), None, "nothing reached the peer");
    assert!(link.is_open());
    assert_eq!(link.carried().bytes_out, 0);

    link.send_to(2, vec![9; 1_472], "10.0.0.1".into(), PEER_PORT);
    bench.run(30);
    let (data, from) = received(&mut bench, peer).expect("the datagram of 1,472 bytes");
    assert_eq!((data.len(), from.port()), (1_472, CHIP_PORT));
    assert!(data.iter().all(|byte| *byte == 9));
    assert_eq!(link.carried().bytes_out, 1_472);
}

/// §6 item 3 and §3 item 1: a destination that `connect` does not list is refused with
/// `NotAllowed` naming the entry to add, before anything is sent, and the socket stays open.
/// Catches a list that is read after the datagram left.
#[test]
fn a_destination_that_the_list_does_not_allow_gets_no_datagram() {
    let mut bench = Bench::plain();
    let peer = udp_socket(&mut bench, PEER_PORT);
    let (_sockets, link) = one_socket(&mut bench);
    link.open("", CHIP_PORT, timing(3_000, 500, 30));
    bench.run(20);
    let _ = link.take_happened();
    link.send_to(1, b"x".to_vec(), "10.0.0.1".into(), 4009);
    bench.run(30);
    let happened = link.take_happened();
    let [Happened::Event(Event::SendFailed(1, failure), _)] = happened.as_slice() else {
        panic!("one failed send: {happened:?}");
    };
    assert_eq!(
        cause_and_text(failure),
        cause_and_text(&Failure::not_in_connect("10.0.0.1", 4009))
    );
    assert_eq!(received(&mut bench, peer), None);
    assert!(link.is_open());
}

/// §6 item 1: a router's report that a datagram's port is unreachable changes nothing, because UDP
/// gives no answer of its own: the socket stays open, records no event but the send's and goes on
/// sending and receiving. Catches a report taken for a failure of the socket, which would close it
/// and give `Refused` for a protocol that has no refusal.
#[test]
fn a_routers_unreachable_report_about_a_datagram_changes_nothing() {
    let mut bench = Bench::plain();
    let peer = udp_socket(&mut bench, PEER_PORT);
    let (_sockets, link) = one_socket(&mut bench);
    link.open("", CHIP_PORT, timing(3_000, 500, 30));
    bench.run(20);
    let _ = link.take_happened();
    bench.udp_report = Some(3);
    link.send_to(1, b"x".to_vec(), "10.0.0.1".into(), PEER_PORT);
    bench.run(100);
    assert!(link.is_open());
    assert_eq!(
        shape(&link.take_happened()),
        vec![
            format!(
                "{:?} {:?} 10.0.0.1:4002 datagram=true",
                Direction::Out,
                b"x".to_vec()
            ),
            "Sent(1)".to_string(),
        ],
        "the send's own events are all the socket records"
    );
    assert!(received(&mut bench, peer).is_some(), "the datagram went");
    bench.udp_report = None;
    send_to_chip(&mut bench, peer, CHIP_PORT, b"still here");
    bench.run(30);
    assert!(link.receive_datagram(|_, data| data == b"still here"));
}

/// §6 item 2 and specification 34 Appendix D.2: datagrams wait in the order they arrived, as many
/// as the network holds, and the network loses the others. The block keeps 8 datagrams that it has
/// not taken and the socket's buffer holds 8 more, so of 20 datagrams of 40 bytes that arrive in a
/// burst, before the block takes any, the first 16 reach it, in order, and the last 4 are lost.
/// Catches a queue that reorders, one that drops the oldest to make room, one that stops after the
/// first 8, and one that keeps what exceeds the buffers.
#[test]
fn datagrams_wait_in_order_and_the_network_loses_those_it_cannot_hold() {
    let mut bench = Bench::plain();
    let peer = udp_socket(&mut bench, PEER_PORT);
    let (_sockets, link) = one_socket(&mut bench);
    link.open("", CHIP_PORT, timing(3_000, 500, 30));
    bench.run(20);
    let _ = link.take_happened();
    for number in 0..20_u8 {
        send_to_chip(&mut bench, peer, CHIP_PORT, &[number; 40]);
        bench.run(2);
    }
    bench.run(50);
    let mut numbers = Vec::new();
    for _ in 0..30 {
        // A scan: it takes what the socket noted, and then the datagram that waits.
        let _ = link.take_happened();
        link.receive_datagram(|_, data| {
            numbers.push(data[0]);
            true
        });
        bench.run(2);
    }
    let expected: Vec<u8> = (0..16).collect();
    assert_eq!(numbers, expected);
}

/// §10 item 2 and Appendix D.2: the pool's sockets keep their protocol from the load, so a
/// `UdpSocket` finds no free socket in a pool of TCP sockets and a client finds none in a pool of UDP
/// sockets, each reporting `NoFreeSocket` with the device's number; when a block gives its socket
/// back, the block that waits opens its socket after `RetryTime`. Catches a pool that lends a UDP
/// socket to a TCP block (the stack would panic on the wrong type), and a block that waits silently.
#[test]
fn a_block_takes_a_socket_of_its_protocol_and_reports_when_none_is_free() {
    let mut bench = Bench::plain();
    let tcp_only = pool_of(
        &mut bench,
        Pool { tcp: 1, udp: 0 },
        DEVICE,
        allow(&[], &["4001"]),
    );
    let link = tcp_only.udp_link(timing(3_000, 500, 30));
    link.open("", CHIP_PORT, timing(3_000, 500, 30));
    bench.run(20);
    assert_eq!(
        failures(&udp_events(&link)),
        vec![cause_and_text(&Failure::no_free_socket(DEVICE))]
    );

    let mut bench = Bench::plain();
    let udp_only = pool_of(
        &mut bench,
        Pool { tcp: 0, udp: 2 },
        DEVICE,
        allow(&["10.0.0.1:502"], &["4001", "4003", "4007"]),
    );
    let client = udp_only.link(timing(3_000, 500, 30));
    client.connect("10.0.0.1", 502, timing(3_000, 500, 30));
    bench.run(20);
    assert_eq!(
        failures(&events(&client)),
        vec![cause_and_text(&Failure::no_free_socket(DEVICE))]
    );

    let first = udp_only.udp_link(timing(3_000, 500, 30));
    let second = udp_only.udp_link(timing(3_000, 500, 30));
    let third = udp_only.udp_link(timing(3_000, 500, 30));
    first.open("", 4001, timing(3_000, 500, 30));
    second.open("", 4003, timing(3_000, 500, 30));
    third.open("", 4007, timing(3_000, 500, 30));
    bench.run(20);
    assert!(first.is_open() && second.is_open());
    assert!(!third.is_open());
    assert_eq!(
        failures(&udp_events(&third)),
        vec![cause_and_text(&Failure::no_free_socket(DEVICE))]
    );
    let _ = second.close();
    bench.run(600);
    assert!(third.is_open(), "{:?}", shape(&third.take_happened()));
}

/// §3 item 2 and §6 item 3: a name that an entry allows is looked up with the chip's name server and
/// the datagram goes to the address it answers, one query for it; a name that no entry allows is
/// refused without a query; and a name server that answers nothing fails the send within the time
/// the block gives, here 400 ms. Catches a datagram sent to the unresolved name, a refused name that
/// still asks the server, and a lookup that waits past the time.
#[test]
fn a_name_for_a_send_is_looked_up_only_when_an_entry_can_allow_it() {
    let mut bench = Bench::new(vec![PEER], None);
    let peer = udp_socket(&mut bench, PEER_PORT);
    let server = udp_socket(&mut bench, 53);
    let sockets = pool_of(
        &mut bench,
        Pool { tcp: 0, udp: 1 },
        DEVICE,
        allow(&["plc7.plant.local:4002"], &["4001"]),
    );
    let link = sockets.udp_link(timing(400, 500, 30));
    link.open("", CHIP_PORT, timing(400, 500, 30));
    bench.run(20);
    let _ = link.take_happened();
    link.send_to(1, b"named".to_vec(), "plc7.plant.local".into(), PEER_PORT);
    let mut queries = 0;
    for _ in 0..100 {
        bench.run(1);
        let socket = bench.sockets.get_mut::<udp::Socket>(server);
        let Ok((query, meta)) = socket.recv() else {
            continue;
        };
        queries += 1;
        let query = query.to_vec();
        let endpoint = meta.endpoint;
        socket
            .send_slice(&dns_answer(&query, PEER), endpoint)
            .expect("the answer goes out");
    }
    assert_eq!(queries, 1, "one query, for the name an entry allows");
    let (data, _) = received(&mut bench, peer).expect("the datagram went to the answer");
    assert_eq!(data, b"named".to_vec());
    let _ = link.take_happened();

    link.send_to(2, b"x".to_vec(), "other.plant.local".into(), PEER_PORT);
    bench.run(50);
    let refused: Vec<_> = udp_events(&link)
        .iter()
        .filter_map(|event| match event {
            Event::SendFailed(2, failure) => Some(cause_and_text(failure)),
            _ => None,
        })
        .collect();
    assert_eq!(
        refused,
        vec![cause_and_text(&Failure::not_in_connect(
            "other.plant.local",
            PEER_PORT
        ))]
    );
    assert_eq!(received(&mut bench, peer), None);

    // A name server that answers nothing: the send fails within the block's time.
    let mut quiet = Bench::new(vec![PEER], None);
    let sockets = pool_of(
        &mut quiet,
        Pool { tcp: 0, udp: 1 },
        DEVICE,
        allow(&["plc7.plant.local:4002"], &["4001"]),
    );
    let waiting = sockets.udp_link(timing(400, 500, 30));
    waiting.open("", CHIP_PORT, timing(400, 500, 30));
    quiet.run(20);
    let _ = waiting.take_happened();
    waiting.send_to(1, b"x".to_vec(), "plc7.plant.local".into(), PEER_PORT);
    quiet.run(390);
    assert!(udp_events(&waiting).is_empty(), "still waiting at 390 ms");
    quiet.run(30);
    assert_eq!(
        udp_events(&waiting)
            .iter()
            .filter_map(|event| match event {
                Event::SendFailed(1, failure) => Some(cause_and_text(failure)),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![cause_and_text(&Failure::cannot_resolve_within(
            "plc7.plant.local",
            "T#400ms"
        ))]
    );
    assert!(waiting.is_open());
}

/// §6 item 1 and §10 item 3: a socket with `LocalHost` set to an address that is not the chip's does
/// not open, and says so as `Other` with `Cannot assign requested address`, and is tried again after
/// `RetryTime`. Catches a socket that opens on an address the chip does not have.
#[test]
fn a_local_host_that_is_not_the_chips_address_does_not_open() {
    let mut bench = Bench::plain();
    let sockets = pool_of(
        &mut bench,
        Pool { tcp: 0, udp: 1 },
        DEVICE,
        allow(&[], &["10.0.0.9:4001"]),
    );
    let link = sockets.udp_link(timing(3_000, 500, 30));
    link.open("10.0.0.9", CHIP_PORT, timing(3_000, 500, 30));
    bench.run(20);
    assert_eq!(
        failures(&udp_events(&link)),
        vec![cause_and_text(&Failure::other(
            "open a socket on 10.0.0.9, port 4001",
            "Cannot assign requested address"
        ))]
    );
    assert!(!link.is_open());
}
