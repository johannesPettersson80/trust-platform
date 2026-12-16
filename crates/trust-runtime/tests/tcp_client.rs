//! `Comm.TcpClient` against servers the test runs on this computer (specification 49 §3 item 5,
//! §4, §7 and §12 item 2). Each test takes its expected values from the specification and names
//! the rule it holds. A connection runs on the runtime's network thread in real time, so a test
//! runs scans until what it waits for shows, within a deadline. The tests of `config_set` run the
//! real `trust-runtime` and change its lists with `ctl`.

#[path = "tcp_client/causes.rs"]
mod causes;
#[path = "tcp_client/config_set.rs"]
mod config_set;
#[path = "tcp_client/diagnose.rs"]
mod diagnose;
#[path = "tcp_client/events.rs"]
mod events;
#[path = "tcp_client/exchange.rs"]
mod exchange;
#[cfg(target_os = "linux")]
#[path = "tcp_client/keep_alive.rs"]
mod keep_alive;
#[path = "tcp_client/lifecycle.rs"]
mod lifecycle;
#[path = "tcp_client/links.rs"]
mod links;
#[path = "tcp_client/pcapng.rs"]
mod pcapng;
#[path = "support/runtime_process.rs"]
mod runtime_process;
#[path = "tcp_client/sending.rs"]
mod sending;
#[path = "tcp_client/topology.rs"]
mod topology;
#[path = "tcp_client/traffic.rs"]
mod traffic;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;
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

    /// Changes the running program online to `program` (specification 44 §12).
    fn change_to(&mut self, program: &str) {
        self.harness
            .reload_sources(&[ALARM, COMM, program])
            .expect("the online change");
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
                "{want} bytes within 10 s, not {} in {counts:?}",
                bytes.len()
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

/// Waits, without scans, until `done` holds, at most 10 s.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "{what} within 10 s");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A server on a loopback port the system chose: it takes the connections one after the other and
/// runs `serve` for each, on a thread of its own, and counts those it took and those that ended.
struct Server {
    port: u16,
    connections: Arc<AtomicUsize>,
    ended: Arc<AtomicUsize>,
}

impl Server {
    fn start(serve: impl FnMut(TcpStream) + Send + 'static) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
        Self::on(listener, serve)
    }

    /// The server of `listener`.
    fn on(listener: TcpListener, mut serve: impl FnMut(TcpStream) + Send + 'static) -> Self {
        let port = listener.local_addr().expect("its address").port();
        let connections = Arc::new(AtomicUsize::new(0));
        let ended = Arc::new(AtomicUsize::new(0));
        let (counted, done) = (Arc::clone(&connections), Arc::clone(&ended));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::SeqCst);
                serve(stream);
                done.fetch_add(1, Ordering::SeqCst);
            }
        });
        Self {
            port,
            connections,
            ended,
        }
    }

    /// The connections the server took.
    fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    /// The connections whose serving ended: for [`echo`] and [`hold`], those the client closed.
    fn ended(&self) -> usize {
        self.ended.load(Ordering::SeqCst)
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

/// Holds the connection, dropping what arrives, until the client closes it.
fn hold(mut stream: TcpStream) {
    let mut buffer = [0u8; 64];
    while let Ok(1..) = stream.read(&mut buffer) {}
}

/// Holds the first connection until `close` says how to end it: true with a reset, false with the
/// end of the stream; the server sends the moment it ended it on `ended`. The connections after it
/// are echoed.
fn closing_server() -> (Server, mpsc::Sender<bool>, mpsc::Receiver<Instant>) {
    let (close, closing) = mpsc::channel::<bool>();
    let (ending, ended) = mpsc::channel::<Instant>();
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
        let _ = ending.send(Instant::now());
    });
    (server, close, ended)
}
