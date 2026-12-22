//! The calls that are not about moving bytes (specification 49 §14 items 3, 4, 5 and 9): blocking
//! sockets, the table of slots, select, the options, the conversions and the arguments a call
//! refuses.

use std::net::TcpListener;
use std::time::{Duration, Instant};

use trust_runtime::value::Value;
use trust_runtime_core::sockets::codesys::code;

use super::{entry, err, free_port, Call, Plc, FIONBIO, LOOPBACK, MSG_DONTWAIT, TYPES};

/// The server of a test, which accepts without blocking, and its port.
fn server() -> (TcpListener, u16) {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    server.set_nonblocking(true).expect("a non-blocking server");
    let port = server.local_addr().expect("its address").port();
    (server, port)
}

/// Catches a call on a blocking socket that waits, connects, or answers another code, a refusal
/// that leaves no word or count behind, and a socket that stays refused after `SOCKET_FIONBIO`
/// (§14 item 5): a stream socket is blocking until `SysSockIoctl` says otherwise, so
/// `SysSockConnect`, `SysSockSend` and `SysSockRecv` each answer `ERR_NOT_SUPPORTED` (16#18) with 0
/// bytes; the socket's `LastError` names the last call in the words `SysSockRecv refused: the socket
/// is blocking; make it non-blocking with SysSockIoctl and SOCKET_FIONBIO` and `Refusals` counts 3;
/// the test's server sees no connection; after `SOCKET_FIONBIO` the connect answers
/// `ERR_SOCK_WOULDBLOCK` and then `ERR_OK`, and the server sees the connection.
#[test]
fn a_blocking_socket_is_refused_and_does_nothing_until_it_is_made_non_blocking() {
    let (server, port) = server();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.address(LOOPBACK, port);
    plc.set("size", Value::DInt(4));
    assert_eq!(plc.call(Call::Connect).0, err::NOT_SUPPORTED);
    assert_eq!(plc.call(Call::Send), (err::NOT_SUPPORTED, 0));
    assert_eq!(plc.call(Call::Recv), (err::NOT_SUPPORTED, 0));
    assert_eq!(
        plc.text("SysSocket.Info[1].LastError"),
        "SysSockRecv refused: the socket is blocking; make it non-blocking with SysSockIoctl and SOCKET_FIONBIO"
    );
    assert_eq!(plc.udint("SysSocket.Info[1].Refusals"), 3);
    plc.idle(60);
    assert!(
        matches!(server.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
        "the refused connect did nothing on the network"
    );

    plc.non_blocking(0);
    assert_eq!(plc.call(Call::Connect).0, err::WOULDBLOCK);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    let until = Instant::now() + Duration::from_secs(10);
    while server.accept().is_err() {
        assert!(Instant::now() < until, "the server sees the connection");
        plc.idle(1);
    }
}

/// Catches a close that wipes the words of a refusal before the program can read them, and a new
/// socket that inherits the words or the count of the one before (§14 item 5): a connect on a
/// blocking socket is refused, and the socket is closed; `SysSocket.Info[1].LastError` still says
/// `SysSockConnect refused: the socket is blocking; make it non-blocking with SysSockIoctl and
/// SOCKET_FIONBIO` and `Refusals` counts 1; a new socket takes slot 1 and has no words and no count.
#[test]
fn the_words_of_a_refusal_stay_after_the_socket_is_closed_until_a_new_socket_takes_the_slot() {
    let mut plc = Plc::new(&[], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.address(LOOPBACK, free_port());
    assert_eq!(plc.call(Call::Connect).0, err::NOT_SUPPORTED);
    plc.set("slot", Value::Int(0));
    assert_eq!(plc.call(Call::Close).0, err::OK);
    plc.idle(2);
    assert_eq!(
        plc.text("SysSocket.Info[1].LastError"),
        "SysSockConnect refused: the socket is blocking; make it non-blocking with SysSockIoctl and SOCKET_FIONBIO"
    );
    assert_eq!(plc.udint("SysSocket.Info[1].Refusals"), 1);

    assert_eq!(plc.create(1, 1), (err::OK, 0));
    assert_eq!(plc.text("SysSocket.Info[1].LastError"), "");
    assert_eq!(plc.udint("SysSocket.Info[1].Refusals"), 0);
}

/// Catches a flag that is ignored or refused on a call that waits for nothing (§14 items 4 and 5):
/// on a socket made blocking again, a receive without a flag is refused (`ERR_NOT_SUPPORTED`), and
/// one with `SOCKET_MSG_DONTWAIT` (8) is taken as non-blocking: it answers `ERR_SOCK_WOULDBLOCK`
/// while nothing came, and the 3 bytes `hey` once the server sent them; another flag,
/// `SOCKET_MSG_PEEK` (2), answers `ERR_NOT_SUPPORTED`.
#[test]
fn a_call_with_msg_dontwait_is_non_blocking_on_a_blocking_socket() {
    let (server, port) = server();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    plc.call(Call::Connect);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    let until = Instant::now() + Duration::from_secs(10);
    let mut peer = loop {
        match server.accept() {
            Ok((peer, _)) => break peer,
            Err(_) => {
                assert!(Instant::now() < until, "the server sees the connection");
                plc.idle(1);
            }
        }
    };
    peer.set_nonblocking(false).expect("a blocking peer");

    plc.set("slot", Value::Int(0));
    plc.set("option", Value::DInt(FIONBIO));
    plc.set("value", Value::DInt(0));
    assert_eq!(plc.call(Call::Ioctl).0, err::OK, "blocking again");
    plc.set("size", Value::DInt(10));
    plc.set("flags", Value::DInt(0));
    assert_eq!(plc.call(Call::Recv), (err::NOT_SUPPORTED, 0));
    plc.set("flags", Value::DInt(2));
    assert_eq!(
        plc.call(Call::Recv),
        (err::NOT_SUPPORTED, 0),
        "SOCKET_MSG_PEEK"
    );
    plc.set("flags", Value::DInt(MSG_DONTWAIT));
    assert_eq!(plc.call(Call::Recv), (err::WOULDBLOCK, 0));
    std::io::Write::write_all(&mut peer, b"hey").expect("the server's bytes");
    assert_eq!(plc.call_until_ready(Call::Recv), (err::OK, 3));
    assert_eq!(plc.bytes("Main.rxbuf", 3), b"hey");
}

/// What `SysSockSelect` answers for the socket at handle `slot` in all three sets, with a timeout
/// of `seconds`: its code, the number of ready handles, and which sets still hold the handle (bit 0
/// the one for reading, 1 for writing and 2 for failures).
pub(super) fn select(plc: &mut Plc, slot: i16, seconds: i32) -> (u32, i32, i32) {
    plc.set("slot", Value::Int(slot));
    plc.call(Call::FdZero);
    plc.call(Call::FdInitRead);
    plc.call(Call::FdInitWrite);
    plc.call(Call::FdInitExcept);
    plc.set("seconds", Value::DInt(seconds));
    let (code, _) = plc.call(Call::Select);
    let ready = plc.dint("ready");
    plc.call(Call::FdIsset);
    (code, ready, plc.dint("value"))
}

/// What [`select`] answers for the listener at handle `slot`, without a timeout, once it is ready:
/// the runtime writes the layer's servers only after a scan with a call of the layer, so that the
/// first answer after scans without one does not know of a client. The last answer when the listener
/// is not ready after twenty.
pub(super) fn select_until_ready(plc: &mut Plc, slot: i16) -> (u32, i32, i32) {
    let mut answer = select(plc, slot, 0);
    for _ in 0..20 {
        if answer.0 == err::OK {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        answer = select(plc, slot, 0);
    }
    answer
}

/// Catches a select that waits, reports a socket ready that is not, never reports one, or lets a
/// wait without end through (§14 items 5 and 9): a connected socket with nothing held is ready for
/// writing only (code `ERR_OK`, 1 handle, mask 2); once the server's 2 bytes are held it is ready for
/// reading too (2 handles, mask 3); a socket that is not connected is in no set, so a select over
/// it answers `ERR_SOCK_TIMEDOUT` (16#20A) with 0 handles and an empty mask, at once for a timeout
/// of 5 s as for 0; a timeout of -1 s, which waits without end, answers `ERR_NOT_SUPPORTED` and the
/// socket's `Refusals` counts it.
#[test]
fn select_reports_what_is_ready_without_waiting_and_refuses_to_wait_without_end() {
    let (server, port) = server();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    plc.call(Call::Connect);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    let until = Instant::now() + Duration::from_secs(10);
    let mut peer = loop {
        match server.accept() {
            Ok((peer, _)) => break peer,
            Err(_) => {
                assert!(Instant::now() < until, "the server sees the connection");
                plc.idle(1);
            }
        }
    };
    peer.set_nonblocking(false).expect("a blocking peer");

    assert_eq!(select(&mut plc, 0, 0), (err::OK, 1, 2), "writable only");
    std::io::Write::write_all(&mut peer, b"hi").expect("the server's bytes");
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let answer = select(&mut plc, 0, 0);
        if answer.2 & 1 == 1 {
            assert_eq!(answer, (err::OK, 2, 3), "readable and writable");
            break;
        }
        assert!(
            Instant::now() < until,
            "the bytes become readable within 10 s"
        );
    }

    assert_eq!(plc.create(1, 1), (err::OK, 0));
    plc.non_blocking(1);
    let started = Instant::now();
    assert_eq!(select(&mut plc, 1, 5), (err::TIMEDOUT, 0, 0));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "a timeout of 5 s does not wait"
    );
    assert_eq!(select(&mut plc, 1, 0), (err::TIMEDOUT, 0, 0));
    assert_eq!(select(&mut plc, 1, -1).0, err::NOT_SUPPORTED);
    assert_eq!(plc.udint("SysSocket.Info[2].Refusals"), 1);
}

/// Catches a table of the wrong size, a slot that is not free again once its socket is closed and
/// its block written, and a handle of a closed socket that still names a socket (§14 items 3 and 4):
/// 16 sockets can exist at once, a 17th `SysSockCreate` answers `RTS_INVALID_HANDLE` with
/// `ERR_SOCK_NOBUFFER` (16#205), closing the connected one answers `ERR_OK` and shuts its
/// connection, the closed handle names no socket (`ERR_SOCK_NOTSOCKET`, 16#202) from the call
/// after, and the scan after the close a new socket is created (slot reuse), whose handle is the
/// one the closed socket had, as a pointer into the slot's tag.
#[test]
fn sixteen_sockets_are_the_most_and_a_closed_slot_is_free_the_scan_after() {
    let (server, port) = server();
    let mut plc = Plc::new(&[entry(port)], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    plc.call(Call::Connect);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK);
    for slot in 1..16 {
        assert_eq!(plc.create(slot, 1), (err::OK, 0), "socket {}", slot + 1);
        assert!(plc.bool("valid"));
    }
    assert_eq!(plc.create(16, 1).0, err::NOBUFFER, "the 17th");
    assert!(!plc.bool("valid"), "RTS_INVALID_HANDLE");

    plc.set("slot", Value::Int(0));
    assert_eq!(plc.call(Call::Close).0, err::OK);
    plc.set("size", Value::DInt(4));
    assert_eq!(plc.call(Call::Recv), (err::NOTSOCKET, 0), "a closed handle");
    assert_eq!(
        plc.create(16, 1),
        (err::OK, 0),
        "the slot is free the scan after"
    );
    assert!(plc.bool("valid"));
    let until = Instant::now() + Duration::from_secs(10);
    let (mut peer, _) = loop {
        match server.accept() {
            Ok(accepted) => break accepted,
            Err(_) => {
                assert!(Instant::now() < until, "the server saw the connection");
                plc.idle(1);
            }
        }
    };
    let mut byte = [0u8; 1];
    peer.set_nonblocking(false).expect("a blocking peer");
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a timeout");
    assert_eq!(
        std::io::Read::read(&mut peer, &mut byte).expect("an end"),
        0,
        "closed"
    );
}

/// Catches a call that works on an argument it should refuse or answers the wrong code (§14 items
/// 4 and 6): `SysSockCreate` answers `ERR_SOCK_AFUNSUPPORTED` (16#203) for another family than
/// `SOCKET_AF_INET`, `ERR_SOCK_PROTOUNSUPPORTED` (16#204) for a raw socket, a stream with the UDP
/// protocol and a datagram socket with the TCP protocol; a handle that names no socket answers
/// `ERR_SOCK_NOTSOCKET` (16#202) from close, ioctl and receive; a receive of 0 bytes answers
/// `ERR_PARAMETER` (16#2) and one with `SOCKET_MSG_PEEK` `ERR_NOT_SUPPORTED` (16#18); `SysSockSend`
/// on a datagram socket and `SysSockSendTo` on a stream socket answer `ERR_NOT_SUPPORTED`; a second
/// bind, a listen without a bind and a listen of backlog 0 answer `ERR_PARAMETER`; connect on a
/// datagram socket answers `ERR_NOT_SUPPORTED`.
#[test]
fn a_call_with_an_argument_it_refuses_answers_the_code_of_item_4() {
    let port = free_port();
    let mut plc = Plc::new(&[], &[]);
    plc.set("family", Value::Int(3));
    assert_eq!(plc.create(0, 1).0, err::AFUNSUPPORTED);
    assert!(!plc.bool("valid"));
    plc.set("family", Value::Int(2));
    assert_eq!(plc.create(0, 3).0, err::PROTOUNSUPPORTED, "SOCK_RAW");
    plc.set("proto", Value::DInt(17));
    assert_eq!(
        plc.create(0, 1).0,
        err::PROTOUNSUPPORTED,
        "a stream with UDP"
    );
    plc.set("proto", Value::DInt(6));
    assert_eq!(
        plc.create(0, 2).0,
        err::PROTOUNSUPPORTED,
        "a datagram socket with TCP"
    );
    plc.set("proto", Value::DInt(0));

    plc.set("slot", Value::Int(5));
    assert_eq!(plc.call(Call::Close).0, err::NOTSOCKET, "no handle");
    plc.set("option", Value::DInt(FIONBIO));
    assert_eq!(plc.call(Call::Ioctl).0, err::NOTSOCKET);
    plc.set("size", Value::DInt(4));
    assert_eq!(plc.call(Call::Recv), (err::NOTSOCKET, 0));

    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    assert_eq!(plc.create(1, 2), (err::OK, 0));
    plc.non_blocking(1);
    plc.set("slot", Value::Int(0));
    plc.set("size", Value::DInt(0));
    assert_eq!(plc.call(Call::Recv), (err::PARAMETER, 0));
    plc.set("size", Value::DInt(4));
    plc.set("flags", Value::DInt(2));
    assert_eq!(plc.call(Call::Recv), (err::NOT_SUPPORTED, 0));
    plc.set("flags", Value::DInt(0));
    plc.set("slot", Value::Int(1));
    assert_eq!(
        plc.call(Call::Send),
        (err::NOT_SUPPORTED, 0),
        "a datagram socket sends with SendTo"
    );
    plc.address(LOOPBACK, port);
    assert_eq!(
        plc.call(Call::Connect).0,
        err::NOT_SUPPORTED,
        "a datagram socket does not connect"
    );
    plc.set("slot", Value::Int(0));
    assert_eq!(
        plc.call(Call::SendTo),
        (err::NOT_SUPPORTED, 0),
        "a stream socket sends with Send"
    );

    plc.set("backlog", Value::DInt(1));
    assert_eq!(plc.call(Call::Listen).0, err::PARAMETER, "not bound");
    assert_eq!(plc.call(Call::Bind).0, err::OK);
    assert_eq!(plc.call(Call::Bind).0, err::PARAMETER, "a second bind");
    plc.set("backlog", Value::DInt(0));
    assert_eq!(plc.call(Call::Listen).0, err::PARAMETER, "a backlog of 0");
}

/// Catches an option or a command that answers the wrong code or value (§14 item 4): `SysSockIoctl`
/// of another command answers `ERR_NOT_SUPPORTED` and `SOCKET_FIONREAD` gives 0 bytes with nothing
/// held; `SysSockSetOption` answers `ERR_OK` for `SOCKET_SO_KEEPALIVE` and `SOCKET_SO_RCVBUF` and
/// `ERR_NOT_SUPPORTED` for another option (16#7777); `SysSockGetOption` gives `SOCKET_SO_TYPE` 1 for a
/// stream and 2 for a datagram socket and `SOCKET_SO_ERROR` 0 for no pending failure; `SysSockShutdown`
/// with `SOCKET_SD_BOTH` (2) answers `ERR_OK`, one direction (1) `ERR_NOT_SUPPORTED` and 7
/// `ERR_PARAMETER`.
#[test]
fn options_commands_and_shutdown_answer_as_item_4_says() {
    let mut plc = Plc::new(&[], &[]);
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    assert_eq!(plc.create(1, 2), (err::OK, 0));
    plc.set("slot", Value::Int(0));
    plc.set("option", Value::DInt(0x5421));
    plc.set("value", Value::DInt(0));
    assert_eq!(plc.call(Call::Ioctl).0, err::NOT_SUPPORTED);
    plc.set("option", Value::DInt(1));
    plc.set("value", Value::DInt(77));
    assert_eq!(plc.call(Call::Ioctl).0, err::OK);
    assert_eq!(plc.dint("value"), 0, "SOCKET_FIONREAD with nothing held");

    plc.set("level", Value::DInt(0xFFFF));
    plc.set("value", Value::DInt(1));
    for (option, answer) in [
        (0x8, err::OK),
        (0x1002, err::OK),
        (0x7777, err::NOT_SUPPORTED),
    ] {
        plc.set("option", Value::DInt(option));
        assert_eq!(plc.call(Call::SetOption).0, answer, "option {option:#x}");
    }
    plc.set("option", Value::DInt(0x1008));
    assert_eq!(plc.call(Call::GetOption).0, err::OK);
    assert_eq!(plc.dint("value"), 1, "SOCKET_SO_TYPE of a stream");
    plc.set("slot", Value::Int(1));
    assert_eq!(plc.call(Call::GetOption).0, err::OK);
    assert_eq!(plc.dint("value"), 2, "SOCKET_SO_TYPE of a datagram socket");
    plc.set("option", Value::DInt(0x1007));
    plc.set("value", Value::DInt(9));
    assert_eq!(plc.call(Call::GetOption).0, err::OK);
    assert_eq!(plc.dint("value"), 0, "SOCKET_SO_ERROR");

    for (how, answer) in [(2, err::OK), (1, err::NOT_SUPPORTED), (7, err::PARAMETER)] {
        plc.set("value", Value::DInt(how));
        assert_eq!(plc.call(Call::Shutdown).0, answer, "how {how}");
    }
}

/// Catches a byte order or an address conversion that is wrong or reads a bad address as good
/// (§14 item 4): `SysSockHtons(16#1234)` is 16#3412 and `SysSockHtonl(16#0A000107)` is 16#0701000A (the
/// bytes 10, 0, 1 and 7 in memory order, which is 10.0.1.7); `SysSockInetAddr` of `10.0.1.7` gives the
/// address 16#0701000A in network order (16#0A000107 in host order once converted back), `SysSockInetNtoa`
/// of the host-order address 16#0A000107 gives `10.0.1.7`, and `10.0.1.256`, `10.0.1` and
/// `10.0.1.7.` answer `ERR_PARAMETER`.
#[test]
fn byte_order_and_address_conversions_give_the_values_of_item_4() {
    let mut plc = Plc::new(&[], &[]);
    plc.set("port", Value::UInt(0x1234));
    plc.set("ip", Value::UDInt(0x0A00_0107));
    plc.call(Call::ByteOrder);
    assert_eq!(plc.uint("fromPort"), 0x3412);
    assert_eq!(plc.udint("fromIp"), 0x0701_000A);

    plc.set("msg", Value::String("10.0.1.7".into()));
    assert_eq!(plc.call(Call::InetAddr).0, err::OK);
    assert_eq!(plc.udint("fromIp"), 0x0A00_0107, "back in host order");
    plc.set("ip", Value::UDInt(0x0A00_0107));
    plc.set("msg", Value::String("".into()));
    assert_eq!(plc.call(Call::InetNtoa).0, err::OK);
    assert_eq!(plc.text("msg"), "10.0.1.7");
    for bad in ["10.0.1.256", "10.0.1", "10.0.1.7.", "10.0.1.x", ""] {
        plc.set("msg", Value::String(bad.into()));
        assert_eq!(plc.call(Call::InetAddr).0, err::PARAMETER, "{bad:?}");
    }
}

/// Catches a constant of the library that is not the value the core's table answers, which would
/// make a program's test of a code differ from what the runtime gives (§14 items 1 and 6): every
/// code of the core's `code` module has an `Errors` constant of that name in `types.st` with the same
/// value.
#[test]
fn the_errors_constants_of_the_library_have_the_values_of_the_cores_table() {
    let table = [
        ("ERR_OK", code::OK),
        ("ERR_FAILED", code::FAILED),
        ("ERR_PARAMETER", code::PARAMETER),
        ("ERR_NOT_SUPPORTED", code::NOT_SUPPORTED),
        ("ERR_SECURITY_CHECKS_FAILED", code::SECURITY_CHECKS_FAILED),
        ("ERR_SOCK_NOTINITIALIZED", code::SOCK_NOTINITIALIZED),
        ("ERR_SOCK_NOTSOCKET", code::SOCK_NOTSOCKET),
        ("ERR_SOCK_AFUNSUPPORTED", code::SOCK_AFUNSUPPORTED),
        ("ERR_SOCK_PROTOUNSUPPORTED", code::SOCK_PROTOUNSUPPORTED),
        ("ERR_SOCK_NOBUFFER", code::SOCK_NOBUFFER),
        ("ERR_SOCK_WOULDBLOCK", code::SOCK_WOULDBLOCK),
        ("ERR_SOCK_ADDRINUSE", code::SOCK_ADDRINUSE),
        ("ERR_SOCK_CONNREFUSED", code::SOCK_CONNREFUSED),
        ("ERR_SOCK_TIMEDOUT", code::SOCK_TIMEDOUT),
        ("ERR_SOCK_HOSTNOTFOUND", code::SOCK_HOSTNOTFOUND),
        ("ERR_SOCK_HOSTUNREACHABLE", code::SOCK_HOSTUNREACHABLE),
        ("ERR_SOCK_ISCONNECTED", code::SOCK_ISCONNECTED),
        ("ERR_SOCK_NOTCONNECTED", code::SOCK_NOTCONNECTED),
        ("ERR_SOCK_MSGSIZE", code::SOCK_MSGSIZE),
        ("ERR_SOCK_CLOSED", code::SOCK_CLOSED),
    ];
    for (name, value) in table {
        let line = TYPES
            .lines()
            .find(|line| {
                line.trim_start()
                    .starts_with(&format!("{name} : UDINT := 16#"))
            })
            .unwrap_or_else(|| panic!("{name} is declared in types.st"));
        let text = line
            .split("16#")
            .nth(1)
            .expect("a value")
            .trim_end_matches(';');
        assert_eq!(
            u32::from_str_radix(text, 16).expect("a hexadecimal value"),
            value,
            "{name}"
        );
    }
}
