//! The blocks of a program on a device, run against a fake network and a fake program (specification
//! 49 §4 to §6 and §8). The rules of the blocks are the portable core's, which its own tests prove;
//! these tests prove that the device reads the block's inputs, steps its connection, writes its
//! outputs, and keeps its events and traffic as the specification says.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::net::{Ipv4Addr, SocketAddrV4};

use smol_str::SmolStr;
use trust_plc_abi::module::GENERATION;
use trust_plc_abi::{RefValue, AREA_GLOBALS};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::{BlockKind, Carried, Ends, Event};
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::traffic::{Bytes, Content, Direction, Limits};
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_core::value::{Duration as PlcTime, EnumValue, Value};

use super::program::{BlockProgram, BlockStructure, Located, Walk};
use super::{BlockConnection, BlockNetwork, DeviceBlocks, NoNetwork};

/// The members a block has, in the order the fake program numbers them.
const MEMBERS: [&str; 27] = [
    "Enable",
    "Host",
    "LocalHost",
    "Port",
    "LocalPort",
    "Timeout",
    "RetryTime",
    "KeepAlive",
    "RxBuffer",
    "TxBuffer",
    "Connected",
    "ClientHost",
    "ClientPort",
    "Received",
    "Busy",
    "Done",
    "Error",
    "ErrorID",
    "LastError",
    "State",
    "Calls",
    "SendRequests",
    "SendLength",
    "Ready",
    "Truncated",
    "FromHost",
    "FromPort",
];

/// A block's instance lies at this offset of the globals, and the member `n` at 64 bytes more for
/// each, so that the 32 bytes of an in-out member never touch the next.
const BLOCK_AT: u32 = 64;

/// Where the receive buffer's bytes lie, and where the transmit buffer's.
const RX_AT: usize = 2_048;
const TX_AT: usize = 2_304;

/// The type of `ErrorID` and of `State` in the fake program.
const ERROR_TYPE: &str = "Comm.Error";
const STATE_TYPE: &str = "Comm.LinkState";

/// A program that holds blocks: their members' values and a byte area of the globals.
struct Program {
    kind: BlockKind,
    values: Vec<(u32, Value)>,
    area: Vec<u8>,
}

fn at_member(name: &str) -> Located {
    let index = MEMBERS.iter().position(|member| *member == name).unwrap();
    let offset = BLOCK_AT + 64 * (u32::try_from(index).unwrap() + 1);
    Located {
        place: Place::Area {
            area: AREA_GLOBALS,
            offset,
        },
        type_index: 0,
    }
}

fn offset_of(at: &Located) -> u32 {
    match at.place {
        Place::Area { offset, .. } => offset,
        Place::Frame { .. } => unreachable!("the fake program has no frames"),
    }
}

impl Program {
    /// A program of one block of `kind` that the program has called once, switched off.
    fn new(kind: BlockKind) -> Self {
        let mut program = Self {
            kind,
            values: Vec::new(),
            area: vec![0; 4_096],
        };
        program.set("Enable", Value::Bool(false));
        program.set("Host", Value::String(SmolStr::default()));
        program.set("LocalHost", Value::String(SmolStr::default()));
        program.set("Port", Value::UInt(0));
        program.set("LocalPort", Value::UInt(0));
        program.set("Calls", Value::UDInt(1));
        program.set("SendRequests", Value::UDInt(0));
        program.set("SendLength", Value::UDInt(0));
        program.set("Connected", Value::Bool(false));
        program.set("ClientHost", Value::String(SmolStr::default()));
        program.set("ClientPort", Value::UInt(0));
        program.set("Ready", Value::Bool(false));
        program.set("Truncated", Value::Bool(false));
        program.set("FromHost", Value::String(SmolStr::default()));
        program.set("FromPort", Value::UInt(0));
        program.set("Received", Value::UDInt(0));
        program.set("Busy", Value::Bool(false));
        program.set("Done", Value::Bool(false));
        program.set("Error", Value::Bool(false));
        program.set("LastError", Value::String(SmolStr::default()));
        program.set("ErrorID", enumerated(ERROR_TYPE, "None", 0));
        program.set("State", enumerated(STATE_TYPE, "Disabled", 5));
        program.reference("RxBuffer", RX_AT, 8);
        program.reference("TxBuffer", TX_AT, 16);
        program
    }

    fn set(&mut self, name: &str, value: Value) {
        let offset = offset_of(&at_member(name));
        match self.values.iter_mut().find(|(at, _)| *at == offset) {
            Some((_, old)) => *old = value,
            None => self.values.push((offset, value)),
        }
    }

    fn get(&self, name: &str) -> Value {
        let offset = offset_of(&at_member(name));
        self.values
            .iter()
            .find(|(at, _)| *at == offset)
            .map(|(_, value)| value.clone())
            .unwrap()
    }

    /// The program calls the block once more.
    fn call(&mut self) {
        let Value::UDInt(calls) = self.get("Calls") else {
            unreachable!();
        };
        self.set("Calls", Value::UDInt(calls + 1));
    }

    /// Makes the in-out member `name` refer to `len` bytes of the globals from `from`, as the
    /// program's call of the block does (specification 44 §7.3).
    fn reference(&mut self, name: &str, from: usize, len: usize) {
        let at = usize::try_from(offset_of(&at_member(name))).unwrap();
        let mut bytes = [0u8; 32];
        bytes[0] = AREA_GLOBALS;
        bytes[1] = RefValue::VARIABLE;
        bytes[4..8].copy_from_slice(&u32::try_from(from).unwrap().to_le_bytes());
        bytes[8..12].copy_from_slice(&u32::try_from(len).unwrap().to_le_bytes());
        bytes[12..16].copy_from_slice(&GENERATION.to_le_bytes());
        self.area[at..at + 32].copy_from_slice(&bytes);
    }

    fn text(&self, name: &str) -> String {
        match self.get(name) {
            Value::String(text) => text.to_string(),
            other => panic!("{name} is {other:?}"),
        }
    }

    fn flag(&self, name: &str) -> bool {
        match self.get(name) {
            Value::Bool(flag) => flag,
            other => panic!("{name} is {other:?}"),
        }
    }

    /// The name and value of the enumeration member `name`.
    fn enumeration(&self, name: &str) -> (String, i64) {
        match self.get(name) {
            Value::Enum(value) => (value.variant_name().to_string(), value.numeric_value()),
            other => panic!("{name} is {other:?}"),
        }
    }
}

fn enumerated(type_name: &str, variant: &str, value: i64) -> Value {
    Value::Enum(Box::new(EnumValue::from_canonical_parts(
        SmolStr::new(type_name),
        SmolStr::new(variant),
        value,
    )))
}

impl BlockStructure for Program {
    fn instances(&self, visit: &mut dyn FnMut(&str, Located) -> Walk) {
        let at = Located {
            place: Place::Area {
                area: AREA_GLOBALS,
                offset: BLOCK_AT,
            },
            type_index: 1,
        };
        let _ = visit("Main.Block", at);
    }

    fn is_a(&self, at: &Located, name: &str) -> bool {
        at.type_index == 1
            && name.eq_ignore_ascii_case(match self.kind {
                BlockKind::TcpClient => "Comm.TcpClient",
                BlockKind::TcpServer => "Comm.TcpServer",
                BlockKind::UdpSocket => "Comm.UdpSocket",
            })
    }

    fn member(&self, at: &Located, name: &str) -> Option<Located> {
        (at.type_index == 1 && MEMBERS.contains(&name)).then(|| at_member(name))
    }
}

impl BlockProgram for Program {
    fn read_at(&self, at: &Located) -> Result<Value, RuntimeError> {
        let offset = offset_of(at);
        self.values
            .iter()
            .find(|(place, _)| *place == offset)
            .map(|(_, value)| value.clone())
            .ok_or(RuntimeError::InvalidExecutionState)
    }

    fn write_at(&mut self, at: &Located, value: &Value) -> Result<(), RuntimeError> {
        let offset = offset_of(at);
        match self.values.iter_mut().find(|(place, _)| *place == offset) {
            Some((_, old)) => *old = value.clone(),
            None => self.values.push((offset, value.clone())),
        }
        Ok(())
    }

    fn read_bytes(&self, area: u8, offset: usize, out: &mut [u8]) -> bool {
        match self.area.get(offset..offset + out.len()) {
            Some(bytes) if area == AREA_GLOBALS => {
                out.copy_from_slice(bytes);
                true
            }
            _ => false,
        }
    }

    fn write_bytes(&mut self, area: u8, offset: usize, data: &[u8]) -> bool {
        match self.area.get_mut(offset..offset + data.len()) {
            Some(bytes) if area == AREA_GLOBALS => {
                bytes.copy_from_slice(data);
                true
            }
            _ => false,
        }
    }
}

/// What the program's block asked of its connection, and what the network gives it.
#[derive(Default)]
struct Wire {
    connects: Vec<(String, u16)>,
    listens: Vec<(String, u16)>,
    timings: Vec<Timing>,
    closes: usize,
    sent: Vec<(u32, Vec<u8>)>,
    happened: Vec<Happened>,
    carried: Carried,
    incoming: Vec<u8>,
}

struct Connection(Rc<RefCell<Wire>>);

impl BlockConnection for Connection {
    fn connect(&mut self, host: &str, port: u16, timing: Timing) {
        let mut wire = self.0.borrow_mut();
        wire.connects.push((host.to_string(), port));
        wire.timings.push(timing);
    }

    fn listen(&mut self, local_host: &str, port: u16, timing: Timing) {
        let mut wire = self.0.borrow_mut();
        wire.listens.push((local_host.to_string(), port));
        wire.timings.push(timing);
    }

    fn set_timing(&mut self, timing: Timing) {
        self.0.borrow_mut().timings.push(timing);
    }

    fn close(&mut self) -> Last {
        let mut wire = self.0.borrow_mut();
        wire.closes += 1;
        Last {
            happened: core::mem::take(&mut wire.happened),
            carried: wire.carried,
        }
    }

    fn send(&mut self, id: u32, bytes: Vec<u8>) {
        self.0.borrow_mut().sent.push((id, bytes));
    }

    fn carried(&self) -> Carried {
        self.0.borrow().carried
    }

    fn take_happened(&mut self) -> Vec<Happened> {
        core::mem::take(&mut self.0.borrow_mut().happened)
    }

    fn receive(&mut self, limit: usize, deliver: &mut dyn FnMut(&[u8]) -> bool) -> usize {
        let mut wire = self.0.borrow_mut();
        let count = wire.incoming.len().min(limit);
        if count == 0 || !deliver(&wire.incoming[..count]) {
            return 0;
        }
        wire.incoming.drain(..count);
        count
    }
}

/// The network: the wires it gave, which the test steers.
struct Network {
    wires: Rc<RefCell<Vec<Rc<RefCell<Wire>>>>>,
}

impl BlockNetwork for Network {
    fn connection(&mut self, _timing: Timing) -> Box<dyn BlockConnection> {
        let wire = Rc::new(RefCell::new(Wire::default()));
        self.wires.borrow_mut().push(Rc::clone(&wire));
        Box::new(Connection(wire))
    }

    fn set_allow(&mut self, _allow: &SocketAllowList) {}

    fn utc_us(&self) -> u64 {
        1_800_000_000_000_000
    }

    fn set_scan(&mut self, _scan: u64) {}
}

/// Blocks over a fake network, with the wire of the first block and the records they gave.
struct Bench {
    blocks: DeviceBlocks,
    wire: Rc<RefCell<Wire>>,
    records: Vec<trust_runtime_core::sockets::history::Record>,
    scan: u64,
}

impl Bench {
    /// The blocks of `program`, which the first scan finds; a block's wire is its network's first.
    fn new(program: &mut Program, limits: Limits) -> Self {
        let wires = Rc::new(RefCell::new(Vec::new()));
        let network = Network {
            wires: Rc::clone(&wires),
        };
        let mut bench = Self {
            blocks: DeviceBlocks::new(Box::new(network), limits, &SocketAllowList::default()),
            wire: Rc::new(RefCell::new(Wire::default())),
            records: Vec::new(),
            scan: 0,
        };
        bench.scan(program, 0);
        bench.wire = Rc::clone(&wires.borrow()[0]);
        bench
    }

    /// One scan at `now_ms`.
    fn scan(&mut self, program: &mut Program, now_ms: u64) {
        self.scan += 1;
        let records = &mut self.records;
        self.blocks.run(program, now_ms, self.scan, &mut |record| {
            records.push(record);
        });
    }
}

fn ends() -> Ends {
    Ends {
        local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 20), 49_152)),
        peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 7), 102),
    }
}

/// A client program, switched on towards `plc7.plant.local:102` and called a second time.
fn switched_on_client() -> Program {
    let mut program = Program::new(BlockKind::TcpClient);
    program.set("Enable", Value::Bool(true));
    program.set("Host", Value::String(SmolStr::new("plc7.plant.local")));
    program.set("Port", Value::UInt(102));
    program.call();
    program
}

#[test]
fn a_block_the_program_has_not_called_orders_nothing() {
    // Catches a device that connects a block before its first call (§4 item 1).
    let mut program = switched_on_client();
    program.set("Calls", Value::UDInt(0));
    let bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(bench.wire.borrow().connects.len(), 0);
    assert_eq!(program.enumeration("State"), ("Disabled".to_string(), 5));
}

#[test]
fn an_enabled_client_connects_to_its_host_and_shows_the_connection() {
    // §4 item 1: `Enable` TRUE connects `Host` and `Port`, once, with the block's times; the
    // opened connection shows as `Connected` and in the link's record (§8 item 2).
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(
        bench.wire.borrow().connects,
        vec![("plc7.plant.local".to_string(), 102)]
    );
    assert_eq!(program.enumeration("State"), ("Connecting".to_string(), 1));
    assert!(!program.flag("Connected"));
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    assert_eq!(bench.wire.borrow().connects.len(), 1);
    assert!(program.flag("Connected"));
    assert_eq!(program.enumeration("State"), ("Connected".to_string(), 2));
    assert_eq!(bench.records.len(), 1);
    assert_eq!(bench.records[0].link, "tcp:Main.Block");
    assert_eq!(bench.records[0].kind, Kind::Connected);
    assert_eq!(bench.records[0].peer, "10.0.1.7:102");
}

#[test]
fn the_timing_of_a_blocks_attempts_follows_its_members() {
    // §4 item 1 and §8 item 6: the connection takes `Timeout`, `RetryTime` and `KeepAlive` from the
    // block, a `KeepAlive` of T#10s500ms in whole seconds rounded up, and a later change at once.
    let mut program = switched_on_client();
    program.set("Timeout", Value::Time(PlcTime::from_millis(2_000)));
    program.set("RetryTime", Value::Time(PlcTime::from_millis(3_000)));
    program.set("KeepAlive", Value::Time(PlcTime::from_millis(10_500)));
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let first = bench.wire.borrow().timings[0].clone();
    assert_eq!(first.timeout.as_millis(), 2_000);
    assert_eq!(first.retry.as_millis(), 3_000);
    assert_eq!(first.keep_alive.map(|time| time.as_secs()), Some(11));
    program.set("KeepAlive", Value::Time(PlcTime::from_millis(0)));
    program.call();
    bench.scan(&mut program, 20);
    let timings = bench.wire.borrow().timings.clone();
    assert_eq!(timings.len(), 2);
    assert_eq!(timings[1].keep_alive, None);
}

#[test]
fn a_failed_attempt_shows_its_cause_in_the_blocks_outputs() {
    // §7: a failed attempt sets `Error`, `ErrorID` (`NoFreeSocket` is 17) and `LastError` with the
    // text the chip's failure gives, and the link records the failure (§8 item 2).
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench.wire.borrow_mut().happened.push(Happened::Event(
        Event::Failed(Failure::no_free_socket(4)),
        5,
    ));
    program.call();
    bench.scan(&mut program, 20);
    assert!(program.flag("Error"));
    assert_eq!(
        program.enumeration("ErrorID"),
        ("NoFreeSocket".to_string(), 17)
    );
    assert_eq!(
        program.text("LastError"),
        "no free socket: the device has 4 for blocks"
    );
    assert_eq!(program.enumeration("State"), ("Failed".to_string(), 4));
    assert_eq!(bench.records.len(), 1);
    assert_eq!(bench.records[0].kind, Kind::Failed);
    assert_eq!(bench.records[0].error.map(Cause::value), Some(17));
}

#[test]
fn a_send_gives_the_connection_the_first_tx_length_bytes_of_tx_buffer() {
    // §4 item 4: a request with `TxLength` 3 sends the first 3 elements of `TxBuffer`, and the
    // send is `Done` once the connection says its bytes are in the network's hands.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    program.area[TX_AT..TX_AT + 5].copy_from_slice(b"abcde");
    program.set("SendLength", Value::UDInt(3));
    program.set("SendRequests", Value::UDInt(1));
    program.call();
    bench.scan(&mut program, 40);
    let sent = bench.wire.borrow().sent.clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, b"abc".to_vec());
    assert!(program.flag("Busy"));
    assert!(!program.flag("Done"));
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Sent(sent[0].0), 45));
    program.call();
    bench.scan(&mut program, 60);
    assert!(program.flag("Done"));
    assert!(!program.flag("Busy"));
}

#[test]
fn a_send_longer_than_tx_buffer_fails_with_its_length_and_sends_nothing() {
    // §4 item 4: a `TxLength` of 20 for a `TxBuffer` of 16 elements fails with `TxLengthTooLarge`
    // and hands no byte to the connection.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    program.set("SendLength", Value::UDInt(20));
    program.set("SendRequests", Value::UDInt(1));
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().sent.len(), 0);
    assert!(program.flag("Error"));
    assert!(program.text("LastError").contains("20"));
}

#[test]
fn arriving_bytes_fill_rx_buffer_from_its_first_element_and_are_counted() {
    // §4 item 3: the 5 bytes that arrived are written into `RxBuffer` of 8 elements, and `Received`
    // counts them for that call.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().incoming = b"hello".to_vec();
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(&program.area[RX_AT..RX_AT + 5], b"hello");
    assert_eq!(program.get("Received"), Value::UDInt(5));
    assert_eq!(bench.wire.borrow().incoming.len(), 0);
}

#[test]
fn bytes_wait_in_the_connection_while_the_program_does_not_call_the_block() {
    // §4 item 2: the runtime writes a block only when the program called it since the last write,
    // so no byte is delivered to a buffer for a call that did not happen.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().incoming = b"hello".to_vec();
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().incoming.len(), 5);
    assert_eq!(&program.area[RX_AT..RX_AT + 5], &[0; 5]);
}

#[test]
fn switching_a_block_off_closes_its_connection_and_records_the_close() {
    // §4 item 1: `Enable` FALSE closes the connection at once; the link records the close with no
    // cause and the bytes the connection carried each way (§8 item 2).
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().carried = Carried {
        bytes_in: 5,
        bytes_out: 3,
    };
    // The first scan's order to connect closed the idle connection once; count the switch-off's.
    let before = bench.wire.borrow().closes;
    program.set("Enable", Value::Bool(false));
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().closes - before, 1);
    assert_eq!(program.enumeration("State"), ("Disabled".to_string(), 5));
    assert!(!program.flag("Connected"));
    let closed = bench.records.last().unwrap();
    assert_eq!(closed.kind, Kind::Closed);
    // `closed` with no cause is recorded as the cause `None`, as the host's link records it.
    assert_eq!(closed.error, Some(Cause::None));
    assert_eq!(
        closed.carried,
        Some(Carried {
            bytes_in: 5,
            bytes_out: 3
        })
    );
}

#[test]
fn a_server_listens_on_its_local_host_and_shows_the_client_that_connected() {
    // §5 items 1 and 2: the server's host is its `LocalHost`, empty for every interface; a client
    // that connects shows as `ClientHost` and `ClientPort`.
    let mut program = Program::new(BlockKind::TcpServer);
    program.set("Enable", Value::Bool(true));
    program.set("Port", Value::UInt(502));
    program.call();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(bench.wire.borrow().listens, vec![(String::new(), 502)]);
    assert_eq!(bench.wire.borrow().connects.len(), 0);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    assert!(program.flag("Connected"));
    assert_eq!(program.text("ClientHost"), "10.0.1.7");
    assert_eq!(program.get("ClientPort"), Value::UInt(102));
    assert_eq!(bench.records[0].link, "tcp_server:Main.Block");
}

#[test]
fn the_traffic_keeps_each_blocks_events_and_bytes_in_order_and_answers_by_link() {
    // §8 item 3: the pieces of a block's traffic, its events among its bytes, are numbered from
    // one count and `comm.traffic` gives those after a piece; no other link has traffic.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let sent = Bytes {
        direction: Direction::Out,
        cycle: 2,
        ends: ends(),
        data: b"abc".to_vec(),
        datagram: false,
    };
    bench.wire.borrow_mut().happened.extend([
        Happened::Event(Event::Connected(ends()), 5),
        Happened::Bytes(sent, 6),
    ]);
    program.call();
    bench.scan(&mut program, 20);
    let part = bench.blocks.traffic_part("tcp:Main.Block", None).unwrap();
    assert_eq!(part.pieces.len(), 2);
    assert!(matches!(part.pieces[0].content, Content::Event(_)));
    assert!(matches!(part.pieces[1].content, Content::Bytes(_)));
    assert_eq!(part.next, part.pieces[1].seq);
    let after = bench
        .blocks
        .traffic_part("tcp:Main.Block", Some(part.pieces[0].seq))
        .unwrap();
    assert_eq!(after.pieces.len(), 1);
    assert!(bench.blocks.traffic_part("tcp:Main.Other", None).is_none());
    assert_eq!(
        bench.blocks.traffic_pieces("tcp:Main.Block").unwrap().len(),
        2
    );
}

#[test]
fn a_chips_smaller_traffic_keeps_only_its_newest_bytes() {
    // Specification 34 Appendix H.4: a chip keeps `traffic_bytes` bytes in `traffic_pieces`
    // pieces; 512 bytes in 8 pieces keep the newest two of three 300-byte pieces.
    let mut program = switched_on_client();
    let limits = Limits {
        bytes: 512,
        pieces: 8,
    };
    let mut bench = Bench::new(&mut program, limits);
    let piece = |cycle: u64| {
        Happened::Bytes(
            Bytes {
                direction: Direction::In,
                cycle,
                ends: ends(),
                data: vec![u8::try_from(cycle).unwrap(); 300],
                datagram: false,
            },
            cycle,
        )
    };
    bench
        .wire
        .borrow_mut()
        .happened
        .extend([piece(1), piece(2), piece(3)]);
    program.call();
    bench.scan(&mut program, 20);
    // Asked after piece 0, the part tells that pieces after it were displaced.
    let part = bench
        .blocks
        .traffic_part("tcp:Main.Block", Some(0))
        .unwrap();
    let kept: Vec<u64> = part
        .pieces
        .iter()
        .filter_map(|piece| match &piece.content {
            Content::Bytes(bytes) => Some(bytes.cycle),
            Content::Event(_) => None,
        })
        .collect();
    assert_eq!(kept, vec![3]);
    assert!(part.lost);
}

#[test]
fn the_latest_capture_is_the_only_one_the_blocks_keep() {
    // §8 item 3: a capture is numbered from 1, a new one replaces the one before, and the older
    // id reads nothing.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let first = bench.blocks.keep_capture(b"first".to_vec());
    assert_eq!(first, 1);
    assert_eq!(bench.blocks.capture_bytes(first), Some(5));
    let second = bench.blocks.keep_capture(b"second!".to_vec());
    assert_eq!(second, 2);
    assert_eq!(bench.blocks.capture_bytes(first), None);
    let mut out = [0u8; 4];
    assert_eq!(bench.blocks.capture_part(second, 3, &mut out), Some(4));
    assert_eq!(&out, b"ond!");
}

#[test]
fn a_device_without_a_network_fails_each_block_with_no_network() {
    // Specification 49 §10 item 2: on a device that serves no network, an enabled block fails with
    // `NoNetwork` (18), whose text names `device.toml`.
    let mut program = switched_on_client();
    let mut blocks = DeviceBlocks::new(
        Box::new(NoNetwork),
        Limits {
            bytes: 512,
            pieces: 8,
        },
        &SocketAllowList::default(),
    );
    let mut records = Vec::new();
    blocks.run(&mut program, 0, 1, &mut |record| records.push(record));
    program.call();
    blocks.run(&mut program, 20, 2, &mut |record| records.push(record));
    assert!(program.flag("Error"));
    assert_eq!(
        program.enumeration("ErrorID"),
        ("NoNetwork".to_string(), 18)
    );
    assert_eq!(
        program.text("LastError"),
        "the device serves no network: name one in device.toml"
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, Kind::Failed);
}

#[test]
fn the_memory_for_a_blocks_traffic_is_twice_its_bytes_and_pieces() {
    // Specification 34 Appendix D.2: a chip that keeps 512 bytes in 8 pieces of 192 bytes takes
    // 2 x (512 + 8 x 192) = 4,096 bytes for a block, 8,192 for two.
    let limits = Limits {
        bytes: 512,
        pieces: 8,
    };
    assert_eq!(DeviceBlocks::traffic_bytes(1, limits), 4_096);
    assert_eq!(DeviceBlocks::traffic_bytes(2, limits), 8_192);
}

#[test]
fn ending_the_program_closes_every_connection_and_records_the_last_events() {
    // A stop, a fault or a restart closes the blocks' connections, and each link records `closed`
    // with the bytes it carried (§8 item 2); the traffic stays readable, and the next scan finds
    // the blocks anew.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().carried = Carried {
        bytes_in: 7,
        bytes_out: 9,
    };
    // The first scan's order to connect closed the idle connection once; count the end's.
    let before = bench.wire.borrow().closes;
    bench.blocks.finish();
    assert_eq!(bench.wire.borrow().closes - before, 1);
    let last = bench.blocks.take_last_records();
    let closed = last.last().unwrap();
    assert_eq!(closed.kind, Kind::Closed);
    assert_eq!(
        closed.carried,
        Some(Carried {
            bytes_in: 7,
            bytes_out: 9
        })
    );
    assert_eq!(bench.blocks.take_last_records().len(), 0);
    assert!(bench.blocks.traffic_part("tcp:Main.Block", None).is_some());
    // Ending twice closes nothing more.
    bench.blocks.finish();
    assert_eq!(bench.wire.borrow().closes - before, 1);
}

#[test]
fn each_opening_and_end_of_a_connection_sits_in_the_traffic_while_the_link_counts_them() {
    // Specification 49 §8 items 2 and 3: a device that opens a connection for each request, three
    // times within a minute, leaves three `connected` and three `closed` in the traffic, each
    // connection's bytes between its own, at the times the connection did them, while the event
    // store records the first of each kind and counts the others. Catches a device that keeps in
    // the traffic only what the link records, or that gives every piece the scan's time.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let time = |millis: u64| 1_800_000_000_000_000 + millis * 1_000;
    let mut happened = Vec::new();
    for request in 0..3u64 {
        let opened = 10 * request;
        happened.push(Happened::Event(Event::Connected(ends()), time(opened)));
        let bytes = Bytes {
            direction: Direction::In,
            cycle: 1,
            ends: ends(),
            data: vec![1, 2],
            datagram: false,
        };
        happened.push(Happened::Bytes(bytes, time(opened + 1)));
        let ended = Event::Ended(
            Failure::closed_by_peer("10.0.1.7", 102),
            Carried {
                bytes_in: 2,
                bytes_out: 0,
            },
        );
        happened.push(Happened::Event(ended, time(opened + 2)));
    }
    bench.wire.borrow_mut().happened.extend(happened);
    program.call();
    bench.scan(&mut program, 20);
    let part = bench.blocks.traffic_part("tcp:Main.Block", None).unwrap();
    let seen: Vec<(&str, u64)> = part
        .pieces
        .iter()
        .map(|piece| {
            let what = match &piece.content {
                Content::Event(record) if record.kind == Kind::Connected => "connected",
                Content::Event(record) if record.kind == Kind::Closed => "closed",
                Content::Event(_) => "other",
                Content::Bytes(_) => "bytes",
            };
            (what, piece.time_us)
        })
        .collect();
    let expected: Vec<(&str, u64)> = [
        ("connected", 0),
        ("bytes", 1),
        ("closed", 2),
        ("connected", 10),
        ("bytes", 11),
        ("closed", 12),
        ("connected", 20),
        ("bytes", 21),
        ("closed", 22),
    ]
    .into_iter()
    .map(|(what, millis)| (what, time(millis)))
    .collect();
    assert_eq!(seen, expected);
    let recorded: Vec<Kind> = bench.records.iter().map(|record| record.kind).collect();
    assert_eq!(recorded, vec![Kind::Connected, Kind::Closed]);
}

mod udp;
