//! The session against a CPU stand-in on 127.0.0.1 that answers as an S7-300 and an S7-1500 do
//! (specification 51 §13 item 3), error answers included. Each test names the wrong behaviour it
//! would catch.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Instant;

use trust_s7::{Area, Cause};

use super::super::config::parse_s7_toml;
use super::super::fake::{Behaviour, FakeCpu, Iso, Seen, DATA_BLOCK, FLAGS, INPUTS, OUTPUTS};
use super::*;

/// The connection to `port` on 127.0.0.1, with `extra` lines after its keys; slot 1 and a
/// `timeout_ms` of 500 unless `extra` gives its own.
fn connection(port: u16, extra: &str) -> S7Connection {
    let mut text = format!(
        "[[connections]]\nname = \"cpu\"\nhost = \"127.0.0.1\"\nport = {port}\nretry_ms = 100\n{extra}"
    );
    for (key, default) in [("slot", "slot = 1\n"), ("timeout_ms", "timeout_ms = 500\n")] {
        if !extra.contains(key) {
            text.push_str(default);
        }
    }
    parse_s7_toml(&text).unwrap().connections.remove(0)
}

fn allow(port: u16) -> SocketAllowList {
    SocketAllowList::new(vec![format!("127.0.0.1:{port}").parse().unwrap()], vec![])
}

fn open(connection: &S7Connection) -> Result<(Session, Vec<Piece>), Interrupt> {
    let mut pieces = Vec::new();
    let stop = Arc::new(AtomicBool::new(false));
    Session::open(
        connection,
        &allow(connection.port),
        &mut Lookup::default(),
        &stop,
        &mut pieces,
    )
    .map(|session| (session, pieces))
}

fn failure(result: Result<(Session, Vec<Piece>), Interrupt>) -> Failure {
    match result {
        Err(Interrupt::Failed(failure)) => failure,
        Err(Interrupt::Closing) => panic!("the attempt was closed"),
        Ok(_) => panic!("the attempt opened"),
    }
}

/// An S7-300 stand-in takes a PDU of 240 though 960 is asked, and rack 0, slot 2 name its CPU with
/// the TSAPs `01 00` and `01 02` (§10 item 3). The four packets of the opening are 22, 22, 25 and
/// 27 bytes (§10 items 2 and 5), 47 out and 49 in. Catches TSAPs of rack and slot swapped, a PDU
/// size taken as asked instead of as answered, and an opening that is not counted.
#[test]
fn opening_asks_for_the_cpus_tsaps_and_takes_the_pdu_it_answers() {
    let cpu = FakeCpu::start(Behaviour {
        pdu: 240,
        ..Behaviour::default()
    });
    let connection = connection(cpu.port(), "rack = 0\nslot = 2\n");
    let (session, pieces) = open(&connection).unwrap();
    assert_eq!(session.pdu_size(), 240);
    assert_eq!(
        cpu.seen(),
        [
            Seen::Connect {
                local: 0x0100,
                remote: 0x0102
            },
            Seen::Setup { pdu: 960 }
        ]
    );
    let sizes: Vec<(Direction, usize)> = pieces
        .iter()
        .map(|piece| (piece.direction, piece.bytes.len()))
        .collect();
    assert_eq!(
        sizes,
        [
            (Direction::Out, 22),
            (Direction::In, 22),
            (Direction::Out, 25),
            (Direction::In, 27)
        ]
    );
    let (local, peer) = session.ends();
    assert_eq!(peer.port(), cpu.port());
    assert_ne!(local.port(), 0);
}

/// A read returns each item's bytes, bits among them, in every area of §4 item 3: data block 10,
/// flags, inputs and outputs, in one request. Catches an area code of the wrong area, a bit read as a
/// byte, and a fill byte between odd items that shifts the items after it.
#[test]
fn a_read_returns_each_item_of_each_area() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(
        DATA_BLOCK,
        10,
        &[0, 0, 0, 0, 0x42, 0xC8, 0x00, 0x00, 7, 8, 9],
    );
    cpu.set(FLAGS, 0, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0b0000_1000, 0x55]);
    cpu.set(INPUTS, 0, &[0xA1, 0xA2]);
    cpu.set(OUTPUTS, 0, &[0xB1, 0xB2]);
    let (mut session, _) = open(&connection(cpu.port(), "")).unwrap();
    let items = [
        Item::bytes(Area::DataBlock(10), 4, 4),
        Item::bit(Area::Flags, 10, 3),
        Item::bytes(Area::DataBlock(10), 8, 3),
        Item::bytes(Area::Inputs, 1, 1),
        Item::bytes(Area::Outputs, 0, 2),
        Item::bit(Area::Flags, 10, 2),
    ];
    let answers = session.read(&items).unwrap();
    assert_eq!(
        answers,
        [
            Ok(vec![0x42, 0xC8, 0, 0]),
            Ok(vec![1]),
            Ok(vec![7, 8, 9]),
            Ok(vec![0xA2]),
            Ok(vec![0xB1, 0xB2]),
            Ok(vec![0]),
        ]
    );
    assert_eq!(
        cpu.seen()[2],
        Seen::Read(vec![
            (DATA_BLOCK, 10, 32, 4),
            (FLAGS, 0, 83, 1),
            (DATA_BLOCK, 10, 64, 3),
            (INPUTS, 0, 8, 1),
            (OUTPUTS, 0, 0, 2),
            (FLAGS, 0, 82, 1),
        ])
    );
}

/// A missing data block and an address past a data block's end are refused item by item, with
/// return codes 0x0A and 0x05, and the other items of the request are answered (§7 item 2). Catches
/// an item error that fails the whole request, and codes read at the wrong item.
#[test]
fn an_item_error_leaves_the_other_items_answered() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &[1, 2, 3, 4]);
    let (mut session, _) = open(&connection(cpu.port(), "")).unwrap();
    let answers = session
        .read(&[
            Item::bytes(Area::DataBlock(99), 0, 2),
            Item::bytes(Area::DataBlock(10), 0, 2),
            Item::bytes(Area::DataBlock(10), 3, 4),
        ])
        .unwrap();
    assert_eq!(answers, [Err(0x0A), Ok(vec![1, 2]), Err(0x05)]);
}

/// A write is stored by the CPU, a bit too, and each item answers its own code: success `0xFF`, a
/// missing data block 0x0A. Catches data written at the wrong offset, a bit write that clears its
/// neighbours, and a fill byte that shifts the second item's data.
#[test]
fn a_write_is_stored_item_by_item() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &[0; 12]);
    cpu.set(FLAGS, 0, &[0, 0b0000_0100]);
    let (mut session, _) = open(&connection(cpu.port(), "")).unwrap();
    let real = [0x40, 0xA0, 0x00, 0x00];
    let codes = session
        .write(&[
            (Item::bytes(Area::DataBlock(10), 8, 4), &real[..]),
            (Item::bit(Area::Flags, 1, 0), &[1]),
            (Item::bytes(Area::DataBlock(10), 0, 3), &[7, 8, 9]),
            (Item::bytes(Area::DataBlock(77), 0, 1), &[1]),
        ])
        .unwrap();
    assert_eq!(codes, [Ok(()), Ok(()), Ok(()), Err(0x0A)]);
    assert_eq!(
        cpu.get(DATA_BLOCK, 10),
        [7, 8, 9, 0, 0, 0, 0, 0, 0x40, 0xA0, 0, 0]
    );
    assert_eq!(cpu.get(FLAGS, 0), [0, 0b0000_0101]);
}

/// A CPU that refuses the ISO connection, with a disconnect request or by closing the TCP
/// connection as one without a free connection does, is `ConnectionRejected`, naming the host and
/// the rack and slot (§7). Catches a refusal reported as a lost connection.
#[test]
fn a_refused_iso_connection_is_connection_rejected() {
    for iso in [Iso::Refuse, Iso::Close] {
        let cpu = FakeCpu::start(Behaviour {
            iso,
            ..Behaviour::default()
        });
        let failure = failure(open(&connection(cpu.port(), "rack = 0\nslot = 2\n")));
        assert_eq!(failure.cause(), Cause::ConnectionRejected, "{iso:?}");
        assert_eq!(
            failure.text(),
            "127.0.0.1 refused the S7 connection to rack 0, slot 2"
        );
    }
}

/// A connection by TSAPs words its refusal with them (§7, `ConnectionRejected`).
#[test]
fn a_refusal_of_tsaps_names_them() {
    let cpu = FakeCpu::start(Behaviour {
        iso: Iso::Refuse,
        ..Behaviour::default()
    });
    let text = format!(
        "[[connections]]\nname = \"logo\"\nhost = \"127.0.0.1\"\nport = {}\nlocal_tsap = 0x0100\nremote_tsap = 0x0200\ntimeout_ms = 500\n",
        cpu.port()
    );
    let connection = parse_s7_toml(&text).unwrap().connections.remove(0);
    let failure = failure(open(&connection));
    assert_eq!(
        failure.text(),
        "127.0.0.1 refused the S7 connection to TSAP 0x0100/0x0200"
    );
    assert_eq!(
        cpu.seen(),
        [Seen::Connect {
            local: 0x0100,
            remote: 0x0200
        }]
    );
}

/// An S7-1200 or S7-1500 refuses every read and write as a whole, with error 0x8104, while PUT/GET
/// communication is not permitted; the connection stays open and works once it is permitted.
/// Catches a refusal that ends the connection, and one worded as a bad answer.
#[test]
fn a_request_refused_as_a_whole_leaves_the_connection_open() {
    let cpu = FakeCpu::start(Behaviour {
        header_error: Some((0x81, 0x04)),
        ..Behaviour::default()
    });
    cpu.set(DATA_BLOCK, 10, &[1, 2, 3, 4]);
    let (mut session, _) = open(&connection(cpu.port(), "")).unwrap();
    let item = [Item::bytes(Area::DataBlock(10), 0, 2)];
    let Err(SessionError::Refused(failure)) = session.read(&item) else {
        panic!("the read was not refused");
    };
    assert_eq!(failure.cause(), Cause::NotPermitted);
    assert!(
        failure
            .text()
            .starts_with("127.0.0.1 refused the request: function not available (error 0x8104)"),
        "{}",
        failure.text()
    );
    let Err(SessionError::Refused(_)) = session.write(&[(item[0], &[9, 9][..])]) else {
        panic!("the write was not refused");
    };
    cpu.behave(|behaviour| behaviour.header_error = None);
    assert_eq!(session.read(&item).unwrap(), [Ok(vec![1, 2])]);
}

/// A request that the CPU does not answer within `timeout_ms` fails with `NoAnswer`, naming the
/// request's number: the setup was 1, so the first read is 2 (§10 item 4). It ends the connection
/// (§8 item 2, `closed`), and takes about the timeout, not much more. Catches a wait that never
/// ends and a request number not counted.
#[test]
fn an_unanswered_request_ends_with_no_answer_after_the_timeout() {
    let cpu = FakeCpu::start(Behaviour::default());
    let (mut session, _) = open(&connection(cpu.port(), "timeout_ms = 300\n")).unwrap();
    cpu.behave(|behaviour| behaviour.silent = true);
    let started = Instant::now();
    let Err(SessionError::Ended(failure)) = session.read(&[Item::bytes(Area::Flags, 0, 1)]) else {
        panic!("the read ended no connection");
    };
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(280) && waited < Duration::from_secs(3),
        "{waited:?}"
    );
    assert_eq!(failure.cause(), Cause::NoAnswer);
    assert_eq!(
        failure.text(),
        format!(
            "no answer to request 2 from 127.0.0.1:{} within T#300ms",
            cpu.port()
        )
    );
}

/// A CPU that closes the connection after an answer is found at the next request: the end of the
/// stream is `ClosedByPeer` and a reset `ConnectionLost`, whichever the operating system gives for
/// a send to a connection the peer closed.
#[test]
fn a_cpu_that_closes_the_connection_ends_the_next_request() {
    let cpu = FakeCpu::start(Behaviour {
        close_after: Some(1),
        ..Behaviour::default()
    });
    cpu.set(FLAGS, 0, &[1, 2]);
    let (mut session, _) = open(&connection(cpu.port(), "")).unwrap();
    let item = [Item::bytes(Area::Flags, 0, 1)];
    session.read(&item).unwrap();
    let Err(SessionError::Ended(failure)) = session.read(&item) else {
        panic!("the second read did not end the connection");
    };
    assert!(
        matches!(failure.cause(), Cause::ClosedByPeer | Cause::ConnectionLost),
        "{failure:?}"
    );
}

/// On macOS a reset that has already arrived makes `setsockopt` return `EINVAL` before the next
/// write. Catches reporting that as `Other` and losing the connection's cause (§8 item 6).
#[test]
fn a_cpu_that_reset_the_connection_before_the_next_request_ends_it() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(FLAGS, 0, &[1]);
    let (mut session, _) = open(&connection(cpu.port(), "")).unwrap();
    let item = [Item::bytes(Area::Flags, 0, 1)];
    assert_eq!(session.read(&item).unwrap(), [Ok(vec![1])]);
    cpu.reset();
    std::thread::sleep(Duration::from_millis(200));

    let Err(SessionError::Ended(failure)) = session.read(&item) else {
        panic!("the second read did not end the connection");
    };
    assert!(
        matches!(failure.cause(), Cause::ClosedByPeer | Cause::ConnectionLost),
        "{failure:?}"
    );
}

/// Read the next packet without a preceding send that could itself detect the reset. Catches a
/// timeout update hiding a reset as `Other` and an orderly EOF reported as a reset (§8 item 6).
#[test]
fn receiving_distinguishes_the_end_of_the_stream_from_a_reset() {
    for (reset, cause) in [(false, Cause::ClosedByPeer), (true, Cause::ConnectionLost)] {
        let cpu = FakeCpu::start(Behaviour::default());
        let (mut session, _) = open(&connection(cpu.port(), "")).unwrap();
        if reset {
            cpu.reset();
            std::thread::sleep(Duration::from_millis(200));
        } else {
            cpu.drop_connections();
        }

        let deadline = Instant::now() + session.timeout;
        let Err(Interrupt::Failed(failure)) = session.read_packet(deadline, None) else {
            panic!("the connection did not end");
        };
        assert_eq!(failure.cause(), cause, "{failure:?}");
    }
}

/// Catches a first refused timeout update leaving the handshake free to block forever (§5 item 2).
#[test]
fn the_tcp_connection_has_both_timeouts_before_the_iso_request() {
    let cpu = FakeCpu::start(Behaviour::default());
    let connection = connection(cpu.port(), "");
    let (stream, _) = connect(
        &connection,
        &allow(cpu.port()),
        &mut Lookup::default(),
        &AtomicBool::new(false),
        Instant::now() + connection.timeout(),
    )
    .unwrap();
    assert!(stream.read_timeout().unwrap().is_some());
    assert!(stream.write_timeout().unwrap().is_some());
}

/// An address that `[runtime.sockets] connect` does not list is not connected to: `NotAllowed`,
/// naming the entry to add (§3 item 2); the CPU sees no connection at all.
#[test]
fn an_address_the_list_does_not_allow_is_not_connected_to() {
    let cpu = FakeCpu::start(Behaviour::default());
    let connection = connection(cpu.port(), "");
    let mut pieces = Vec::new();
    let result = Session::open(
        &connection,
        &SocketAllowList::default(),
        &mut Lookup::default(),
        &Arc::new(AtomicBool::new(false)),
        &mut pieces,
    );
    let failure = failure(result.map(|session| (session, Vec::new())));
    assert_eq!(failure.cause(), Cause::NotAllowed);
    assert_eq!(
        failure.text(),
        format!(
            "not allowed: 127.0.0.1:{} is not in [runtime.sockets] connect",
            cpu.port()
        )
    );
    assert_eq!(cpu.connections(), 0);
}

/// A port where nothing listens is `Refused` (§7). Windows reports a refusal only after it has tried
/// the connection again, about 2 s, so the attempt has 10 s; a refusal ends it as soon as the system
/// reports it.
#[test]
fn a_port_nothing_listens_on_is_refused() {
    // Nothing listens on this port, which the test holds to its end.
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
    let failure = failure(open(&connection(port, "timeout_ms = 10000\n")));
    assert_eq!(failure.cause(), Cause::Refused);
    assert!(
        failure
            .text()
            .starts_with(&format!("connection refused by 127.0.0.1:{port}")),
        "{}",
        failure.text()
    );
}

/// A device on the port that is no S7 CPU, here one that answers a web server's words, is
/// `BadAnswer`, with what was wrong in the text (§7).
#[test]
fn a_device_that_is_no_cpu_gives_a_bad_answer() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 22];
        stream.read_exact(&mut request).unwrap();
        stream
            .write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n")
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));
    });
    let failure = failure(open(&connection(port, "")));
    server.join().unwrap();
    assert_eq!(failure.cause(), Cause::BadAnswer);
    assert_eq!(
        failure.text(),
        format!(
            "127.0.0.1:{port} gave no S7 answer: the packet does not start with TPKT version 3"
        )
    );
}

/// Closing ends a wait for an answer at once, not after the timeout (§5 item 7): a CPU that
/// answers nothing and a `timeout_ms` of 30 s, closed after 150 ms, give `Closing` within a
/// second.
#[test]
fn closing_ends_a_wait_for_an_answer() {
    let cpu = FakeCpu::start(Behaviour::default());
    let stop = Arc::new(AtomicBool::new(false));
    let mut pieces = Vec::new();
    let connection = connection(cpu.port(), "timeout_ms = 30000\n");
    let mut session = Session::open(
        &connection,
        &allow(cpu.port()),
        &mut Lookup::default(),
        &stop,
        &mut pieces,
    )
    .ok()
    .unwrap();
    cpu.behave(|behaviour| behaviour.silent = true);
    let closer = Arc::clone(&stop);
    let closing = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        closer.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let result = session.read(&[Item::bytes(Area::Flags, 0, 1)]);
    closing.join().unwrap();
    assert_eq!(result, Err(SessionError::Closing));
    assert!(started.elapsed() < Duration::from_secs(1));
}

/// A listener on 127.0.0.1 whose queue of connections that wait to be accepted is full, and the
/// two connections that fill it. Linux drops a SYN while the queue is full, and the system that
/// sent it sends it again after a second (RFC 6298's first timeout), so the next connection's
/// handshake waits.
#[cfg(target_os = "linux")]
fn full_listener() -> (socket2::Socket, SocketAddrV4, [TcpStream; 2]) {
    use socket2::{Domain, Protocol, Socket, Type};
    let listener = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).expect("a socket");
    listener
        .bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).into())
        .expect("an address");
    // A backlog of 1 queues two connections; the third waits.
    listener.listen(1).expect("listening");
    let Some(SocketAddr::V4(at)) = listener.local_addr().expect("its address").as_socket() else {
        panic!("an IPv4 address");
    };
    let fillers = [
        TcpStream::connect(at).expect("the first connection is queued"),
        TcpStream::connect(at).expect("the second connection is queued"),
    ];
    // The listener takes a connection into its queue when the handshake's last packet arrives.
    std::thread::sleep(Duration::from_millis(20));
    (listener, at, fillers)
}

/// Specification 51 §5 items 1 and 7: a stop ends the worker at once, also while it opens a
/// connection whose handshake waits. The listener's queue is full and stays full, and the stop
/// comes after 300 ms. Catches an opening that keeps the stop waiting until its handshake ends or
/// its `timeout_ms` of 10 s passes.
#[cfg(target_os = "linux")]
#[test]
fn a_stop_ends_an_opening_whose_handshake_waits() {
    let (_listener, at, _fillers) = full_listener();
    let stop = Arc::new(AtomicBool::new(false));
    let setter = Arc::clone(&stop);
    let stopping = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        setter.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let opened = open_stream(at, &stop, started + Duration::from_secs(10));
    let took = started.elapsed();
    stopping.join().expect("the stop is set");
    assert!(matches!(opened, Err(Opening::Closing)), "{opened:?}");
    assert!(took < Duration::from_millis(300) + 3 * SLICE, "{took:?}");
}

/// Specification 51 §5 item 1: a connection opens within `timeout_ms` although its handshake takes
/// longer than the slice in which the worker looks at the stop, as a CPU's does over a slow link.
/// The listener's queue is full until 300 ms, so the first SYN is dropped, and the connection opens
/// when the SYN is sent again, a second after the first. Catches an opening that gives up when a
/// slice passes without an answer, and one that starts a new attempt instead: its new SYN would
/// find room at once after 300 ms, and the connection would open long before the second, while a
/// handshake slower than the slice would never end.
#[cfg(target_os = "linux")]
#[test]
fn an_opening_whose_handshake_waits_past_a_slice_connects() {
    let (listener, at, fillers) = full_listener();
    let freeing = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        let queued = [
            listener.accept().expect("the first queued connection"),
            listener.accept().expect("the second queued connection"),
        ];
        (listener, queued)
    });
    let stop = AtomicBool::new(false);
    let started = Instant::now();
    let opened =
        open_stream(at, &stop, started + Duration::from_secs(5)).expect("the connection opens");
    let took = started.elapsed();
    let (listener, _queued) = freeing.join().expect("the queue has room");
    let (_taken, from) = listener.accept().expect("this connection");
    assert_eq!(
        from.as_socket(),
        Some(opened.local_addr().expect("its address"))
    );
    assert!(
        took >= Duration::from_millis(800),
        "the first SYN's attempt: {took:?}"
    );
    drop(fillers);
}
