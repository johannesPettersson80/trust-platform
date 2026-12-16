//! A server through the SysSock calls (specification 49 §14 item 8): bind, listen and accept
//! against clients the test runs on this computer.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::Kind;

use super::{err, free_port, on_free_ports, Call, Plc, Taken, LOOPBACK};

/// The program's listener on `port` of every interface, backlog `backlog`, as handle 0: create,
/// non-blocking, bind, listen. Runs `SysSockAccept` until the waiting servers listen: gives `Taken`
/// when another socket held the port.
fn listening(plc: &mut Plc, port: u16, backlog: i32) -> Result<(), Taken> {
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(0, port);
    assert_eq!(
        plc.call(Call::Bind).0,
        err::OK,
        "SysSockBind answers at once"
    );
    plc.set("backlog", Value::DInt(backlog));
    assert_eq!(
        plc.call(Call::Listen).0,
        err::OK,
        "SysSockListen answers at once"
    );
    plc.set("target", Value::Int(1));
    let until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let (code, _) = plc.call(Call::Accept);
        if code == err::ADDRINUSE {
            return Err(Taken(port));
        }
        assert_eq!(code, err::WOULDBLOCK, "no client yet");
        plc.take_events();
        let listening = plc.events.iter().any(|record| {
            record.kind == Kind::Listening && record.link.starts_with("tcp_server:SysSocket.Srv[")
        });
        if listening {
            return Ok(());
        }
        assert!(
            std::time::Instant::now() < until,
            "the servers listen within 10 s"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A client of the program's server on `port`.
fn client(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).expect("the client's connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    stream
}

/// Whether the other side closed the connection: a read ends at once, with no byte.
fn closed_by_the_other_side(stream: &mut TcpStream) -> bool {
    let mut byte = [0u8; 1];
    match stream.read(&mut byte) {
        Ok(count) => count == 0,
        Err(error) => error.kind() == ErrorKind::ConnectionReset,
    }
}

/// Catches an accept that answers a client that is not there, hands out one client twice or with
/// another client's address, a third client that is let in or left hanging, and sockets that do
/// not serve and close on their own (§14 item 8): a listener of backlog 2 on `listen`'s port
/// answers `ERR_SOCK_WOULDBLOCK` and `RTS_INVALID_HANDLE` without a client; two clients that
/// connect, and a third that finds no waiting server and is closed at once (its link records a
/// `turned_away`), are accepted as two handles, each answered with its client's address 127.0.0.1
/// and its own port; the peer name of each is the same; each serves its own client: bytes of the
/// first client reach the first handle only, bytes sent through the second reach the second client
/// only; closing the first handle closes the first client's connection, and the second still
/// serves; the closed handle names no socket (`ERR_SOCK_NOTSOCKET`, 16#202); a third accept finds no
/// client.
#[test]
fn a_server_accepts_two_clients_with_their_addresses_turns_a_third_away_and_serves_each_alone() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        listening(&mut plc, port, 2)?;
        assert!(!plc.bool("valid"), "RTS_INVALID_HANDLE without a client");

        let mut first = client(port);
        let mut second = client(port);
        plc.idle(3);
        let mut third = client(port);
        plc.idle(3);
        let first_port = first.local_addr().expect("an address").port();
        let second_port = second.local_addr().expect("an address").port();
        assert!(
            closed_by_the_other_side(&mut third),
            "the third client finds no waiting server"
        );

        plc.set("target", Value::Int(1));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
        assert!(plc.bool("valid"));
        assert_eq!(
            (plc.udint("fromIp"), plc.uint("fromPort")),
            (LOOPBACK, first_port)
        );
        plc.set("target", Value::Int(2));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
        assert_eq!(
            (plc.udint("fromIp"), plc.uint("fromPort")),
            (LOOPBACK, second_port)
        );
        // The driver stores an accept's answer in `h[target]`, an invalid one included.
        plc.set("target", Value::Int(3));
        assert_eq!(
            plc.call(Call::Accept),
            (err::WOULDBLOCK, 0),
            "no third client is waiting"
        );
        assert!(!plc.bool("valid"));

        for (slot, port) in [(1, first_port), (2, second_port)] {
            plc.set("slot", Value::Int(slot));
            assert_eq!(plc.call(Call::GetPeerName).0, err::OK);
            assert_eq!(
                (plc.udint("fromIp"), plc.uint("fromPort")),
                (LOOPBACK, port)
            );
        }

        first.write_all(b"one").expect("the first client's bytes");
        second
            .write_all(b"two!")
            .expect("the second client's bytes");
        assert_eq!(plc.receive(2, 10), (err::OK, 4));
        assert_eq!(plc.bytes("Main.rxbuf", 4), b"two!");
        assert_eq!(plc.receive(1, 10), (err::OK, 3));
        assert_eq!(plc.bytes("Main.rxbuf", 3), b"one");

        plc.load("pong");
        plc.set("slot", Value::Int(2));
        assert_eq!(plc.call(Call::Send), (err::OK, 4));
        plc.idle(2);
        let mut pong = [0u8; 4];
        second.read_exact(&mut pong).expect("the answer");
        assert_eq!(&pong, b"pong");

        plc.set("slot", Value::Int(1));
        assert_eq!(plc.call(Call::Close).0, err::OK);
        plc.idle(2);
        assert!(
            closed_by_the_other_side(&mut first),
            "the first client's connection ends"
        );
        assert_eq!(plc.call(Call::Recv), (err::NOTSOCKET, 0), "a closed handle");
        second
            .write_all(b"x")
            .expect("the second client still serves");
        assert_eq!(plc.receive(2, 10), (err::OK, 1));
        assert_eq!(plc.bytes("Main.rxbuf", 1), b"x");

        plc.take_events();
        assert!(
            plc.events
                .iter()
                .any(|record| record.kind == Kind::TurnedAway
                    && record.link.starts_with("tcp_server:SysSocket.Srv[")),
            "the link of the first server records the third client turned away"
        );
        Ok(())
    });
}

/// Catches a listener whose refusal never reaches the program and a refusal that has another cause
/// or text than §3 item 3 and §7 give (§14 items 4 and 8, D4): `SysSockBind` and `SysSockListen`
/// on a port that `listen` does not list answer `ERR_OK`, and `SysSockAccept` answers
/// `RTS_INVALID_HANDLE` with `ERR_SECURITY_CHECKS_FAILED` (16#39), the waiting server showing
/// `NotAllowed` and `not allowed: port <port> is not in [runtime.sockets] listen`.
#[test]
fn a_listener_the_list_does_not_allow_answers_the_refusal_at_the_next_accept() {
    let port = free_port();
    let mut plc = Plc::new(&[], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(0, port);
    assert_eq!(plc.call(Call::Bind).0, err::OK);
    plc.set("backlog", Value::DInt(1));
    assert_eq!(plc.call(Call::Listen).0, err::OK);
    plc.set("target", Value::Int(1));
    assert_eq!(
        plc.call_until_ready(Call::Accept).0,
        err::SECURITY_CHECKS_FAILED
    );
    assert!(!plc.bool("valid"));
    assert_eq!(
        plc.word("SysSocket.Srv[2].ErrorID"),
        ("NotAllowed".to_string(), 1)
    );
    assert_eq!(
        plc.text("SysSocket.Srv[2].LastError"),
        format!("not allowed: port {port} is not in [runtime.sockets] listen")
    );
}

/// Catches a client that connected, sent and left before the program's next call, which the layer
/// drops with its bytes, hands out as another client's, accepts without its end, or leaves a waiting
/// slot dead for (§14 item 8, §5 item 2): on a listener of backlog 1, a client sends the 5 bytes
/// `quick` and closes while the program makes no call, so that no write of the block ever showed it
/// connected; the next accept answers `ERR_OK` and a handle, with the address 0.0.0.0 and port 0
/// since the block showed no client; the program takes the 5 bytes, then each read answers
/// `ERR_SOCK_CLOSED` (16#211) with no byte; a second client that comes after that, with the 4
/// bytes `slow`, is accepted as another handle and brings only its own bytes, so the one waiting
/// slot was replaced.
#[test]
fn a_client_that_sent_and_left_between_two_calls_is_accepted_with_its_bytes_and_its_end() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        listening(&mut plc, port, 1)?;
        let mut quick = client(port);
        quick.write_all(b"quick").expect("the first client's bytes");
        drop(quick);
        // No scan runs meanwhile: the runtime has the whole connection before the block's next
        // write.
        std::thread::sleep(Duration::from_millis(300));

        plc.set("target", Value::Int(1));
        assert_eq!(
            plc.call_until_ready(Call::Accept).0,
            err::OK,
            "a client that has left is accepted"
        );
        assert!(plc.bool("valid"));
        assert_eq!((plc.udint("fromIp"), plc.uint("fromPort")), (0, 0));
        assert_eq!(plc.receive(1, 10), (err::OK, 5));
        assert_eq!(plc.bytes("Main.rxbuf", 5), b"quick");
        assert_eq!(
            plc.receive(1, 10),
            (err::CLOSED, 0),
            "the end, after the bytes"
        );
        assert_eq!(plc.call(Call::Recv), (err::CLOSED, 0), "and again");

        let mut slow = client(port);
        slow.write_all(b"slow").expect("the second client's bytes");
        // The driver accepts on `h[slot]`, which the receives above left at the first client's
        // handle: the listener is handle 0.
        plc.set("slot", Value::Int(0));
        plc.set("target", Value::Int(2));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
        assert_eq!(plc.receive(2, 10), (err::OK, 4));
        assert_eq!(
            plc.bytes("Main.rxbuf", 4),
            b"slow",
            "no byte of the first client"
        );
        Ok(())
    });
}

/// Catches a block that serves a second client once its first has left, so that the handle of the
/// first names the second's connection and the second is taken for the first (§14 item 8, §5 item
/// 2): a first client is accepted as handle 1 and leaves; the program makes no call while a second
/// client connects and sends the 3 bytes `two`, so that the runtime has the first client's block
/// free again before the layer has switched it off; the second is accepted as handle 2 with its
/// own port and takes `two` through it; handle 1 answers `ERR_SOCK_CLOSED` (16#211), the end of
/// its own connection, with no byte.
#[test]
fn a_client_that_comes_as_the_first_leaves_is_a_socket_of_its_own() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        listening(&mut plc, port, 2)?;
        let first = client(port);
        plc.set("target", Value::Int(1));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
        drop(first);
        std::thread::sleep(Duration::from_millis(300));
        let mut second = client(port);
        second.write_all(b"two").expect("the second client's bytes");
        let second_port = second.local_addr().expect("an address").port();
        std::thread::sleep(Duration::from_millis(300));

        plc.set("target", Value::Int(2));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
        assert_eq!(
            (plc.udint("fromIp"), plc.uint("fromPort")),
            (LOOPBACK, second_port)
        );
        assert_eq!(plc.receive(2, 10), (err::OK, 3));
        assert_eq!(plc.bytes("Main.rxbuf", 3), b"two");
        assert_eq!(
            plc.receive(1, 10),
            (err::CLOSED, 0),
            "the first handle has the end of its own connection and no byte of the second"
        );
        Ok(())
    });
}

/// Catches a listen on the handle of a client that a listener accepted, which answers
/// `ERR_PARAMETER` as for a socket of a server, turns the client's socket into a listener so that it
/// serves no more, or takes a slot (§14 items 4 and 8): a listener of backlog 1 is handle 0 (slot
/// 1) and accepts a client as handle 1 (slot 2); `SysSockListen` on handle 1 answers
/// `ERR_SOCK_ISCONNECTED` (16#20D); slot 2 stays a stream socket (`Stream`, 1), the slot after the
/// one that waits for the next client is not taken (slot 4 `Free`, 0), and the client's 2 bytes
/// `hi` are received through handle 1.
#[test]
fn a_listen_on_an_accepted_client_is_refused_and_the_client_is_still_served() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        listening(&mut plc, port, 1)?;
        let mut served = client(port);
        plc.set("target", Value::Int(1));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);

        plc.set("slot", Value::Int(1));
        plc.set("backlog", Value::DInt(1));
        assert_eq!(
            plc.call(Call::Listen).0,
            err::ISCONNECTED,
            "a client of a listener is a connected socket"
        );
        assert_eq!(plc.kind_of(2), ("Stream".to_string(), 1));
        assert_eq!(
            plc.kind_of(3),
            ("Waiting".to_string(), 4),
            "the slot that waits for the next client"
        );
        assert_eq!(plc.kind_of(4), ("Free".to_string(), 0), "no slot is taken");
        served.write_all(b"hi").expect("the client's bytes");
        assert_eq!(plc.receive(1, 10), (err::OK, 2));
        assert_eq!(plc.bytes("Main.rxbuf", 2), b"hi");
        Ok(())
    });
}
