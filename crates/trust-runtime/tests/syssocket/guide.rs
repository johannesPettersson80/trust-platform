//! The chapter *SysSocket (CODESYS)* of the Comm library guide (specification 49 §14 item 12): each
//! program in its code blocks builds under the CODESYS profile with the layer's library and does
//! what the chapter says of it, against peers the test plays on this computer, and the answers the
//! chapter lists are the codes the library declares.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::time::Duration;

use trust_runtime_core::sockets::codesys::code;

use super::{entry, err, free_port, free_udp_port, on_free_ports, Plc, Taken, TYPES};

/// The chapter's text: the guide from its heading to the next chapter.
fn chapter() -> String {
    let guide = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/guides/COMM_LIBRARY_GUIDE.md"
    ))
    .expect("the Comm guide");
    let from = guide
        .find("\n## SysSocket (CODESYS)\n")
        .expect("the SysSocket chapter");
    let rest = &guide[from + 1..];
    let until = rest[3..].find("\n## ").map_or(rest.len(), |at| at + 3);
    rest[..until].to_string()
}

/// The program `name` of the chapter: the code block fenced `codesys` that declares it.
fn program(name: &str) -> String {
    chapter()
        .split("```codesys")
        .skip(1)
        .filter_map(|rest| rest.split("```").next())
        .find(|block| block.contains(&format!("PROGRAM {name}\n")))
        .unwrap_or_else(|| panic!("the chapter's program {name}"))
        .to_string()
}

/// The test's own UDP socket, and its port.
fn transmitter() -> (UdpSocket, u16) {
    let socket = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let port = socket.local_addr().expect("its address").port();
    (socket, port)
}

/// Catches a chapter whose table of answers differs from the codes the library declares, which a
/// program that tests an answer would take wrong (§14 item 6): each row of the first table of the
/// chapter, `ERR_...` and its code `16#...`, has the value that `types.st` gives the constant and
/// the core's table gives the code.
#[test]
fn the_chapters_table_of_answers_has_the_codes_the_library_declares() {
    let chapter = chapter();
    let rows: Vec<(String, u32)> = chapter
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let name = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            let value = cells.get(2)?.strip_prefix("16#")?;
            name.starts_with("ERR_").then(|| {
                (
                    name.to_string(),
                    u32::from_str_radix(value, 16).expect("hex"),
                )
            })
        })
        .collect();
    assert!(rows.len() >= 10, "the table's rows: {rows:?}");
    let core = [
        ("ERR_OK", code::OK),
        ("ERR_NOT_SUPPORTED", code::NOT_SUPPORTED),
        ("ERR_SECURITY_CHECKS_FAILED", code::SECURITY_CHECKS_FAILED),
        ("ERR_SOCK_NOBUFFER", code::SOCK_NOBUFFER),
        ("ERR_SOCK_WOULDBLOCK", code::SOCK_WOULDBLOCK),
        ("ERR_SOCK_ADDRINUSE", code::SOCK_ADDRINUSE),
        ("ERR_SOCK_CONNREFUSED", code::SOCK_CONNREFUSED),
        ("ERR_SOCK_TIMEDOUT", code::SOCK_TIMEDOUT),
        ("ERR_SOCK_HOSTNOTFOUND", code::SOCK_HOSTNOTFOUND),
        ("ERR_SOCK_NOTCONNECTED", code::SOCK_NOTCONNECTED),
        ("ERR_SOCK_CLOSED", code::SOCK_CLOSED),
    ];
    for (name, value) in rows {
        let declared = TYPES
            .lines()
            .find(|line| {
                line.trim_start()
                    .starts_with(&format!("{name} : UDINT := 16#"))
            })
            .unwrap_or_else(|| panic!("{name} is declared in types.st"))
            .split("16#")
            .nth(1)
            .and_then(|text| u32::from_str_radix(text.trim_end_matches(';'), 16).ok())
            .expect("a hexadecimal value");
        assert_eq!(declared, value, "{name} in the chapter and in types.st");
        let known = core.iter().find(|(known, _)| *known == name);
        assert_eq!(
            known.map(|(_, code)| *code),
            Some(value),
            "{name} in the core"
        );
    }
}

/// Catches a refusal text in the chapter that is not the one the library writes: the chapter quotes
/// the words a blocking call leaves in `SysSocket.Info[n].LastError`, which `engine.st` composes
/// (§14 item 5). The chapter wraps its lines, so its text is compared with the whitespace collapsed.
#[test]
fn the_chapter_quotes_the_words_a_refused_call_leaves() {
    let words = "refused: the socket is blocking; make it non-blocking with SysSockIoctl and SOCKET_FIONBIO";
    let flat = chapter().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains(words), "the chapter quotes the refusal");
    assert!(
        super::ENGINE.contains(&format!("' {words}'")),
        "the library writes it"
    );
}

/// Catches an example that does not connect, that gives up before the device has answered, that
/// takes the first byte of a reply that comes in parts for the whole, or that does not ask again
/// (§14 item 7): the first `SysSockConnect` answers `ERR_SOCK_WOULDBLOCK` (16#206) and a later one
/// `ERR_OK`; the request is the one byte 16#54, `T`; the device answers the high byte 16#00 and,
/// 150 ms later, the low byte 16#D7, and `Tenths` is 16#D7 = 215 only then, the program staying
/// in state 3 after the first byte; it asks again, state 3 once more.
#[test]
fn the_guides_client_connects_asks_and_collects_the_two_bytes_of_the_reply() {
    let device = TcpListener::bind(("127.0.0.1", 0)).expect("the test's device");
    let port = device.local_addr().expect("its address").port();
    let text = program("Thermometer")
        .replace("'10.0.1.7'", "'127.0.0.1'")
        .replace("SysSockHtons(4001)", &format!("SysSockHtons({port})"));
    let mut plc = Plc::with_program(&text, &[entry(port)], &[]);
    plc.scan();
    assert_eq!(plc.number("Thermometer.State"), 1, "the socket is made");
    plc.scan();
    assert_eq!(
        plc.number("Thermometer.Result"),
        i64::from(err::WOULDBLOCK),
        "the first call starts the connection"
    );
    plc.scan_until("connected", |plc| plc.number("Thermometer.State") == 2);
    assert_eq!(plc.number("Thermometer.Result"), i64::from(err::OK));

    let (mut peer, _) = device.accept().expect("the program's connection");
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    plc.scan_until("the request", |plc| plc.number("Thermometer.State") == 3);
    plc.idle(2);
    let mut request = [0u8; 1];
    peer.read_exact(&mut request).expect("the request");
    assert_eq!(request, [0x54], "the letter T");

    peer.write_all(&[0x00]).expect("the high byte");
    plc.idle(30);
    assert_eq!(
        plc.number("Thermometer.State"),
        3,
        "one byte is not the reply"
    );
    assert_eq!(plc.number("Thermometer.Tenths"), 0);
    peer.write_all(&[0xD7]).expect("the low byte");
    plc.scan_until("the temperature", |plc| {
        plc.number("Thermometer.Tenths") == 215
    });
    plc.scan_until("the next request", |plc| {
        plc.number("Thermometer.State") == 3
    });
}

/// Catches an example that connects where `connect` does not allow it: with an empty list, the call
/// that follows the first `SysSockConnect` answers `ERR_SECURITY_CHECKS_FAILED` (16#39), and the
/// socket's link block shows `NotAllowed` with the text of §7 (§3 item 1, §7, §14 item 7).
#[test]
fn the_guides_client_is_refused_as_a_tcp_client_is_when_connect_leaves_the_device_out() {
    let port = free_port();
    let text = program("Thermometer")
        .replace("'10.0.1.7'", "'127.0.0.1'")
        .replace("SysSockHtons(4001)", &format!("SysSockHtons({port})"));
    let mut plc = Plc::with_program(&text, &[], &[]);
    plc.scan();
    plc.scan();
    plc.scan_until("the refusal", |plc| {
        plc.number("Thermometer.Result") == i64::from(err::SECURITY_CHECKS_FAILED)
    });
    assert_eq!(
        plc.word("SysSocket.Tcp[1].ErrorID"),
        ("NotAllowed".to_string(), 1)
    );
    assert_eq!(
        plc.text("SysSocket.Tcp[1].LastError"),
        format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect")
    );
}

/// Catches an example that does not reach the host whose name it gives, or that a list with the
/// host's name does not let through (§3 item 1, §14 item 4): `connect` lists `localhost` at the
/// device's port, the program connects, the device has its connection, and the block's `Host` is the
/// name.
#[test]
fn the_guides_client_reaches_a_host_by_its_name() {
    let device = TcpListener::bind(("127.0.0.1", 0)).expect("the test's device");
    let port = device.local_addr().expect("its address").port();
    let text = program("ByName")
        .replace("'thermometer.plant.local'", "'localhost'")
        .replace("SysSockHtons(4001)", &format!("SysSockHtons({port})"));
    let mut plc = Plc::with_program(&text, &[format!("localhost:{port}")], &[]);
    plc.scan_until("connected", |plc| plc.bool("ByName.Connected"));
    assert_eq!(plc.number("ByName.Result"), i64::from(err::OK));
    let _peer = device.accept().expect("the program's connection");
    assert_eq!(plc.text("SysSocket.Tcp[1].Host"), "localhost");
}

/// Catches an example that accepts a client twice or never, answers with another count than the
/// requests served, or does not take the next client after the first has gone (§14 items 7 and 8):
/// the client sends one byte and gets the two bytes 0, 1; sends another and gets 0, 2; the program
/// has the client's port in `PeerPort`; the client closes and a second one sends a byte and gets 0,
/// 3, since `Served` counts on.
#[test]
fn the_guides_server_accepts_one_client_at_a_time_and_counts_the_requests() {
    on_free_ports(|| {
        let port = free_port();
        let text =
            program("Counter").replace("SysSockHtons(4002)", &format!("SysSockHtons({port})"));
        let mut plc = Plc::with_program(&text, &[], &[port.to_string()]);
        plc.scan_until("the server listens", |plc| {
            plc.listening() || plc.word("SysSocket.Srv[2].ErrorID").0 == "PortInUse"
        });
        if plc.word("SysSocket.Srv[2].ErrorID").0 == "PortInUse" {
            return Err(Taken(port));
        }
        let ask = |plc: &mut Plc, client: &mut TcpStream, served: i64| {
            client.write_all(&[1]).expect("a request");
            plc.scan_until("the request is served", |plc| {
                plc.number("Counter.Served") == served
            });
            plc.idle(2);
            let mut answer = [0u8; 2];
            client.read_exact(&mut answer).expect("the answer");
            answer
        };
        let mut first = TcpStream::connect(("127.0.0.1", port)).expect("the first client");
        first
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        let first_port = i64::from(first.local_addr().expect("an address").port());
        plc.scan_until("the client is accepted", |plc| {
            plc.number("Counter.State") == 2
        });
        assert_eq!(plc.number("Counter.PeerPort"), first_port);
        assert_eq!(ask(&mut plc, &mut first, 1), [0, 1]);
        assert_eq!(ask(&mut plc, &mut first, 2), [0, 2]);

        drop(first);
        plc.scan_until("the program takes the next client", |plc| {
            plc.number("Counter.State") == 1
        });
        let mut second = TcpStream::connect(("127.0.0.1", port)).expect("the second client");
        second
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        plc.scan_until("the second client is accepted", |plc| {
            plc.number("Counter.State") == 2
        });
        assert_eq!(ask(&mut plc, &mut second, 3), [0, 3]);
        Ok(())
    });
}

/// Catches an example that sends its request as more than one datagram, takes the level from a
/// part of the answer, or does not ask again (§14 items 4 and 7): the request leaves as the one
/// datagram 16#4C, `L`, from the bound port; the transmitter answers the digits `1250`, which the
/// program reads as ((1 * 10 + 2) * 10 + 5) * 10 + 0 = 1,250 millimetres.
#[test]
fn the_guides_udp_program_asks_the_transmitter_and_reads_the_level() {
    on_free_ports(|| {
        let (device, device_port) = transmitter();
        let port = free_udp_port();
        let text = program("Asker")
            .replace("'10.0.1.7'", "'127.0.0.1'")
            .replace("SysSockHtons(4001)", &format!("SysSockHtons({port})"))
            .replace(
                "SysSockHtons(4002)",
                &format!("SysSockHtons({device_port})"),
            );
        let mut plc = Plc::with_program(&text, &[entry(device_port)], &[port.to_string()]);
        plc.scan_until("the request is taken", |plc| {
            plc.word("SysSocket.Udp[1].ErrorID").0 == "PortInUse" || plc.number("Asker.State") == 2
        });
        if plc.word("SysSocket.Udp[1].ErrorID").0 == "PortInUse" {
            return Err(Taken(port));
        }
        plc.idle(2);
        let mut buffer = [0u8; 64];
        let (count, from) = device.recv_from(&mut buffer).expect("the request");
        assert_eq!(&buffer[..count], [0x4C], "the letter L, as one datagram");
        assert_eq!(from.port(), port, "from the bound port");

        device
            .send_to(b"1250", ("127.0.0.1", port))
            .expect("the level");
        plc.scan_until("the level", |plc| plc.number("Asker.Millimetres") == 1250);
        Ok(())
    });
}
