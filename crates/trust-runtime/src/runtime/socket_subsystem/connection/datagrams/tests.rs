//! A UDP socket against a socket of this computer (specification 49 §6 items 2 and 3): the
//! datagrams it keeps for its block, the bound at which it reads no more, how it reads on, and the
//! senders it answers. The numbers hold for the Linux kernel's receive buffer, which keeps more than
//! nine datagrams of 8,000 bytes.

use std::net::UdpSocket;
use std::sync::Arc;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry, SocketAllowList};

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
        for item in connection.take_happened(u64::MAX) {
            if let Happened::Event(Event::Opened(local), _) = item {
                return local.port();
            }
        }
        assert!(Instant::now() < until, "the socket opens within 10 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The socket's times: an answer within 2 s, and `RetryTime` 100 ms.
fn timing() -> Timing {
    Timing {
        timeout: Duration::from_secs(2),
        timeout_text: "T#2s".to_string(),
        retry: Duration::from_millis(100),
        keep_alive: None,
    }
}

/// The lists that allow a socket on `port` of 127.0.0.1 and name no destination.
fn listening(port: u16) -> SocketAllowList {
    let entry: ListenEntry = format!("127.0.0.1:{port}").parse().expect("an entry");
    SocketAllowList::new(Vec::new(), vec![entry])
}

/// Takes what the connection did, as a scan does, until its socket opened or its first opening
/// failed: the port it receives on, or the failure's cause.
fn opening(connection: &Connection) -> Result<u16, Cause> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        for item in connection.take_happened(u64::MAX) {
            match item {
                Happened::Event(Event::Opened(local), _) => return Ok(local.port()),
                Happened::Event(Event::Failed(failure), _) => return Err(failure.cause()),
                _ => {}
            }
        }
        assert!(
            Instant::now() < until,
            "the socket opens or fails within 10 s"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Takes what the connection did, as a scan does, until its open socket ended: the cause.
fn ended(connection: &Connection) -> Cause {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        for item in connection.take_happened(u64::MAX) {
            if let Happened::Event(Event::Ended(failure, _), _) = item {
                return failure.cause();
            }
        }
        assert!(Instant::now() < until, "the socket ends within 10 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Takes what the connection did and the next datagram, as a scan does, until a datagram came.
fn took_one(connection: &Connection) {
    let until = Instant::now() + Duration::from_secs(10);
    while !connection.receive_datagram(|_| true) {
        assert!(Instant::now() < until, "a datagram within 10 s");
        let _ = connection.take_happened(u64::MAX);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A socket on a port of 127.0.0.1 that `allow` lists, as a block with that `LocalPort` opens it:
/// the socket and its port.
fn socket_on_a_listed_port(network: &mut Network, allow: &Arc<AllowList>) -> (Connection, u16) {
    for _ in 0..10 {
        // A port that another program takes before the socket opens fails with PortInUse.
        // port-retry-ok: the loop then tries another port.
        let port = UdpSocket::bind(("127.0.0.1", 0))
            .and_then(|probe| probe.local_addr())
            .expect("a free port")
            .port();
        allow.set(listening(port));
        let connection = Connection::socket(network, "127.0.0.1", port, timing(), allow);
        match opening(&connection) {
            Ok(opened) => {
                assert_eq!(opened, port, "the socket receives on its LocalPort");
                return (connection, port);
            }
            Err(cause) => {
                assert_eq!(cause, Cause::PortInUse, "only a taken port is tried again");
                let _ = connection.close();
            }
        }
    }
    panic!("a free port within 10 tries");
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
    // `LocalPort` 0: the network chooses the port, which the `connected` event gives.
    let connection = Connection::socket(&mut network, "127.0.0.1", 0, timing(), &allow);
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
        let _ = connection.take_happened(u64::MAX);
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..60 {
        let _ = connection.take_happened(u64::MAX);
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
        let _ = connection.take_happened(u64::MAX);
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

/// Specification 49 §6 item 3: a socket forgets the senders it keeps when it closes. A socket on a
/// port that `listen` allows takes a datagram from the test's socket, whose port no entry of
/// `connect` names, and answers it. A list that no longer allows the socket's port closes it (§6
/// item 1), and the closed socket answers no one. Once the list allows the port again, the socket
/// opens again `RetryTime` later, and it answers the test's socket only after that sent again.
///
/// Catches a socket that keeps its senders after it closed for an error of its own, so that its
/// next opening answers a host that sent to the one before, and a closed socket that the diagnosis
/// shows as answering one.
#[test]
fn a_socket_forgets_its_senders_when_it_closes() {
    let peer = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
    let peer_port = peer.local_addr().expect("its address").port();
    let allow = Arc::new(AllowList::default());
    let mut network = Network::default();
    let (connection, port) = socket_on_a_listed_port(&mut network, &allow);

    peer.send_to(b"L", ("127.0.0.1", port))
        .expect("the test's datagram");
    took_one(&connection);
    assert!(
        connection.answers("127.0.0.1", peer_port),
        "the sender of a datagram that the socket took"
    );

    allow.set(SocketAllowList::default());
    assert_eq!(ended(&connection), Cause::NotAllowed, "the list closed it");
    assert!(
        !connection.answers("127.0.0.1", peer_port),
        "a closed socket answers no one"
    );

    allow.set(listening(port));
    assert_eq!(opened_at(&connection), port, "opened again on its port");
    assert!(
        !connection.answers("127.0.0.1", peer_port),
        "an opening answers no sender of the one before"
    );
    peer.send_to(b"L", ("127.0.0.1", port))
        .expect("the test's datagram");
    took_one(&connection);
    assert!(
        connection.answers("127.0.0.1", peer_port),
        "the sender of a datagram that this opening took"
    );
}

/// Specification 49 §6 item 2 keeps unread datagrams only until the socket opens again.
/// Catches dropping one on close and keeping it on reopening.
#[test]
fn an_unread_datagram_waits_until_the_socket_opens_again() {
    let peer = UdpSocket::bind(("127.0.0.1", 0)).expect("a sender");
    let allow = Arc::new(AllowList::default());
    let mut network = Network::default();
    let (connection, port) = socket_on_a_listed_port(&mut network, &allow);
    peer.send_to(b"old", ("127.0.0.1", port))
        .expect("a datagram");
    let deadline = Instant::now() + Duration::from_secs(5);
    while held(&connection) != (1, 3) {
        assert!(Instant::now() < deadline, "the datagram arrives");
        std::thread::yield_now();
    }
    allow.set(SocketAllowList::default());
    assert_eq!(ended(&connection), Cause::NotAllowed);
    assert_eq!(held(&connection), (1, 3));
    allow.set(listening(port));
    assert_eq!(opened_at(&connection), port);
    assert_eq!(held(&connection), (0, 0));
    assert!(!connection.receive_datagram(|_| true));
}

/// Specification 49 §6 item 1 with §4 items 2 to 4: a list that no longer allows the socket's port
/// closes it, and once the list allows the port again the socket opens again and takes the datagram
/// `hi`, before a scan has seen any of it. A send that the scan then hands over was for the socket
/// that closed: the one that is open takes nothing of it, and gives its datagram only once a scan
/// has seen it open. The send that comes after that is the first one that arrives.
///
/// Catches a socket that sends what the program asked of the one before it, which the program is
/// told has failed, and a datagram that shows before the socket that received it.
#[test]
fn a_socket_that_opened_since_the_last_scan_takes_no_send_and_gives_no_datagram() {
    let peer = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let peer_port = peer.local_addr().expect("its address").port();
    let allow = Arc::new(AllowList::default());
    let mut network = Network::default();
    let (connection, port) = socket_on_a_listed_port(&mut network, &allow);
    let until = |what: &str, done: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "{what} within 10 s");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let open = || connection.shared.lock().open;

    allow.set(SocketAllowList::default());
    until("the list closes the socket", &|| !open());
    allow.set(listening(port));
    until("the socket opens again", &open);
    peer.send_to(b"hi", ("127.0.0.1", port))
        .expect("the test's datagram");
    until("the datagram arrives", &|| held(&connection) == (1, 2));

    let to_peer = |id, bytes: &[u8]| {
        connection.send_to(id, bytes.to_vec(), "127.0.0.1".to_string(), peer_port);
    };
    to_peer(0, b"old");
    assert!(!connection.receive_datagram(|_| true));
    let _ = connection.take_happened(u64::MAX);
    assert!(connection.receive_datagram(|datagram| datagram.data == b"hi"));
    to_peer(1, b"new");
    let mut arrived = [0; 8];
    let count = peer.recv(&mut arrived).expect("a datagram within 10 s");
    assert_eq!(&arrived[..count], b"new");
}
