//! `Comm.UdpSocket` against sockets the test opens on this computer (specification 49 §3 item 3,
//! §6, §7 and §12 item 2). Each test takes its expected values from the specification and names
//! the rule it holds. The socket opens, receives and sends on the runtime's network thread in real
//! time, so a test runs scans until what it waits for shows, within a deadline. Another socket can
//! take a port the test chose before the runtime opens it: the test then runs again on a fresh
//! port ([`on_free_ports`]). The tests of `real_runtime` run the real `trust-runtime`.

#[path = "udp_socket/answers.rs"]
mod answers;
#[path = "udp_socket/guide.rs"]
mod guide;
#[path = "udp_socket/lifecycle.rs"]
mod lifecycle;
#[path = "udp_socket/local_port_zero.rs"]
mod local_port_zero;
#[path = "udp_socket/real_runtime.rs"]
mod real_runtime;
#[path = "support/runtime_process.rs"]
mod runtime_process;
#[path = "udp_socket/sending.rs"]
mod sending;
#[path = "udp_socket/traffic.rs"]
mod traffic;

use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime::control::{new_traffic, SharedTraffic};
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::history::{Kind, Record};
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry, SocketAllowList};

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

/// A program that calls one socket as the test's variables say, and shows its link with a
/// `Comm.Link` whose `Enable` is FALSE.
const PROGRAM: &str = r#"
PROGRAM Main
VAR
    u : Comm.UdpSocket;
    l : Comm.Link;
    call : BOOL := TRUE;
    enable : BOOL;
    local_host : STRING[80] := '127.0.0.1';
    local_port : UINT;
    retry : TIME := T#200ms;
    remote_host : STRING[80] := '127.0.0.1';
    remote_port : UINT;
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
            u(Enable := enable, LocalHost := local_host, LocalPort := local_port,
              RetryTime := retry, RemoteHost := remote_host, RemotePort := remote_port,
              TxLength := tx_length, Send := send, RxBuffer := rx4, TxBuffer := tx);
        ELSE
            u(Enable := enable, LocalHost := local_host, LocalPort := local_port,
              RetryTime := retry, RemoteHost := remote_host, RemotePort := remote_port,
              TxLength := tx_length, Send := send, RxBuffer := rx, TxBuffer := tx);
        END_IF;
        IF again THEN
            (* A second rising edge of Send in the same scan. *)
            u(Send := FALSE, RxBuffer := rx, TxBuffer := tx);
            u(Send := TRUE, RxBuffer := rx, TxBuffer := tx);
            again := FALSE;
        END_IF;
    END_IF;
    l(Name := 'udp:Main.u', Enable := FALSE);
END_PROGRAM
"#;

/// The link of the program's socket.
const LINK: &str = "udp:Main.u";

/// Why a start was given up: another socket took the chosen port before the runtime opened it.
#[derive(Debug)]
struct Taken(u16);

/// The program, its socket allowed what `[runtime.sockets]` lists, with a debugger's control that
/// takes the events the links record and a store that keeps the traffic.
struct Plc {
    harness: TestHarness,
    debug: DebugControl,
    traffic: SharedTraffic,
    /// The records taken so far, oldest first.
    events: Vec<Record>,
}

impl Plc {
    fn new(connect: &[String], listen: &[String]) -> Self {
        Self::with_program(PROGRAM, connect, listen)
    }

    fn with_program(program: &str, connect: &[String], listen: &[String]) -> Self {
        let mut harness =
            TestHarness::from_sources(&[ALARM, COMM, program]).expect("the program builds");
        let connect = connect
            .iter()
            .map(|entry| entry.parse::<ConnectEntry>().expect("a connect entry"))
            .collect();
        let listen = listen
            .iter()
            .map(|entry| match entry.parse::<u16>() {
                // A port alone allows it on every interface (§3 item 3).
                Ok(port) => ListenEntry {
                    address: None,
                    port,
                },
                Err(_) => entry.parse::<ListenEntry>().expect("a listen entry"),
            })
            .collect();
        harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::new(connect, listen));
        let debug = DebugControl::new();
        harness.runtime_mut().set_debug_control(debug.clone());
        let traffic = new_traffic();
        harness.runtime_mut().set_socket_traffic(traffic.clone());
        Self {
            harness,
            debug,
            traffic,
            events: Vec::new(),
        }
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

    fn port(&self, name: &str) -> u16 {
        match self.get(name) {
            Value::UInt(value) => value,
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

    /// One scan, which must not fault, taking what the links recorded.
    fn scan(&mut self) {
        let result = self.harness.cycle();
        assert!(
            result.errors.is_empty(),
            "the scan faulted: {:?}",
            result.errors
        );
        self.take_events();
    }

    /// Takes what the links recorded since the last call: in the scans, and as the runtime closed
    /// the sockets outside a scan.
    fn take_events(&mut self) {
        self.events.extend(
            self.debug
                .drain_runtime_events()
                .into_iter()
                .filter_map(|event| match event {
                    RuntimeEvent::Socket { record, .. } => Some(*record),
                    _ => None,
                }),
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

    /// The records of the socket's link taken so far.
    fn records(&self) -> Vec<&Record> {
        self.events
            .iter()
            .filter(|record| record.link == LINK)
            .collect()
    }

    /// The kinds of the records of the socket's link taken so far.
    fn kinds(&self) -> Vec<Kind> {
        self.records().iter().map(|record| record.kind).collect()
    }

    /// The socket's `Comm.Link` detail, which words its link's `Detail` (§9).
    fn detail(&self) -> String {
        self.text("l.Detail")
    }

    /// Whether the socket shows that another socket took the port that the test chose (§7).
    fn taken(&self) -> bool {
        self.word("u.State").0 == "Failed" && self.word("u.ErrorID").0 == "PortInUse"
    }

    /// Switches the socket on to `port` of 127.0.0.1 and runs scans until it is open.
    fn open(&mut self, port: u16) -> Result<(), Taken> {
        self.set("local_port", Value::UInt(port));
        self.set("enable", Value::Bool(true));
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            self.scan();
            if self.bool("u.Ready") {
                return Ok(());
            }
            if self.taken() {
                return Err(Taken(port));
            }
            assert!(Instant::now() < until, "the socket opens within 10 s");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Runs scans until `want` datagrams were written, at most 10 s: the `Received` of each write
    /// that brought a datagram and its first bytes, from the array at `rx`, with where it came
    /// from.
    fn receive(&mut self, rx: &str, want: usize) -> Vec<(Vec<u8>, u16)> {
        let until = Instant::now() + Duration::from_secs(10);
        let mut datagrams = Vec::new();
        while datagrams.len() < want {
            assert!(
                Instant::now() < until,
                "{want} datagrams within 10 s, not {datagrams:?}"
            );
            self.scan();
            let from = self.port("u.FromPort");
            if from != 0 {
                let received = usize::try_from(self.count("u.Received")).expect("a count");
                datagrams.push((self.bytes(rx, received), from));
            }
            thread::sleep(Duration::from_millis(5));
        }
        datagrams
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

    /// Makes the reference of the socket's in-out member `member` NULL: a reference that fails a
    /// check of §2 item 5, until the next call binds it again.
    fn break_reference(&mut self, member: &str) {
        self.harness.runtime_mut().with_program(|program| {
            let block = program.locate("Main.u").expect("the socket");
            let at = program.member(&block, member).expect("the in-out member");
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

/// The entry of `connect` or `listen` for `port` of this computer.
fn entry(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

/// A socket of the test on a loopback port the system chose, which a block sends to and receives
/// from.
struct Peer {
    socket: UdpSocket,
    port: u16,
}

impl Peer {
    fn new() -> Self {
        let socket = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
        let port = socket.local_addr().expect("its address").port();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        Self { socket, port }
    }

    /// The entry of `connect` that allows the block to send to the peer.
    fn entry(&self) -> String {
        entry(self.port)
    }

    /// Sends `bytes` to `port` of this computer, as one datagram.
    fn send_to(&self, port: u16, bytes: &[u8]) {
        self.socket
            .send_to(bytes, ("127.0.0.1", port))
            .expect("the test's datagram");
    }

    /// The next datagram that arrives, within 10 s, and where it came from.
    fn receive(&self) -> (Vec<u8>, SocketAddr) {
        let mut buffer = vec![0u8; 70_000];
        let (count, from) = self.socket.recv_from(&mut buffer).expect("a datagram");
        buffer.truncate(count);
        (buffer, from)
    }

    /// Whether no datagram arrives within 300 ms.
    fn hears_nothing(&self) -> bool {
        self.socket
            .set_read_timeout(Some(Duration::from_millis(300)))
            .expect("a read timeout");
        let mut buffer = [0u8; 64];
        let silent = self.socket.recv_from(&mut buffer).is_err();
        self.socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        silent
    }
}

/// A port that no socket held a moment ago.
// port-retry-ok: `on_free_ports` runs the test again on a fresh port when this one was taken
fn free_port() -> u16 {
    UdpSocket::bind(("127.0.0.1", 0))
        .and_then(|socket| socket.local_addr())
        .expect("a free loopback port")
        .port()
}

/// Runs `test`, and again when another socket took the port it chose before the runtime opened it,
/// ten times at most.
fn on_free_ports(test: impl Fn() -> Result<(), Taken>) {
    let mut taken = Vec::new();
    for _ in 0..10 {
        match test() {
            Ok(()) => return,
            Err(Taken(port)) => taken.push(port),
        }
    }
    panic!("another socket took each chosen port before the runtime opened it: {taken:?}");
}

/// Catches a datagram written in parts or without its sender, a send that leaves as several
/// datagrams or from another port, and a `Busy` or `Done` that does not follow §4 item 4: the
/// socket on a port `listen` allows takes a datagram of 5 bytes from the test's socket with
/// `Received` 5 and the sender's address and port, and its send of 3 bytes reaches the test's
/// socket as one datagram of 3 bytes from the block's port, `Busy` from the call that sees the
/// edge and `Done` once (§6 items 2 and 3).
#[test]
fn a_datagram_arrives_whole_with_its_sender_and_a_send_leaves_as_one() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let mut plc = Plc::new(&[peer.entry()], &[entry(port)]);
        plc.open(port)?;
        assert_eq!(plc.word("u.State").0, "Connected");

        peer.send_to(port, &[10, 20, 30, 40, 50]);
        plc.scan_until("the datagram arrives", |plc| plc.count("u.Received") > 0);
        assert_eq!(plc.count("u.Received"), 5);
        assert_eq!(plc.bytes("Main.rx", 5), [10, 20, 30, 40, 50]);
        assert_eq!(plc.text("u.FromHost"), "127.0.0.1");
        assert_eq!(plc.port("u.FromPort"), peer.port);
        assert!(!plc.bool("u.Truncated"));

        plc.set("remote_port", Value::UInt(peer.port));
        plc.set("tx_length", Value::UDInt(3));
        plc.set("send", Value::Bool(true));
        plc.scan();
        assert!(plc.bool("u.Busy"), "Busy in the call that sees the edge");
        assert!(!plc.bool("u.Done"));
        let mut dones = 0;
        for _ in 0..60 {
            plc.scan();
            if plc.bool("u.Done") {
                dones += 1;
                assert!(!plc.bool("u.Busy"), "Busy falls when Done shows");
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(dones, 1, "Done shows for one write");
        assert!(!plc.bool("u.Error"));
        let (datagram, from) = peer.receive();
        assert_eq!(
            datagram,
            [1, 2, 3],
            "one datagram of the first TxLength bytes"
        );
        assert_eq!(from.port(), port, "from the block's port");
        assert!(peer.hears_nothing(), "no second datagram");
        Ok(())
    });
}

/// Catches a datagram that is not cut to `RxBuffer` or not marked `Truncated`, two datagrams that
/// come in one write or out of order, and a write without a datagram that keeps the last one's
/// `Received`, `Truncated`, `FromHost` or `FromPort`: a datagram of 10 bytes into 4, then two
/// datagrams of 2 and 3 bytes (§6 item 2).
#[test]
fn a_long_datagram_is_cut_two_datagrams_take_two_writes_and_an_empty_write_clears() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let mut plc = Plc::new(&[peer.entry()], &[entry(port)]);
        plc.set("small", Value::Bool(true));
        plc.open(port)?;

        peer.send_to(port, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        plc.scan_until("the datagram arrives", |plc| plc.count("u.Received") > 0);
        assert_eq!(plc.count("u.Received"), 4);
        assert_eq!(plc.bytes("Main.rx4", 4), [1, 2, 3, 4]);
        assert!(plc.bool("u.Truncated"), "Truncated: its end is lost");
        assert_eq!(plc.port("u.FromPort"), peer.port);

        plc.scan();
        assert_eq!(plc.count("u.Received"), 0);
        assert!(!plc.bool("u.Truncated"));
        assert_eq!(plc.text("u.FromHost"), "");
        assert_eq!(plc.port("u.FromPort"), 0);

        peer.send_to(port, &[7, 7]);
        peer.send_to(port, &[8, 8, 8]);
        let datagrams = plc.receive("Main.rx4", 2);
        assert_eq!(
            datagrams,
            [(vec![7, 7], peer.port), (vec![8, 8, 8], peer.port)],
            "one datagram per write, in order"
        );
        Ok(())
    });
}

/// Catches an empty datagram that no write shows: it shows by its `FromPort`, with `Received` 0,
/// and the write after it shows nothing (§6 item 2).
#[test]
fn an_empty_datagram_shows_by_its_from_port() {
    on_free_ports(|| {
        let peer = Peer::new();
        let port = free_port();
        let mut plc = Plc::new(&[peer.entry()], &[entry(port)]);
        plc.open(port)?;
        peer.send_to(port, &[]);
        plc.scan_until("the empty datagram shows", |plc| {
            plc.port("u.FromPort") != 0
        });
        assert_eq!(plc.count("u.Received"), 0);
        assert_eq!(plc.text("u.FromHost"), "127.0.0.1");
        assert_eq!(plc.port("u.FromPort"), peer.port);
        plc.scan();
        assert_eq!(plc.port("u.FromPort"), 0, "the next write has no datagram");
        Ok(())
    });
}
