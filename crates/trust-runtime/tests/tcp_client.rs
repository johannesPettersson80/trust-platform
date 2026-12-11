//! `Comm.TcpClient` against servers the test runs on this computer (specification 49 §4, §7 and
//! §12 item 2). Each test takes its expected values from the specification and names the rule it
//! holds. A connection runs on the runtime's worker threads in real time, so a test runs scans
//! until what it waits for shows, within a deadline.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration as PlcTime, Value};
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

/// A program that calls one client as the test's variables say.
const PROGRAM: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
    call : BOOL := TRUE;
    enable : BOOL;
    host : STRING[80] := '127.0.0.1';
    port : UINT;
    timeout : TIME := T#2s;
    retry : TIME := T#5s;
    send : BOOL;
    again : BOOL;
    tx_length : UDINT;
    small : BOOL;
    rx : ARRAY[0..15] OF BYTE;
    rx4 : ARRAY[0..3] OF BYTE;
    tx : ARRAY[0..15] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
END_VAR
    IF call THEN
        IF small THEN
            c(Enable := enable, Host := host, Port := port, Timeout := timeout, RetryTime := retry,
              TxLength := tx_length, Send := send, RxBuffer := rx4, TxBuffer := tx);
        ELSE
            c(Enable := enable, Host := host, Port := port, Timeout := timeout, RetryTime := retry,
              TxLength := tx_length, Send := send, RxBuffer := rx, TxBuffer := tx);
        END_IF;
        IF again THEN
            (* A second rising edge of Send in the same scan. *)
            c(Send := FALSE, RxBuffer := rx, TxBuffer := tx);
            c(Send := TRUE, RxBuffer := rx, TxBuffer := tx);
            again := FALSE;
        END_IF;
    END_IF;
END_PROGRAM
"#;

/// The code this operating system names a refused connection with (§7 item 2).
#[cfg(target_os = "linux")]
const REFUSED: i32 = 111;
#[cfg(target_os = "macos")]
const REFUSED: i32 = 61;
#[cfg(windows)]
const REFUSED: i32 = 10061;

/// The code this operating system names a reset connection with (§7 item 2).
#[cfg(target_os = "linux")]
const RESET: i32 = 104;
#[cfg(target_os = "macos")]
const RESET: i32 = 54;
#[cfg(windows)]
const RESET: i32 = 10054;

/// The program, its client allowed what `[runtime.sockets]` connect lists.
struct Plc {
    harness: TestHarness,
}

impl Plc {
    fn new(connect: &[String]) -> Self {
        Self::with_program(PROGRAM, connect)
    }

    fn with_program(program: &str, connect: &[String]) -> Self {
        let mut harness =
            TestHarness::from_sources(&[ALARM, COMM, program]).expect("the program builds");
        let connect = connect
            .iter()
            .map(|entry| entry.parse::<ConnectEntry>().expect("a connect entry"))
            .collect();
        harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::new(connect, Vec::new()));
        Self { harness }
    }

    fn set(&mut self, name: &str, value: Value) {
        self.harness
            .try_set_input(name, value)
            .unwrap_or_else(|error| panic!("set {name}: {error}"));
    }

    fn get(&self, name: &str) -> Value {
        self.harness
            .try_get_output(name)
            .unwrap_or_else(|error| panic!("read {name}: {error}"))
    }

    fn bool(&self, name: &str) -> bool {
        match self.get(name) {
            Value::Bool(value) => value,
            other => panic!("{name} is {other:?}"),
        }
    }

    fn count(&self, name: &str) -> u32 {
        match self.get(name) {
            Value::UDInt(value) => value,
            other => panic!("{name} is {other:?}"),
        }
    }

    fn text(&self, name: &str) -> String {
        match self.get(name) {
            Value::String(value) => value.to_string(),
            other => panic!("{name} is {other:?}"),
        }
    }

    /// The name and the value of the enumeration value at `name`.
    fn word(&self, name: &str) -> (String, i64) {
        match self.get(name) {
            Value::Enum(value) => (value.variant_name().to_string(), value.numeric_value()),
            other => panic!("{name} is {other:?}"),
        }
    }

    /// One scan, which must not fault.
    fn scan(&mut self) {
        let result = self.harness.cycle();
        assert!(
            result.errors.is_empty(),
            "the scan faulted: {:?}",
            result.errors
        );
    }

    /// Runs scans, 5 ms apart, until `done` holds, at most 10 s.
    fn scan_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            self.scan();
            if done(self) {
                return;
            }
            assert!(Instant::now() < until, "{what} within 10 s");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Runs scans, 5 ms apart, for `time`.
    fn scan_for(&mut self, time: Duration) {
        let until = Instant::now() + time;
        while Instant::now() < until {
            self.scan();
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Switches the client on to `port` of this computer and runs scans until it is connected.
    fn connect(&mut self, port: u16) {
        self.set("port", Value::UInt(port));
        self.set("enable", Value::Bool(true));
        self.scan_until("connected", |plc| plc.bool("c.Connected"));
    }

    /// Runs scans until the client's attempt failed: its cause and its text.
    fn failure(&mut self) -> ((String, i64), String) {
        self.scan_until("the attempt fails", |plc| plc.word("c.State").0 == "Failed");
        assert!(self.bool("c.Error"), "Error with State Failed");
        assert!(
            !self.bool("c.Connected"),
            "Connected FALSE with State Failed"
        );
        (self.word("c.ErrorID"), self.text("c.LastError"))
    }

    /// The first `count` bytes of the array at `path`.
    fn bytes(&self, path: &str, count: usize) -> Vec<u8> {
        self.harness.runtime().with_program_view(|program| {
            let at = program.locate(path).expect("the array");
            (0..count)
                .map(|index| {
                    let index = i64::try_from(index).expect("an index");
                    let element = program.element(&at, &[index]).expect("an element");
                    match program.read_at(&element) {
                        Ok(Value::Byte(byte)) => byte,
                        other => panic!("{path}[{index}] is {other:?}"),
                    }
                })
                .collect()
        })
    }

    /// Runs scans until `want` bytes arrived in the array at `rx`, at most 10 s: the bytes, and the
    /// `Received` of each write that brought some.
    fn receive(&mut self, rx: &str, want: usize) -> (Vec<u8>, Vec<u32>) {
        let until = Instant::now() + Duration::from_secs(10);
        let (mut bytes, mut counts) = (Vec::new(), Vec::new());
        while bytes.len() < want {
            assert!(
                Instant::now() < until,
                "{want} bytes within 10 s, not {bytes:?}"
            );
            self.scan();
            let received = self.count("c.Received");
            if received > 0 {
                counts.push(received);
                bytes.extend(self.bytes(rx, usize::try_from(received).expect("a count")));
            }
            thread::sleep(Duration::from_millis(5));
        }
        (bytes, counts)
    }

    /// Makes the reference of the client's in-out member `member` NULL: a reference that fails a
    /// check of §2 item 5, until the next call binds it again.
    fn break_reference(&mut self, member: &str) {
        self.harness.runtime_mut().with_program(|program| {
            let client = program.locate("Main.c").expect("the client");
            let at = program.member(&client, member).expect("the in-out member");
            let Place::Area { area, offset } = at.place else {
                panic!("{member} lies in no area");
            };
            let offset = usize::try_from(offset).expect("an offset");
            let mut reference = [0u8; 32];
            assert!(program.read_bytes(area, offset, &mut reference));
            // The reference's kind, its second byte: 0 is NULL (specification 44 §7.3).
            reference[1] = 0;
            assert!(program.write_bytes(area, offset, &reference));
        });
    }
}

/// The connect entry for `port` of this computer.
fn entry(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

/// A server on a loopback port the system chose: it takes the connections one after the other and
/// runs `serve` for each, on a thread of its own.
struct Server {
    port: u16,
    connections: Arc<AtomicUsize>,
}

impl Server {
    fn start(mut serve: impl FnMut(TcpStream) + Send + 'static) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
        let port = listener.local_addr().expect("its address").port();
        let connections = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&connections);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::SeqCst);
                serve(stream);
            }
        });
        Self { port, connections }
    }

    fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }
}

/// Sends back what arrives until the connection ends.
fn echo(mut stream: TcpStream) {
    let mut buffer = [0u8; 64];
    while let Ok(count @ 1..) = stream.read(&mut buffer) {
        if stream.write_all(&buffer[..count]).is_err() {
            return;
        }
    }
}

/// Holds the connection until `close` says how to end it: true with a reset, false with the end
/// of the stream; the connections after it are echoed.
fn closing_server() -> (Server, mpsc::Sender<bool>) {
    let (close, closing) = mpsc::channel::<bool>();
    let mut first = true;
    let server = Server::start(move |stream| {
        if !std::mem::take(&mut first) {
            echo(stream);
            return;
        }
        match closing.recv() {
            Ok(true) => trust_test_support::reset_connection(stream),
            Ok(false) | Err(_) => drop(stream),
        }
    });
    (server, close)
}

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
        // Holds the connection until the client closes it.
        let _ = stream.read(&mut [0u8; 1]);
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

/// Catches `Busy` that rises only at the next write or falls before the send is done, and `Done`
/// that shows for more than one write or not at all (§4 item 4).
#[test]
fn busy_rises_with_the_edge_and_holds_until_done_shows_once() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(4));
    plc.set("send", Value::Bool(true));
    plc.scan();
    assert!(plc.bool("c.Busy"), "Busy in the call that sees the edge");
    assert!(!plc.bool("c.Done"));

    let mut dones = 0;
    for _ in 0..100 {
        plc.scan();
        if plc.bool("c.Done") {
            dones += 1;
            assert!(!plc.bool("c.Busy"), "Busy falls when Done shows");
        } else if dones == 0 {
            assert!(plc.bool("c.Busy"), "Busy holds until Done");
        } else {
            assert!(!plc.bool("c.Busy"));
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(dones, 1, "Done shows for one write");
}

/// Catches a refusal with another cause or text than §7 gives, or the cause of a later check where
/// an earlier one refuses; and a `TxLength` of 0 that is not done at once (§4 items 4 and 5, §7).
#[test]
fn the_send_refusals_come_with_their_causes_and_texts() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    // A rising edge of Send, and with `twice` a second one in the same scan.
    let edge = |plc: &mut Plc, tx_length: u32, twice: bool| {
        plc.set("send", Value::Bool(false));
        plc.scan();
        plc.set("tx_length", Value::UDInt(tx_length));
        plc.set("send", Value::Bool(true));
        plc.set("again", Value::Bool(twice));
        plc.scan();
    };
    let refusal = |plc: &Plc| {
        assert!(plc.bool("c.Error"));
        (plc.word("c.ErrorID"), plc.text("c.LastError"))
    };

    // Not connected comes before a TxLength larger than TxBuffer.
    edge(&mut plc, 99, false);
    plc.scan();
    assert_eq!(
        refusal(&plc),
        (
            ("NotConnected".to_string(), 12),
            "send refused: not connected".to_string()
        )
    );

    plc.connect(server.port);
    edge(&mut plc, 17, false);
    plc.scan();
    assert_eq!(
        refusal(&plc),
        (
            ("TxLengthTooLarge".to_string(), 13),
            "send refused: TxLength 17 exceeds TxBuffer (16 bytes)".to_string()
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
    assert!(plc.bool("c.Busy"), "the first send goes on");
    plc.scan_until("the first send done", |plc| plc.bool("c.Done"));

    edge(&mut plc, 0, false);
    plc.scan();
    assert!(plc.bool("c.Done"), "a TxLength of 0 is done at once");
    assert!(!plc.bool("c.Error"));
    assert_eq!(plc.word("c.ErrorID"), ("None".to_string(), 0));
}

/// Catches a `VAR_TEMP` buffer that the runtime would reach after the call, when the variable no
/// longer holds the bytes (§4 item 5, specification 44 §7.3).
#[test]
fn a_var_temp_given_as_a_buffer_faults_the_program_with_reference_lifetime() {
    const TEMP: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
END_VAR
VAR_TEMP
    scratch_rx : ARRAY[0..3] OF BYTE;
    scratch_tx : ARRAY[0..3] OF BYTE;
END_VAR
    c(Enable := FALSE, RxBuffer := scratch_rx, TxBuffer := scratch_tx);
END_PROGRAM
"#;
    let mut harness = TestHarness::from_sources(&[ALARM, COMM, TEMP]).expect("the program builds");
    let result = harness.cycle();
    assert!(
        result
            .errors
            .iter()
            .any(|error| matches!(error, RuntimeError::ReferenceLifetime)),
        "{:?}",
        result.errors
    );
}

/// Catches a send that a block switched off leaves busy, or ends without `Aborted` (§4 item 1).
#[test]
fn enable_false_during_a_send_ends_it_with_aborted() {
    let server = Server::start(echo);
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(4));
    plc.set("send", Value::Bool(true));
    plc.scan();
    // The runtime hands the send to the network before this scan, whose call switches the block
    // off; the next closes the connection, the send still in progress for the block.
    plc.set("enable", Value::Bool(false));
    plc.scan();
    plc.scan();
    assert!(plc.bool("c.Error"));
    assert_eq!(plc.word("c.ErrorID"), ("Aborted".to_string(), 15));
    assert_eq!(plc.text("c.LastError"), "send aborted: Enable went FALSE");
    assert!(!plc.bool("c.Busy"));
    assert!(!plc.bool("c.Connected"));
    assert_eq!(plc.word("c.State"), ("Disabled".to_string(), 5));
}

/// Catches an address the list does not allow that the runtime connects to, or refuses with
/// another cause or text (§3, §7).
#[test]
fn an_address_not_in_the_connect_list_is_not_allowed_and_not_reached() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
    listener
        .set_nonblocking(true)
        .expect("a listener that does not wait");
    let port = listener.local_addr().expect("its address").port();
    let mut plc = Plc::new(&[]);
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("NotAllowed".to_string(), 1),
            format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect")
        )
    );
    assert!(
        listener.accept().is_err(),
        "no connection to a refused address"
    );
}

/// Catches a name that does not resolve reported with another cause or text (§7): a name under
/// `.invalid` never resolves (RFC 6761).
#[test]
fn a_name_that_does_not_resolve_cannot_resolve() {
    let mut plc = Plc::new(&["nothing.invalid:2000".to_string()]);
    plc.set("host", Value::String(SmolStr::new("nothing.invalid")));
    plc.set("port", Value::UInt(2000));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("CannotResolve".to_string(), 2),
            "cannot resolve nothing.invalid".to_string()
        )
    );
}

/// Catches a port nothing listens on reported with another cause, or a text without the system's
/// code (§7).
#[test]
fn a_port_nothing_listens_on_refuses_the_connection() {
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
    let mut plc = Plc::new(&[entry(port)]);
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("Refused".to_string(), 3),
            format!("connection refused by 127.0.0.1:{port} (os error {REFUSED})")
        )
    );
}

/// Catches an attempt that waits past its `Timeout`, or a missing answer reported with another
/// cause or text (§4 item 1, §7): Linux drops an attempt that finds a listener's queue full.
#[cfg(target_os = "linux")]
#[test]
fn an_attempt_without_an_answer_fails_at_its_timeout() {
    let unanswered = trust_test_support::unanswered_loopback_port();
    let port = unanswered.port();
    let mut plc = Plc::new(&[entry(port)]);
    plc.set("timeout", Value::Time(PlcTime::from_millis(300)));
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("NoAnswer".to_string(), 4),
            format!("no answer from 127.0.0.1:{port} within T#300ms")
        )
    );
}

/// Catches a connection the server ends reported with another cause or text than `ClosedByPeer`
/// (§7).
#[test]
fn a_connection_the_server_ends_is_closed_by_peer() {
    let (server, close) = closing_server();
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(10_000)));
    plc.connect(server.port);
    close.send(false).expect("the server waits");
    assert_eq!(
        plc.failure(),
        (
            ("ClosedByPeer".to_string(), 6),
            format!("closed by 127.0.0.1:{}", server.port)
        )
    );
}

/// Catches a connection the server resets reported with another cause, or a text without the
/// system's reason and code (§7).
#[test]
fn a_connection_the_server_resets_is_lost() {
    let (server, close) = closing_server();
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(10_000)));
    plc.connect(server.port);
    close.send(true).expect("the server waits");
    let ((cause, value), text) = plc.failure();
    assert_eq!((cause.as_str(), value), ("ConnectionLost", 7));
    let start = format!("connection lost to 127.0.0.1:{}: ", server.port);
    assert!(text.starts_with(&start), "{text}");
    assert!(text.ends_with(&format!("(os error {RESET})")), "{text}");
}

/// Catches a block that stays down after the server ended its connection, connects again before
/// `RetryTime`, or shows the lost connection otherwise than `Connected` FALSE and `Failed` (§4
/// item 1, §9).
#[test]
fn a_lost_connection_shows_failed_and_connects_again_after_retry_time() {
    let (server, close) = closing_server();
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(500)));
    plc.connect(server.port);
    close.send(false).expect("the server waits");
    let (cause, _) = plc.failure();
    let failed = Instant::now();
    assert_eq!(cause, ("ClosedByPeer".to_string(), 6));

    plc.scan_until("connected again", |plc| plc.bool("c.Connected"));
    let waited = failed.elapsed();
    assert!(
        waited >= Duration::from_millis(450),
        "connected again after {waited:?}, before RetryTime T#500ms"
    );
    assert_eq!(plc.word("c.State"), ("Connected".to_string(), 2));
    assert!(!plc.bool("c.Error"));
    assert_eq!(server.connections(), 2);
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
        // Holds the connection until the client closes it.
        let _ = stream.read(&mut [0u8; 1]);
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
