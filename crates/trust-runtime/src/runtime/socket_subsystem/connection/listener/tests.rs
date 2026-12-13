//! The ports the servers listen on (specification 49 §3 item 5, §5 item 1, §8 item 2), driven as
//! the scan drives them, against clients the test connects on this computer. Each test names the
//! wrong behaviour it catches; the server's rules themselves are the core's, tested there.
//! Another socket can take a port the test chose before the listener binds it: the test then runs
//! again on fresh ports ([`on_free_ports`]).

use std::io::{ErrorKind, Read};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener as HeldPort, TcpStream as Client};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::{Ends, Event};
use trust_runtime_core::sockets::{ListenEntry, SocketAllowList};

use super::super::{AllowList, Connection, Network, Timing};
use super::Listeners;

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
            ("127.0.0.1", port, &first, RETRY),
            ("127.0.0.1", port, &second, RETRY),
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
            ("127.0.0.1", port, &first, RETRY),
            ("127.0.0.1", busy, &third, NO_RETRY),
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
            ("127.0.0.1", port, &first, RETRY),
            ("127.0.0.1", port, &second, RETRY),
            ("127.0.0.1", busy, &third, NO_RETRY),
            ("127.0.0.1", busy, &fourth, NO_RETRY),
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
            ("127.0.0.1", port, &first, RETRY),
            ("127.0.0.1", port, &second, RETRY),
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
        listeners.set([("127.0.0.1", port, &first, NO_RETRY)]);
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
        listeners.set([("127.0.0.1", port, &first, NO_RETRY)]);
        listeners.start(&mut network, &allow);
        events_until(&first, failed_with(Cause::PortInUse));
        drop(held);

        let second = Connection::serving(&network, timing());
        listeners.set([
            ("127.0.0.1", port, &first, NO_RETRY),
            ("127.0.0.1", port, &second, RETRY),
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
        listeners.set([("127.0.0.1", port, &block, NO_RETRY)]);
        listeners.start(&mut network, &allow);
        events_until(&block, failed_with(Cause::PortInUse));
        drop(held);

        listeners.set([("127.0.0.1", port, &block, RETRY)]);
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
            ("127.0.0.1", port, &staying, NO_RETRY),
            ("127.0.0.1", port, &leaving, RETRY),
        ]);
        listeners.start(&mut network, &allow);
        // Right after a failure, so that no attempt is under way while the block leaves and the
        // port is let go.
        events_until(&staying, failed_with(Cause::PortInUse));
        listeners.set([("127.0.0.1", port, &staying, NO_RETRY)]);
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
