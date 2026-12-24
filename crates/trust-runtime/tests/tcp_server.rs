//! `Comm.TcpServer` against clients the test connects on this computer (specification 49 §5, §7,
//! §8 item 2 and §12 item 2). Each test takes its expected values from the specification and names
//! the rule it holds. The port listens and the clients' connections run on the runtime's network
//! thread in real time, so a test runs scans until what it waits for shows, within a deadline.
//! Another socket can take a port the test chose before the runtime listens there: the test then
//! runs again on fresh ports ([`on_free_ports`]).

#[path = "tcp_server/config_set.rs"]
mod config_set;
#[path = "tcp_server/last_records.rs"]
mod last_records;
#[path = "support/runtime_process.rs"]
mod runtime_process;
#[path = "tcp_server/telegrams.rs"]
mod telegrams;
#[path = "tcp_server/traffic.rs"]
mod traffic;

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddrV4, TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration as PlcTime, Value};
use trust_runtime::RestartMode;
use trust_runtime_core::sockets::cause::{peer, Cause};
use trust_runtime_core::sockets::history::{Kind, Record};
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry, SocketAllowList};

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

#[path = "tcp_server/profile_change.rs"]
mod profile_change;

/// A program with two servers, each called as the test's variables say.
const PROGRAM: &str = r#"
PROGRAM Main
VAR
    s1 : Comm.TcpServer;
    s2 : Comm.TcpServer;
    enable1 : BOOL;
    enable2 : BOOL;
    host1 : STRING[80] := '127.0.0.1';
    host2 : STRING[80] := '127.0.0.1';
    port1 : UINT;
    port2 : UINT;
    retry : TIME := T#200ms;
    send1 : BOOL;
    tx_length1 : UDINT;
    rx1 : ARRAY[0..15] OF BYTE;
    rx2 : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
END_VAR
    s1(Enable := enable1, LocalHost := host1, Port := port1, RetryTime := retry,
       TxLength := tx_length1, Send := send1, RxBuffer := rx1, TxBuffer := tx);
    s2(Enable := enable2, LocalHost := host2, Port := port2, RetryTime := retry,
       RxBuffer := rx2, TxBuffer := tx);
END_PROGRAM
"#;

/// A program without the Comm library.
const WITHOUT_COMM: &str = "
PROGRAM Main
VAR
    count : INT;
END_VAR
    count := count + 1;
END_PROGRAM
";

/// The call of the second server in [`PROGRAM`].
const S2_CALL: &str =
    "    s2(Enable := enable2, LocalHost := host2, Port := port2, RetryTime := retry,
       RxBuffer := rx2, TxBuffer := tx);
";

/// The program, its servers allowed the ports `[runtime.sockets] listen` lists, with a debugger's
/// control that takes the events their links record.
struct Plc {
    harness: TestHarness,
    debug: DebugControl,
    /// The links' records taken so far, oldest first.
    events: Vec<Record>,
}

impl Plc {
    fn new(listen: &[String]) -> Self {
        Self::with_program(PROGRAM, listen)
    }

    fn with_program(program: &str, listen: &[String]) -> Self {
        let mut harness =
            TestHarness::from_sources(&[ALARM, COMM, program]).expect("the program builds");
        harness
            .runtime_mut()
            .set_socket_allow_list(allowing(listen));
        let debug = DebugControl::new();
        harness.runtime_mut().set_debug_control(debug.clone());
        Self {
            harness,
            debug,
            events: Vec::new(),
        }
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

    fn port(&self, name: &str) -> u16 {
        match self.get(name) {
            Value::UInt(value) => value,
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

    /// The name of the enumeration value at `name`.
    fn word(&self, name: &str) -> String {
        match self.get(name) {
            Value::Enum(value) => value.variant_name().to_string(),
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
    /// the connections outside a scan.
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

    /// Runs scans, 5 ms apart, for `time`.
    fn scan_for(&mut self, time: Duration) {
        let until = Instant::now() + time;
        while Instant::now() < until {
            self.scan();
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The records of the link of server `block` of `Main`, `s1` or `s2`, taken so far.
    fn records(&self, block: &str) -> Vec<&Record> {
        self.link_records(&format!("tcp_server:Main.{block}"))
    }

    /// The records of `link` taken so far.
    fn link_records(&self, link: &str) -> Vec<&Record> {
        self.events
            .iter()
            .filter(|record| record.link == link)
            .collect()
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

    /// Whether the link of `block` has recorded `kind`.
    fn recorded(&self, block: &str, kind: Kind) -> bool {
        self.records(block).iter().any(|record| record.kind == kind)
    }

    /// Whether server `block` shows its port in use (§7): another socket took the port that the
    /// test chose for it before the runtime listened there.
    fn taken(&self, block: &str) -> bool {
        self.word(&format!("{block}.State")) == "Failed"
            && self.word(&format!("{block}.ErrorID")) == "PortInUse"
    }

    /// Runs scans, 5 ms apart, until `done` holds, at most 10 s, or until server `block` shows
    /// that another socket took `port`.
    fn scan_until_or_taken(
        &mut self,
        what: &str,
        block: &str,
        port: u16,
        done: impl Fn(&Self) -> bool,
    ) -> Result<(), Taken> {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            self.scan();
            if done(self) {
                return Ok(());
            }
            if self.taken(block) {
                return Err(Taken(port));
            }
            assert!(Instant::now() < until, "{what} within 10 s");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Switches server `n`, 1 or 2, on to `port` of 127.0.0.1 and runs scans until its port
    /// listens for it (§8 item 2).
    fn listen(&mut self, n: u8, port: u16) -> Result<(), Taken> {
        self.set(&format!("port{n}"), Value::UInt(port));
        self.set(&format!("enable{n}"), Value::Bool(true));
        let block = format!("s{n}");
        self.scan_until_or_taken("the port listens", &block, port, |plc| {
            plc.recorded(&block, Kind::Listening)
        })
    }

    /// Connects a client to `port` of this computer once it listens for server `block`, and runs
    /// scans until the block serves it. A refused attempt is tried again, within 10 s: a link
    /// records only the first `listening` of a minute (§8 item 2), so a port that listens again
    /// shows to a client first.
    fn serve(&mut self, block: &str, port: u16) -> Result<TcpStream, Taken> {
        let until = Instant::now() + Duration::from_secs(10);
        let client = loop {
            self.scan();
            if self.taken(block) {
                return Err(Taken(port));
            }
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(client) => break client,
                Err(error) => assert!(
                    Instant::now() < until,
                    "port {port} listens within 10 s: {error}"
                ),
            }
            thread::sleep(Duration::from_millis(5));
        };
        self.scan_until_or_taken("the block serves the client", block, port, |plc| {
            plc.bool(&format!("{block}.Connected"))
        })?;
        Ok(client)
    }

    /// Whether the runtime still serves on `port` for server `block`, which has no client: a client
    /// the runtime accepts there goes to the block within 1 s (§5 item 1). Another socket of this
    /// computer may take the port once the runtime let it go, and a client it answers reaches no
    /// block, so only the block tells.
    fn serves_on(&mut self, block: &str, port: u16) -> bool {
        let Ok(_client) = TcpStream::connect(("127.0.0.1", port)) else {
            return false;
        };
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until {
            self.scan();
            if self.bool(&format!("{block}.Connected")) {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }
}

/// The list that allows the `listen` entries.
fn allowing(listen: &[String]) -> SocketAllowList {
    let listen = listen
        .iter()
        .map(|entry| entry.parse::<ListenEntry>().expect("a listen entry"))
        .collect();
    SocketAllowList::new(Vec::new(), listen)
}

/// A port that the runtime could not listen on: another socket took it after the test chose it.
#[derive(Debug)]
struct Taken(u16);

/// Runs `test` on loopback ports that were free a moment ago ([`free_port`]). Another socket can
/// take a port before the runtime listens there, as a connection's own port or a listener's: the
/// block then fails with `PortInUse`, and `test` runs again on fresh ports, ten times at most, and
/// after no other failure (specification 22).
fn on_free_ports(test: impl Fn() -> Result<(), Taken>) {
    let mut taken = Vec::new();
    for _ in 0..10 {
        match test() {
            Ok(()) => return,
            Err(Taken(port)) => taken.push(port),
        }
    }
    panic!("another socket took each chosen port before the runtime listened there: {taken:?}");
}

/// A loopback port that nothing listens on now. Another socket may take it before the runtime
/// listens there, so a test that gives it to a block runs in [`on_free_ports`].
// port-retry-ok: `on_free_ports` runs the test again on fresh ports when one was taken.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
}

/// Two different loopback ports that nothing listens on now.
fn two_ports() -> (u16, u16) {
    let first = free_port();
    loop {
        let second = free_port();
        if second != first {
            return (first, second);
        }
    }
}

/// Whether nothing listens on `port` of this computer within 5 s, without scans: a connection is
/// refused. For a port that no block gives, where a client the runtime accepted would reach no
/// block; one with a block that has no client is asked with [`Plc::serves_on`].
fn stops_listening(port: u16) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if TcpStream::connect(("127.0.0.1", port)).is_err() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

/// The listen entry for `port` of 127.0.0.1.
fn entry(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

/// The client's own address and port, which its server sees.
fn ends_of(client: &TcpStream) -> SocketAddrV4 {
    match client.local_addr().expect("the client's address") {
        std::net::SocketAddr::V4(address) => address,
        std::net::SocketAddr::V6(address) => panic!("an IPv6 client {address}"),
    }
}

/// Reads until the server closes the client's connection, within 10 s: the bytes that came first.
fn read_to_end(client: &mut TcpStream) -> Vec<u8> {
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let mut bytes = Vec::new();
    client
        .read_to_end(&mut bytes)
        .expect("the server closes the connection");
    bytes
}

/// Whether the client's connection is still open: a read finds neither bytes nor an end.
fn still_open(client: &mut TcpStream) -> bool {
    client
        .set_read_timeout(Some(Duration::from_millis(200)))
        .expect("a read timeout");
    matches!(
        client.read(&mut [0u8; 1]),
        Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
    )
}

/// Specification 49 §5 item 1 and §12 item 2: two blocks on one port serve two clients, and a
/// third is closed at once and recorded as `turned_away` by the first block, with both ends.
/// Catches clients given to the blocks out of the walk's order, a block given a second client,
/// a third client served or left waiting, the turned-away client recorded by the second block or
/// without its ends, and `ClientHost` and `ClientPort` that do not give the client.
#[test]
fn two_blocks_on_one_port_serve_two_clients_and_turn_away_a_third() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        plc.listen(2, port)?;

        let first = plc.serve("s1", port)?;
        assert!(
            !plc.bool("s2.Connected"),
            "the first client goes to s1 only"
        );
        assert_eq!(plc.text("s1.ClientHost"), "127.0.0.1");
        assert_eq!(plc.port("s1.ClientPort"), ends_of(&first).port());
        assert_eq!(plc.word("s1.State"), "Connected");
        let second = plc.serve("s2", port)?;
        assert_eq!(plc.port("s2.ClientPort"), ends_of(&second).port());

        let mut third = TcpStream::connect(("127.0.0.1", port)).expect("the third client connects");
        assert!(read_to_end(&mut third).is_empty(), "closed at once");
        plc.scan_until("the turned-away client recorded", |plc| {
            plc.recorded("s1", Kind::TurnedAway)
        });
        let turned_away: Vec<_> = plc
            .records("s1")
            .into_iter()
            .filter(|record| record.kind == Kind::TurnedAway)
            .collect();
        assert_eq!(turned_away.len(), 1);
        assert_eq!(
            turned_away[0].local,
            Some(SocketAddrV4::new([127, 0, 0, 1].into(), port))
        );
        assert_eq!(turned_away[0].peer, ends_of(&third).to_string());
        assert!(
            !plc.recorded("s2", Kind::TurnedAway),
            "the first block in the walk records it"
        );
        assert!(plc.bool("s1.Connected") && plc.bool("s2.Connected"));
        assert_eq!(plc.port("s1.ClientPort"), ends_of(&first).port());
        Ok(())
    });
}

/// Specification 49 §5 item 4: a server receives and sends as a client does. Catches bytes from
/// the client that do not reach `RxBuffer` or reach the other block, and a send that does not reach
/// the client or ends without `Done`.
#[test]
fn a_server_receives_and_sends_as_a_client_does() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let mut client = plc.serve("s1", port)?;

        client.write_all(&[9, 8, 7]).expect("the client sends");
        plc.scan_until("the bytes arrive", |plc| plc.count("s1.Received") == 3);
        assert_eq!(plc.bytes("Main.rx1", 3), [9, 8, 7]);
        assert_eq!(plc.count("s2.Received"), 0, "nothing for the other block");

        plc.set("tx_length1", Value::UDInt(4));
        plc.set("send1", Value::Bool(true));
        plc.scan_until("the send is done", |plc| plc.bool("s1.Done"));
        let mut bytes = [0u8; 4];
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        client.read_exact(&mut bytes).expect("the client receives");
        assert_eq!(bytes, [1, 2, 3, 4]);
        assert!(!plc.bool("s1.Error"));
        Ok(())
    });
}

/// Specification 49 §5 item 2: a client that closes its connection frees the block, which shows
/// how the connection ended, with the client's address and port, until the next client connects.
/// Catches a block that stays `Connected` or keeps the client's address, shows the end without
/// its cause or as a failure to listen, stops listening, or keeps the error with the next client.
#[test]
fn a_client_that_leaves_frees_its_block_and_shows_how() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let first = plc.serve("s1", port)?;
        let ends = ends_of(&first);
        drop(first);
        plc.scan_until("the end shows", |plc| !plc.bool("s1.Connected"));
        assert_eq!(plc.word("s1.State"), "Connecting", "it listens again");
        assert!(plc.bool("s1.Error"));
        assert_eq!(plc.word("s1.ErrorID"), "ClosedByPeer");
        // A client's port that is a well-known one names its protocol (§7 item 1).
        assert_eq!(
            plc.text("s1.LastError"),
            format!("closed by {}", peer("127.0.0.1", ends.port()))
        );
        assert_eq!(
            (plc.text("s1.ClientHost"), plc.port("s1.ClientPort")),
            (String::new(), 0)
        );

        let next = plc.serve("s1", port)?;
        assert!(!plc.bool("s1.Error"), "the next client ends the error");
        assert_eq!(plc.port("s1.ClientPort"), ends_of(&next).port());
        Ok(())
    });
}

/// Specification 49 §5 items 1 and 2 and §8 item 2: `Enable` FALSE closes the client's connection
/// without an error, recorded as `closed` with no cause, and the port that no enabled block gives
/// stops listening. Catches a connection left open, an error or a cause for a close the block
/// made, the client's address kept, and a port that goes on listening.
#[test]
fn enable_false_closes_the_client_without_an_error() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let mut client = plc.serve("s1", port)?;
        plc.set("enable1", Value::Bool(false));
        // The runtime acts on the block's last call, which the next scan makes (§5 item 4).
        plc.scan_until("the block is switched off", |plc| {
            plc.word("s1.State") == "Disabled"
        });
        assert!(
            read_to_end(&mut client).is_empty(),
            "the client's connection closes"
        );
        assert!(!plc.bool("s1.Connected"));
        assert!(!plc.bool("s1.Error"));
        assert_eq!(plc.word("s1.State"), "Disabled");
        assert_eq!(plc.text("s1.ClientHost"), "");
        let closed: Vec<_> = plc
            .records("s1")
            .into_iter()
            .filter(|record| record.kind == Kind::Closed)
            .map(|record| record.error)
            .collect();
        assert_eq!(closed, [Some(Cause::None)]);
        assert!(
            stops_listening(port),
            "nothing listens on a port no enabled block gives"
        );
        Ok(())
    });
}

/// Specification 49 §5 item 1, §7 and §8 item 2: a port another socket holds fails with
/// `PortInUse`, is tried again after `RetryTime`, and listens once it is free, recorded with the
/// failed attempts. Catches a failure given another cause or text, a port never tried again, an
/// error kept once it listens, and `listening` without the attempts.
#[test]
fn a_port_in_use_fails_and_listens_once_it_is_free() {
    on_free_ports(|| {
        // port-retry-ok: the test runs again on a fresh port when another socket took this one.
        let held = TcpListener::bind("127.0.0.1:0").expect("a port another socket holds");
        let port = held.local_addr().expect("its address").port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.set("port1", Value::UInt(port));
        plc.set("enable1", Value::Bool(true));
        plc.scan_until("the failure", |plc| plc.word("s1.State") == "Failed");
        assert_eq!(plc.word("s1.ErrorID"), "PortInUse");
        let text = plc.text("s1.LastError");
        assert!(
            text.starts_with(&format!("port {port} is in use (os error ")),
            "{text}"
        );
        plc.scan_for(Duration::from_millis(500));
        drop(held);
        // Another socket can take the port before the block tries it again: it then holds the
        // port when the block has had 5 s to listen.
        let until = Instant::now() + Duration::from_secs(5);
        while !plc.recorded("s1", Kind::Listening) {
            if Instant::now() >= until {
                assert!(
                    TcpListener::bind(("127.0.0.1", port)).is_err(),
                    "the free port listens within 5 s"
                );
                return Err(Taken(port));
            }
            plc.scan();
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(plc.word("s1.State"), "Connecting");
        assert!(!plc.bool("s1.Error"), "listening ends the error");
        let listening = plc
            .records("s1")
            .into_iter()
            .find(|record| record.kind == Kind::Listening)
            .expect("listening");
        assert!(
            listening.attempts.is_some_and(|attempts| attempts >= 2),
            "the failed attempts, tried again every 200 ms: {listening:?}"
        );
        assert!(listening.down_ms.is_some(), "{listening:?}");
        plc.serve("s1", port)?;
        Ok(())
    });
}

/// Specification 49 §3 and §7: a server listens only where `listen` allows its `LocalHost` and
/// `Port`. Catches a port listened on without its entry, and texts other than the table's for an
/// address, for `0.0.0.0` and for a name.
#[test]
fn a_server_listens_only_where_listen_allows() {
    let port = free_port();
    let mut plc = Plc::new(&[entry(free_port())]);
    plc.set("port1", Value::UInt(port));
    plc.set("enable1", Value::Bool(true));
    let refused = |plc: &mut Plc, host: &str| {
        plc.set("host1", Value::String(host.into()));
        plc.scan_until("the refusal", |plc| {
            plc.word("s1.State") == "Failed" && plc.text("s1.LastError").contains(host)
        });
        assert_eq!(plc.word("s1.ErrorID"), "NotAllowed");
        plc.text("s1.LastError")
    };
    assert_eq!(
        refused(&mut plc, "127.0.0.1"),
        format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] listen")
    );
    assert!(
        !plc.serves_on("s1", port),
        "the runtime listens on no port that listen does not allow"
    );
    assert_eq!(
        refused(&mut plc, "0.0.0.0"),
        "not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost empty \
         for every interface"
    );
    assert_eq!(
        refused(&mut plc, "localhost"),
        format!("not allowed: localhost:{port} is not in [runtime.sockets] listen")
    );
}

/// Specification 49 §5 item 1: a server whose `LocalHost` is an address of the computer listens on
/// that address only, so the same port of another address stays free. Catches a port opened on
/// every interface, which `listen` did not allow. Linux answers on every address of 127.0.0.0/8,
/// so the test takes the port on 127.0.0.2 there.
#[cfg(target_os = "linux")]
#[test]
fn a_server_listens_on_its_local_host_only() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        TcpListener::bind(("127.0.0.2", port)).expect("the same port of another address is free");
        Ok(())
    });
}

/// Specification 49 §3 item 5 and §5 item 1: a changed `listen` applies at once, and the port tries
/// again after the shortest `RetryTime` of its blocks as they are now, 200 ms. Catches a port that
/// goes on listening after the change, and one that waits the 60 s its block no longer gives.
#[test]
fn a_changed_list_stops_the_port_until_it_allows_it_again() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.set("retry", Value::Time(PlcTime::from_millis(60_000)));
        plc.listen(1, port)?;
        plc.set("retry", Value::Time(PlcTime::from_millis(200)));
        plc.scan_for(Duration::from_millis(50));
        plc.harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::default());
        plc.scan_until("the port fails", |plc| plc.word("s1.State") == "Failed");
        assert_eq!(plc.word("s1.ErrorID"), "NotAllowed");
        assert!(!plc.serves_on("s1", port), "the port stops listening");
        plc.harness
            .runtime_mut()
            .set_socket_allow_list(allowing(&[entry(port)]));
        plc.serve("s1", port)?;
        assert!(!plc.bool("s1.Error"), "listening again ends the error");
        Ok(())
    });
}

/// Specification 49 §5 item 2: a change of `Port` closes the client's connection and listens on
/// the new port. Catches a client kept across the change, an error for a close the block made,
/// and the old port still listening or the new one not.
#[test]
fn a_new_port_closes_the_client_and_listens_there() {
    on_free_ports(|| {
        let (old, new) = two_ports();
        let mut plc = Plc::new(&[entry(old), entry(new)]);
        plc.listen(1, old)?;
        let mut client = plc.serve("s1", old)?;
        plc.set("port1", Value::UInt(new));
        // The runtime acts on the block's last call, which the next scan makes (§5 item 4).
        plc.scan_until("the client's connection closes", |plc| {
            !plc.bool("s1.Connected")
        });
        assert!(
            read_to_end(&mut client).is_empty(),
            "the client's connection closes"
        );
        assert!(!plc.bool("s1.Error"), "the block closed it");
        assert_eq!(plc.word("s1.State"), "Connecting");
        let next = plc.serve("s1", new)?;
        assert_eq!(plc.port("s1.ClientPort"), ends_of(&next).port());
        assert!(stops_listening(old), "nothing listens on the old port");
        Ok(())
    });
}

/// Specification 49 §5 items 1 and 5: an online change keeps the client of a block at the same
/// path with the same `LocalHost` and `Port`, and the port of a block it removes stops listening.
/// Catches a client closed by the change, a block that no longer receives its bytes after it, and
/// a removed block's port that goes on listening.
#[test]
fn an_online_change_keeps_the_client_and_stops_a_removed_blocks_port() {
    on_free_ports(|| {
        let (port, other) = two_ports();
        let mut plc = Plc::new(&[entry(port), entry(other)]);
        plc.listen(1, port)?;
        plc.listen(2, other)?;
        let mut client = plc.serve("s1", port)?;
        let changed = PROGRAM
            .replace("    s2 : Comm.TcpServer;\n", "    added : INT;\n")
            .replace(S2_CALL, "");
        assert!(
            !changed.contains("s2 :") && !changed.contains("s2("),
            "the change removes s2"
        );
        plc.harness
            .reload_sources(&[ALARM, COMM, changed.as_str()])
            .expect("the online change");
        plc.scan_for(Duration::from_millis(300));
        assert!(plc.bool("s1.Connected"));
        assert!(
            still_open(&mut client),
            "the client's connection stays open"
        );
        client.write_all(&[5, 6]).expect("the client sends");
        plc.scan_until("the bytes arrive", |plc| plc.count("s1.Received") == 2);
        assert!(
            stops_listening(other),
            "nothing listens on the removed block's port"
        );
        Ok(())
    });
}

/// Specification 49 §4 item 6 and §5 item 1: an online change to a program without the Comm library
/// leaves no block, so the port stops listening and the client's connection closes. Catches a port
/// that goes on listening for blocks the program no longer has.
#[test]
fn an_online_change_to_a_program_without_the_library_stops_its_port() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let mut client = plc.serve("s1", port)?;
        plc.harness
            .reload_sources(&[ALARM, WITHOUT_COMM])
            .expect("the online change");
        plc.scan();
        assert!(
            read_to_end(&mut client).is_empty(),
            "the client's connection closes"
        );
        assert!(stops_listening(port), "nothing listens on the port");
        Ok(())
    });
}

/// Specification 49 §4 item 6 and §5 item 5: an online change that makes the block at a path a
/// client instead of a server gives a new block, which connects as a client, and closes the
/// server's client. The change carries `Connected` from the server by its name (specification 44
/// §12), so the peer's accepted connection is the proof. Catches the server's rules and its client
/// kept by a block that is a client now, which would listen instead of connecting.
#[test]
fn an_online_change_from_server_to_client_gives_a_new_block() {
    on_free_ports(|| {
        let port = free_port();
        let peer = TcpListener::bind("127.0.0.1:0").expect("a peer for the client");
        let peer_port = peer.local_addr().expect("its address").port();
        let (accepted, connections) = mpsc::channel();
        thread::spawn(move || {
            for stream in peer.incoming().flatten() {
                if accepted.send(stream).is_err() {
                    return;
                }
            }
        });
        let mut plc = Plc::new(&[entry(port)]);
        let connect = vec![entry(peer_port)
            .parse::<ConnectEntry>()
            .expect("a connect entry")];
        let listen = vec![entry(port).parse::<ListenEntry>().expect("a listen entry")];
        plc.harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::new(connect, listen));
        plc.listen(1, port)?;
        let mut client = plc.serve("s1", port)?;
        let changed = PROGRAM
            .replace("    s1 : Comm.TcpServer;\n", "    s1 : Comm.TcpClient;\n")
            .replace(
                "s1(Enable := enable1, LocalHost := host1,",
                "s1(Enable := enable1, Host := host1,",
            );
        assert!(changed.contains("s1 : Comm.TcpClient") && changed.contains("Host := host1"));
        plc.harness
            .reload_sources(&[ALARM, COMM, changed.as_str()])
            .expect("the online change");
        plc.set("port1", Value::UInt(peer_port));
        let until = Instant::now() + Duration::from_secs(10);
        let _held = loop {
            plc.scan();
            if let Ok(stream) = connections.try_recv() {
                break stream;
            }
            assert!(
                Instant::now() < until,
                "the block connects to the peer within 10 s"
            );
            thread::sleep(Duration::from_millis(5));
        };
        plc.scan_until("the block shows its connection", |plc| {
            plc.bool("s1.Connected") && plc.word("s1.State") == "Connected"
        });
        assert!(
            read_to_end(&mut client).is_empty(),
            "the server's client is closed"
        );
        assert!(
            stops_listening(port),
            "nothing listens on the server's port"
        );
        Ok(())
    });
}

/// Specification 49 §5 item 6, §8 item 2 and §12 item 2: 100 clients turned away within a minute
/// leave two `turned_away` events, the first at once and the second with `repeats` 99. The second
/// comes when the minute ends; here a restart closes the link first, which records the counted
/// events with how many came (the minute's end is the core's test), and stops the port listening
/// at once. Catches every client recorded, clients counted and lost, and a port that listens on
/// after the restart.
#[test]
fn a_hundred_clients_turned_away_leave_two_events() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[entry(port)]);
        plc.listen(1, port)?;
        let _served = plc.serve("s1", port)?;
        for _ in 0..100 {
            let mut client = TcpStream::connect(("127.0.0.1", port)).expect("a client connects");
            assert!(read_to_end(&mut client).is_empty(), "turned away");
            plc.scan();
        }
        plc.scan_for(Duration::from_millis(100));
        plc.harness.restart(RestartMode::Cold).expect("the restart");
        assert!(
            stops_listening(port),
            "the restart stops the listening at once, before the next scan (§5 item 6)"
        );
        plc.scan();
        let repeats: Vec<_> = plc
            .records("s1")
            .into_iter()
            .filter(|record| record.kind == Kind::TurnedAway)
            .map(|record| record.repeats)
            .collect();
        assert_eq!(repeats, [None, Some(99)]);
        Ok(())
    });
}

/// Catches a guide example that does not work as the guide says: a scanner the test plays connects
/// to the scanning station and sends two codes, and the program keeps the last with its length
/// and counts the reads (§12 item 1).
#[test]
fn the_guides_example_keeps_each_scanned_code() {
    on_free_ports(|| {
        let guide = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/guides/COMM_LIBRARY_GUIDE.md"
        ))
        .expect("the Comm guide");
        let example = guide
            .split("```iecst")
            .skip(1)
            .filter_map(|rest| rest.split("```").next())
            .find(|example| example.contains("TcpServer"))
            .expect("the TCP server's example");
        let port = free_port();
        let program = example.replace(
            "Port := 2000",
            &format!("LocalHost := '127.0.0.1', Port := {port}"),
        );
        assert_ne!(program, example, "the example listens on port 2000");
        let mut plc = Plc::with_program(&program, &[entry(port)]);
        plc.scan_until_or_taken("the port listens", "Scanner", port, |plc| {
            plc.link_records("tcp_server:Scanning.Scanner")
                .iter()
                .any(|record| record.kind == Kind::Listening)
        })?;
        let mut scanner = TcpStream::connect(("127.0.0.1", port)).expect("the scanner connects");
        plc.scan_until("the scanner is served", |plc| plc.bool("Scanner.Connected"));
        scanner
            .write_all(b"4006381333931\r\n")
            .expect("the scanner sends");
        plc.scan_until("the first code", |plc| plc.count("Reads") == 1);
        assert_eq!(plc.count("CodeLength"), 15);
        assert_eq!(plc.bytes("Scanning.Code", 15), b"4006381333931\r\n");
        scanner
            .write_all(b"9780201379624\r\n")
            .expect("the scanner sends");
        plc.scan_until("the second code", |plc| plc.count("Reads") == 2);
        assert_eq!(plc.bytes("Scanning.Code", 15), b"9780201379624\r\n");
        Ok(())
    });
}
