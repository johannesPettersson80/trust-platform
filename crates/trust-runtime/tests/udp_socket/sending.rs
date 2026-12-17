//! Sending: a rising edge of `Send` asks for a send, which the runtime checks in the order of §4
//! item 4, then for its size, then against `connect` (specification 49 §6 item 3), and a refused
//! send leaves the socket open (§6 item 3, §7).

use smol_str::SmolStr;
use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::Kind;

use super::{entry, free_port, on_free_ports, Peer, Plc};

/// A program whose socket sends from 65,600 bytes, more than a datagram carries.
const LARGE_TX: &str = r#"
PROGRAM Main
VAR
    u : Comm.UdpSocket;
    enable : BOOL;
    local_port : UINT;
    remote_host : STRING[80] := '127.0.0.1';
    remote_port : UINT;
    send : BOOL;
    again : BOOL;
    tx_length : UDINT;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..65599] OF BYTE;
END_VAR
    u(Enable := enable, LocalHost := '127.0.0.1', LocalPort := local_port,
      RemoteHost := remote_host, RemotePort := remote_port, TxLength := tx_length, Send := send,
      RxBuffer := rx, TxBuffer := tx);
    IF again THEN
        u(Send := FALSE, RxBuffer := rx, TxBuffer := tx);
        u(Send := TRUE, RxBuffer := rx, TxBuffer := tx);
        again := FALSE;
    END_IF;
END_PROGRAM
"#;

/// A rising edge of `Send` for a send of `tx_length` bytes, and with `twice` a second one in the
/// same scan.
fn edge(plc: &mut Plc, tx_length: u32, twice: bool) {
    plc.set("send", Value::Bool(false));
    plc.scan();
    plc.set("tx_length", Value::UDInt(tx_length));
    plc.set("send", Value::Bool(true));
    plc.set("again", Value::Bool(twice));
    plc.scan();
}

/// The cause and the text of the refusal that the block shows.
fn refusal(plc: &Plc) -> ((String, i64), String) {
    assert!(plc.bool("u.Error"), "a refusal shows as Error");
    (plc.word("u.ErrorID"), plc.text("u.LastError"))
}

/// The refusal of a destination that `connect` does not allow. The socket's own task resolves the
/// destination and checks it as the datagram goes out (§6 item 3), so the block shows the refusal
/// some scans after the edge: runs scans until it shows `text`.
fn refusal_by_the_socket(plc: &mut Plc, text: &str) -> ((String, i64), String) {
    plc.scan_until(&format!("the refusal {text:?}"), |plc| {
        plc.bool("u.Error") && plc.text("u.LastError") == text
    });
    refusal(plc)
}

/// Catches a refusal with another cause or text than §6 item 3 and §7 give, the cause of a later
/// check where an earlier one refuses, a refused send that closes the socket, records an event or
/// fails the link, and a socket that sends no more afterwards: the checks come in the order
/// `NotConnected` (no socket open yet), `TxLengthTooLarge`, `NoBuffer`, `SendBusy`,
/// `DatagramTooLarge` above 65,507 bytes, then `NotAllowed` for an address `connect` does not allow
/// and for a broadcast address that no address entry names; then a send of 2 bytes and a send of 0
/// bytes still leave as datagrams of that length.
#[test]
fn the_send_refusals_come_in_their_order_with_their_causes_and_texts() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        // A network entry allows every address at the peer's port, and no broadcast address.
        let connect = [format!("0.0.0.0/0:{}", peer.port)];
        let mut plc = Plc::with_program(LARGE_TX, &connect, &[entry(port)]);
        plc.set("remote_port", Value::UInt(peer.port));

        // No socket is open: that comes before a TxLength larger than TxBuffer.
        edge(&mut plc, 70_000, false);
        plc.scan();
        assert_eq!(
            refusal(&plc),
            (
                ("NotConnected".to_string(), 12),
                "send refused: not connected".to_string()
            )
        );

        plc.set("local_port", Value::UInt(port));
        plc.set("enable", Value::Bool(true));
        plc.scan_until("the socket opens", |plc| plc.bool("u.Ready") || plc.taken());
        if plc.taken() {
            return Err(super::Taken(port));
        }

        edge(&mut plc, 65_601, false);
        plc.scan();
        assert_eq!(
            refusal(&plc),
            (
                ("TxLengthTooLarge".to_string(), 13),
                "send refused: TxLength 65601 exceeds TxBuffer (65600 bytes)".to_string()
            )
        );

        edge(&mut plc, 4, false);
        plc.break_reference("TxBuffer");
        plc.scan();
        assert_eq!(
            refusal(&plc),
            (
                ("NoBuffer".to_string(), 16),
                "no TxBuffer: its reference is NULL".to_string()
            )
        );

        // A second edge in the scan of the first finds the first send busy.
        edge(&mut plc, 4, true);
        plc.scan();
        assert_eq!(
            refusal(&plc),
            (
                ("SendBusy".to_string(), 11),
                "send refused: the previous send is busy".to_string()
            )
        );
        plc.scan_until("the first send done", |plc| plc.bool("u.Done"));
        assert_eq!(peer.receive().0, [0, 0, 0, 0], "the first send went");

        edge(&mut plc, 65_508, false);
        plc.scan();
        assert_eq!(
            refusal(&plc),
            (
                ("DatagramTooLarge".to_string(), 14),
                "send refused: 65508 bytes exceed a datagram (65,507)".to_string()
            )
        );

        let other = peer.port.wrapping_add(1).max(1024);
        plc.set("remote_port", Value::UInt(other));
        edge(&mut plc, 4, false);
        let text = format!("not allowed: 127.0.0.1:{other} is not in [runtime.sockets] connect");
        assert_eq!(
            refusal_by_the_socket(&mut plc, &text),
            (("NotAllowed".to_string(), 1), text)
        );

        plc.set("remote_port", Value::UInt(peer.port));
        plc.set(
            "remote_host",
            Value::String(SmolStr::new("255.255.255.255")),
        );
        edge(&mut plc, 4, false);
        let text = "not allowed: 255.255.255.255 is a broadcast address; name it in \
                    [runtime.sockets] connect";
        assert_eq!(
            refusal_by_the_socket(&mut plc, text),
            (("NotAllowed".to_string(), 1), text.to_string())
        );

        // The socket is open and its link connected after every refusal, which recorded nothing.
        assert!(plc.bool("u.Ready"));
        assert_eq!(plc.word("u.State").0, "Connected");
        assert_eq!(
            plc.kinds(),
            [Kind::Connected],
            "a refused send records no event"
        );

        // It still sends: 2 bytes, then a datagram without bytes.
        plc.set("remote_host", Value::String(SmolStr::new("127.0.0.1")));
        for length in [2usize, 0] {
            edge(&mut plc, u32::try_from(length).expect("a length"), false);
            plc.scan_until("the send is done", |plc| plc.bool("u.Done"));
            assert!(!plc.bool("u.Error"), "{}", plc.text("u.LastError"));
            let (datagram, from) = peer.receive();
            assert_eq!(datagram.len(), length, "a datagram of that length");
            assert_eq!(from.port(), port);
        }
        Ok(())
    });
}

/// Catches a send to a name that never resolves that is given another cause or text, that closes
/// the socket, records an event or fails the link, or that stops the socket from sending again
/// (§6 item 3, §7): the name is under `.invalid`, which never resolves (RFC 6761), and `connect`
/// names it, so that the runtime asks for it. The send fails with `CannotResolve` and a text that
/// names the host, the socket stays open and the link `Connected`, and a send to the test's socket
/// after it goes out as one datagram.
#[test]
fn a_send_to_a_name_that_does_not_resolve_fails_and_leaves_the_socket_open() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let connect = [format!("nothing.invalid:{}", peer.port), peer.entry()];
        let mut plc = Plc::new(&connect, &[entry(port)]);
        plc.open(port)?;
        plc.set(
            "remote_host",
            Value::String(SmolStr::new("nothing.invalid")),
        );
        plc.set("remote_port", Value::UInt(peer.port));
        plc.set("tx_length", Value::UDInt(2));
        plc.set("send", Value::Bool(true));
        plc.scan_until("the send fails", |plc| plc.bool("u.Error"));
        assert_eq!(plc.word("u.ErrorID"), ("CannotResolve".to_string(), 2));
        let text = plc.text("u.LastError");
        assert!(text.starts_with("cannot resolve nothing.invalid"), "{text}");
        assert!(plc.bool("u.Ready"), "the socket stays open");
        assert_eq!(plc.word("u.State").0, "Connected");
        assert_eq!(
            plc.kinds(),
            [Kind::Connected],
            "a failed send records nothing"
        );

        plc.set("remote_host", Value::String(SmolStr::new("127.0.0.1")));
        edge(&mut plc, 2, false);
        plc.scan_until("the send is done", |plc| plc.bool("u.Done"));
        assert_eq!(peer.receive().0, [1, 2]);
        Ok(())
    });
}
