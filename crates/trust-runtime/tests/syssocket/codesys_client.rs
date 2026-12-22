//! A client as CODESYS programs are written (specification 49 §14, "The forms in which CODESYS code
//! writes the calls"): `client.st` builds as it is, and works.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use trust_runtime::value::Value;

use super::{err, Plc};

/// The program: a function block whose methods hold their own variables, a structure sent by its
/// address, two sends in a scan, and a goodbye in the scan that closes the socket.
const CLIENT: &str = include_str!("client.st");

/// Runs the client against a server of the test on this computer, which it reaches as `host`, with
/// `connect` listing that host. The server must read the question, the header 16#31, 5 and the
/// number 16#0102 with its high byte first, and the name `speed` behind it; it answers the length
/// 0, 4 and `1480`, and must then read the goodbye, 16#7F, 0 and the number, and the end of the
/// connection. The program must have taken the text and the length 4, with no byte left over.
fn asks_and_takes_the_answer(host: &str) {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut plc = Plc::with_program(CLIENT, &[format!("{host}:{port}")], &[]);
    plc.set("sHost", Value::String(host.into()));
    plc.set("uiPort", Value::UInt(port));
    plc.scan_until("the client has asked", |plc| {
        assert_ne!(
            plc.number("fbClient.eStep"),
            4,
            "{host}: failed with {:#X}",
            plc.udint("fbClient.udiLastResult")
        );
        plc.number("fbClient.eStep") == 2
    });
    plc.idle(2);
    let (mut peer, _) = server.accept().expect("the client's connection");
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let mut question = [0u8; 9];
    peer.read_exact(&mut question).expect("the question");
    assert_eq!(&question, b"\x31\x05\x01\x02speed", "{host}");

    peer.write_all(b"\x00\x041480").expect("the answer");
    plc.scan_until("the client is finished", |plc| {
        plc.number("fbClient.eStep") == 3
    });
    plc.idle(3);
    let mut rest = Vec::new();
    peer.read_to_end(&mut rest).expect("the end, no reset");
    assert_eq!(rest, b"\x7F\x00\x01\x02", "{host}: the goodbye");
    assert_eq!(plc.text("fbClient.sAnswer"), "1480", "{host}");
    assert_eq!(plc.uint("fbClient.uiAnswerLength"), 4, "{host}");
    assert_eq!(plc.number("fbClient.xiLeft"), 0, "{host}");
    assert_eq!(plc.udint("fbClient.udiLastResult"), err::OK, "{host}");
}

/// Catches CODESYS code that does not build or stops the program: an address of a method's own
/// variable or of its input, a structure's bytes, an arithmetic of `UINT` with bits, and the namespace
/// before each name; and a layer that takes one send a scan or drops the bytes before a close. The
/// server is reached by its address, which `SysSockInetAddr` reads, and then by a name, which the
/// program looks up with `SysSockGetHostByName` in every scan until the connect answers.
#[test]
fn a_client_as_codesys_programs_are_written_builds_unchanged_and_works() {
    asks_and_takes_the_answer("127.0.0.1");
    asks_and_takes_the_answer("localhost");
}
