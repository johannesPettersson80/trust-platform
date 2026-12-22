//! A datagram socket through the SysSock calls (specification 49 §14 items 4 and 7), and the rule
//! that `SysSockSendTo` has no rule of its own: it sends through the `Comm.UdpSocket` of its
//! socket, so that the runtime checks each destination as it checks a block's.

use std::net::UdpSocket;
use std::time::Duration;

use trust_runtime::value::Value;

use super::{entry, err, free_udp_port, on_free_ports, Call, Plc, Taken, LOOPBACK};

/// The test's own UDP socket on a port the system chose, which the program sends to and receives
/// from.
fn peer() -> (UdpSocket, u16) {
    let socket = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let port = socket.local_addr().expect("its address").port();
    (socket, port)
}

/// Catches a datagram that arrives in parts or without its sender, two datagrams that merge or one
/// that is taken twice, and a send that leaves as several datagrams or from another port (§14
/// items 4 and 7): the program creates a datagram socket, makes it non-blocking and binds it to
/// `127.0.0.1` and a port that `listen` allows; the test's socket sends it `one` (3 bytes) and
/// `three` (5 bytes), and two calls of `SysSockRecvFrom` answer one datagram each, 3 bytes and
/// then 5, each with the sender 127.0.0.1 and the test's port; a third answers
/// `ERR_SOCK_WOULDBLOCK`; `SysSockGetSockName` gives the address it was bound to; `SysSockSendTo` of
/// `abc` to the test's socket leaves as one datagram of 3 bytes from the bound port.
#[test]
fn a_datagram_socket_binds_takes_one_datagram_a_call_with_its_sender_and_sends_one() {
    on_free_ports(|| {
        let (socket, peer_port) = peer();
        let port = free_udp_port();
        let mut plc = Plc::new(&[entry(peer_port)], &[port.to_string()]);
        assert_eq!(plc.create(0, 2), (err::OK, 0));
        assert!(plc.bool("valid"));
        plc.non_blocking(0);
        plc.address(LOOPBACK, port);
        assert_eq!(
            plc.call(Call::Bind).0,
            err::OK,
            "SysSockBind answers at once"
        );
        assert_eq!(plc.call(Call::GetSockName).0, err::OK);
        assert_eq!(
            (plc.udint("fromIp"), plc.uint("fromPort")),
            (LOOPBACK, port),
            "the socket's name is the address it was bound to"
        );
        plc.set("size", Value::DInt(100));
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !plc.bool("SysSocket.Udp[1].Ready") {
            let (code, _) = plc.call(Call::RecvFrom);
            if plc.word("SysSocket.Udp[1].ErrorID").0 == "PortInUse" {
                return Err(Taken(port));
            }
            assert_eq!(code, err::WOULDBLOCK, "nothing came yet");
            assert!(
                std::time::Instant::now() < until,
                "the socket opens within 10 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }

        socket
            .send_to(b"one", ("127.0.0.1", port))
            .expect("a datagram");
        socket
            .send_to(b"three", ("127.0.0.1", port))
            .expect("a datagram");
        assert_eq!(plc.call_until_ready(Call::RecvFrom), (err::OK, 3));
        assert_eq!(plc.bytes("Main.rxbuf", 3), b"one");
        assert_eq!(
            (plc.udint("fromIp"), plc.uint("fromPort")),
            (LOOPBACK, peer_port)
        );
        assert_eq!(plc.call_until_ready(Call::RecvFrom), (err::OK, 5));
        assert_eq!(plc.bytes("Main.rxbuf", 5), b"three");
        assert_eq!(
            (plc.udint("fromIp"), plc.uint("fromPort")),
            (LOOPBACK, peer_port)
        );
        assert_eq!(plc.call(Call::RecvFrom).0, err::WOULDBLOCK);

        plc.load("abc");
        plc.address(LOOPBACK, peer_port);
        assert_eq!(plc.call_until_ready(Call::SendTo), (err::OK, 3));
        plc.idle(2);
        let mut buffer = [0u8; 64];
        let (count, from) = socket.recv_from(&mut buffer).expect("the datagram");
        assert_eq!(&buffer[..count], b"abc");
        assert_eq!(from.port(), port, "it leaves from the bound port");
        Ok(())
    });
}

/// Catches a second datagram of a scan that takes the place of the first, which then never leaves,
/// or that says it was sent (§14 item 7: a scan sends one datagram): two calls of `SysSockSendTo`
/// of `abc` in one scan answer `ERR_OK` with 3 and `ERR_SOCK_WOULDBLOCK` with 0; the test's socket
/// gets one datagram. A call of a later scan is taken again, and the socket gets a second one.
#[test]
fn a_scan_sends_one_datagram_and_refuses_the_second() {
    let (socket, port) = peer();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(plc.create(0, 2), (err::OK, 0));
    plc.non_blocking(0);
    plc.load("abc");
    plc.address(LOOPBACK, port);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let mut answers = plc.twice(Call::SendToTwice);
    while answers[0].0 == err::WOULDBLOCK {
        assert!(
            std::time::Instant::now() < until,
            "the socket opens within 10 s"
        );
        std::thread::sleep(Duration::from_millis(5));
        answers = plc.twice(Call::SendToTwice);
    }
    assert_eq!(answers, [(err::OK, 3), (err::WOULDBLOCK, 0)]);
    let mut buffer = [0u8; 64];
    plc.idle(2);
    let (count, _) = socket.recv_from(&mut buffer).expect("the first datagram");
    assert_eq!(&buffer[..count], b"abc");
    socket
        .set_nonblocking(true)
        .expect("a look without waiting");
    assert!(socket.recv_from(&mut buffer).is_err(), "and no second one");

    assert_eq!(plc.call_until_ready(Call::SendTo), (err::OK, 3), "again");
    plc.idle(2);
    socket.set_nonblocking(false).expect("a read that waits");
    let (count, _) = socket.recv_from(&mut buffer).expect("another datagram");
    assert_eq!(&buffer[..count], b"abc");
}

/// What a socket made a send of: whether the runtime refused it, and its cause and text, as the
/// block that sent it shows them once the send is over.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    error: bool,
    cause: (String, i64),
    text: String,
}

/// What the block at `path` shows.
fn outcome(plc: &Plc, path: &str) -> Outcome {
    Outcome {
        error: plc.bool(&format!("{path}.Error")),
        cause: plc.word(&format!("{path}.ErrorID")),
        text: plc.text(&format!("{path}.LastError")),
    }
}

/// A send through the program's own `Comm.UdpSocket` of `bytes` datagram bytes to `host` and
/// `port`, which runs scans until the block is not busy.
fn send_by_block(plc: &mut Plc, host: &str, port: u16) -> Outcome {
    plc.set("u_host", Value::String(host.into()));
    plc.set("u_port", Value::UInt(port));
    plc.set("u_length", Value::UDInt(4));
    plc.set("u_send", Value::Bool(false));
    plc.scan();
    plc.set("u_send", Value::Bool(true));
    plc.scan();
    plc.set("u_send", Value::Bool(false));
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while plc.bool("u.Busy") {
        assert!(
            std::time::Instant::now() < until,
            "the block's send is over within 10 s"
        );
        std::thread::sleep(Duration::from_millis(5));
        plc.scan();
    }
    outcome(plc, "u")
}

/// A send through `SysSockSendTo` of 3 bytes to `ip` and `port`, with `SysSockRecvFrom` called once
/// a scan after it until a write shows the send over, done or refused (item 2). Gives the code that
/// the last of these calls answered, `ERR_SOCK_WOULDBLOCK` unless it reported a refusal, and what the
/// socket's block showed of the send.
fn send_by_sendto(plc: &mut Plc, ip: u32, port: u16) -> (u32, Outcome) {
    plc.address(ip, port);
    plc.set("slot", Value::Int(0));
    plc.set("size", Value::DInt(3));
    assert_eq!(
        plc.call_until_ready(Call::SendTo),
        (err::OK, 3),
        "the send is taken"
    );
    plc.set("size", Value::DInt(16));
    let until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let reported = plc.call(Call::RecvFrom).0;
        let shown = outcome(plc, "SysSocket.Udp[1]");
        if shown.error || plc.bool("SysSocket.Udp[1].Done") {
            return (reported, shown);
        }
        assert!(
            std::time::Instant::now() < until,
            "the call's send is over within 10 s"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Catches an address rule of its own in `SysSockSendTo` that decides a destination otherwise than a
/// `Comm.UdpSocket`'s send does, or a refusal that the call never reports (§14 intro and item 7,
/// §3 item 1, §6 item 3, §7): the program holds a `Comm.UdpSocket` and a datagram socket that sends
/// through `SysSockSendTo`, and `connect` lists 127.0.0.1 at the test's port (an address entry),
/// the network 127.0.0.0/30 at a second port, 127.0.0.3 at a third port (an address entry), and
/// `localhost` at a fourth port (a host-name entry, which allows no address given as a number).
/// For each destination both sends are decided alike: 127.0.0.1 at the first port is sent by both and
/// the test's socket receives both datagrams, the block's first 4 bytes 1, 2, 3, 4 and `abc`; 127.0.0.1 at a port no
/// entry names is refused by both with `not allowed: 127.0.0.1:<port> is not in [runtime.sockets]
/// connect`; 127.0.0.3 at the network's port is the network's broadcast address, which a network
/// entry never allows, refused by both with `not allowed: 127.0.0.3 is a broadcast address; name it
/// in [runtime.sockets] connect`; 127.0.0.3 at the port that names it as an address entry is
/// allowed by both; 127.0.0.1 at the host-name entry's port is refused by both as not listed. A
/// refusal is answered by the call that follows the send as `ERR_SECURITY_CHECKS_FAILED` (16#39).
#[test]
fn sendto_decides_each_destination_as_a_comm_udpsocket_does() {
    let (socket, listed) = peer();
    let network = listed + 1;
    let named = listed + 2;
    let by_name = listed + 3;
    let unlisted = listed + 4;
    let connect = [
        entry(listed),
        format!("127.0.0.0/30:{network}"),
        format!("127.0.0.3:{named}"),
        format!("localhost:{by_name}"),
    ];
    let mut plc = Plc::new(&connect, &[]);
    plc.set("u_enable", Value::Bool(true));
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !plc.bool("u.Ready") {
        plc.scan();
        assert!(
            std::time::Instant::now() < until,
            "the block's socket opens within 10 s"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(plc.create(0, 2), (err::OK, 0));
    plc.non_blocking(0);
    plc.load("abc");

    let not_listed =
        |port: u16| format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect");
    let broadcast =
        "not allowed: 127.0.0.3 is a broadcast address; name it in [runtime.sockets] connect";
    let destinations: [(&str, u32, u16, Option<String>); 5] = [
        ("127.0.0.1", LOOPBACK, listed, None),
        ("127.0.0.1", LOOPBACK, unlisted, Some(not_listed(unlisted))),
        (
            "127.0.0.3",
            0x7F00_0003,
            network,
            Some(broadcast.to_string()),
        ),
        ("127.0.0.3", 0x7F00_0003, named, None),
        ("127.0.0.1", LOOPBACK, by_name, Some(not_listed(by_name))),
    ];
    for (host, ip, port, refusal) in destinations {
        let by_block = send_by_block(&mut plc, host, port);
        let (reported, by_socket) = send_by_sendto(&mut plc, ip, port);
        assert_eq!(by_block, by_socket, "the same decision for {host}:{port}");
        match refusal {
            Some(text) => {
                assert_eq!(
                    by_socket.cause,
                    ("NotAllowed".to_string(), 1),
                    "{host}:{port}"
                );
                assert_eq!(by_socket.text, text);
                assert_eq!(
                    reported,
                    err::SECURITY_CHECKS_FAILED,
                    "the call that follows reports it"
                );
            }
            None => {
                assert_ne!(by_socket.cause.0, "NotAllowed", "{host}:{port} is allowed");
                assert_eq!(reported, err::WOULDBLOCK, "no refusal to report");
            }
        }
    }
    // The two sends to the listed destination, the block's and the call's, were the only ones sent
    // to the test's socket.
    let mut buffer = [0u8; 64];
    let (count, _) = socket.recv_from(&mut buffer).expect("the block's datagram");
    assert_eq!(&buffer[..count], &[1, 2, 3, 4]);
    let (count, _) = socket.recv_from(&mut buffer).expect("the call's datagram");
    assert_eq!(&buffer[..count], b"abc");
}
