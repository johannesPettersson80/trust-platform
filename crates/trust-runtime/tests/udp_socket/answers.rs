//! Answers: a socket's send to the sender of a datagram it took needs no entry of `connect`, as a
//! TCP server answers its client; another port of that host, a sender the socket dropped the
//! datagram of, and a sender after the socket opened anew need one (specification 49 §6 item 3).

use smol_str::SmolStr;
use trust_runtime::value::Value;

use super::local_port_zero::chosen_port;
use super::{entry, free_port, on_free_ports, Peer, Plc};

/// A rising edge of `Send` for a send of 2 bytes to `port` of 127.0.0.1.
fn send_to(plc: &mut Plc, port: u16) {
    plc.set("send", Value::Bool(false));
    plc.scan();
    plc.set("remote_host", Value::String(SmolStr::new("127.0.0.1")));
    plc.set("remote_port", Value::UInt(port));
    plc.set("tx_length", Value::UDInt(2));
    plc.set("send", Value::Bool(true));
    plc.scan();
}

/// Runs scans until the block shows the refusal of `connect` for `port` of 127.0.0.1, which the
/// socket's own task gives as the datagram goes out (§6 item 3, §7).
fn refused(plc: &mut Plc, port: u16) {
    let text = format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect");
    plc.scan_until(&format!("the refusal {text:?}"), |plc| {
        plc.bool("u.Error") && plc.text("u.LastError") == text
    });
    assert_eq!(plc.word("u.ErrorID"), ("NotAllowed".to_string(), 1));
}

/// Catches an answer to the sender of a datagram that the socket took refused for want of an
/// entry or sent from another port than the socket's, a send to another port of that host let
/// through without one, and a sender still answered after a change of `LocalPort` opened the
/// socket anew (§6 item 3): `connect` is empty, and `listen` allows the socket's two ports. The
/// test's socket sends a datagram, and the block's send to its `FromHost` and `FromPort` reaches
/// the test's socket from the block's port. A send to the next port of that host fails with
/// `NotAllowed` and §7's text, and so does a send to the test's socket once the socket moved to
/// its second port, where it took nothing.
#[test]
fn a_send_answers_the_sender_of_a_datagram_the_socket_took() {
    on_free_ports(|| {
        let peer = Peer::new();
        let (first, second) = (free_port(), free_port());
        let mut plc = Plc::new(&[], &[entry(first), entry(second)]);
        plc.open(first)?;
        peer.send_to(first, &[7, 7]);
        plc.scan_until("the datagram arrives", |plc| plc.count("u.Received") > 0);
        assert_eq!(plc.text("u.FromHost"), "127.0.0.1");
        assert_eq!(plc.port("u.FromPort"), peer.port);

        send_to(&mut plc, peer.port);
        plc.scan_until("the answer goes", |plc| {
            plc.bool("u.Done") || plc.bool("u.Error")
        });
        assert!(!plc.bool("u.Error"), "{}", plc.text("u.LastError"));
        let (answer, from) = peer.receive();
        assert_eq!(answer, [1, 2]);
        assert_eq!(from.port(), first, "from the socket's port");

        let other = peer.port.wrapping_add(1).max(1024);
        send_to(&mut plc, other);
        refused(&mut plc, other);

        plc.set("local_port", Value::UInt(second));
        let moved = format!("127.0.0.1, port {second}, open ");
        plc.scan_until("the socket moved", |plc| {
            plc.detail().starts_with(&moved) || plc.taken()
        });
        if plc.taken() {
            return Err(super::Taken(second));
        }
        send_to(&mut plc, peer.port);
        refused(&mut plc, peer.port);
        assert!(peer.hears_nothing(), "nothing went to the old sender");
        Ok(())
    });
}

/// Catches a socket with `LocalPort` 0 that answers the sender of a datagram it dropped (§6 items
/// 2 and 3): `connect` allows the first test socket only, so the second's datagram, sent first,
/// is dropped, and a send to the second fails with `NotAllowed`.
#[test]
fn a_dropped_datagram_gives_its_sender_no_answer() {
    let (allowed, stranger) = (Peer::new(), Peer::new());
    let mut plc = Plc::new(&[allowed.entry()], &[]);
    plc.set("enable", Value::Bool(true));
    plc.scan_until("the socket opens", |plc| plc.bool("u.Ready"));
    let port = chosen_port(&plc);
    stranger.send_to(port, &[1]);
    allowed.send_to(port, &[2]);
    plc.scan_until("the allowed datagram arrives", |plc| {
        plc.count("u.Received") > 0
    });
    assert_eq!(plc.port("u.FromPort"), allowed.port);
    send_to(&mut plc, stranger.port);
    refused(&mut plc, stranger.port);
    assert!(stranger.hears_nothing());
}
