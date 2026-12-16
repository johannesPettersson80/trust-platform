//! A UDP socket's receive queue against a socket of this computer (specification 49 §6 item 2): the
//! datagrams it keeps for its block, the bound at which it reads no more, and how it reads on.
//! The numbers hold for the Linux kernel's receive buffer, which keeps more than nine datagrams of
//! 8,000 bytes.

use std::net::UdpSocket;
use std::sync::Arc;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};

use super::super::{AllowList, Connection, Happened, Network, Timing};

/// The datagrams the socket keeps for its block, and the bytes they hold.
fn held(connection: &Connection) -> (usize, usize) {
    let state = connection.shared.lock();
    (state.datagrams.len(), state.datagram_bytes)
}

/// Takes what the connection did, as a scan does, until its socket opens: where it receives.
fn opened_at(connection: &Connection) -> u16 {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        for item in connection.take_happened() {
            if let Happened::Event(Event::Opened(local), _) = item {
                return local.port();
            }
        }
        assert!(Instant::now() < until, "the socket opens within 10 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Specification 49 §6 item 2, worked by hand: the socket keeps the datagrams its block has not
/// taken until they hold 64 KiB, 65,536 bytes, or number 4,096, and then reads no more. Datagrams of
/// 8,000 bytes: 8 of them hold 64,000 bytes, below the bound, so the 9th is read too, and 9 hold
/// 72,000 bytes, which is past it. The socket then reads no more of the 40 that the test sends,
/// though the operating system holds more of them, and reads on as the block takes datagrams.
///
/// Catches a socket that reads whatever the operating system holds, so that a block that takes none
/// has every datagram in memory; a bound that stops it after 8 datagrams or lets it read a 10th; a
/// socket that does not read on once the block takes a datagram; and a datagram that arrives cut,
/// merged with another, out of order or from another port than the test socket's.
#[test]
fn a_socket_reads_no_more_once_64_kib_wait_for_its_block_and_reads_on_as_the_block_takes_them() {
    const LENGTH: usize = 8_000;
    let peer = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
    let peer_port = peer.local_addr().expect("its address").port();
    let entry: ConnectEntry = format!("127.0.0.1:{peer_port}").parse().expect("an entry");
    let allow = Arc::new(AllowList::default());
    allow.set(SocketAllowList::new(vec![entry], Vec::new()));
    let mut network = Network::default();
    let timing = Timing {
        timeout: Duration::from_secs(2),
        timeout_text: "T#2s".to_string(),
        retry: Duration::from_millis(100),
        keep_alive: None,
    };
    // `LocalPort` 0: the network chooses the port, which the `connected` event gives.
    let connection = Connection::socket(&mut network, "127.0.0.1", 0, timing, &allow);
    let port = opened_at(&connection);

    for number in 0..40u16 {
        let mut datagram = vec![0u8; LENGTH];
        datagram[..2].copy_from_slice(&number.to_be_bytes());
        peer.send_to(&datagram, ("127.0.0.1", port))
            .expect("the test's datagram");
    }
    let until = Instant::now() + Duration::from_secs(10);
    while held(&connection) != (9, 9 * LENGTH) {
        assert!(
            Instant::now() < until,
            "9 datagrams within 10 s, not {:?}",
            held(&connection)
        );
        // A scan takes what the socket did, so that only the datagrams wait for the block.
        let _ = connection.take_happened();
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..60 {
        let _ = connection.take_happened();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        held(&connection),
        (9, 9 * LENGTH),
        "no datagram is read while the block has taken none"
    );

    let mut numbers = Vec::new();
    let mut quiet_since = Instant::now();
    while quiet_since.elapsed() < Duration::from_millis(500) {
        let _ = connection.take_happened();
        let took = connection.receive_datagram(|datagram| {
            assert_eq!(datagram.data.len(), LENGTH, "a datagram arrives whole");
            assert_eq!(datagram.from.port(), peer_port, "from the test's socket");
            numbers.push(u16::from_be_bytes([datagram.data[0], datagram.data[1]]));
            true
        });
        if took {
            quiet_since = Instant::now();
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(
        numbers.len() > 9 && numbers.len() <= 40,
        "the socket read on as the block took datagrams: {numbers:?}"
    );
    assert!(
        numbers.windows(2).all(|pair| pair[0] < pair[1]) && numbers[0] == 0,
        "in the order they were sent, from the first: {numbers:?}"
    );
    assert_eq!(
        held(&connection),
        (0, 0),
        "the block took what the socket held"
    );
}
