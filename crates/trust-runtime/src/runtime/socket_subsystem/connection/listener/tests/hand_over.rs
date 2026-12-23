//! How the listening port hands accepted clients to its blocks (specification 49 §5 item 1).

use std::io::Write;
use std::time::{Duration, Instant};

use super::super::{accept, Handed, Listener, Served};
use super::{
    address_of, allowing, closed_at_once, events_until, free_port, listening, on_free_ports,
    shared, timing, Arc, Cause, Client, Connection, Ends, Event, Happened, Listeners, Network,
    SocketAddr, SocketAllowList, NO_RETRY, RETRY,
};

/// A port with one block, as a scanner uses it.
fn one_block(test: impl Fn(u16, &Connection)) {
    on_free_ports(|| {
        let port = free_port();
        let allow = shared(allowing(&[port]));
        let mut network = Network::default();
        let mut listeners = Listeners::default();
        let block = Connection::serving(&network, timing());
        listeners.set([("127.0.0.1", port, &block, RETRY, false)]);
        listeners.start(&mut network, &allow);
        listening(&block, port)?;
        test(port, &block);
        Ok(())
    });
}

/// Send one byte more than the queue holds and wait for the full queue.
fn overfull(port: u16, block: &Connection) {
    let mut client = Client::connect(("127.0.0.1", port)).expect("a client");
    events_until(block, |event| matches!(event, Event::Connected(_)));
    client.write_all(&[0x11; 65_536]).expect("64 KiB");
    client.write_all(&[0x22]).expect("one more byte");
    drop(client);
    let deadline = Instant::now() + Duration::from_secs(5);
    while block.carried().bytes_in < 65_536 && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(block.carried().bytes_in, 65_536);
    assert_eq!(block.left(), 0, "a byte still stands before the end");
}

/// The peer's end must be visible while the queue still holds all 64 KiB.
fn full_at_end(block: &Connection) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while block.left() == 0 && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(block.left(), 65_536, "the end is visible before a read");
}

/// Specification 49 §4 items 3 and 5 require the end to show behind exactly 64 KiB.
/// Catch a full queue hiding the end, or blocking the next byte when there is no receive buffer.
#[test]
fn a_full_queue_shows_the_end_and_no_buffer_lets_the_peer_finish() {
    one_block(|port, block| {
        let mut first = Client::connect(("127.0.0.1", port)).expect("the first client");
        first.write_all(&[0x5A; 65_536]).expect("exactly 64 KiB");
        drop(first);
        full_at_end(block);
        assert!(block.take_events().iter().any(|event| matches!(
            event,
            Event::Ended(end, carried) if end.cause() == Cause::ClosedByPeer && carried.bytes_in == 65_536
        )));
        let count = block.receive(65_536, |bytes| bytes.iter().all(|byte| *byte == 0x5A));
        assert_eq!(count, 65_536);

        overfull(port, block);
        block.drop_left();
        assert!(
            block.shared.lock().incoming.len() <= 1,
            "NoBuffer frees the queue"
        );
        events_until(block, |event| matches!(event, Event::Ended(..)));
        assert_eq!(block.left(), 1);
        assert_eq!(block.receive(1, |bytes| bytes == [0x22]), 1);
    });
}

/// Specification 49 §5 item 1 lets the port turn away a client while more than 64 KiB hide the end.
/// Catch taking the extra byte too soon or missing the end once exactly 64 KiB remain.
#[test]
fn one_byte_beyond_the_limit_can_hide_the_end_from_the_next_client() {
    one_block(|port, block| {
        overfull(port, block);
        let _ = block.take_happened(u64::MAX);
        let mut next = Client::connect(("127.0.0.1", port)).expect("the next client");
        let peer = address_of(&next);
        closed_at_once(&mut next);
        assert!(block
            .take_happened(u64::MAX)
            .iter()
            .any(|item| matches!(item, Happened::TurnedAway(ends, _) if ends.peer == peer)));
        assert_eq!(block.receive(1, |bytes| bytes == [0x11]), 1);
        full_at_end(block);
        assert_eq!(
            block.receive(65_536, |bytes| bytes.last() == Some(&0x22)),
            65_536
        );
    });
}

/// Specification 49 §5 item 1 keeps an accepted client when the port loses permission.
/// Catch dropping its telegram or making it wait for the listener's next attempt.
#[test]
fn removing_the_port_keeps_a_client_waiting_for_a_block() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let network = Network::default();
    let block = Connection::serving(&network, timing());
    let listener = Listener::new();
    let group = &listener.group;
    let served = Served(Arc::clone(&block.shared));
    group.set(vec![(served.clone(), NO_RETRY, false)]);
    // The previous client has left, and the block has yet to take its bytes.
    group.left(&served);
    runtime.block_on(async {
        // port-retry-ok: the port is given up at the end of its use, and nothing opens it again.
        let port = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a listening port");
        let at = port.local_addr().expect("the port's address");
        let allow = shared(allowing(&[at.port()]));
        let mut changes = allow.changes();
        let mut client = Client::connect(at).expect("a client");
        client.write_all(b"stop").expect("the telegram");
        let (stream, _) = port.accept().await.expect("the accepted client");
        let peer = address_of(&client);
        let mut waits = Some((stream, peer));

        allow.set(SocketAllowList::default());
        let failure = accept(
            group,
            &port,
            ("127.0.0.1", at.port()),
            &mut changes,
            &mut waits,
        )
        .await
        .expect("the port must stop listening");
        drop(port);
        assert_eq!(failure.cause(), Cause::NotAllowed);
        group.failed(failure);
        assert!(waits.is_some(), "the accepted client stays connected");
        assert!(
            matches!(block.take_events().as_slice(), [Event::Failed(reason)]
            if reason.cause() == Cause::NotAllowed)
        );

        let deadline = Instant::now() + Duration::from_secs(5);
        tokio::select! {
            biased;
            _ = group.retried(&mut waits) => panic!("the port retried before serving its client"),
            () = async {
                // Free the block only after the port has started waiting for its retry.
                group.free(&served);
                while block.carried().bytes_in < 4 && Instant::now() < deadline {
                    tokio::task::yield_now().await;
                }
            } => {}
        }
        assert!(
            matches!(block.take_events().as_slice(), [Event::Connected(ends)] if ends.peer == peer)
        );
        assert_eq!(block.receive(4, |bytes| bytes == b"stop"), 4);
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
    let listener = Listener::new();
    listener.group.set(vec![
        (Served(Arc::clone(&first.shared)), RETRY, false),
        (Served(Arc::clone(&second.shared)), RETRY, false),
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
