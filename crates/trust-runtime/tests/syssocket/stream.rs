//! A stream socket through the SysSock calls (specification 49 §14 items 4 and 7): a client that
//! connects, sends and receives, against a server the test runs on this computer, and what each
//! call answers while the connection is not there yet or no longer.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use trust_runtime::value::Value;
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::history::Kind;

use super::{entry, err, free_port, pattern_bytes, Call, Plc, LOOPBACK};

/// A client of the test's server that has connected as a CODESYS program does it: `SysSockCreate`,
/// `SysSockIoctl` with `SOCKET_FIONBIO`, then `SysSockConnect` once a scan until it answers. It is
/// handle 0 of the program. Gives the server's side of the connection.
fn connected(plc: &mut Plc, server: &TcpListener, port: u16) -> TcpStream {
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    assert!(plc.bool("valid"), "a handle that is not RTS_INVALID_HANDLE");
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    assert_eq!(
        plc.call(Call::Connect).0,
        err::WOULDBLOCK,
        "the first call starts the connection"
    );
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK, "connected");
    let (peer, _) = server.accept().expect("the client's connection");
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    peer
}

/// Catches a connect that answers success at its first call or never, bytes sent that do not reach
/// the server whole, a receive that gives bytes out of order, twice or in the wrong number, and a
/// hold that loses bytes between two reads (§14 item 7): the first `SysSockConnect` answers
/// `ERR_SOCK_WOULDBLOCK` (16#206), a later one `ERR_OK` (0) once connected; `SysSockSend` of the 10
/// bytes 3, 10, 17, 24, 31, 38, 45, 52, 59, 66 (`(i * 7 + 3) MOD 251`) answers 10 and the server
/// reads them whole; the server's 10 bytes 100 to 109 are taken by a read of 4 bytes (100 to 103),
/// another of 4 (104 to 107) and a third of up to 100, which gives the last 2 (108 and 109); with
/// nothing more held a read answers 0 bytes with `ERR_SOCK_WOULDBLOCK`.
#[test]
fn a_client_connects_sends_ten_bytes_and_takes_the_reply_in_order_in_parts() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    let mut peer = connected(&mut plc, &server, port);

    plc.load_pattern(10);
    plc.set("size", Value::DInt(10));
    assert_eq!(plc.call(Call::Send), (err::OK, 10), "10 bytes accepted");
    plc.idle(2);
    let mut sent = [0u8; 10];
    peer.read_exact(&mut sent).expect("the 10 bytes");
    assert_eq!(sent, [3, 10, 17, 24, 31, 38, 45, 52, 59, 66]);

    let reply: Vec<u8> = (100..110).collect();
    peer.write_all(&reply).expect("the server's reply");
    plc.wait_for_held(0, 10);
    assert_eq!(plc.receive(0, 4), (err::OK, 4));
    assert_eq!(plc.bytes("Main.rxbuf", 4), [100, 101, 102, 103]);
    assert_eq!(plc.receive(0, 4), (err::OK, 4));
    assert_eq!(plc.bytes("Main.rxbuf", 4), [104, 105, 106, 107]);
    assert_eq!(plc.receive(0, 100), (err::OK, 2));
    assert_eq!(plc.bytes("Main.rxbuf", 2), [108, 109]);
    assert_eq!(plc.call(Call::Recv), (err::WOULDBLOCK, 0), "nothing held");
    assert_eq!(plc.call(Call::Close).0, err::OK);
}

/// Catches an end of the connection that loses the bytes sent before it, answers the end before
/// them, or never answers it (§14 item 7): the server sends the 6 bytes `ABCDEF` and closes; the
/// program takes 4 (`ABCD`), then the last 2 (`EF`), and then each read answers 0 bytes with
/// `ERR_SOCK_CLOSED` (16#211), as many times as it is called.
#[test]
fn bytes_that_came_before_the_peer_closed_are_answered_first_and_then_the_end() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    let mut peer = connected(&mut plc, &server, port);

    peer.write_all(b"ABCDEF").expect("the server's bytes");
    drop(peer);
    plc.wait_for_held(0, 6);
    assert_eq!(plc.receive(0, 4), (err::OK, 4));
    assert_eq!(plc.bytes("Main.rxbuf", 4), b"ABCD");
    assert_eq!(plc.receive(0, 4), (err::OK, 2));
    assert_eq!(plc.bytes("Main.rxbuf", 2), b"EF");
    assert_eq!(
        plc.receive(0, 4),
        (err::CLOSED, 0),
        "the end, once the bytes are taken"
    );
    assert_eq!(plc.call(Call::Recv), (err::CLOSED, 0), "and again");
    assert_eq!(plc.call(Call::Close).0, err::OK);
}

/// Catches a refused connection that answers success, keeps answering `ERR_SOCK_WOULDBLOCK`, or
/// shows another cause or text than §7 gives (§14 items 6 and 7): the connect to a port nothing
/// listens on answers `ERR_SOCK_WOULDBLOCK` at its first call, then `ERR_SOCK_CONNREFUSED` (16#209)
/// at each call, which the layer repeats until the program closes the socket; the socket's block
/// shows `Refused` and a text that begins `connection refused by 127.0.0.1:<port>`, followed by the
/// operating system's own code (§7 item 2), which differs between systems.
#[test]
fn a_connect_to_a_port_nothing_listens_on_answers_connection_refused_at_each_call() {
    let port = free_port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::CONNREFUSED);
    assert_eq!(plc.call(Call::Connect).0, err::CONNREFUSED, "repeated");
    assert_eq!(
        plc.word("SysSocket.Tcp[1].ErrorID"),
        ("Refused".to_string(), 3)
    );
    let text = plc.text("SysSocket.Tcp[1].LastError");
    assert!(
        text.starts_with(&format!("connection refused by 127.0.0.1:{port}")),
        "the text of §7: {text}"
    );
}

/// Catches a connect that the list `connect` does not allow and yet reaches the server, answers
/// another code than `ERR_SECURITY_CHECKS_FAILED` (16#39), or has no cause or text of §7 in the
/// block and no failed record in its link (§3 item 1, §7, §8 item 2, §14 items 1 and 6): `connect`
/// lists another port of this computer, so the connect to the server's port is refused as `not
/// allowed: 127.0.0.1:<port> is not in [runtime.sockets] connect`, the block shows `NotAllowed`,
/// its link `tcp:SysSocket.Tcp[1]` records a failed attempt with that cause and text, and the
/// server sees no connection.
#[test]
fn a_connect_that_the_list_does_not_allow_is_refused_with_the_text_of_the_list() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    server.set_nonblocking(true).expect("a non-blocking server");
    let port = server.local_addr().expect("its address").port();
    let other = if port == u16::MAX { port - 1 } else { port + 1 };
    let mut plc = Plc::new(&[entry(other)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(
        plc.call_until_ready(Call::Connect).0,
        err::SECURITY_CHECKS_FAILED
    );

    let text = format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect");
    assert_eq!(
        plc.word("SysSocket.Tcp[1].ErrorID"),
        ("NotAllowed".to_string(), 1)
    );
    assert_eq!(plc.text("SysSocket.Tcp[1].LastError"), text);
    plc.take_events();
    let failed: Vec<_> = plc
        .records("tcp:SysSocket.Tcp[1]")
        .into_iter()
        .filter(|record| record.kind == Kind::Failed)
        .collect();
    assert_eq!(
        failed.len(),
        1,
        "one failed attempt in the link of the block, whose links are {:?}",
        plc.events
            .iter()
            .map(|record| &record.link)
            .collect::<Vec<_>>()
    );
    assert_eq!(failed[0].error, Some(Cause::NotAllowed));
    assert_eq!(failed[0].text.as_deref(), Some(text.as_str()));
    plc.idle(40);
    assert!(
        matches!(server.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock),
        "no connection reached the server"
    );
}

/// Catches a send of more than 4,096 bytes that is refused, or sent whole or in two parts without
/// the call saying so, and a second send that is lost or delayed for ever (§14 items 3 and 7): a
/// send of 5,000 bytes answers 4,096 (the most a call takes), and once the first send is over the
/// next call is accepted: its 904 bytes follow the first 4,096 on the server, the first 4,096
/// being the pattern's first 4,096 bytes and the 904 the pattern's first 904.
#[test]
fn a_send_of_more_than_a_batch_is_accepted_in_part_and_the_next_call_follows() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    let mut peer = connected(&mut plc, &server, port);

    plc.load_pattern(5000);
    plc.set("size", Value::DInt(5000));
    assert_eq!(plc.call(Call::Send), (err::OK, 4096));
    plc.set("size", Value::DInt(904));
    assert_eq!(plc.call_until_ready(Call::Send), (err::OK, 904));
    plc.idle(2);
    let mut received = vec![0u8; 5000];
    peer.read_exact(&mut received).expect("5,000 bytes");
    let expected: Vec<u8> = pattern_bytes(4096)
        .into_iter()
        .chain(pattern_bytes(904))
        .collect();
    assert_eq!(received, expected);
}

/// Catches a hold that loses, repeats or reorders bytes when more arrive than it holds, a send that
/// goes on while more than 4,096 received bytes wait unread, and a hold that never frees (§14
/// item 7, D5): the server sends 9,000 bytes of the pattern; the hold takes two writes of 4,096
/// bytes and no more, so 8,192 are held and the rest waits in the runtime; then a send of 5 bytes
/// answers 0 with `ERR_SOCK_WOULDBLOCK`; reading in parts of 3,000 gives all 9,000 bytes in
/// order, and the send is accepted afterwards.
#[test]
fn a_hold_that_is_full_stops_sends_until_the_program_reads_and_loses_no_byte() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)], &[]);
    let mut peer = connected(&mut plc, &server, port);

    let data = pattern_bytes(9000);
    peer.write_all(&data).expect("9,000 bytes");
    // The runtime has all of them queued before it writes the block first, so that it writes
    // them in batches of 4,096, 4,096 and 808 bytes.
    std::thread::sleep(Duration::from_millis(300));
    plc.wait_for_held(0, 8192);
    plc.load_pattern(5);
    plc.set("size", Value::DInt(5));
    assert_eq!(plc.call(Call::Send), (err::WOULDBLOCK, 0));

    let mut received = Vec::new();
    while received.len() < data.len() {
        let (code, count) = plc.receive(0, 3000);
        assert_eq!(code, err::OK);
        let count = usize::try_from(count).expect("a count");
        received.extend(plc.bytes("Main.rxbuf", count));
    }
    assert_eq!(received, data, "all 9,000 bytes, in order");
    // The reads left their own size in the driver.
    plc.set("size", Value::DInt(5));
    assert_eq!(plc.call(Call::Send), (err::OK, 5));
    plc.idle(2);
    let mut sent = [0u8; 5];
    peer.read_exact(&mut sent).expect("the 5 bytes");
    assert_eq!(sent.to_vec(), pattern_bytes(5));
}

/// The connection of handle 0 works both ways: a send of the 5 bytes of the pattern reaches `peer`,
/// and the 3 bytes `abc` that `peer` sends are received.
fn the_connection_serves(plc: &mut Plc, peer: &mut TcpStream) {
    plc.load_pattern(5);
    assert_eq!(plc.call(Call::Send), (err::OK, 5), "5 bytes accepted");
    plc.idle(2);
    let mut sent = [0u8; 5];
    peer.read_exact(&mut sent).expect("the 5 bytes");
    assert_eq!(sent.to_vec(), pattern_bytes(5));
    peer.write_all(b"abc").expect("the server's bytes");
    assert_eq!(plc.receive(0, 10), (err::OK, 3));
    assert_eq!(plc.bytes("Main.rxbuf", 3), b"abc");
}

/// Catches a listen that turns a socket whose connect has started into a listener, or answers it as
/// a socket that is not bound, a bind that it takes, and a refusal that changes the socket or takes
/// a slot (§14 item 4): after the first `SysSockConnect`, which answers `ERR_SOCK_WOULDBLOCK`
/// (16#206), `SysSockListen` answers `ERR_SOCK_ISCONNECTED` (16#20D), a bind to a port of the
/// program's own answers `ERR_PARAMETER` (16#2), and the listen is refused again; the socket stays
/// a stream socket (slot 1 `Stream`, 1), no slot waits for a client (slot 2 `Free`, 0), the connect
/// goes on (a receive answers `ERR_SOCK_WOULDBLOCK`, "nothing held", once the connection is made,
/// and `SysSockConnect` answers `ERR_OK`, where a bind that it had taken would make it answer
/// `ERR_NOT_SUPPORTED`), and the connection sends the 5 bytes of the pattern and receives the 3
/// bytes `abc`.
#[test]
fn a_listen_on_a_socket_that_is_connecting_is_refused_and_the_connect_goes_on() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let own = free_port();
    let mut plc = Plc::new(&[entry(port)], &[own.to_string()]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    assert_eq!(
        plc.call(Call::Connect).0,
        err::WOULDBLOCK,
        "the first call starts the connection"
    );

    plc.set("backlog", Value::DInt(1));
    assert_eq!(
        plc.call(Call::Listen).0,
        err::ISCONNECTED,
        "a socket that connects cannot listen"
    );
    plc.address(0, own);
    assert_eq!(
        plc.call(Call::Bind).0,
        err::PARAMETER,
        "a socket that connects has its address already"
    );
    assert_eq!(
        plc.call(Call::Listen).0,
        err::ISCONNECTED,
        "it is still a socket that connects"
    );
    assert_eq!(plc.kind_of(1), ("Stream".to_string(), 1));
    assert_eq!(plc.kind_of(2), ("Free".to_string(), 0), "no slot waits");

    plc.set("size", Value::DInt(10));
    plc.call_until("the connect is made", Call::Recv, |code, _| {
        code == err::WOULDBLOCK
    });
    plc.address(LOOPBACK, port);
    assert_eq!(
        plc.call(Call::Connect).0,
        err::OK,
        "the refused bind left the connect as it was"
    );
    let (mut peer, _) = server.accept().expect("the client's connection");
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    the_connection_serves(&mut plc, &mut peer);
}

/// Catches a listen that turns a connected socket into a listener, which ends its service, a bind
/// that it takes, and a refusal that changes the socket or takes a slot (§14 item 4): on a socket
/// that has connected, a bind to a port of the program's own and `SysSockListen` of backlog 1
/// answer `ERR_PARAMETER` (16#2) and `ERR_SOCK_ISCONNECTED` (16#20D); the socket stays a stream
/// socket (slot 1 `Stream`, 1), no slot waits for a client (slot 2 `Free`, 0), `SysSockConnect`
/// still answers `ERR_OK`, where a bind that it had taken would make it answer
/// `ERR_NOT_SUPPORTED`, and the connection sends the 5 bytes of the pattern and receives the 3
/// bytes `abc`.
#[test]
fn a_listen_on_a_connected_socket_is_refused_and_the_connection_keeps_working() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let own = free_port();
    let mut plc = Plc::new(&[entry(port)], &[own.to_string()]);
    let mut peer = connected(&mut plc, &server, port);

    plc.address(0, own);
    assert_eq!(
        plc.call(Call::Bind).0,
        err::PARAMETER,
        "a connected socket has its address already"
    );
    plc.set("backlog", Value::DInt(1));
    assert_eq!(
        plc.call(Call::Listen).0,
        err::ISCONNECTED,
        "a connected socket cannot listen"
    );
    assert_eq!(plc.kind_of(1), ("Stream".to_string(), 1));
    assert_eq!(plc.kind_of(2), ("Free".to_string(), 0), "no slot waits");
    plc.address(LOOPBACK, port);
    assert_eq!(
        plc.call(Call::Connect).0,
        err::OK,
        "the refused bind left the connection as it was"
    );
    the_connection_serves(&mut plc, &mut peer);
}

/// Catches a listen that turns a socket into a listener after its connect failed or its connection
/// ended, which leaves the failure or the end it answers under a listener's slot, and a refusal that
/// loses them (§14 items 4 and 7): handle 0 connects to a port nothing listens on and is answered
/// `ERR_SOCK_CONNREFUSED` (16#209); handle 1 connects to the test's server, which closes the
/// connection, and is answered `ERR_SOCK_CLOSED` (16#211); `SysSockListen` of each answers
/// `ERR_SOCK_ISCONNECTED` (16#20D), a bind of each answers `ERR_PARAMETER` (16#2), and each still
/// answers what it answered.
#[test]
fn a_listen_on_a_socket_whose_connect_failed_or_whose_connection_ended_is_refused() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let nowhere = free_port();
    let mut plc = Plc::new(&[entry(port), entry(nowhere)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, nowhere);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::CONNREFUSED);
    plc.set("backlog", Value::DInt(1));
    assert_eq!(
        plc.call(Call::Listen).0,
        err::ISCONNECTED,
        "a connect that failed"
    );
    assert_eq!(
        plc.call(Call::Bind).0,
        err::PARAMETER,
        "a socket whose connect failed keeps its address until it is closed"
    );
    assert_eq!(
        plc.call(Call::Connect).0,
        err::CONNREFUSED,
        "the failure is still answered"
    );

    assert_eq!(plc.create(1, 1), (err::OK, 0));
    plc.non_blocking(1);
    plc.address(LOOPBACK, port);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    let (peer, _) = server.accept().expect("the client's connection");
    drop(peer);
    assert_eq!(
        plc.receive(1, 4),
        (err::CLOSED, 0),
        "the end of the connection"
    );
    assert_eq!(
        plc.call(Call::Listen).0,
        err::ISCONNECTED,
        "a connection that ended"
    );
    assert_eq!(
        plc.call(Call::Bind).0,
        err::PARAMETER,
        "a socket whose connection ended keeps its address until it is closed"
    );
    assert_eq!(
        plc.call(Call::Recv),
        (err::CLOSED, 0),
        "the end is still answered"
    );
}
