//! The outputs that the runtime writes into a block of the SysSocket layer (specification 49 §14
//! items 2 and 6): `SockResult`, the code of the block's state and latest error, `SockWrites`, how
//! many times the runtime has written the block, and a TCP block's `SockConnection`, the number of
//! its connection. A block that is not derived with them is written as before.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry, SocketAllowList};

use super::{err, free_port, on_free_ports, until_closed, Taken, ALARM, COMM};

/// A block derived as the layer derives its own, and a plain one, each called while `go` says so.
/// Windows reports a refused connection only after it has tried it again, about 2 s, so an attempt
/// has 5 s; a refusal ends it as soon as the system reports it.
const PROGRAM: &str = r#"
FUNCTION_BLOCK Probe EXTENDS Comm.TcpClient
VAR_OUTPUT
    SockResult : UDINT;
    SockWrites : UDINT;
END_VAR
    SUPER(RxBuffer := RxBuffer, TxBuffer := TxBuffer);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    p : Probe;
    plain : Comm.TcpClient;
    go : BOOL;
    go_plain : BOOL;
    enable : BOOL;
    port : UINT;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
    rx2 : ARRAY[0..15] OF BYTE;
    tx2 : ARRAY[0..15] OF BYTE;
END_VAR
    IF go THEN
        p(Enable := enable, Host := '127.0.0.1', Port := port, Timeout := T#5s, RetryTime := T#24h,
          RxBuffer := rx, TxBuffer := tx);
    END_IF;
    IF go_plain THEN
        plain(Enable := enable, Host := '127.0.0.1', Port := port, Timeout := T#5s, RetryTime := T#24h,
              RxBuffer := rx2, TxBuffer := tx2);
    END_IF;
END_PROGRAM
"#;

/// The program, allowed to connect to `port`.
fn plc(port: u16) -> TestHarness {
    allowed_to(&[ALARM, COMM, PROGRAM], port)
}

/// The program of `sources`, allowed to connect to `port`.
fn allowed_to(sources: &[&str], port: u16) -> TestHarness {
    let mut harness = TestHarness::from_sources(sources).expect("the program builds");
    let connect = vec![format!("127.0.0.1:{port}")
        .parse::<ConnectEntry>()
        .expect("a connect entry")];
    let listen: Vec<ListenEntry> = Vec::new();
    harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(connect, listen));
    harness
}

fn scan(harness: &mut TestHarness) {
    let result = harness.cycle();
    assert!(
        result.errors.is_empty(),
        "the scan faulted: {:?}",
        result.errors
    );
}

fn udint(harness: &TestHarness, name: &str) -> u32 {
    match harness.try_get_output(name).expect(name) {
        Value::UDInt(value) => value,
        other => panic!("{name} is {other:?}"),
    }
}

/// Runs scans, 5 ms apart, until `SockResult` of the probe is `want`, at most 10 s.
fn until_result(harness: &mut TestHarness, want: u32) {
    let until = Instant::now() + Duration::from_secs(10);
    while udint(harness, "p.SockResult") != want {
        assert!(
            Instant::now() < until,
            "SockResult is {want:#x} within 10 s, not {:#x}",
            udint(harness, "p.SockResult")
        );
        thread::sleep(Duration::from_millis(5));
        scan(harness);
    }
}

/// Runs scans, 5 ms apart, until the `BOOL` at `name` is TRUE, at most 10 s.
fn until_bool(harness: &mut TestHarness, name: &str) {
    let until = Instant::now() + Duration::from_secs(10);
    scan(harness);
    while harness.get_output(name) != Some(Value::Bool(true)) {
        assert!(Instant::now() < until, "{name} is TRUE within 10 s");
        thread::sleep(Duration::from_millis(5));
        scan(harness);
    }
}

/// Catches a counter that does not count a write, counts a scan in which the block was not called,
/// or counts one write twice (§14 item 2): the runtime writes a block the scan after the program
/// called it, so a block called in scans 1, 2 and 3 has `SockWrites` 0, 1 and 2 at the end of
/// them; the scan after the last call writes it once more (3), and scans that do not call it do
/// not write it, so the counter stays 3.
#[test]
fn sockwrites_counts_the_writes_of_the_block_and_no_other_scan() {
    let mut harness = plc(40_000);
    harness.set_input("go", true);
    let mut counts = Vec::new();
    for _ in 0..3 {
        scan(&mut harness);
        counts.push(udint(&harness, "p.SockWrites"));
    }
    harness.set_input("go", false);
    for _ in 0..3 {
        scan(&mut harness);
        counts.push(udint(&harness, "p.SockWrites"));
    }
    assert_eq!(counts, [0, 1, 2, 3, 3, 3]);
}

/// Catches a result that does not follow the block's state, or that the runtime does not write
/// (§14 items 2 and 6): a block that is `Disabled` gives `ERR_SOCK_NOTCONNECTED` (16#20E), a
/// connected one `ERR_OK` (0), and one whose attempt a closed port refuses `ERR_SOCK_CONNREFUSED`
/// (16#209); a plain `Comm.TcpClient` declares no `SockResult` and connects as before. The code of a
/// block that is connecting, `ERR_SOCK_WOULDBLOCK`, is proved by the core's tests, since the scan
/// cannot tell when a connection on this computer is still being made.
#[test]
fn sockresult_follows_the_state_of_the_block_and_a_plain_block_has_none() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut harness = plc(port);
    harness.set_input("port", Value::UInt(port));
    harness.set_input("go", true);
    scan(&mut harness);
    scan(&mut harness);
    assert_eq!(udint(&harness, "p.SockResult"), 0x20E, "Disabled");

    harness.set_input("enable", true);
    until_result(&mut harness, 0);
    assert_eq!(
        harness.get_output("p.Connected"),
        Some(Value::Bool(true)),
        "connected"
    );

    // A plain block connects too, and has no SockResult to write.
    harness.set_input("go_plain", true);
    let until = Instant::now() + Duration::from_secs(10);
    while harness.get_output("plain.Connected") != Some(Value::Bool(true)) {
        assert!(
            Instant::now() < until,
            "the plain block connects within 10 s"
        );
        thread::sleep(Duration::from_millis(5));
        scan(&mut harness);
    }
    assert!(harness.try_get_output("plain.SockResult").is_err());

    // A port that nothing listens on refuses the attempt.
    let closed = free_port();
    let mut refused = plc(closed);
    refused.set_input("port", Value::UInt(closed));
    refused.set_input("go", true);
    refused.set_input("enable", true);
    until_result(&mut refused, 0x209);
}

/// Catches a counter that starts again after an online change (§14 item 2, specification 49 §4 item
/// 6): after three writes, the program is changed online to the same text, and the next write is
/// the fourth, not the first.
#[test]
fn an_online_change_keeps_the_counter_of_the_writes() {
    let mut harness = plc(40_000);
    harness.set_input("go", true);
    for _ in 0..4 {
        scan(&mut harness);
    }
    assert_eq!(udint(&harness, "p.SockWrites"), 3);
    harness
        .reload_sources(&[ALARM, COMM, PROGRAM])
        .expect("the online change");
    scan(&mut harness);
    scan(&mut harness);
    assert_eq!(udint(&harness, "p.SockWrites"), 4);
}

/// A block that a project derives for itself with an input and two outputs of the layer's names, and
/// without `SockResult`.
const OWN_BLOCK: &str = r#"
FUNCTION_BLOCK Own EXTENDS Comm.TcpClient
VAR_INPUT
    SockHold : BOOL;
END_VAR
VAR_OUTPUT
    SockWrites : UDINT := 77;
    SockConnection : ULINT := 78;
END_VAR
    SUPER(RxBuffer := RxBuffer, TxBuffer := TxBuffer);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    p : Own;
    port : UINT;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
    total : UDINT;
END_VAR
    p(Enable := TRUE, Host := '127.0.0.1', Port := port, SockHold := TRUE, RxBuffer := rx, TxBuffer := tx);
    total := total + p.Received;
END_PROGRAM
"#;

/// Catches a rule of the layer applied to a block that is none of its own (§14 item 2, which the
/// output `SockResult` decides): `Own` has an input `SockHold`, which is TRUE, and no `SockResult`;
/// it gets the 5 bytes that the server sends. Its outputs `SockWrites` and `SockConnection`, which
/// the project gave the values 77 and 78, keep them.
#[test]
fn members_of_a_project_s_own_block_with_the_layers_names_stay_its_own() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let mut harness = allowed_to(&[ALARM, COMM, OWN_BLOCK], port);
    harness.set_input("port", Value::UInt(port));
    scan(&mut harness);
    scan(&mut harness);
    let (mut peer, _) = server.accept().expect("the block's connection");
    peer.write_all(b"hello").expect("five bytes");
    let until = Instant::now() + Duration::from_secs(10);
    while udint(&harness, "total") < 5 {
        assert!(Instant::now() < until, "the bytes within 10 s");
        thread::sleep(Duration::from_millis(5));
        scan(&mut harness);
    }
    assert_eq!(udint(&harness, "total"), 5);
    assert_eq!(udint(&harness, "p.SockWrites"), 77);
    assert_eq!(
        harness.get_output("p.SockConnection"),
        Some(Value::ULInt(78))
    );
}

/// A program whose block `p` is of the type that `block` names, and which asks for two sends in one
/// scan while `twice` is TRUE.
fn two_sends_of(block: &str) -> String {
    format!(
        r#"
USING Comm;

FUNCTION_BLOCK Probe EXTENDS TcpClient
VAR_OUTPUT
    SockResult : UDINT;
    SockWrites : UDINT;
END_VAR
    SUPER(RxBuffer := RxBuffer, TxBuffer := TxBuffer);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    p : {block};
    port : UINT;
    twice : BOOL;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
    refused : BOOL;
END_VAR
    p(Enable := TRUE, Host := '127.0.0.1', Port := port, Send := FALSE, TxLength := 4, RxBuffer := rx,
      TxBuffer := tx);
    refused := refused OR p.Error AND p.ErrorID = SocketError#SendBusy;
    IF twice THEN
        p(Send := TRUE, RxBuffer := rx, TxBuffer := tx);
        p(Send := FALSE, RxBuffer := rx, TxBuffer := tx);
        p(Send := TRUE, RxBuffer := rx, TxBuffer := tx);
        twice := FALSE;
    END_IF;
END_PROGRAM
"#
    )
}

/// Catches a block that keeps the layer's rules after an online change gave it another type (§14
/// item 2; §4 item 6 keeps its connection): `p` is a block of the layer and connects; the program is
/// changed online so that `p` is a plain `Comm.TcpClient`. Two sends asked for in one scan are then
/// one send and one refused, `SendBusy`, as the Comm library says (§4 item 4), and the server gets 4
/// bytes; the layer would send the last of the two and refuse none.
#[test]
fn an_online_change_to_a_plain_block_ends_the_layers_rules() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let of_layer = two_sends_of("Probe");
    let mut harness = allowed_to(&[ALARM, COMM, &of_layer], port);
    harness.set_input("port", Value::UInt(port));
    until_bool(&mut harness, "p.Connected");
    let (mut peer, _) = server.accept().expect("the block's connection");

    let plain = two_sends_of("TcpClient");
    harness
        .reload_sources(&[ALARM, COMM, &plain])
        .expect("the online change");
    harness.set_input("port", Value::UInt(port));
    until_bool(&mut harness, "p.Connected");
    harness.set_input("twice", true);
    until_bool(&mut harness, "refused");
    let mut bytes = [0u8; 4];
    peer.read_exact(&mut bytes).expect("the first send");
}

/// A server derived as the layer derives its own, called in every scan.
const SERVER: &str = r#"
FUNCTION_BLOCK ServerProbe EXTENDS Comm.TcpServer
VAR_OUTPUT
    SockResult : UDINT;
    SockWrites : UDINT;
    SockConnection : ULINT;
END_VAR
    SUPER(RxBuffer := RxBuffer, TxBuffer := TxBuffer);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    s : ServerProbe;
    enable : BOOL;
    port : UINT;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    s(Enable := enable, LocalHost := '127.0.0.1', Port := port, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"#;

/// Runs scans, 5 ms apart, until the server has a client that connects to `port`, which it then
/// gives: `Taken` when another socket held the port. The port must not be closing ([`until_closed`]).
fn served(harness: &mut TestHarness, port: u16) -> Result<TcpStream, Taken> {
    let until = Instant::now() + Duration::from_secs(10);
    let mut client = None;
    while harness.get_output("s.Connected") != Some(Value::Bool(true)) {
        if udint(harness, "s.SockResult") == err::ADDRINUSE {
            return Err(Taken(port));
        }
        assert!(
            Instant::now() < until,
            "a client within 10 s: {:?}, client {client:?}",
            ["State", "Error", "LastError", "SockResult", "SockWrites"]
                .map(|name| harness.get_output(&format!("s.{name}")))
        );
        if client.is_none() {
            client = TcpStream::connect(("127.0.0.1", port)).ok();
        }
        thread::sleep(Duration::from_millis(5));
        scan(harness);
    }
    Ok(client.expect("the client that the server shows"))
}

/// Catches a client that the layer cannot tell (§14 item 2): a number that goes with the client, so
/// that one that came and left between two writes was never there; one that stays when the block is
/// switched off, so that the slot has a client before it waits for one; and one that two clients
/// share. The program's only connections are the server's two clients: the first is number 1 while
/// it is connected and after it has left, 0 follows once the block is switched off, and the second
/// is number 2.
#[test]
fn sockconnection_is_the_clients_number_until_the_block_is_switched_off() {
    on_free_ports(|| {
        let port = free_port();
        let mut harness =
            TestHarness::from_sources(&[ALARM, COMM, SERVER]).expect("the program builds");
        let entry: ListenEntry = format!("127.0.0.1:{port}").parse().expect("a listen entry");
        harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::new(Vec::new(), vec![entry]));
        let number = |harness: &TestHarness| harness.get_output("s.SockConnection");
        harness.set_input("port", Value::UInt(port));
        harness.set_input("enable", true);
        scan(&mut harness);
        scan(&mut harness);
        assert_eq!(number(&harness), Some(Value::ULInt(0)), "no client yet");

        let first = served(&mut harness, port)?;
        assert_eq!(number(&harness), Some(Value::ULInt(1)));
        drop(first);
        let until = Instant::now() + Duration::from_secs(10);
        while harness.get_output("s.Connected") == Some(Value::Bool(true)) {
            assert!(Instant::now() < until, "the client's end within 10 s");
            thread::sleep(Duration::from_millis(5));
            scan(&mut harness);
        }
        assert_eq!(number(&harness), Some(Value::ULInt(1)), "it has left");

        harness.set_input("enable", false);
        for _ in 0..3 {
            scan(&mut harness);
        }
        assert_eq!(number(&harness), Some(Value::ULInt(0)), "switched off");
        until_closed(port);
        harness.set_input("enable", true);
        let _second = served(&mut harness, port)?;
        assert_eq!(number(&harness), Some(Value::ULInt(2)));
        Ok(())
    });
}
