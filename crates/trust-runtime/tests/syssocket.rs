//! The SysSocket layer (specification 49 §14) against sockets the test opens on this computer. A
//! CODESYS program, `driver.st`, makes the one `SysSock` call a test names each scan, as a CODESYS
//! program does, and each test takes its expected values from the specification and names the
//! rule it holds. The runtime opens, connects, receives and sends on its network thread in real
//! time, so a test runs scans until what it waits for shows, within a deadline. Another socket can
//! take a port the test chose before the runtime opens it: the test then runs again on a fresh
//! port ([`on_free_ports`]). The tests need the toolchain of specification 44 §4.6 at
//! `TRUST_TOOLCHAIN`.

#[path = "syssocket/calls.rs"]
mod calls;
#[path = "syssocket/datagram.rs"]
mod datagram;
#[path = "syssocket/guide.rs"]
mod guide;
#[path = "syssocket/internal.rs"]
mod internal;
#[path = "syssocket/result.rs"]
mod result;
#[path = "syssocket/server.rs"]
mod server;
#[path = "syssocket/stream.rs"]
mod stream;

use std::io::Write;
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::harness::{CompileSession, SourceFile, TestHarness};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::{Kind, Record};
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry, SocketAllowList};

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");
const TYPES: &str = include_str!("../../../libraries/syssocket/src/types.st");
const SLOTS: &str = include_str!("../../../libraries/syssocket/src/slots.st");
const ADDRESSES: &str = include_str!("../../../libraries/syssocket/src/addresses.st");
const ENGINE: &str = include_str!("../../../libraries/syssocket/src/engine.st");
const READINESS: &str = include_str!("../../../libraries/syssocket/src/readiness.st");
const STREAM_CALLS: &str = include_str!("../../../libraries/syssocket/src/stream_calls.st");
const DATAGRAM_CALLS: &str = include_str!("../../../libraries/syssocket/src/datagram_calls.st");
const MISC_CALLS: &str = include_str!("../../../libraries/syssocket/src/misc_calls.st");
const DRIVER: &str = include_str!("syssocket/driver.st");

/// The calls of `driver.st`, by the number the test gives `cmd`.
#[derive(Clone, Copy)]
enum Call {
    Create = 1,
    Close = 2,
    Ioctl = 3,
    Connect = 4,
    Bind = 5,
    Listen = 6,
    Accept = 7,
    Send = 8,
    Recv = 9,
    SendTo = 10,
    RecvFrom = 11,
    SetOption = 12,
    GetOption = 13,
    FdZero = 14,
    FdInitRead = 15,
    FdInitWrite = 16,
    FdInitExcept = 17,
    Select = 18,
    FdIsset = 19,
    GetPeerName = 20,
    GetSockName = 21,
    Shutdown = 22,
    FillText = 23,
    FillPattern = 24,
    InetAddr = 25,
    InetNtoa = 26,
    ByteOrder = 27,
}

/// CODESYS's result codes, as `CmpErrors2 Interfaces` gives them.
mod err {
    pub const OK: u32 = 0x0;
    pub const PARAMETER: u32 = 0x2;
    pub const NOT_SUPPORTED: u32 = 0x18;
    pub const SECURITY_CHECKS_FAILED: u32 = 0x39;
    pub const NOTSOCKET: u32 = 0x202;
    pub const AFUNSUPPORTED: u32 = 0x203;
    pub const PROTOUNSUPPORTED: u32 = 0x204;
    pub const NOBUFFER: u32 = 0x205;
    pub const WOULDBLOCK: u32 = 0x206;
    pub const ADDRINUSE: u32 = 0x207;
    pub const CONNREFUSED: u32 = 0x209;
    pub const TIMEDOUT: u32 = 0x20A;
    pub const ISCONNECTED: u32 = 0x20D;
    pub const CLOSED: u32 = 0x211;
}

/// `SOCKET_FIONREAD`, `SOCKET_FIONBIO` and `SOCKET_MSG_DONTWAIT` of CODESYS's `SysSocket Interfaces`.
const FIONREAD: i32 = 1;
const FIONBIO: i32 = 2;
const MSG_DONTWAIT: i32 = 8;

/// The sockets that exist at once: `SlotCount` of `slots.st`.
const SLOT_COUNT: usize = 16;

/// Why a start was given up: another socket took the chosen port before the runtime opened it.
#[derive(Debug)]
struct Taken(u16);

/// The driver program under the CODESYS profile, with the layer's library, and the sockets it may
/// reach as `[runtime.sockets]` lists them; the events its links record are taken from the
/// debugger's control as the scans run.
struct Plc {
    harness: TestHarness,
    debug: DebugControl,
    /// The records taken so far, oldest first.
    events: Vec<Record>,
}

impl Plc {
    /// The driver program with the layer's library, and the sockets `connect` and `listen` list.
    fn new(connect: &[String], listen: &[String]) -> Self {
        Self::with_program(DRIVER, connect, listen)
    }

    /// `program` with the layer's library under the CODESYS profile, and the sockets `connect` and
    /// `listen` list.
    fn with_program(program: &str, connect: &[String], listen: &[String]) -> Self {
        let sources = [
            ALARM,
            COMM,
            TYPES,
            SLOTS,
            ADDRESSES,
            ENGINE,
            READINESS,
            STREAM_CALLS,
            DATAGRAM_CALLS,
            MISC_CALLS,
            program,
        ]
        .into_iter()
        .map(SourceFile::new)
        .collect();
        let session = CompileSession::from_sources(sources)
            .with_conversion_profile(ConversionProfile::Codesys);
        let mut harness = TestHarness::from_session(session)
            .unwrap_or_else(|error| panic!("the program builds: {error}"));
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

    /// The whole number at `name`, of any integer or bit-string type.
    fn number(&self, name: &str) -> i64 {
        match self.get(name) {
            Value::SInt(value) => value.into(),
            Value::Int(value) => value.into(),
            Value::DInt(value) => value.into(),
            Value::LInt(value) => value,
            Value::USInt(value) | Value::Byte(value) => value.into(),
            Value::UInt(value) | Value::Word(value) => value.into(),
            Value::UDInt(value) | Value::DWord(value) => value.into(),
            other => panic!("{name} is {other:?}"),
        }
    }

    fn dint(&self, name: &str) -> i32 {
        match self.get(name) {
            Value::DInt(value) => value,
            other => panic!("{name} is {other:?}"),
        }
    }

    fn udint(&self, name: &str) -> u32 {
        match self.get(name) {
            Value::UDInt(value) => value,
            other => panic!("{name} is {other:?}"),
        }
    }

    fn uint(&self, name: &str) -> u16 {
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

    /// The kind of slot `slot` of the layer's table, by name and number (`SlotKind` of `types.st`).
    fn kind_of(&self, slot: usize) -> (String, i64) {
        self.word(&format!("SysSocket.Info[{slot}].Kind"))
    }

    /// One scan, which must not fault, taking what the links recorded, and after which no slot holds
    /// an internal error of the layer (§14 item 3): so that every test is also a test that a flow
    /// of a program never meets a slot a function has no rule for.
    fn scan(&mut self) {
        self.scan_allowing_internal_errors();
        for slot in 1..=SLOT_COUNT {
            let words = self.text(&format!("SysSocket.Info[{slot}].LastError"));
            assert!(
                !words.starts_with("internal error"),
                "the layer found a fault of its own in slot {slot}: {words}"
            );
        }
    }

    /// One scan as [`Plc::scan`] runs it, without the look at the slots' words: for a test that
    /// makes a function of the layer meet a slot it has no rule for.
    fn scan_allowing_internal_errors(&mut self) {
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

    /// The records of the link named `link` taken so far.
    fn records(&self, link: &str) -> Vec<&Record> {
        self.events
            .iter()
            .filter(|record| record.link == link)
            .collect()
    }

    /// Makes `call` in one scan, with the arguments the test set, and gives what it answered:
    /// the result code `code`, and `count`, the bytes of a send or a receive.
    fn call(&mut self, call: Call) -> (u32, i32) {
        self.set("cmd", Value::Int(call as i16));
        self.scan();
        (self.udint("code"), self.dint("count"))
    }

    /// Makes `call` once a scan, 5 ms apart, until `done` holds for its answer, at most 10 s.
    fn call_until(
        &mut self,
        what: &str,
        call: Call,
        done: impl Fn(u32, i32) -> bool,
    ) -> (u32, i32) {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let answer = self.call(call);
            if done(answer.0, answer.1) {
                return answer;
            }
            assert!(
                Instant::now() < until,
                "{what} within 10 s, the last answer was {answer:?}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Makes `call` once a scan until its code is not `ERR_SOCK_WOULDBLOCK`, at most 10 s.
    fn call_until_ready(&mut self, call: Call) -> (u32, i32) {
        self.call_until("the call answers", call, |code, _| code != err::WOULDBLOCK)
    }

    /// Runs scans, 5 ms apart, until `done` holds, at most 10 s.
    fn scan_until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        self.scan();
        while !done(self) {
            assert!(Instant::now() < until, "{what} within 10 s");
            thread::sleep(Duration::from_millis(5));
            self.scan();
        }
    }

    /// Whether a server of the layer has begun to listen, as its link's events say.
    fn listening(&mut self) -> bool {
        self.take_events();
        self.events.iter().any(|record| {
            record.kind == Kind::Listening && record.link.starts_with("tcp_server:SysSocket.Srv[")
        })
    }

    /// Runs `scans` scans with no call, 5 ms apart.
    fn idle(&mut self, scans: usize) {
        for _ in 0..scans {
            self.scan();
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Creates a socket into handle `slot` of the program, of `kind` (1 stream, 2 datagram).
    fn create(&mut self, slot: i16, kind: i32) -> (u32, i32) {
        self.set("slot", Value::Int(slot));
        self.set("kind", Value::DInt(kind));
        self.call(Call::Create)
    }

    /// Makes socket `slot` non-blocking, as CODESYS code does (§14 item 5).
    fn non_blocking(&mut self, slot: i16) {
        self.set("slot", Value::Int(slot));
        self.set("option", Value::DInt(FIONBIO));
        self.set("value", Value::DInt(1));
        assert_eq!(self.call(Call::Ioctl).0, err::OK, "SOCKET_FIONBIO");
    }

    /// Sets the address the next call that takes one is given, in host byte order.
    fn address(&mut self, ip: u32, port: u16) {
        self.set("ip", Value::UDInt(ip));
        self.set("port", Value::UInt(port));
    }

    /// Calls `SysSockRecv` of up to `size` bytes on handle `slot`, once a scan, until it answers
    /// something other than `ERR_SOCK_WOULDBLOCK`, and gives the answer.
    fn receive(&mut self, slot: i16, size: i32) -> (u32, i32) {
        self.set("slot", Value::Int(slot));
        self.set("size", Value::DInt(size));
        self.call_until_ready(Call::Recv)
    }

    /// Runs `SysSockIoctl` with `SOCKET_FIONREAD` once a scan until it gives `want` bytes.
    fn wait_for_held(&mut self, slot: i16, want: i32) {
        self.set("slot", Value::Int(slot));
        self.set("option", Value::DInt(FIONREAD));
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            assert_eq!(self.call(Call::Ioctl).0, err::OK, "SOCKET_FIONREAD");
            let held = self.dint("value");
            if held == want {
                return;
            }
            assert!(
                Instant::now() < until,
                "{want} bytes held within 10 s, not {held}"
            );
            thread::sleep(Duration::from_millis(5));
        }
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

    /// Puts `message` into the program's send buffer, and its length into `size`.
    fn load(&mut self, message: &str) {
        self.set("msg", Value::String(SmolStr::new(message)));
        self.call(Call::FillText);
    }

    /// Puts `size` bytes of the pattern into the program's send buffer.
    fn load_pattern(&mut self, size: i32) {
        self.set("size", Value::DInt(size));
        self.call(Call::FillPattern);
    }
}

/// The byte `index` of the pattern `driver.st` fills: `(index * 7 + 3) MOD 251`.
fn pattern(index: usize) -> u8 {
    u8::try_from((index * 7 + 3) % 251).expect("below 251")
}

/// The first `count` bytes of the pattern.
fn pattern_bytes(count: usize) -> Vec<u8> {
    (0..count).map(pattern).collect()
}

/// The loopback address 127.0.0.1 as a CODESYS program holds it in host order.
const LOOPBACK: u32 = 0x7F00_0001;

/// The entry of `connect` or `listen` for `port` of this computer.
fn entry(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

/// A port that no socket held a moment ago.
// port-retry-ok: `on_free_ports` runs the test again on a fresh port when this one was taken
fn free_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|socket| socket.local_addr())
        .expect("a free loopback port")
        .port()
}

/// A free UDP port.
// port-retry-ok: `on_free_ports` runs the test again on a fresh port when this one was taken
fn free_udp_port() -> u16 {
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

/// The test's own UDP socket on a port the system chose, which sends datagrams to the program's
/// socket and receives what the program sends.
fn new_peer() -> (UdpSocket, u16) {
    let socket = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let port = socket.local_addr().expect("its address").port();
    (socket, port)
}

/// The program's datagram socket as handle 0: non-blocking and bound to `127.0.0.1` and `port`,
/// with `SysSockRecvFrom` called once a scan until the runtime has opened it. Gives `Taken` when
/// another socket held the port.
fn open_datagram_socket(plc: &mut Plc, port: u16) -> Result<(), Taken> {
    assert_eq!(plc.create(0, 2), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    assert_eq!(
        plc.call(Call::Bind).0,
        err::OK,
        "SysSockBind answers at once"
    );
    plc.set("size", Value::DInt(100));
    let until = Instant::now() + Duration::from_secs(10);
    while !plc.bool("SysSocket.Udp[1].Ready") {
        let (code, _) = plc.call(Call::RecvFrom);
        if plc.word("SysSocket.Udp[1].ErrorID").0 == "PortInUse" {
            return Err(Taken(port));
        }
        assert_eq!(code, err::WOULDBLOCK, "nothing came yet");
        assert!(Instant::now() < until, "the socket opens within 10 s");
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// Runs `SysSockSelect` over handle 0, `times` times and 5 ms apart, as a program that polls once
/// a scan does, and gives the last answer as [`calls::select`] does: the code, the number of ready
/// handles, and the sets that still hold the handle (bit 0 reading, 1 writing, 2 failures).
fn poll_with_select(plc: &mut Plc, times: usize) -> (u32, i32, i32) {
    let mut answer = (err::OK, 0, 0);
    for _ in 0..times {
        answer = calls::select(plc, 0, 0);
        thread::sleep(Duration::from_millis(5));
    }
    answer
}

/// Calls `SysSockRecvFrom` for up to 100 bytes once, and checks that it answers a datagram of
/// `message`, whole and from `from_port` of this computer.
fn assert_datagram(plc: &mut Plc, message: &str, from_port: u16, what: &str) {
    let length = i32::try_from(message.len()).expect("a short message");
    assert_eq!(plc.call(Call::RecvFrom), (err::OK, length), "{what}");
    assert_eq!(plc.bytes("Main.rxbuf", message.len()), message.as_bytes());
    assert_eq!(
        (plc.udint("fromIp"), plc.uint("fromPort")),
        (LOOPBACK, from_port),
        "{what}: its own sender"
    );
}

/// Catches a datagram that the program has not read being replaced by the next one that arrives, so
/// that two datagrams collapse into one with the second's bytes, length and sender (§14 items 7 and
/// 9, D8): the program polls its socket with `SysSockSelect` and sends with `SysSockSendTo`, which
/// each take what the runtime wrote into the block, and reads nothing meanwhile. The test's first
/// socket sends `alpha` (5 bytes) and the select reports the program's socket readable and
/// writable (2 handles, mask 3); the test's second socket sends `bravo9` (6 bytes); the program
/// sends `ack` (3 bytes) to the first socket, which `SysSockSendTo` answers with `ERR_OK` and 3,
/// and polls again. `SOCKET_FIONREAD` then gives 5, the length of the oldest datagram; three calls
/// of `SysSockRecvFrom` answer the first datagram, 5 bytes `alpha` from the first socket's port,
/// the second, 6 bytes `bravo9` from the second socket's port, and `ERR_SOCK_WOULDBLOCK`; the
/// first socket receives `ack` as one datagram from the bound port.
#[test]
fn unread_datagram_survives_select_and_send() {
    on_free_ports(|| {
        let (first, first_port) = new_peer();
        let (second, second_port) = new_peer();
        let port = free_udp_port();
        let mut plc = Plc::new(&[entry(first_port)], &[port.to_string()]);
        open_datagram_socket(&mut plc, port)?;

        first
            .send_to(b"alpha", ("127.0.0.1", port))
            .expect("the first datagram");
        // No scan runs meanwhile: the runtime holds the datagram before the block's next write.
        thread::sleep(Duration::from_millis(300));
        assert_eq!(
            poll_with_select(&mut plc, 3),
            (err::OK, 2, 3),
            "alpha is readable and the socket writable"
        );

        second
            .send_to(b"bravo9", ("127.0.0.1", port))
            .expect("the second datagram");
        thread::sleep(Duration::from_millis(300));
        plc.load("ack");
        plc.address(LOOPBACK, first_port);
        assert_eq!(
            plc.call_until_ready(Call::SendTo),
            (err::OK, 3),
            "the send is taken"
        );
        let polled = poll_with_select(&mut plc, 3);
        assert_eq!(polled.2 & 1, 1, "still readable");

        plc.set("slot", Value::Int(0));
        plc.set("option", Value::DInt(FIONREAD));
        assert_eq!(plc.call(Call::Ioctl).0, err::OK, "SOCKET_FIONREAD");
        assert_eq!(
            plc.dint("value"),
            5,
            "the oldest datagram is alpha, 5 bytes"
        );

        plc.set("size", Value::DInt(100));
        assert_datagram(&mut plc, "alpha", first_port, "the first datagram first");
        assert_datagram(&mut plc, "bravo9", second_port, "the second datagram next");
        assert_eq!(plc.call(Call::RecvFrom).0, err::WOULDBLOCK, "no third one");

        let mut buffer = [0u8; 64];
        let (count, from) = first
            .recv_from(&mut buffer)
            .expect("the program's datagram");
        assert_eq!(&buffer[..count], b"ack");
        assert_eq!(from.port(), port, "it leaves from the bound port");
        Ok(())
    });
}

/// Catches a poll that loses the datagrams that arrive while the program only watches its socket
/// (§14 items 7 and 9, D8, §6 item 2): three datagrams, `one` (3 bytes), `three` (5 bytes) and
/// `four` (4 bytes), arrive one after another, each followed by three `SysSockSelect` polls that
/// find the socket readable and writable (2 handles, mask 3), and the program reads none. Three
/// calls of `SysSockRecvFrom` then answer the datagrams in the order they arrived, 3, 5 and 4 bytes
/// of `one`, `three` and `four`, each from the sender's port, and the fourth answers
/// `ERR_SOCK_WOULDBLOCK`.
#[test]
fn datagrams_arriving_while_select_polls_wait_for_their_reads_in_order() {
    on_free_ports(|| {
        let (peer, peer_port) = new_peer();
        let port = free_udp_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        open_datagram_socket(&mut plc, port)?;

        let messages = ["one", "three", "four"];
        for message in messages {
            peer.send_to(message.as_bytes(), ("127.0.0.1", port))
                .expect("a datagram");
            thread::sleep(Duration::from_millis(100));
            assert_eq!(
                poll_with_select(&mut plc, 3),
                (err::OK, 2, 3),
                "{message} is readable"
            );
        }
        plc.set("size", Value::DInt(100));
        for message in messages {
            assert_datagram(&mut plc, message, peer_port, message);
        }
        assert_eq!(plc.call(Call::RecvFrom).0, err::WOULDBLOCK, "no fourth one");
        Ok(())
    });
}

/// Catches a layer that calls the block while it holds as many datagrams as it keeps, so that the
/// datagrams that come meanwhile are lost, and a send that drops a datagram it holds instead of the
/// one that its write brings (§14 item 7, D8, §6 item 2): the test's socket sends the twelve
/// datagrams `d01` to `d12` (3 bytes each) at once, and 20 `SysSockSelect` polls take 8 into the
/// layer, `d01` to `d08`, which is all it keeps (the runtime keeps `d09` to `d12`, since the layer
/// does not call the block while it has no room). `SysSockSendTo` of `ack` calls the block, and its
/// write brings `d09`, which the layer has no place for and drops. The program then reads `d01` to
/// `d08` in order, and `d10`, `d11` and `d12`, which come as the reads make room, and the next call
/// answers `ERR_SOCK_WOULDBLOCK`: only `d09` is lost. The test's socket receives `ack`.
#[test]
fn a_full_queue_keeps_its_datagrams_and_a_send_drops_only_the_newest() {
    on_free_ports(|| {
        let (peer, peer_port) = new_peer();
        let port = free_udp_port();
        let mut plc = Plc::new(&[entry(peer_port)], &[port.to_string()]);
        open_datagram_socket(&mut plc, port)?;

        for number in 1..=12 {
            peer.send_to(format!("d{number:02}").as_bytes(), ("127.0.0.1", port))
                .expect("a datagram");
        }
        thread::sleep(Duration::from_millis(300));
        assert_eq!(
            poll_with_select(&mut plc, 20),
            (err::OK, 2, 3),
            "readable and writable"
        );
        plc.load("ack");
        plc.address(LOOPBACK, peer_port);
        assert_eq!(
            plc.call_until_ready(Call::SendTo),
            (err::OK, 3),
            "a send is taken while the layer is full"
        );

        plc.set("size", Value::DInt(100));
        let expected = [
            "d01", "d02", "d03", "d04", "d05", "d06", "d07", "d08", "d10", "d11", "d12",
        ];
        for message in expected {
            assert_datagram(&mut plc, message, peer_port, message);
        }
        assert_eq!(
            plc.call(Call::RecvFrom).0,
            err::WOULDBLOCK,
            "d09 was dropped, nothing else is left"
        );

        let mut buffer = [0u8; 64];
        let (count, from) = peer.recv_from(&mut buffer).expect("the program's datagram");
        assert_eq!(&buffer[..count], b"ack");
        assert_eq!(from.port(), port, "it leaves from the bound port");
        Ok(())
    });
}

/// Whether every byte of `bytes` is `value`.
fn filled_with(bytes: &[u8], value: u8) -> bool {
    bytes.iter().all(|byte| *byte == value)
}

/// Catches datagrams of a size that fills the hold whose bytes are lost, mixed up or cut where the
/// layer makes room for a new one, and a datagram that does not fit that is kept in part (§14 item
/// 7, D8): the test's socket sends four datagrams at once, `A` of 3,000 bytes of 16#A1, `B` of
/// 3,000 of 16#B2, `C` of 3,000 of 16#C3 and `D` of 2,500 of 16#D4. Polling takes `A` (3,000 bytes
/// held, room for one more datagram of 4,096) and `B` (6,000 held, no room), and the runtime keeps
/// `C` and `D`. `SysSockSendTo` calls the block and its write brings `C`: 6,000 + 3,000 = 9,000
/// bytes do not fit the 8,192 of the hold, so it is dropped. The program reads `A`, 3,000 bytes of
/// 16#A1, which leaves 3,000 held and makes room, so that `D` comes: 3,000 + 2,500 = 5,500 bytes
/// fit, though they end at 6,000 + 2,500 = 8,500, beyond the hold, so the bytes held move to its
/// front. The program then reads `B`, 3,000 bytes of 16#B2, and `D`, 2,500 bytes of 16#D4, and the
/// next call answers `ERR_SOCK_WOULDBLOCK`.
#[test]
fn datagrams_that_fill_the_hold_keep_their_bytes_and_the_one_that_does_not_fit_is_dropped() {
    on_free_ports(|| {
        let (peer, peer_port) = new_peer();
        let port = free_udp_port();
        let mut plc = Plc::new(&[entry(peer_port)], &[port.to_string()]);
        open_datagram_socket(&mut plc, port)?;

        for (value, length) in [
            (0xA1u8, 3000usize),
            (0xB2, 3000),
            (0xC3, 3000),
            (0xD4, 2500),
        ] {
            peer.send_to(&vec![value; length], ("127.0.0.1", port))
                .expect("a datagram");
        }
        thread::sleep(Duration::from_millis(300));
        assert_eq!(
            poll_with_select(&mut plc, 10),
            (err::OK, 2, 3),
            "readable and writable"
        );
        plc.load("ack");
        plc.address(LOOPBACK, peer_port);
        assert_eq!(
            plc.call_until_ready(Call::SendTo),
            (err::OK, 3),
            "a send is taken while the hold is full"
        );

        plc.set("size", Value::DInt(4096));
        for (name, value, length) in [
            ("A", 0xA1u8, 3000usize),
            ("B", 0xB2, 3000),
            ("D", 0xD4, 2500),
        ] {
            let (code, count) = plc.call(Call::RecvFrom);
            assert_eq!(
                (code, usize::try_from(count).expect("a length")),
                (err::OK, length),
                "datagram {name}"
            );
            assert!(
                filled_with(&plc.bytes("Main.rxbuf", length), value),
                "datagram {name} is {length} bytes of {value:#X}"
            );
        }
        assert_eq!(
            plc.call(Call::RecvFrom).0,
            err::WOULDBLOCK,
            "C was dropped, nothing else is left"
        );
        Ok(())
    });
}

/// Catches a send that never completes while the layer holds as many datagrams as it keeps, so
/// that a program that sends and does not read cannot send again (§14 item 7, D8): the write that
/// follows a `SysSockSendTo` takes the send's request and shows it still busy, and only a later
/// write shows it over, so the layer calls the block for that write although it has no room, and
/// drops the datagram that write brings. The test's socket sends `d01` to `d12` and the polls fill
/// the layer with `d01` to `d08`; `SysSockSendTo` of `ack1` (4 bytes) is taken; after three polls
/// and no read, `SysSockSendTo` of `ack2` is taken as well, answering `ERR_OK` and 4 within 20
/// calls, not `ERR_SOCK_WOULDBLOCK` for as long as the program reads nothing; the test's socket
/// receives `ack1` and `ack2` from the bound port, and the first 8 reads of the program are `d01`
/// to `d08`, none of them lost to the sends.
#[test]
fn a_send_completes_while_the_layer_is_full_so_a_program_that_does_not_read_can_send_again() {
    on_free_ports(|| {
        let (peer, peer_port) = new_peer();
        let port = free_udp_port();
        let mut plc = Plc::new(&[entry(peer_port)], &[port.to_string()]);
        open_datagram_socket(&mut plc, port)?;

        for number in 1..=12 {
            peer.send_to(format!("d{number:02}").as_bytes(), ("127.0.0.1", port))
                .expect("a datagram");
        }
        thread::sleep(Duration::from_millis(300));
        assert_eq!(
            poll_with_select(&mut plc, 20),
            (err::OK, 2, 3),
            "readable and writable"
        );
        plc.address(LOOPBACK, peer_port);
        plc.load("ack1");
        assert_eq!(
            plc.call_until_ready(Call::SendTo),
            (err::OK, 4),
            "the first send is taken"
        );
        let polled = poll_with_select(&mut plc, 3);
        assert_eq!(polled.2 & 1, 1, "still readable");

        plc.load("ack2");
        let mut second = plc.call(Call::SendTo);
        for _ in 0..20 {
            if second.0 != err::WOULDBLOCK {
                break;
            }
            thread::sleep(Duration::from_millis(5));
            second = plc.call(Call::SendTo);
        }
        assert_eq!(
            second,
            (err::OK, 4),
            "the second send is taken though the program read nothing"
        );
        // The runtime takes the request of the second send at the next write.
        plc.idle(2);

        let mut buffer = [0u8; 64];
        for text in ["ack1", "ack2"] {
            let (count, from) = peer.recv_from(&mut buffer).expect("the program's datagram");
            assert_eq!(&buffer[..count], text.as_bytes());
            assert_eq!(from.port(), port, "it leaves from the bound port");
        }
        plc.set("size", Value::DInt(100));
        for message in ["d01", "d02", "d03", "d04", "d05", "d06", "d07", "d08"] {
            assert_datagram(&mut plc, message, peer_port, message);
        }
        Ok(())
    });
}

/// The program's listener as handle 0 on `port` of every interface, with backlog `backlog`: create,
/// non-blocking, bind and listen, and `SysSockAccept` once a scan until the servers that wait for
/// its clients listen. Gives `Taken` when another socket held the port.
fn open_listener(plc: &mut Plc, port: u16, backlog: i32) -> Result<(), Taken> {
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(0, port);
    assert_eq!(
        plc.call(Call::Bind).0,
        err::OK,
        "SysSockBind answers at once"
    );
    plc.set("backlog", Value::DInt(backlog));
    assert_eq!(
        plc.call(Call::Listen).0,
        err::OK,
        "SysSockListen answers at once"
    );
    plc.set("target", Value::Int(1));
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let (code, _) = plc.call(Call::Accept);
        if code == err::ADDRINUSE {
            return Err(Taken(port));
        }
        assert_eq!(code, err::WOULDBLOCK, "no client yet");
        if plc.listening() {
            return Ok(());
        }
        assert!(Instant::now() < until, "the servers listen within 10 s");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Catches a select that never reports a listener readable for a client that connected, sent and
/// left before the program accepted it, so that a program that waits for `SysSockSelect` before
/// `SysSockAccept` never takes the client or reads its bytes, though `SysSockAccept` takes such a
/// client (§14 items 8 and 9): on a listener of backlog 1 a client sends `quick` (5 bytes) and
/// closes while the program makes no call; `SysSockSelect` over the listener answers `ERR_OK` with 1
/// ready handle, in the set for reading only (mask 1), as a listener is never ready for a send;
/// `SysSockAccept` then answers a handle, and a read of it gives the 5 bytes `quick`.
#[test]
fn select_reports_listener_readable_for_departed_pending_client() {
    on_free_ports(|| {
        let port = free_port();
        let mut plc = Plc::new(&[], &[port.to_string()]);
        open_listener(&mut plc, port, 1)?;
        let mut quick = TcpStream::connect(("127.0.0.1", port)).expect("the client's connection");
        quick.write_all(b"quick").expect("the client's bytes");
        drop(quick);
        // No scan runs meanwhile: the runtime has the whole connection before the block's next
        // write.
        thread::sleep(Duration::from_millis(300));

        let mut answer = calls::select(&mut plc, 0, 0);
        for _ in 0..20 {
            if answer.0 == err::OK {
                break;
            }
            thread::sleep(Duration::from_millis(5));
            answer = calls::select(&mut plc, 0, 0);
        }
        assert_eq!(
            answer,
            (err::OK, 1, 1),
            "the listener is readable for the client that has left"
        );

        plc.set("slot", Value::Int(0));
        plc.set("target", Value::Int(1));
        assert_eq!(plc.call_until_ready(Call::Accept).0, err::OK);
        assert!(plc.bool("valid"));
        assert_eq!(plc.receive(1, 10), (err::OK, 5));
        assert_eq!(plc.bytes("Main.rxbuf", 5), b"quick");
        Ok(())
    });
}
