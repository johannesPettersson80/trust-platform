//! The fakes of the socket blocks' tests: a program that holds blocks, the connections and the
//! network a device would give them, and blocks run over them. The tests of the blocks and of the
//! loop that serves a block's diagnosis build on them (specification 49 §4 to §6 and §8).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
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
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{BlockKind, Carried, Ends};
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::traffic::Limits;
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_core::value::{EnumValue, Value};

use super::program::{BlockProgram, BlockStructure, Located, Walk};
use super::{Answer, BlockConnection, BlockNetwork, DeviceBlocks, Question};

/// The members a block has, in the order the fake program numbers them.
pub(crate) const MEMBERS: [&str; 29] = [
    "Enable",
    "Host",
    "LocalHost",
    "Port",
    "LocalPort",
    "Timeout",
    "RetryTime",
    "KeepAlive",
    "RemoteHost",
    "RemotePort",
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
pub(crate) const BLOCK_AT: u32 = 64;

/// Where the receive buffer's bytes lie, and where the transmit buffer's.
pub(crate) const RX_AT: usize = 2_048;
pub(crate) const TX_AT: usize = 2_304;

/// The type of `ErrorID` and of `State` in the fake program.
pub(crate) const ERROR_TYPE: &str = "Comm.Error";
pub(crate) const STATE_TYPE: &str = "Comm.LinkState";

/// A program that holds blocks: their members' values and a byte area of the globals.
pub(crate) struct Program {
    pub(crate) kind: BlockKind,
    pub(crate) values: Vec<(u32, Value)>,
    pub(crate) area: Vec<u8>,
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
    pub(crate) fn new(kind: BlockKind) -> Self {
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
        program.set("RemoteHost", Value::String(SmolStr::default()));
        program.set("RemotePort", Value::UInt(0));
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

    pub(crate) fn set(&mut self, name: &str, value: Value) {
        let offset = offset_of(&at_member(name));
        match self.values.iter_mut().find(|(at, _)| *at == offset) {
            Some((_, old)) => *old = value,
            None => self.values.push((offset, value)),
        }
    }

    pub(crate) fn get(&self, name: &str) -> Value {
        let offset = offset_of(&at_member(name));
        self.values
            .iter()
            .find(|(at, _)| *at == offset)
            .map(|(_, value)| value.clone())
            .unwrap()
    }

    /// The program calls the block once more.
    pub(crate) fn call(&mut self) {
        let Value::UDInt(calls) = self.get("Calls") else {
            unreachable!();
        };
        self.set("Calls", Value::UDInt(calls + 1));
    }

    /// Makes the in-out member `name` refer to `len` bytes of the globals from `from`, as the
    /// program's call of the block does (specification 44 §7.3).
    pub(crate) fn reference(&mut self, name: &str, from: usize, len: usize) {
        let at = usize::try_from(offset_of(&at_member(name))).unwrap();
        let mut bytes = [0u8; 32];
        bytes[0] = AREA_GLOBALS;
        bytes[1] = RefValue::VARIABLE;
        bytes[4..8].copy_from_slice(&u32::try_from(from).unwrap().to_le_bytes());
        bytes[8..12].copy_from_slice(&u32::try_from(len).unwrap().to_le_bytes());
        bytes[12..16].copy_from_slice(&GENERATION.to_le_bytes());
        self.area[at..at + 32].copy_from_slice(&bytes);
    }

    pub(crate) fn text(&self, name: &str) -> String {
        match self.get(name) {
            Value::String(text) => text.to_string(),
            other => panic!("{name} is {other:?}"),
        }
    }

    pub(crate) fn flag(&self, name: &str) -> bool {
        match self.get(name) {
            Value::Bool(flag) => flag,
            other => panic!("{name} is {other:?}"),
        }
    }

    /// The name and value of the enumeration member `name`.
    pub(crate) fn enumeration(&self, name: &str) -> (String, i64) {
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
pub(crate) struct Wire {
    pub(crate) connects: Vec<(String, u16)>,
    pub(crate) listens: Vec<(String, u16)>,
    pub(crate) timings: Vec<Timing>,
    pub(crate) closes: usize,
    pub(crate) sent: Vec<(u32, Vec<u8>)>,
    pub(crate) happened: Vec<Happened>,
    pub(crate) carried: Carried,
    pub(crate) incoming: Vec<u8>,
    /// The sockets of a `UdpSocket` that were opened, by their address and port.
    pub(crate) opens: Vec<(String, u16)>,
    /// Why the device cannot open the socket, which it says as it is asked.
    pub(crate) refuses_open: Option<Failure>,
    /// The datagrams handed over: the send's number, its bytes, the host and the port.
    pub(crate) sent_to: Vec<(u32, Vec<u8>, String, u16)>,
    /// The datagrams that arrived, oldest first.
    pub(crate) datagrams: VecDeque<(SocketAddrV4, Vec<u8>)>,
    /// An attempt of the block that runs, which keeps the block's turn from a diagnosis.
    pub(crate) attempting: bool,
    /// How often a diagnosis took the block's turn and gave it back.
    pub(crate) turns: (usize, usize),
    /// The connection as it is now: the address it reached, and since when.
    pub(crate) opened: Option<(SocketAddrV4, u64)>,
    /// The microseconds until the block's next attempt, while its connection waits to make one.
    pub(crate) next_attempt_us: Option<u64>,
}

pub(crate) struct Connection(Rc<RefCell<Wire>>);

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

    fn open(&mut self, local_host: &str, port: u16, timing: Timing) -> Result<(), Failure> {
        let mut wire = self.0.borrow_mut();
        wire.opens.push((local_host.to_string(), port));
        wire.timings.push(timing);
        wire.refuses_open.clone().map_or(Ok(()), Err)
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

    fn send_to(&mut self, id: u32, bytes: Vec<u8>, host: String, port: u16) {
        self.0.borrow_mut().sent_to.push((id, bytes, host, port));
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

    fn receive_datagram(&mut self, deliver: &mut dyn FnMut(SocketAddrV4, &[u8]) -> bool) -> bool {
        let mut wire = self.0.borrow_mut();
        let Some((from, data)) = wire.datagrams.front() else {
            return false;
        };
        if !deliver(*from, data) {
            return false;
        }
        wire.datagrams.pop_front();
        true
    }

    fn take_turn(&mut self) -> bool {
        let mut wire = self.0.borrow_mut();
        let free = !wire.attempting;
        wire.turns.0 += usize::from(free);
        free
    }

    fn give_turn(&mut self) {
        self.0.borrow_mut().turns.1 += 1;
    }

    fn opened_since(&self) -> Option<(SocketAddrV4, u64)> {
        self.0.borrow().opened
    }

    fn next_attempt_us(&self) -> Option<u64> {
        self.0.borrow().next_attempt_us
    }
}

/// What a diagnosis asks the network, and the answers the test gives, each after so many calls of
/// `answer` that find it not yet in.
#[derive(Default)]
pub(crate) struct Script {
    /// The answers in the order of the questions, each with the calls it takes.
    pub(crate) answers: VecDeque<(u32, Answer)>,
    /// Every question put to the network, in order.
    pub(crate) asked: Vec<Question>,
    /// The answer to the question that waits, and the calls left before it is in.
    pub(crate) waiting: Option<(u32, Answer)>,
}

/// The network: the wires it gave, which the test steers, and the script of its answers.
pub(crate) struct Network {
    pub(crate) wires: Rc<RefCell<Vec<Rc<RefCell<Wire>>>>>,
    pub(crate) script: Rc<RefCell<Script>>,
}

impl BlockNetwork for Network {
    fn connection(&mut self, _kind: BlockKind, _timing: Timing) -> Box<dyn BlockConnection> {
        let wire = Rc::new(RefCell::new(Wire::default()));
        self.wires.borrow_mut().push(Rc::clone(&wire));
        Box::new(Connection(wire))
    }

    fn set_allow(&mut self, _allow: &SocketAllowList) {}

    fn utc_us(&self) -> u64 {
        1_800_000_000_000_000
    }

    fn set_scan(&mut self, _scan: u64) {}

    fn ask(&mut self, question: Question) {
        let mut script = self.script.borrow_mut();
        script.asked.push(question);
        script.waiting = Some(
            script
                .answers
                .pop_front()
                .expect("an answer the test set up"),
        );
    }

    fn answer(&mut self) -> Option<Answer> {
        let mut script = self.script.borrow_mut();
        let (calls, _) = script.waiting.as_mut()?;
        if *calls > 0 {
            *calls -= 1;
            return None;
        }
        script.waiting.take().map(|(_, answer)| answer)
    }
}

/// Blocks over a fake network, with the wire of the first block and the records they gave.
pub(crate) struct Bench {
    pub(crate) blocks: DeviceBlocks,
    pub(crate) wire: Rc<RefCell<Wire>>,
    /// The wires of every connection the network gave, in the order it gave them: a program that
    /// ends and runs again finds its blocks anew, and each gets a connection.
    pub(crate) wires: Rc<RefCell<Vec<Rc<RefCell<Wire>>>>>,
    pub(crate) script: Rc<RefCell<Script>>,
    pub(crate) records: Vec<trust_runtime_core::sockets::history::Record>,
    pub(crate) scan: u64,
}

impl Bench {
    /// The blocks of `program`, which the first scan finds; a block's wire is its network's first.
    pub(crate) fn new(program: &mut Program, limits: Limits) -> Self {
        Self::allowing(program, limits, &SocketAllowList::default())
    }

    /// As [`new`](Self::new), the blocks reaching and serving what `allow` lists.
    pub(crate) fn allowing(program: &mut Program, limits: Limits, allow: &SocketAllowList) -> Self {
        let wires = Rc::new(RefCell::new(Vec::new()));
        let script = Rc::new(RefCell::new(Script::default()));
        let network = Network {
            wires: Rc::clone(&wires),
            script: Rc::clone(&script),
        };
        let mut bench = Self {
            blocks: DeviceBlocks::new(Box::new(network), limits, allow),
            wire: Rc::new(RefCell::new(Wire::default())),
            wires: Rc::clone(&wires),
            script,
            records: Vec::new(),
            scan: 0,
        };
        bench.scan(program, 0);
        bench.wire = Rc::clone(&wires.borrow()[0]);
        bench
    }

    /// One scan at `now_ms`.
    pub(crate) fn scan(&mut self, program: &mut Program, now_ms: u64) {
        self.scan += 1;
        let records = &mut self.records;
        self.blocks.run(program, now_ms, self.scan, &mut |record| {
            records.push(record);
        });
    }
}

pub(crate) fn ends() -> Ends {
    Ends {
        local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 20), 49_152)),
        peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 7), 102),
    }
}

/// A client program, switched on towards `host` and `port` and called a second time.
pub(crate) fn client_of(host: &str, port: u16) -> Program {
    let mut program = Program::new(BlockKind::TcpClient);
    program.set("Enable", Value::Bool(true));
    program.set("Host", Value::String(SmolStr::new(host)));
    program.set("Port", Value::UInt(port));
    program.call();
    program
}

/// A client program, switched on towards `plc7.plant.local:102` and called a second time.
pub(crate) fn switched_on_client() -> Program {
    client_of("plc7.plant.local", 102)
}
