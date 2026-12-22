//! A block's query to the name servers across its attempts (specification 49 §4 item 1), the
//! options a connection carries (§4 item 4, §8 item 6), its attempts while what it did waits for
//! the scan (§8 item 3), and its attempts beside its block's diagnosis (§8 item 4).

use std::io::{ErrorKind, Write};
use std::net::{SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};

use super::{
    next_part, AllowList, Answer, Connection, Happened, Lookup, Network, Sending, Timing, Turn,
    CHUNK,
};
#[cfg(target_os = "linux")]
use crate::value::Duration as PlcTime;

/// A query that counts itself in `asked` and answers `address`: once `answer` fires, or at once
/// without one.
fn query(
    asked: &Arc<AtomicUsize>,
    answer: Option<oneshot::Receiver<()>>,
    address: &str,
) -> impl FnOnce() -> JoinHandle<Answer> {
    let asked = Arc::clone(asked);
    let address: SocketAddr = address.parse().expect("an address");
    move || {
        asked.fetch_add(1, Ordering::SeqCst);
        tokio::spawn(async move {
            if let Some(answer) = answer {
                let _ = answer.await;
            }
            Ok(vec![address])
        })
    }
}

/// `milliseconds` from now.
fn within(milliseconds: u64) -> Option<Instant> {
    Some(Instant::now() + Duration::from_millis(milliseconds))
}

/// What an attempt took: the addresses of its answer, or none when its time ran out.
fn took(answer: Option<Answer>) -> Option<Vec<SocketAddr>> {
    answer.map(|answer| answer.expect("an answer"))
}

/// Specification 49 §4 item 1, worked by hand: attempts 1 and 2, of 20 ms each, end without an
/// answer while the first query goes unanswered, and ask 1 query between them; attempt 3, during
/// which that query's answer 192.0.2.7 comes, takes it, still 1 query; attempt 4 asks a 2nd and
/// takes its 192.0.2.9. Attempt 5's query is answered only after the attempt failed, so attempt 6
/// does not use that answer, 192.0.2.10, and asks a 4th, which answers 192.0.2.11.
///
/// Catches an attempt that asks again while the block's query is unanswered, so that name servers
/// that do not answer gather a query and a thread for each attempt; an attempt that ignores the
/// answer to the query it waits for; and a late answer taken by a later attempt.
#[test]
fn a_block_asks_the_name_servers_one_query_at_a_time() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let asked = Arc::new(AtomicUsize::new(0));
        let mut lookup = Lookup::default();

        let (answer, unanswered) = oneshot::channel();
        let first = query(&asked, Some(unanswered), "192.0.2.7:2000");
        assert_eq!(
            took(lookup.answer("pump.example", within(20), first).await),
            None,
            "attempt 1"
        );
        let again = query(&asked, None, "192.0.2.8:2000");
        assert_eq!(
            took(lookup.answer("pump.example", within(20), again).await),
            None,
            "attempt 2"
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1, "queries after attempt 2");

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let _ = answer.send(());
        });
        let again = query(&asked, None, "192.0.2.8:2000");
        let first_answer = vec!["192.0.2.7:2000".parse().expect("an address")];
        assert_eq!(
            took(lookup.answer("pump.example", within(2_000), again).await),
            Some(first_answer)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1, "queries after attempt 3");

        let next = query(&asked, None, "192.0.2.9:2000");
        let next_answer = vec!["192.0.2.9:2000".parse().expect("an address")];
        assert_eq!(
            took(lookup.answer("pump.example", within(2_000), next).await),
            Some(next_answer)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 2, "queries after attempt 4");

        let (answer, unanswered) = oneshot::channel();
        let late = query(&asked, Some(unanswered), "192.0.2.10:2000");
        assert_eq!(
            took(lookup.answer("pump.example", within(20), late).await),
            None,
            "attempt 5"
        );
        answer.send(()).expect("the query waits");
        tokio::time::sleep(Duration::from_millis(20)).await;
        let fresh = query(&asked, None, "192.0.2.11:2000");
        let fresh_answer = vec!["192.0.2.11:2000".parse().expect("an address")];
        assert_eq!(
            took(lookup.answer("pump.example", within(2_000), fresh).await),
            Some(fresh_answer)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 4, "queries after attempt 6");
    });
}

/// Specification 49 §6 item 3, worked by hand: a UDP socket sends to `pump.example`, whose query
/// goes unanswered, and then to `valve.example`. The second send asks nothing while the first
/// query is unanswered, so its 20 ms pass with 1 query. The third, to `valve.example` again, sees
/// that query's answer 192.0.2.7 come after 20 ms, does not take it, asks its own, the 2nd, and
/// takes 192.0.2.9.
///
/// Catches a send that takes the answer for the host of an earlier one, so that its bytes go to
/// another machine, and one that asks beside an unanswered query.
#[test]
fn a_name_never_takes_the_answer_for_another_name() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let asked = Arc::new(AtomicUsize::new(0));
        let mut lookup = Lookup::default();

        let (answer, unanswered) = oneshot::channel();
        let pump = query(&asked, Some(unanswered), "192.0.2.7:2000");
        assert_eq!(
            took(lookup.answer("pump.example", within(20), pump).await),
            None,
            "the first name"
        );
        let valve = query(&asked, None, "192.0.2.9:2000");
        assert_eq!(
            took(lookup.answer("valve.example", within(20), valve).await),
            None,
            "the second name, behind the first one's query"
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1, "queries at a time");

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let _ = answer.send(());
        });
        let valve = query(&asked, None, "192.0.2.9:2000");
        let own_answer = vec!["192.0.2.9:2000".parse().expect("an address")];
        assert_eq!(
            took(lookup.answer("valve.example", within(2_000), valve).await),
            Some(own_answer)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 2, "queries in all");
    });
}

/// Specification 49 §8 item 6 and §12 item 2, worked by hand: the default `KeepAlive`, T#30s,
/// gives a connection the keep-alive with 30 s idle, 5 s between probes and 3 probes, and 45 s for
/// bytes its peer has not acknowledged (`TCP_USER_TIMEOUT`); T#1500ms, rounded up to 2 s, gives
/// 2 s idle and 17 s; T#0s no keep-alive and 45 s. Each connection sends at once (`TCP_NODELAY`,
/// §4 item 4). Read back from the operating system.
///
/// Catches a connection left with the system's own keep-alive (two hours idle, or none) or without
/// a limit, a limit counted without the probes' 15 s, probes sent at T#0s, and a time not rounded
/// up to whole seconds.
#[cfg(target_os = "linux")]
#[test]
fn a_connection_carries_the_keep_alive_and_the_limit_its_block_gives() {
    use socket2::SockRef;

    use super::super::{timing, Times};
    use super::connect;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .expect("a runtime");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener");
    let port = listener.local_addr().expect("its address").port();
    let entry: ConnectEntry = format!("127.0.0.1:{port}").parse().expect("an entry");
    let allow = SocketAllowList::new(vec![entry], Vec::new());
    for (keep_alive, idle) in [(30_000, Some(30)), (1_500, Some(2)), (0, None)] {
        let timing = timing(Times {
            timeout: PlcTime::from_millis(5_000),
            retry: PlcTime::from_millis(5_000),
            keep_alive: PlcTime::from_millis(keep_alive),
        });
        let (stream, reached) = runtime
            .block_on(connect(
                "127.0.0.1",
                port,
                &timing,
                &allow,
                &mut Lookup::default(),
            ))
            .expect("connected");
        assert_eq!(reached.to_string(), format!("127.0.0.1:{port}"));
        let socket = SockRef::from(&stream);
        let what = format!("KeepAlive {keep_alive} ms");
        assert!(socket.tcp_nodelay().expect("TCP_NODELAY"), "{what}");
        let limit = socket.tcp_user_timeout().expect("TCP_USER_TIMEOUT");
        match idle {
            Some(idle) => {
                assert!(socket.keepalive().expect("SO_KEEPALIVE"), "{what}");
                assert_eq!(
                    (
                        socket.tcp_keepalive_time().expect("TCP_KEEPIDLE"),
                        socket.tcp_keepalive_interval().expect("TCP_KEEPINTVL"),
                        socket.tcp_keepalive_retries().expect("TCP_KEEPCNT"),
                        limit,
                    ),
                    (
                        Duration::from_secs(idle),
                        Duration::from_secs(5),
                        3,
                        Some(Duration::from_secs(idle + 15)),
                    ),
                    "{what}"
                );
            }
            None => {
                assert!(!socket.keepalive().expect("SO_KEEPALIVE"), "{what}");
                assert_eq!(limit, Some(Duration::from_secs(45)), "{what}");
            }
        }
    }
}

#[test]
fn a_write_hands_the_network_at_most_a_chunk_of_a_send() {
    // Specification 49 §4 item 4: the runtime hands a send to the network at most 16 KiB at a
    // time, so that `Busy` follows what the network has taken on every system. Worked by hand: a
    // send of 40 KiB goes as 16 KiB, 16 KiB and the 8 KiB that remain, each part from the first
    // byte not yet sent. Catches the whole rest handed over at once (40 KiB, as Windows took it),
    // and a part that starts elsewhere (the bytes repeat every 251, which 16 KiB is no multiple
    // of).
    let mut send = Sending {
        id: 1,
        bytes: (0..=250u8).cycle().take(40 * 1024).collect(),
        sent: 0,
    };
    assert_eq!(CHUNK, 16 * 1024);
    for length in [16 * 1024, 16 * 1024, 8 * 1024] {
        let start = send.sent;
        assert_eq!(next_part(&send), &send.bytes[start..start + length]);
        send.sent += length;
    }
}

/// A peer on this computer that sends each connection its reply and closes it, counting them,
/// until it is dropped.
struct Peer {
    port: u16,
    served: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl Peer {
    fn replying(reply: Vec<u8>) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener");
        listener
            .set_nonblocking(true)
            .expect("a listener that does not block");
        let port = listener.local_addr().expect("its address").port();
        let served = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (count, stopped) = (Arc::clone(&served), Arc::clone(&stop));
        std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).expect("a blocking stream");
                        stream.write_all(&reply).expect("the reply goes");
                        count.fetch_add(1, Ordering::SeqCst);
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(1)),
                }
            }
        });
        Self { port, served, stop }
    }

    fn served(&self) -> usize {
        self.served.load(Ordering::SeqCst)
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Specification 49 §8 item 3, worked by hand: a block's traffic keeps 64 KiB of bytes on a
/// computer. A peer sends each connection 16 KiB and closes it, and the block tries again after
/// 10 ms. While no scan takes what the connection did, as while the debugger holds the program, 4
/// connections bring 64 KiB, so the connection makes no 5th attempt; what waits is the 4
/// connections, each opened, its 16 KiB and its end, in order. Once the scan takes them, the
/// connection makes its 5th attempt.
///
/// Catches a connection that goes on reconnecting while nothing takes what it did, so that what
/// waits grows without end (each new connection drops what the block has not taken, not what
/// waits for the scan); one that stops at more or fewer bytes than the traffic keeps; and one
/// that makes no attempt again once the scan took them.
#[test]
fn a_connection_whose_waiting_traffic_is_full_makes_no_attempt_until_the_scan_takes_it() {
    const REPLY: usize = 16 * 1024;
    let peer = Peer::replying(vec![0x5a; REPLY]);
    let entry: ConnectEntry = format!("127.0.0.1:{}", peer.port)
        .parse()
        .expect("an entry");
    let allow = Arc::new(AllowList::default());
    allow.set(SocketAllowList::new(vec![entry], Vec::new()));
    let mut network = Network::default();
    let timing = Timing {
        timeout: Duration::from_secs(2),
        timeout_text: "T#2s".to_string(),
        retry: Duration::from_millis(10),
        keep_alive: Some(Duration::from_secs(30)),
    };
    let turn = Arc::default();
    let connection = Connection::open(&mut network, "127.0.0.1", peer.port, timing, &allow, &turn);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while peer.served() < 4 {
        assert!(std::time::Instant::now() < deadline, "4 connections");
        std::thread::sleep(Duration::from_millis(5));
    }
    // 30 times the block's `RetryTime`, in which a connection that went on would connect again.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(peer.served(), 4, "no 5th connection while 64 KiB wait");

    let happened = connection.take_happened(u64::MAX);
    let mut shape = String::new();
    for item in &happened {
        let letter = match item {
            Happened::Event(Event::Connected(_), _) => 'c',
            Happened::Bytes(..) => 'b',
            Happened::Event(Event::Ended(..), _) => 'e',
            other => panic!("only openings, bytes and ends: {other:?}"),
        };
        // The 16 KiB of one connection may come in several reads.
        if !(letter == 'b' && shape.ends_with('b')) {
            shape.push(letter);
        }
    }
    assert_eq!(shape, "cbecbecbecbe");
    assert_eq!(
        happened.iter().map(Happened::byte_count).sum::<usize>(),
        4 * REPLY
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while peer.served() < 5 {
        assert!(
            std::time::Instant::now() < deadline,
            "the 5th connection once the scan took them"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A listener of this computer that the test accepts from, and the address and port it has.
fn listener() -> (TcpListener, SocketAddrV4) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a listener");
    listener
        .set_nonblocking(true)
        .expect("a listener that does not block");
    match listener.local_addr().expect("its address") {
        SocketAddr::V4(address) => (listener, address),
        SocketAddr::V6(address) => panic!("an IPv4 address, not {address}"),
    }
}

/// The connection that reached `listener`, once one did within 10 s.
fn accepted(listener: &TcpListener) -> TcpStream {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        match listener.accept() {
            Ok((stream, _)) => return stream,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                assert!(std::time::Instant::now() < deadline, "a connection came");
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("the listener failed: {error}"),
        }
    }
}

/// The open connection the block's next diagnosis finds, once `found` holds of it, within 10 s.
fn diagnosed_until(
    turn: &Turn,
    found: impl Fn(Option<SocketAddrV4>) -> bool,
) -> Option<SocketAddrV4> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let open = turn.test().open().map(|(reached, _)| reached);
        if found(open) || std::time::Instant::now() >= deadline {
            return open;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Specification 49 §8 item 4, on a listener of this computer: while the block's diagnosis runs,
/// its connection makes no attempt, so that nothing waits to be accepted within 30 times its
/// `RetryTime`; once the diagnosis ends, the connection connects, and the block's next diagnosis
/// finds it open at the listener's address, until the scan closes it.
///
/// Catches a connection that attempts beside its block's diagnosis, whose test connection a
/// device that serves one connection at a time could refuse, or answer by dropping the block's;
/// an open connection that a diagnosis does not see, which it would test beside; and a closed one
/// that it still sees.
#[test]
fn a_connection_attempts_outside_its_blocks_diagnosis_which_sees_it_open() {
    let (listener, address) = listener();
    let entry: ConnectEntry = address.to_string().parse().expect("an entry");
    let allow = Arc::new(AllowList::default());
    allow.set(SocketAllowList::new(vec![entry], Vec::new()));
    let mut network = Network::default();
    let timing = Timing {
        timeout: Duration::from_secs(2),
        timeout_text: "T#2s".to_string(),
        retry: Duration::from_millis(10),
        keep_alive: None,
    };
    let turn = Arc::new(Turn::default());
    let testing = turn.test();
    let connection = Connection::open(
        &mut network,
        "127.0.0.1",
        address.port(),
        timing,
        &allow,
        &turn,
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        listener.accept().map(|_| ()).map_err(|error| error.kind()),
        Err(ErrorKind::WouldBlock),
        "no attempt while the diagnosis runs"
    );
    drop(testing);
    let _held = accepted(&listener);
    assert_eq!(
        diagnosed_until(&turn, |open| open.is_some()),
        Some(address),
        "the diagnosis finds the connection open"
    );
    drop(connection);
    assert_eq!(
        diagnosed_until(&turn, |open| open.is_none()),
        None,
        "the closed connection is not open"
    );
}
