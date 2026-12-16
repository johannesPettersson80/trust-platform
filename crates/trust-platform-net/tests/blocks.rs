//! The sockets of a program's TCP blocks on a chip's network, against a peer on the other end of a
//! cable (specification 49 §3 to §5, §8 and §10 item 2): the attempts, the failures and their
//! causes, the keep-alive, the pool of sockets and the clients a server serves and turns away.
//! Each expected value is worked out from the specification, not from what the code returns.

mod support;

use support::bench::{
    allow, cause_and_text, dns_answer, events, failures, pool, timing, Bench, CHIP, MODBUS, PEER,
};
use trust_platform_net::smoltcp::socket::udp;
use trust_platform_net::BlockLink;
use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::link::Happened;
use trust_runtime_core::sockets::traffic::Direction;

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
