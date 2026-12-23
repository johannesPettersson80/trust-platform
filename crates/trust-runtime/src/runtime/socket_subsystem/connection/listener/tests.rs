//! The ports the servers listen on (specification 49 §3 item 5, §5 item 1, §8 items 2 and 3),
//! driven as the scan drives them, against clients the test connects on this computer. Each test
//! names the wrong behaviour it catches; the server's rules themselves are the core's, tested
//! there. Another socket can take a port the test chose before the listener binds it: the test
//! then runs again on fresh ports ([`on_free_ports`]).

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener as HeldPort, TcpStream as Client};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::{Ends, Event};
use trust_runtime_core::sockets::traffic::Direction;
use trust_runtime_core::sockets::{ListenEntry, SocketAllowList};

use super::super::{AllowList, Connection, Happened, Network, Timing};
use super::{Handed, Listeners};

const RETRY: Duration = Duration::from_millis(200);
/// A `RetryTime` longer than a test, so that a port that cannot listen does not try again in it.
const NO_RETRY: Duration = Duration::from_secs(60);

fn timing() -> Timing {
    Timing {
        timeout: Duration::from_secs(2),
        timeout_text: "T#2s".to_string(),
        retry: RETRY,
        keep_alive: Some(Duration::from_secs(30)),
    }
}

/// A port that the listener could not bind: another socket took it after the test chose it.
#[derive(Debug)]
struct Taken(u16);

/// Runs `test` on ports of this computer that were free a moment ago ([`free_port`]). Another
/// socket can take a port before the listener binds it, as a connection's own port or a
/// listener's: the port then fails with `PortInUse`, and `test` runs again on fresh ports, ten
/// times at most, and after no other failure (specification 22).
fn on_free_ports(test: impl Fn() -> Result<(), Taken>) {
    let mut taken = Vec::new();
    for _ in 0..10 {
        match test() {
            Ok(()) => return,
            Err(Taken(port)) => taken.push(port),
        }
    }
    panic!("another socket took each chosen port before the listener bound it: {taken:?}");
}

/// A port of this computer that nothing listens on now. Another socket may take it before the
/// listener binds it, so a test that gives it to a block runs in [`on_free_ports`].
// port-retry-ok: `on_free_ports` runs the test again on fresh ports when one was taken.
fn free_port() -> u16 {
    HeldPort::bind("127.0.0.1:0")
        .and_then(|port| port.local_addr())
        .expect("a free port")
        .port()
}

/// A list that allows `ports` on 127.0.0.1.
fn allowing(ports: &[u16]) -> SocketAllowList {
    let listen = ports
        .iter()
        .map(|port| {
            format!("127.0.0.1:{port}")
                .parse::<ListenEntry>()
                .expect("a listen entry")
        })
        .collect();
    SocketAllowList::new(Vec::new(), listen)
}

/// The list as the scan holds it, set to `allow`.
fn shared(allow: SocketAllowList) -> Arc<AllowList> {
    let list = Arc::new(AllowList::default());
    list.set(allow);
    list
}

/// The events of `connection` up to the first that `wanted` accepts, within 5 s.
fn events_until(connection: &Connection, wanted: impl Fn(&Event) -> bool) -> Vec<Event> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    loop {
        events.extend(connection.take_events());
        if events.iter().any(&wanted) {
            return events;
        }
        assert!(Instant::now() < deadline, "no such event in {events:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn failed_with(cause: Cause) -> impl Fn(&Event) -> bool {
    move |event| matches!(event, Event::Failed(failure) if failure.cause() == cause)
}

/// Waits until `port`, the port of `block`, listens: `Err` when another socket took it first.
fn listening(block: &Connection, port: u16) -> Result<(), Taken> {
    let events = events_until(block, |event| {
        *event == Event::Listening || matches!(event, Event::Failed(_))
    });
    if events.contains(&Event::Listening) {
        return Ok(());
    }
    assert!(
        events.iter().any(failed_with(Cause::PortInUse)),
        "the port listens: {events:?}"
    );
    Err(Taken(port))
}

/// The client's own address, which the server sees as its peer.
fn address_of(client: &Client) -> SocketAddrV4 {
    match client.local_addr().expect("the client's address") {
        SocketAddr::V4(address) => address,
        SocketAddr::V6(address) => panic!("an IPv6 client {address}"),
    }
}

/// Specification 49 §5 item 1: a client goes to the first block, in the order of the walk, that is
/// enabled on the port. Catches a client handed to a block that the scan switched off before its
/// next setting of the port: that client would be closed at once instead of served.
#[test]
fn a_client_skips_a_block_switched_off_since_the_port_was_set() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, false),
            ("127.0.0.1", port, &second, RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        listening(&second, port)?;
        drop(first);
        let client = Client::connect(("127.0.0.1", port)).expect("the client connects");
        let events = events_until(&second, |event| matches!(event, Event::Connected(_)));
        assert!(
            events.contains(&Event::Connected(Ends {
                local: Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)),
                peer: address_of(&client),
            })),
            "the second block serves the client: {events:?}"
        );
        Ok(())
    });
}

/// Specification 49 §14 item 8: a block that serves one client only does not take another when its
/// client is gone, as a block of the program does (§5 item 2). Catches a port that frees such a
/// block when its client's connection ends, so that the next client goes to the block whose socket
/// the program may still hold, and is dropped with it.
#[test]
fn a_block_that_serves_one_client_only_leaves_the_next_client_to_another_block() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, true),
            ("127.0.0.1", port, &second, RETRY, true),
        ]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        let gone = Client::connect(("127.0.0.1", port)).expect("the first client connects");
        events_until(&first, |event| matches!(event, Event::Connected(_)));
        drop(gone);
        events_until(&first, |event| matches!(event, Event::Ended(..)));
        // The port's task frees a block as it ends its client's connection, moments after the end
        // that the block noted.
        thread::sleep(RETRY);

        let next = Client::connect(("127.0.0.1", port)).expect("the second client connects");
        let events = events_until(&second, |event| matches!(event, Event::Connected(_)));
        assert!(
            events.contains(&Event::Connected(Ends {
                local: Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)),
                peer: address_of(&next),
            })),
            "the second block serves the second client: {events:?}"
        );
        assert!(
            !first
                .take_events()
                .iter()
                .any(|event| matches!(event, Event::Connected(_))),
            "the first block serves no second client"
        );
        Ok(())
    });
}

/// Specification 49 §5 item 1 and §8 item 2: a block that joins a port shows at once what the port
/// did. Catches a block that joins a listening port and never records `listening`, one that joins
/// a port that cannot listen and shows nothing until the port's next attempt, a block that does not
/// show when its port tries again, and blocks already on the port told again.
#[test]
fn a_block_new_to_a_port_shows_its_listening_or_its_failure_at_once() {
    on_free_ports(|| {
        let port = free_port();
        let held = HeldPort::bind("127.0.0.1:0").expect("a port that another socket holds");
        let busy = held.local_addr().expect("its address").port();
        let allow = shared(allowing(&[port, busy]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        let third = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, false),
            ("127.0.0.1", busy, &third, NO_RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        events_until(&third, failed_with(Cause::PortInUse));
        assert!(
            third.next_attempt().is_some(),
            "a block on a port that cannot listen shows when it tries again"
        );

        let second = Connection::serving(&network, timing());
        let fourth = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, false),
            ("127.0.0.1", port, &second, RETRY, false),
            ("127.0.0.1", busy, &third, NO_RETRY, false),
            ("127.0.0.1", busy, &fourth, NO_RETRY, false),
        ]);
        assert_eq!(second.take_events(), [Event::Listening]);
        let failed = fourth.take_events();
        assert!(
            matches!(&failed[..], [Event::Failed(failure)] if failure.cause() == Cause::PortInUse),
            "the busy port's failure, once: {failed:?}"
        );
        assert!(
            fourth.next_attempt().is_some(),
            "the block shows when the port tries again"
        );
        assert!(first.take_events().is_empty(), "the first block knew");
        Ok(())
    });
}

/// Specification 49 §5 item 1 and §14 item 2: a block that serves one client only has had its
/// client when its port stops listening, which it does not follow then. An online change makes it a
/// block of the Comm library, which follows its port: it shows why the port cannot listen. Catches a
/// block that goes on showing how its last client left, as if the port still listened for the next.
#[test]
fn a_block_that_follows_its_port_again_shows_why_the_port_cannot_listen() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let block = Connection::serving(&network, timing());
        let other = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &block, NO_RETRY, true),
            ("127.0.0.1", port, &other, NO_RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        listening(&block, port)?;
        drop(Client::connect(("127.0.0.1", port)).expect("the client connects"));
        events_until(&block, |event| matches!(event, Event::Ended(..)));
        allow.set(SocketAllowList::default());
        events_until(&other, failed_with(Cause::NotAllowed));
        assert!(
            block.take_events().is_empty(),
            "it does not follow the port"
        );

        listeners.set([
            ("127.0.0.1", port, &block, NO_RETRY, false),
            ("127.0.0.1", port, &other, NO_RETRY, false),
        ]);
        let shown = block.take_events();
        assert!(
            matches!(&shown[..], [Event::Failed(failure)] if failure.cause() == Cause::NotAllowed),
            "the port's failure, once: {shown:?}"
        );
        assert!(other.take_events().is_empty(), "the other block knew");
        Ok(())
    });
}

/// Specification 49 §3 item 5: a changed list applies at once, and an open connection stays open.
/// Catches a port that goes on listening after the list no longer allows it, and one that closes
/// its clients' connections with it.
#[test]
fn a_changed_list_stops_the_listening_and_keeps_the_clients() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, false),
            ("127.0.0.1", port, &second, RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        let mut client = Client::connect(("127.0.0.1", port)).expect("the client connects");
        events_until(&first, |event| matches!(event, Event::Connected(_)));

        allow.set(SocketAllowList::default());
        events_until(&second, failed_with(Cause::NotAllowed));
        // Another socket of this computer may take the port once the listener lets it go, and
        // answer the connection; a client the port accepted would go to the second block, which
        // has none (§5 item 1).
        if let Ok(other) = Client::connect(("127.0.0.1", port)) {
            thread::sleep(Duration::from_secs(1));
            let events = second.take_events();
            assert!(
                !events
                    .iter()
                    .any(|event| matches!(event, Event::Connected(_))),
                "nothing listens on the port: {events:?}"
            );
            drop(other);
        }
        client
            .set_read_timeout(Some(Duration::from_millis(300)))
            .expect("a read timeout");
        let read = client.read(&mut [0u8; 1]);
        assert!(
            matches!(
                &read,
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
            ),
            "the client's connection stays open: {read:?}"
        );
        assert!(
            !first
                .take_events()
                .iter()
                .any(|event| matches!(event, Event::Ended(..))),
            "the first block keeps its client"
        );
        Ok(())
    });
}

/// Specification 49 §5 item 1: each block on a port that cannot listen and has no client shows the
/// failure, so a block whose client leaves then shows it at once, after the end of its client's
/// connection. Catches a block that shows it listens again while nothing listens on its port.
#[test]
fn a_block_whose_client_leaves_while_its_port_cannot_listen_shows_why() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        listeners.set([("127.0.0.1", port, &first, NO_RETRY, false)]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        let client = Client::connect(("127.0.0.1", port)).expect("the client connects");
        events_until(&first, |event| matches!(event, Event::Connected(_)));
        allow.set(SocketAllowList::default());
        events_until(&first, failed_with(Cause::NotAllowed));

        drop(client);
        let events = events_until(&first, failed_with(Cause::NotAllowed));
        assert!(
            matches!(
                &events[..],
                [.., Event::Ended(ended, _), Event::Failed(failed)]
                    if ended.cause() == Cause::ClosedByPeer && failed.cause() == Cause::NotAllowed
            ),
            "the client's end, then the port's failure: {events:?}"
        );
        assert!(first.next_attempt().is_some());
        Ok(())
    });
}

/// Specification 49 §14 item 2: from its client on, a block that serves one client only is that
/// client's socket, so that a port that can no longer listen does not hide how the client's
/// connection ended. The list stops allowing the port, once after the first block's client has left
/// and once before; the second block, which waits for a client, shows `NotAllowed`, and the first
/// shows the end, `ClosedByPeer`, and nothing else. Catches a failure told to such a block as the
/// port fails, or as its client leaves: the program would read it as the connection's end.
#[test]
fn a_block_that_has_had_its_one_client_shows_its_end_and_not_its_ports_failure() {
    for leaves_first in [true, false] {
        on_free_ports(|| {
            let port = free_port();
            let allow = shared(allowing(&[port]));
            let mut network = Network::default();
            let mut listeners = Listeners::default();
            let first = Connection::serving(&network, timing());
            let second = Connection::serving(&network, timing());
            listeners.set([
                ("127.0.0.1", port, &first, NO_RETRY, true),
                ("127.0.0.1", port, &second, NO_RETRY, true),
            ]);
            listeners.start(&mut network, &allow);
            listening(&first, port)?;
            let client = Client::connect(("127.0.0.1", port)).expect("the client connects");
            events_until(&first, |event| matches!(event, Event::Connected(_)));
            let refuse = || {
                allow.set(SocketAllowList::default());
                events_until(&second, failed_with(Cause::NotAllowed));
            };
            if !leaves_first {
                refuse();
            }
            drop(client);
            let mut shown = events_until(&first, |event| matches!(event, Event::Ended(..)));
            // The port's task frees a block as it ends its client's connection, moments after the
            // end that the block noted.
            thread::sleep(RETRY);
            if leaves_first {
                refuse();
            }
            shown.extend(first.take_events());
            assert!(
                matches!(&shown[..], [Event::Ended(ended, _)] if ended.cause() == Cause::ClosedByPeer),
                "the client leaves first: {leaves_first}: {shown:?}"
            );
            Ok(())
        });
    }
}

/// Specification 49 §4 item 3, §5 item 1 and §14 item 2: each connection takes the next number as it
/// opens, and a scan whose writes began when one had opened shows the first client and nothing of
/// the second, neither its connection nor its bytes; the next scan shows both. Worked by hand for two
/// clients, of which the second sends the 3 bytes `two`: they have the numbers 1 and 2. Catches a
/// scan that shows the second client without the first when it reads the first's block before
/// they connect, bytes that come before their connection, and a number that two clients share.
#[test]
fn a_scan_shows_nothing_of_a_client_that_came_after_its_writes_began() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, false),
            ("127.0.0.1", port, &second, RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        listening(&second, port)?;
        assert_eq!(network.opened(), 0);
        let _one = Client::connect(("127.0.0.1", port)).expect("the first client connects");
        let mut two = Client::connect(("127.0.0.1", port)).expect("the second client connects");
        two.write_all(b"two").expect("its bytes");
        let deadline = Instant::now() + Duration::from_secs(5);
        while second.waiting() < 2 {
            assert!(Instant::now() < deadline, "the second client and its bytes");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(network.opened(), 2);

        let mut received = Vec::new();
        let mut receive = |block: &Connection| {
            block.receive(16, |bytes| {
                received.extend_from_slice(bytes);
                true
            })
        };
        assert!(
            second.take_happened(1).is_empty(),
            "it came after the first"
        );
        assert_eq!((second.seen(), receive(&second)), (0, 0));
        assert!(matches!(
            first.take_happened(1)[..],
            [Happened::Event(Event::Connected(_), _)]
        ));
        assert_eq!(first.seen(), 1);

        assert!(matches!(
            second.take_happened(2)[..],
            [Happened::Event(Event::Connected(_), _), Happened::Bytes(..)]
        ));
        assert_eq!((second.seen(), receive(&second)), (2, 3));
        assert_eq!(received, b"two");
        Ok(())
    });
}

/// A port of this computer that another socket holds until the test lets it go, for the
/// listener's next attempt. Another socket may take it first: a test that then needs it to listen
/// runs in [`on_free_ports`].
// port-retry-ok: `on_free_ports` runs the test again on fresh ports when one was taken.
fn held_port() -> (HeldPort, u16) {
    let held = HeldPort::bind("127.0.0.1:0").expect("a port that another socket holds");
    let port = held.local_addr().expect("its address").port();
    (held, port)
}

/// Specification 49 §5 item 1: the shortest `RetryTime` of the blocks on a port applies as the
/// blocks are at each moment, so that no block waits longer than its own. A block enabled on a
/// port that could not listen, with a shorter `RetryTime` than the port's other block, brings the
/// next attempt forward. Catches a port that keeps the time its failure gave: the block would wait
/// the other block's minute for the port to try again.
#[test]
fn a_block_enabled_on_a_failed_port_brings_the_next_attempt_forward_to_its_retry_time() {
    on_free_ports(|| {
        let (held, port) = held_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        listeners.set([("127.0.0.1", port, &first, NO_RETRY, false)]);
        listeners.start(&mut network, &allow);
        events_until(&first, failed_with(Cause::PortInUse));
        drop(held);

        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, NO_RETRY, false),
            ("127.0.0.1", port, &second, RETRY, false),
        ]);
        let shown = [first.next_attempt(), second.next_attempt()];
        let bound = Instant::now() + RETRY;
        assert!(
            shown
                .iter()
                .all(|next| next.is_some_and(|next| next <= bound)),
            "both blocks show the next attempt within the second's RetryTime: {shown:?}"
        );
        let joined = second.take_events();
        assert!(
            joined.first().is_some_and(failed_with(Cause::PortInUse)),
            "the second block shows the port's failure at once: {joined:?}"
        );
        if !joined.contains(&Event::Listening) {
            listening(&second, port)?;
        }
        Ok(())
    });
}

/// Specification 49 §5 item 1: a `RetryTime` made shorter applies to the wait of a port that could
/// not listen, as a timer's preset does. Catches a port that keeps the time its failure gave: it
/// would try again only after the minute that the block's `RetryTime` was.
#[test]
fn a_retry_time_made_shorter_brings_a_failed_ports_next_attempt_forward() {
    on_free_ports(|| {
        let (held, port) = held_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let block = Connection::serving(&network, timing());
        listeners.set([("127.0.0.1", port, &block, NO_RETRY, false)]);
        listeners.start(&mut network, &allow);
        events_until(&block, failed_with(Cause::PortInUse));
        drop(held);

        listeners.set([("127.0.0.1", port, &block, RETRY, false)]);
        listening(&block, port)
    });
}

/// Specification 49 §5 item 1: when the block with the shortest `RetryTime` leaves a port that
/// could not listen, the next attempt comes the shortest `RetryTime` of the others after the
/// failure. Catches a port that keeps the time the block that left gave: it would listen again
/// within that block's `RetryTime`, where the block that stays waits its minute.
#[test]
fn a_failed_port_waits_the_others_retry_time_once_the_block_with_the_shortest_leaves() {
    on_free_ports(|| {
        let (held, port) = held_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let staying = Connection::serving(&network, timing());
        let leaving = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &staying, NO_RETRY, false),
            ("127.0.0.1", port, &leaving, RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        // Right after a failure, so that no attempt is under way while the block leaves and the
        // port is let go.
        events_until(&staying, failed_with(Cause::PortInUse));
        listeners.set([("127.0.0.1", port, &staying, NO_RETRY, false)]);
        drop(held);

        let next = staying
            .next_attempt()
            .expect("the block shows when the port tries again");
        assert!(
            next > Instant::now() + NO_RETRY - Duration::from_secs(10),
            "the next attempt a minute after the failure: {next:?}"
        );
        thread::sleep(RETRY * 10);
        let events = staying.take_events();
        assert!(
            !events.contains(&Event::Listening),
            "no attempt within the RetryTime of the block that left: {events:?}"
        );
        Ok(())
    });
}

/// Waits until `pieces` wait in `block` for the scan, within 10 s.
fn waiting(block: &Connection, pieces: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while block.waiting() < pieces {
        assert!(
            Instant::now() < deadline,
            "{} of {pieces} pieces wait",
            block.waiting()
        );
        thread::sleep(Duration::from_millis(2));
    }
}

/// Reads `client` to its end within 5 s, which the port's close gives at once (§5 item 1).
fn closed_at_once(client: &mut Client) {
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a read timeout");
    let read = client.read_to_end(&mut Vec::new());
    assert!(
        matches!(&read, Ok(0))
            || matches!(&read, Err(error) if error.kind() == ErrorKind::ConnectionReset),
        "the port closes the client at once: {read:?}"
    );
}

/// Specification 49 §5 item 1 and §8 item 3, worked by hand: the port's one block serves a
/// client, which sends `one`; a second client is turned away; the first sends `two`. The block's
/// connection gives what it did in that order, `connected`, `one`, the client turned away, `two`,
/// with times that do not run backward.
///
/// Catches the clients turned away kept apart from the connection's events and bytes and added
/// after them, which put `two` before the client turned away before it and made the times of the
/// traffic run backward.
#[test]
fn a_client_turned_away_sits_in_its_place_among_the_bytes_of_the_served_client() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        listeners.set([("127.0.0.1", port, &first, RETRY, false)]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        let mut served = Client::connect(("127.0.0.1", port)).expect("the first client connects");
        served.write_all(b"one").expect("`one` goes");
        waiting(&first, 2);
        let mut turned = Client::connect(("127.0.0.1", port)).expect("the second client connects");
        closed_at_once(&mut turned);
        waiting(&first, 3);
        served.write_all(b"two").expect("`two` goes");
        waiting(&first, 4);

        let local = Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port));
        let happened = first.take_happened(u64::MAX);
        let [Happened::Event(Event::Connected(connected), opened), Happened::Bytes(one, one_at), Happened::TurnedAway(away, refused), Happened::Bytes(two, two_at)] =
            &happened[..]
        else {
            panic!("connected, one, the client turned away, two: {happened:?}");
        };
        assert_eq!(
            (*connected, *away),
            (
                Ends {
                    local,
                    peer: address_of(&served),
                },
                Ends {
                    local,
                    peer: address_of(&turned),
                },
            )
        );
        assert_eq!(
            (one.direction, &one.data[..], two.direction, &two.data[..]),
            (Direction::In, &b"one"[..], Direction::In, &b"two"[..])
        );
        let times = [*opened, *one_at, *refused, *two_at];
        assert!(
            times.is_sorted(),
            "the times in the order it happened: {times:?}"
        );
        Ok(())
    });
}

/// Specification 49 §8 item 3, worked by hand: a block's traffic keeps 4,096 pieces on a
/// computer. The port's one block serves a client, so each further client is turned away and
/// recorded by it, one piece each. While no scan takes what the block's connection did, as while
/// the debugger holds the program, the port turns 4,096 clients away and takes no 4,097th: that
/// client stays open in the system's queue until the scan takes the 4,096, and is then turned
/// away in turn.
///
/// Catches a port that goes on taking clients while nothing takes what its blocks did, so that
/// what waits grows without end; one that stops at more or fewer pieces than the traffic keeps;
/// and one that takes no client again once the scan took them.
#[test]
fn a_port_whose_block_holds_what_its_traffic_keeps_takes_no_client_until_the_scan_takes_it() {
    const KEEPS: usize = 4_096;
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        listeners.set([("127.0.0.1", port, &first, RETRY, false)]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        let _served = Client::connect(("127.0.0.1", port)).expect("the served client connects");
        events_until(&first, |event| matches!(event, Event::Connected(_)));
        assert_eq!(first.waiting(), 0, "the scan took what the block did");

        for _ in 0..KEEPS {
            let mut client = Client::connect(("127.0.0.1", port)).expect("a client connects");
            closed_at_once(&mut client);
        }
        waiting(&first, KEEPS);
        let mut held = Client::connect(("127.0.0.1", port)).expect("one more client connects");
        held.set_read_timeout(Some(Duration::from_millis(500)))
            .expect("a read timeout");
        let read = held.read(&mut [0u8; 1]);
        assert!(
            matches!(
                &read,
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
            ),
            "the port does not take the client: {read:?}"
        );
        assert_eq!(first.waiting(), KEEPS, "nothing more waits");

        let taken = first.take_happened(u64::MAX);
        assert_eq!(taken.len(), KEEPS);
        assert!(
            taken
                .iter()
                .all(|item| matches!(item, Happened::TurnedAway(..))),
            "the clients turned away"
        );
        closed_at_once(&mut held);
        waiting(&first, 1);
        Ok(())
    });
}

/// Specification 49 §4 item 3 and §5 item 1 (checklist G878), worked by hand: the first of two blocks serves
/// a client that sends `one` and leaves. The next client goes to the second block, which is free. The one after
/// it, which sends `three`, finds no free block: it waits, connected, as the first block has yet to take `one`,
/// and is the first block's once that took it. Catches a client given to a block that still holds the bytes of
/// the one before, which are then lost, one turned away or closed while it could wait, and one that waits
/// although another block is free.
#[test]
fn a_client_waits_until_a_block_has_the_last_bytes_of_the_client_before() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, false),
            ("127.0.0.1", port, &second, RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        events_until(&second, |event| *event == Event::Listening);
        let received = |block: &Connection| {
            let mut received = Vec::new();
            block.receive(16, |bytes| {
                received.extend_from_slice(bytes);
                true
            });
            received
        };
        let mut one = Client::connect(("127.0.0.1", port)).expect("the first client connects");
        one.write_all(b"one").expect("`one` goes");
        drop(one);
        events_until(&first, |event| matches!(event, Event::Ended(..)));

        let _two = Client::connect(("127.0.0.1", port)).expect("the second client connects");
        events_until(&second, |event| matches!(event, Event::Connected(_)));
        let mut three = Client::connect(("127.0.0.1", port)).expect("the third client connects");
        three.write_all(b"three").expect("`three` goes");
        three
            .set_read_timeout(Some(Duration::from_millis(300)))
            .expect("a read timeout");
        let read = three.read(&mut [0u8; 1]);
        assert!(
            matches!(
                &read,
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
            ),
            "the third client stays connected: {read:?}"
        );
        assert_eq!(
            (first.waiting(), first.left()),
            (0, 3),
            "it is neither served nor turned away"
        );

        assert_eq!(received(&first), b"one");
        assert_eq!(first.left(), 0);
        let events = events_until(&first, |event| matches!(event, Event::Connected(_)));
        assert!(
            matches!(&events[..], [Event::Connected(ends)] if ends.peer == address_of(&three)),
            "the first block serves the third client: {events:?}"
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut last = received(&first);
        while last.is_empty() {
            assert!(Instant::now() < deadline, "the third client's bytes");
            thread::sleep(Duration::from_millis(5));
            last = received(&first);
        }
        assert_eq!(last, b"three");
        Ok(())
    });
}

/// Specification 49 §5 item 1 (checklist G878): a device that closes its connection and is back at once, 200
/// times in a row, finds the port's one block free each time. Catches a port that turns the next client away
/// because its network thread has yet to notice that the one before has left.
#[test]
fn a_device_that_is_back_at_once_is_never_turned_away() {
    const TIMES: usize = 200;
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        listeners.set([("127.0.0.1", port, &first, RETRY, false)]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        for _ in 0..TIMES {
            drop(Client::connect(("127.0.0.1", port)).expect("the device connects"));
        }
        // Each connection opens and ends: two pieces.
        waiting(&first, 2 * TIMES);
        let happened = first.take_happened(u64::MAX);
        let opened = happened
            .iter()
            .filter(|item| matches!(item, Happened::Event(Event::Connected(_), _)))
            .count();
        assert_eq!((happened.len(), opened), (2 * TIMES, TIMES));
        Ok(())
    });
}

/// Specification 49 §5 item 1 and §8 item 3: a port that waits for the scan to take what a block
/// did goes on once the scan closes that block, as when it switches the block off. Worked by hand:
/// the first of two blocks serves a client that sends 64 KiB, so what waits for it holds what its
/// traffic keeps; a new client waits, and the second block, which is free, does not get it; the
/// scan closes the first block, and the second serves the new client.
///
/// Catches a port that hands the second block the client it was already accepting when the first
/// block filled, and a close that empties what waits for the block without waking its port, which
/// would then take no client again.
#[test]
fn a_port_that_waits_for_a_block_goes_on_once_the_scan_closes_it() {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let first = Connection::serving(&network, timing());
        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, RETRY, false),
            ("127.0.0.1", port, &second, RETRY, false),
        ]);
        listeners.start(&mut network, &allow);
        listening(&first, port)?;
        events_until(&second, |event| *event == Event::Listening);
        let mut filling = Client::connect(("127.0.0.1", port)).expect("the first client connects");
        events_until(&first, |event| matches!(event, Event::Connected(_)));
        filling.write_all(&[0x5a; 64 * 1024]).expect("64 KiB go");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !first.waiting_full() {
            assert!(Instant::now() < deadline, "64 KiB wait for the first block");
            thread::sleep(Duration::from_millis(2));
        }

        let held = Client::connect(("127.0.0.1", port)).expect("the next client connects");
        thread::sleep(Duration::from_millis(500));
        assert_eq!(second.waiting(), 0, "the port takes no client meanwhile");
        drop(first.close());
        let events = events_until(&second, |event| matches!(event, Event::Connected(_)));
        assert!(
            events.contains(&Event::Connected(Ends {
                local: Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)),
                peer: address_of(&held),
            })),
            "the second block serves the client: {events:?}"
        );
        Ok(())
    });
}

/// Specification 49 §5 item 1: a port's clients go to its blocks in the order they came, the first
/// client to the first block, and each block has its client as the port hands it over, before the
/// next one takes its number. Catches a block that has its client only once the client's
/// connection task first runs: a scan then shows the second of two clients that come together
/// without the first.
#[test]
fn each_block_shows_its_client_as_the_port_hands_it_over_in_the_order_the_clients_came() {
    // One thread, so that no connection task runs before the test looks.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let network = Network::default();
    let first = Connection::serving(&network, timing());
    let second = Connection::serving(&network, timing());
    let listener = super::Listener::new();
    listener.group.set(vec![
        (super::Served(Arc::clone(&first.shared)), RETRY, false),
        (super::Served(Arc::clone(&second.shared)), RETRY, false),
    ]);
    runtime.block_on(async {
        let port = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port of this computer");
        let SocketAddr::V4(at) = port.local_addr().expect("the port's address") else {
            panic!("an IPv4 port");
        };
        let one = Client::connect(at).expect("the first client connects");
        let two = Client::connect(at).expect("the second client connects");
        let mut accepted = Vec::new();
        for _ in 0..2 {
            let (stream, client) = port.accept().await.expect("a client");
            let SocketAddr::V4(client) = client else {
                panic!("an IPv6 client {client}");
            };
            accepted.push((stream, client));
        }
        // No await from here on: neither connection's task runs before the blocks are read.
        for arrival in accepted {
            assert!(matches!(
                listener.group.hand_over(arrival, true),
                Handed::Done
            ));
        }
        let shows = |client: &Client| {
            vec![Event::Connected(Ends {
                local: Some(at),
                peer: address_of(client),
            })]
        };
        assert_eq!(
            (first.take_events(), second.take_events()),
            (shows(&one), shows(&two)),
            "each block shows its client at once, the first client the first block's"
        );
    });
}
