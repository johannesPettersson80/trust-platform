//! Receiving: the bytes a server sends reach `RxBuffer` in order, as many as it holds, and only in
//! a block the program called (specification 49 §4 items 1 to 3).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use smol_str::SmolStr;
use trust_runtime::value::{Duration as PlcTime, Value};

use super::{echo, entry, hold, Plc, Server};

/// Catches bytes lost, doubled or reordered between the program and a server, or `Received`
/// values that do not add up to the bytes that arrived (§4 items 1, 3 and 4).
#[test]
fn a_client_sends_10_bytes_and_receives_their_echo_in_order() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(10));
    plc.set("send", Value::Bool(true));
    let (bytes, counts) = plc.receive("Main.rx", 10);
    assert_eq!(bytes, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(counts.iter().sum::<u32>(), 10, "{counts:?}");
}

/// Catches bytes written into a block the program does not call, or over bytes the program has
/// not seen; a buffer filled past its end or out of order; and a connection a block not called
/// loses (§4 items 1, 2 and 3).
#[test]
fn a_block_not_called_keeps_its_bytes_and_a_4_byte_buffer_takes_10_as_4_4_and_2() {
    let (go, going) = mpsc::channel::<()>();
    let server = Server::start(move |mut stream| {
        if going.recv().is_ok() {
            stream
                .write_all(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10])
                .expect("send the 10 bytes");
        }
        hold(stream);
    });
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("small", Value::Bool(true));
    plc.connect(server.port);
    plc.set("call", Value::Bool(false));
    // The runtime writes the block once more, for the program's last call.
    plc.scan();
    plc.scan();
    go.send(()).expect("the server waits");
    plc.scan_for(Duration::from_millis(500));
    assert_eq!(plc.count("c.Received"), 0, "no write without a call");
    assert_eq!(plc.bytes("Main.rx4", 4), [0, 0, 0, 0]);
    assert!(plc.bool("c.Connected"));

    plc.set("call", Value::Bool(true));
    let (bytes, counts) = plc.receive("Main.rx4", 10);
    assert_eq!(bytes, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    assert_eq!(counts, [4, 4, 2]);
    assert_eq!(server.connections(), 1, "the same connection");
}

/// §4 item 3 (checklist G878), worked by hand: the server sends ten bytes to each connection, the tens being
/// the connection's number, and closes it at once. The block's buffer takes 4, `RetryTime` is 100 ms, and
/// the program runs every 150 ms, so an attempt is due before each write. Each connection's ten bytes come
/// in writes of 4, 4 and 2, and the next begins only then. Catches a connection that begins while bytes of the
/// last one wait, which dropped them without a word.
#[test]
fn a_client_connects_again_only_once_it_has_the_last_connections_bytes() {
    let mut number = 0;
    let server = Server::start(move |mut stream| {
        let bytes: Vec<u8> = (number + 1..=number + 10).collect();
        number += 10;
        stream.write_all(&bytes).expect("send the 10 bytes");
    });
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("small", Value::Bool(true));
    plc.set("retry", Value::Time(PlcTime::from_millis(100)));
    plc.set("port", Value::UInt(server.port));
    plc.set("enable", Value::Bool(true));
    let (mut bytes, mut counts) = (Vec::new(), Vec::new());
    for _ in 0..100 {
        plc.scan();
        let received = plc.count("c.Received");
        if received > 0 {
            counts.push(received);
            bytes.extend(plc.bytes("Main.rx4", usize::try_from(received).expect("a count")));
        }
        if bytes.len() >= 30 {
            break;
        }
        thread::sleep(Duration::from_millis(150));
    }
    let sent: Vec<u8> = (1..=30).collect();
    assert_eq!((bytes, counts), (sent, vec![4, 4, 2, 4, 4, 2, 4, 4, 2]));
}

/// §4 items 1 and 3 and §9: a block that the program stops calling keeps the bytes that its connection left,
/// and does not connect again before it has taken them, which its link says; once it is called again, it
/// receives them and connects. `RetryTime` is 100 ms, and the block goes uncalled for five of them. Catches
/// bytes that wait for a call and are dropped all the same, and a link that says that it tries again.
#[test]
fn a_block_not_called_keeps_the_bytes_that_its_connection_left() {
    const LINKED: &str = "
PROGRAM Main
VAR
    c : Comm.TcpClient;
    l : Comm.Link;
    call : BOOL := TRUE;
    enable : BOOL;
    port : UINT;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    IF call THEN
        c(Enable := enable, Host := '127.0.0.1', Port := port, RetryTime := T#100ms,
          RxBuffer := rx, TxBuffer := tx);
    END_IF;
    l(Name := 'tcp:Main.c');
END_PROGRAM
";
    let (go, going) = mpsc::channel::<()>();
    let server = Server::start(move |mut stream| {
        if going.recv().is_ok() {
            stream.write_all(&[7, 8, 9]).expect("send the 3 bytes");
        }
    });
    let mut plc = Plc::with_program(LINKED, &[entry(server.port)]);
    plc.connect(server.port);
    plc.set("call", Value::Bool(false));
    // The runtime writes the block once more, for the program's last call.
    plc.scan();
    plc.scan();
    go.send(()).expect("the server waits");
    plc.scan_until("the link says what waits", |plc| {
        plc.text("l.Detail")
            == format!(
                "127.0.0.1:{}, 3 B of the last connection wait for the program",
                server.port
            )
    });
    plc.scan_for(Duration::from_millis(500));
    assert_eq!(server.connections(), 1);
    plc.set("call", Value::Bool(true));
    let (bytes, _) = plc.receive("Main.rx", 3);
    assert_eq!(bytes, [7, 8, 9]);
    plc.scan_until("it connects again", |plc| plc.bool("c.Connected"));
}

/// Catches a block that connects before the program ever called it, from inputs written from
/// outside the program (§4 item 1).
#[test]
fn a_block_never_called_does_not_connect() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
    listener
        .set_nonblocking(true)
        .expect("a listener that does not wait");
    let port = listener.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[entry(port)]);
    plc.set("call", Value::Bool(false));
    plc.set("c.Enable", Value::Bool(true));
    plc.set("c.Host", Value::String(SmolStr::new("127.0.0.1")));
    plc.set("c.Port", Value::UInt(port));
    plc.scan_for(Duration::from_millis(500));
    assert!(listener.accept().is_err(), "a block never called connected");

    // The same block connects once the program calls it: the test sees a connection.
    plc.set("call", Value::Bool(true));
    plc.connect(port);
    assert!(listener.accept().is_ok());
}

/// A program whose `RxBuffer` is located in the marker area, and which keeps the first byte of
/// the first write that received some, as its own scan reads it.
const LOCATED: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
    enable : BOOL;
    port : UINT;
    send : BOOL;
    rx AT %MB100 : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    seen : BYTE;
    received : UDINT;
END_VAR
    c(Enable := enable, Host := '127.0.0.1', Port := port, TxLength := 4, Send := send,
      RxBuffer := rx, TxBuffer := tx);
    IF c.Received > 0 AND received = 0 THEN
        received := c.Received;
        seen := rx[0];
    END_IF;
END_PROGRAM
"#;

/// Catches received bytes that a located `RxBuffer` loses before the program reads them: the scan
/// copies the marker image into the located variables after the runtime writes, which must not
/// put back the bytes the buffer held before (§4 items 3 and 5: a buffer located at `%M` keeps
/// its value between the scans).
#[test]
fn a_buffer_located_in_the_markers_receives_what_the_program_then_reads() {
    let server = Server::start(echo);
    let mut plc = Plc::with_program(LOCATED, &[entry(server.port)]);
    plc.connect(server.port);
    plc.set("send", Value::Bool(true));
    plc.scan_until("the echo", |plc| plc.count("received") > 0);
    assert_eq!(
        plc.get("seen"),
        Value::Byte(1),
        "the program read the first byte of the echo"
    );
    let received = usize::try_from(plc.count("received")).expect("a count");
    assert_eq!(plc.bytes("Main.rx", received), [1, 2, 3, 4][..received]);
}

/// 128 KiB, the bytes of the next test's server.
const MANY: usize = 128 * 1024;

/// A program whose client receives into 128 KiB, and which the test stops calling.
const LARGE_RX: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
    call : BOOL := TRUE;
    enable : BOOL;
    port : UINT;
    rx : ARRAY[0..131071] OF BYTE;
    tx : ARRAY[0..0] OF BYTE;
END_VAR
    IF call THEN
        c(Enable := enable, Host := '127.0.0.1', Port := port, RxBuffer := rx, TxBuffer := tx);
    END_IF;
END_PROGRAM
"#;

/// Catches a runtime that keeps more than 64 KiB that a block has not taken, so that a peer that
/// sends faster than the program reads fills the computer's memory, or that loses or reorders the
/// bytes past that limit (§4 item 3): 128 KiB sent to a block not called arrive as 64 KiB at the
/// first write, then the rest, in order.
#[test]
fn a_block_not_called_holds_64_kib_and_the_rest_follows_in_order() {
    let (go, going) = mpsc::channel::<()>();
    let pattern: Vec<u8> = (0..MANY)
        .map(|index| u8::try_from(index % 251).expect("a byte"))
        .collect();
    let sent = pattern.clone();
    let server = Server::start(move |mut stream| {
        if going.recv().is_ok() {
            stream.write_all(&sent).expect("send the 128 KiB");
        }
        hold(stream);
    });
    let mut plc = Plc::with_program(LARGE_RX, &[entry(server.port)]);
    plc.connect(server.port);
    plc.set("call", Value::Bool(false));
    plc.scan();
    plc.scan();
    go.send(()).expect("the server waits");
    plc.scan_for(Duration::from_millis(1_000));

    plc.set("call", Value::Bool(true));
    let (bytes, counts) = plc.receive("Main.rx", MANY);
    assert_eq!(counts[0], 64 * 1024, "{counts:?}");
    assert_eq!(bytes.len(), MANY, "{counts:?}");
    assert!(bytes == pattern, "the bytes in order");
}

/// Catches a write that gives the bytes of two connections: those of a connection that ended,
/// which the block had not taken, ahead of the next connection's (§4 item 3).
#[test]
fn the_bytes_a_lost_connection_left_are_dropped_when_the_next_one_opens() {
    let (go, going) = mpsc::channel::<()>();
    let mut first = true;
    let server = Server::start(move |mut stream| {
        if std::mem::take(&mut first) {
            if going.recv().is_ok() {
                stream.write_all(&[1, 2, 3]).expect("send the old bytes");
            }
            return;
        }
        stream.write_all(&[7, 8]).expect("send the new bytes");
        hold(stream);
    });
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set(
        "retry",
        Value::Time(trust_runtime::value::Duration::from_millis(200)),
    );
    plc.connect(server.port);
    plc.set("call", Value::Bool(false));
    plc.scan();
    plc.scan();
    go.send(()).expect("the server waits");
    plc.scan_until("the next connection", |_| server.connections() == 2);
    plc.scan_for(Duration::from_millis(300));

    plc.set("call", Value::Bool(true));
    let (bytes, counts) = plc.receive("Main.rx", 2);
    assert_eq!(bytes, [7, 8], "{counts:?}");
}

/// Catches a guide example that does not work as the guide says: the weighing station's request
/// reaches a scale the test runs, and the scale's reply lands in `Reply` (§12 item 1).
#[test]
fn the_guides_example_asks_the_scale_and_keeps_its_reply() {
    let guide = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/guides/COMM_LIBRARY_GUIDE.md"
    ))
    .expect("the Comm guide");
    let example = guide
        .split("```iecst")
        .skip(1)
        .filter_map(|rest| rest.split("```").next())
        .find(|example| example.contains("TcpClient"))
        .expect("the TCP client's example");
    let server = Server::start(|mut stream| {
        let mut request = [0u8; 3];
        if stream.read_exact(&mut request).is_ok() && &request == b"S\r\n" {
            let _ = stream.write_all(b"S S 12.50 kg\r\n");
        }
        hold(stream);
    });
    let program = example
        .replace("'10.0.1.7'", "'127.0.0.1'")
        .replace("Port := 4001", &format!("Port := {}", server.port));
    let mut plc = Plc::with_program(&program, &[entry(server.port)]);
    plc.scan_until("connected", |plc| plc.bool("Scale.Connected"));
    plc.set("Weigh", Value::Bool(true));
    plc.scan_until("the reply", |plc| plc.count("ReplyLength") > 0);
    assert_eq!(plc.count("ReplyLength"), 14);
    assert_eq!(plc.bytes("Weighing.Reply", 14), b"S S 12.50 kg\r\n");
}
