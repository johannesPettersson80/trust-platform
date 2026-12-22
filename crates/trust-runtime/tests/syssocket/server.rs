//! A server through the SysSock calls (specification 49 §14 item 8): bind, listen and accept
//! against clients the test runs on this computer.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::SocketAllowList;

use super::{calls, err, free_port, on_free_ports, until_closed, Call, Plc, Taken, LOOPBACK};

/// Makes handle `slot`, a stream socket that the program created, a listener on `port` of every
/// interface, backlog `backlog`: non-blocking, bind, listen.
fn listen(plc: &mut Plc, slot: i16, port: u16, backlog: i32) {
    plc.non_blocking(slot);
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
}

/// The program's listener on `port` of every interface, backlog `backlog`, as handle 0. Runs
/// `SysSockAccept` until the waiting servers listen ([`until_listening`]).
fn listening(plc: &mut Plc, port: u16, backlog: i32) -> Result<(), Taken> {
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    listen(plc, 0, port, backlog);
    until_listening(plc, port)
}

/// Runs `SysSockAccept` on the listener at the handle of the last call until its waiting servers
/// listen on `port`: gives `Taken` when another socket held the port.
fn until_listening(plc: &mut Plc, port: u16) -> Result<(), Taken> {
    plc.set("target", Value::Int(5));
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

/// Runs once the port has given every client that connected before to its slot: a further client finds
/// no waiting slot, and the port, which takes its clients one after the other, closes it.
fn every_client_has_its_slot(port: u16) {
    assert!(
        closed_by_the_other_side(&mut client(port)),
        "a client more than the slots that wait is turned away"
    );
}

/// The address and port of `client`, as the program sees them.
fn address_of(client: &TcpStream) -> (u32, u16) {
    let address = client.local_addr().expect("an address");
    (LOOPBACK, address.port())
}

/// The address and port of the client that `SysSockAccept` on handle `listener` gives next, as
/// handle `target`.
fn accepted(plc: &mut Plc, listener: i16, target: i16) -> (u32, u16) {
    plc.set("slot", Value::Int(listener));
    plc.set("target", Value::Int(target));
    assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
    (plc.udint("fromIp"), plc.uint("fromPort"))
}

/// Specification 49 §14 item 8: `SysSockAccept` answers a listener's clients in the order in which
/// they connected, whichever slots have them. Worked by hand on a listener of backlog 2 in slot 1:
/// slots 2 and 3 wait. The first client takes slot 2, and slot 4 waits in its place; the program
/// closes the first client's socket, so that slot 2 is free. The second client takes slot 3, and
/// slot 2 waits in its place. The third client connects before the scan in which the port learns of
/// slot 2, so it takes slot 4, and the fourth takes slot 2; when the port knows of both, the third
/// takes slot 2 and the fourth slot 4. The program polls the listener before it accepts, so that
/// both slots show their clients. Catches an accept in the order of the slots, which gives the
/// fourth client first when the third has the later slot, and one that takes the slot that has
/// waited longest, which does so when the fourth has.
#[test]
fn clients_are_accepted_in_the_order_they_connected_whichever_slots_have_them() {
    for port_knows_both in [false, true] {
        on_free_ports(|| {
            let port = free_port();
            let mut plc = Plc::new(&[], &[port.to_string()]);
            listening(&mut plc, port, 2)?;

            let first = client(port);
            assert_eq!(accepted(&mut plc, 0, 1), address_of(&first));
            plc.set("slot", Value::Int(1));
            assert_eq!(plc.call(Call::Close).0, err::OK);
            plc.idle(3);
            let second = client(port);
            assert_eq!(accepted(&mut plc, 0, 2), address_of(&second));
            for (slot, kind) in [(2, "Waiting"), (3, "Stream"), (4, "Waiting")] {
                assert_eq!(plc.kind_of(slot).0, kind, "slot {slot}");
            }

            if port_knows_both {
                plc.idle(1);
            }
            let third = client(port);
            if !port_knows_both {
                every_client_has_its_slot(port);
                plc.idle(1);
            }
            let fourth = client(port);
            every_client_has_its_slot(port);
            let what = format!("the port knows of both slots: {port_knows_both}");
            let answer = calls::select_until_ready(&mut plc, 0);
            assert_eq!(answer, (err::OK, 1, 1), "{what}");
            let (third_slot, fourth_slot) = if port_knows_both { (2, 4) } else { (4, 2) };
            for (slot, client) in [(third_slot, &third), (fourth_slot, &fourth)] {
                let shown = plc.uint(&format!("SysSocket.Srv[{slot}].ClientPort"));
                assert_eq!(shown, address_of(client).1, "{what}: slot {slot}");
            }
            assert_eq!(accepted(&mut plc, 0, 3), address_of(&third), "{what}");
            assert_eq!(accepted(&mut plc, 0, 4), address_of(&fourth), "{what}");
            Ok(())
        });
    }
}

/// Catches a client that never was (§14 items 2 and 8): a server keeps the error of its last port
/// until its next client, and a layer that reads a client from that error answers one. Worked by
/// hand: the listener in slot 1 waits in slot 2 on a port that `listen` does not list, and the
/// program sees the refusal; it closes the listener and makes slot 3 one on a port of the list, for
/// which slots 1 and 2 wait. Without a client every accept answers `ERR_SOCK_WOULDBLOCK`; of the two
/// clients that connect, neither is turned away, each accept gives one with its own port, and the
/// next finds none.
#[test]
fn a_slot_whose_server_was_refused_before_answers_no_client_that_never_was() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        assert_eq!(plc.create(0, 1), (err::OK, 0));
        let refused = if port == 40_000 { 40_001 } else { 40_000 };
        listen(&mut plc, 0, refused, 1);
        plc.set("target", Value::Int(5));
        assert_eq!(
            plc.call_until_ready(Call::Accept).0,
            err::SECURITY_CHECKS_FAILED
        );
        assert_eq!(plc.create(1, 1), (err::OK, 0));
        assert_eq!(plc.kind_of(3).0, "Stream", "the program's second socket");
        plc.set("slot", Value::Int(0));
        assert_eq!(plc.call(Call::Close).0, err::OK);
        plc.idle(3);

        listen(&mut plc, 1, port, 2);
        for slot in [1, 2] {
            assert_eq!(plc.kind_of(slot).0, "Waiting", "slot {slot}");
        }
        until_listening(&mut plc, port)?;
        plc.idle(2);
        assert_eq!(plc.call(Call::Accept).0, err::WOULDBLOCK, "no client yet");

        let (first, second) = (client(port), client(port));
        assert_eq!(accepted(&mut plc, 1, 2), address_of(&first));
        assert_eq!(accepted(&mut plc, 1, 3), address_of(&second));
        plc.set("slot", Value::Int(1));
        plc.set("target", Value::Int(5));
        for _ in 0..3 {
            assert_eq!(plc.call(Call::Accept).0, err::WOULDBLOCK, "no third client");
        }
        Ok(())
    });
}

/// Catches a client that no accept ever gives, and whose slot waits for ever, because it came to a
/// library that did not know the numbers yet and an online change brought this one (§14 items 2 and
/// 8). Worked by hand for a listener whose clients wait in slots 2 and 3: the first client sends the
/// 5 bytes `quick` and leaves, and the program takes its end from the runtime without accepting it;
/// slot 2 then has no number, as such a change leaves it. A second client comes, sends `slow` and
/// stays. The program accepts the first, which came before the change, with its bytes, and then the
/// second with its own.
#[test]
fn a_client_from_before_the_numbers_is_accepted_before_those_that_have_one() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        listening(&mut plc, port, 2)?;
        let mut quick = client(port);
        quick.write_all(b"quick").expect("the first client's bytes");
        drop(quick);
        calls::select_until_ready(&mut plc, 0);
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !plc.bool("SysSocket.Info[2].Ended") || plc.bool("SysSocket.Info[2].Enabled") {
            assert!(std::time::Instant::now() < until, "its end within 10 s");
            calls::select(&mut plc, 0, 0);
        }
        // The runtime writes no number into the block that the layer has switched off.
        calls::select(&mut plc, 0, 0);
        calls::select(&mut plc, 0, 0);
        plc.set("SysSocket.Info[2].Connection", Value::ULInt(0));

        let mut slow = client(port);
        slow.write_all(b"slow").expect("the second client's bytes");
        for (target, bytes) in [(1, b"quick".as_slice()), (2, b"slow")] {
            plc.set("slot", Value::Int(0));
            plc.set("target", Value::Int(target));
            assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
            let count = i32::try_from(bytes.len()).expect("a few bytes");
            assert_eq!(plc.receive(target, 10), (err::OK, count));
            assert_eq!(plc.bytes("Main.rxbuf", bytes.len()), bytes);
        }
        Ok(())
    });
}

/// Catches a client that is accepted before an older one because it has left: the layer switches the
/// block of such a client off, and the block then shows no number (§14 items 2 and 8). On a listener
/// of backlog 2 a first client connects and stays, and a second sends the 4 bytes `late` and leaves.
/// The program asks with `SysSockSelect` until the second's block is off and shows the number 0. It
/// then accepts the first, by its own port, and after it the second, with its bytes.
#[test]
fn a_client_that_has_left_is_accepted_after_an_older_one_that_stays() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        listening(&mut plc, port, 2)?;
        let stays = client(port);
        let mut leaves = client(port);
        leaves
            .write_all(b"late")
            .expect("the second client's bytes");
        drop(leaves);
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let switched_off = |plc: &Plc| {
            [2, 3].iter().any(|slot| {
                plc.bool(&format!("SysSocket.Info[{slot}].Ended"))
                    && !plc.bool(&format!("SysSocket.Info[{slot}].Enabled"))
                    && plc.word(&format!("SysSocket.Srv[{slot}].State")).0 == "Disabled"
            })
        };
        while !switched_off(&plc) {
            assert!(std::time::Instant::now() < until, "its end within 10 s");
            calls::select(&mut plc, 0, 0);
        }
        // The layer takes what the block showed last, the number 0.
        calls::select(&mut plc, 0, 0);

        assert_eq!(accepted(&mut plc, 0, 1), address_of(&stays));
        plc.set("slot", Value::Int(0));
        plc.set("target", Value::Int(2));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
        assert_eq!(plc.receive(2, 10), (err::OK, 4));
        assert_eq!(plc.bytes("Main.rxbuf", 4), b"late");
        Ok(())
    });
}

/// Catches a client that is lost with its bytes, or that holds up the one after it, when the port
/// stops listening between two of the program's calls (§14 items 2 and 8): on a listener of backlog
/// 2 a first client sends the 5 bytes `quick` and leaves, and a second connects and stays; the list
/// then no longer allows the port. The program, which made no call meanwhile, accepts the first,
/// without an address as it has left, reads its 5 bytes and then `ERR_SOCK_CLOSED` (16#211), and
/// accepts the second with its own port; the next accept answers the port's refusal,
/// `ERR_SECURITY_CHECKS_FAILED` (16#39).
#[test]
fn the_clients_of_a_port_that_can_no_longer_listen_are_all_accepted() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        listening(&mut plc, port, 2)?;
        let mut quick = client(port);
        quick.write_all(b"quick").expect("the first client's bytes");
        drop(quick);
        let second = client(port);
        every_client_has_its_slot(port);
        plc.harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::default());
        until_closed(port);
        std::thread::sleep(Duration::from_millis(100));

        assert_eq!(accepted(&mut plc, 0, 1), (0, 0), "the client that left");
        assert_eq!(plc.receive(1, 10), (err::OK, 5));
        assert_eq!(plc.bytes("Main.rxbuf", 5), b"quick");
        assert_eq!(plc.receive(1, 10), (err::CLOSED, 0));
        assert_eq!(accepted(&mut plc, 0, 2), address_of(&second));
        plc.set("slot", Value::Int(0));
        plc.set("target", Value::Int(5));
        assert_eq!(
            plc.call_until_ready(Call::Accept).0,
            err::SECURITY_CHECKS_FAILED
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
/// serves no more, or takes a slot (§14 items 4 and 8): a listener of backlog 1, handle 0 in slot 1,
/// accepts a client as handle 1 in slot 2; `SysSockListen` on handle 1 answers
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
