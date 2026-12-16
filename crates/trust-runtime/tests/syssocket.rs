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

use std::net::{TcpListener, UdpSocket};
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
