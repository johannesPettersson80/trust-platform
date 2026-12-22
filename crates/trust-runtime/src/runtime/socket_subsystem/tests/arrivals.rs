//! The clients that connect while the runtime writes the blocks (specification 49 §5 item 1): the
//! subsystem writes a copy of a program's memory, and the test acts between two of its writes.

use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::memory::{read_place, write_place, ProgramMemory};
use trust_runtime_core::native::reflect::Located;
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::{ListenEntry, SocketAllowList};

use super::super::SocketSubsystem;
use super::{ALARM, COMM};
use crate::harness::TestHarness;
use crate::io::IoAddress;
use crate::runtime::program_access::{ProgramRead, ProgramWrite};
use crate::runtime::CompiledState;
use crate::value::Value;

/// The blocks of the program, in the order of the walk.
const BLOCKS: [&str; 2] = ["Main.first", "Main.second"];

/// A program whose two servers wait for clients on `port` of this computer.
fn program(port: u16) -> String {
    format!(
        "
PROGRAM Main
VAR
    first : Comm.TcpServer;
    second : Comm.TcpServer;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    first(Enable := TRUE, LocalHost := '127.0.0.1', Port := {port}, RxBuffer := rx, TxBuffer := tx);
    second(Enable := TRUE, LocalHost := '127.0.0.1', Port := {port}, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"
    )
}

/// A program's memory, which the subsystem reads and writes as it does the program's.
struct Memory {
    state: CompiledState,
    /// The bytes of areas 1 to 7, in their order.
    areas: Vec<Vec<u8>>,
    /// What happens at the subsystem's next write of a value, once.
    at_next_write: Option<Box<dyn FnOnce()>>,
}

impl Memory {
    /// The memory of `state`.
    fn of(state: CompiledState) -> Self {
        let areas = (1..=7)
            .map(|id| {
                let length = ProgramMemory::image(&state).area_length(id).unwrap_or(0);
                let mut bytes = vec![0; usize::try_from(length).expect("an area's length")];
                assert!(bytes.is_empty() || state.read_area(id, 0, &mut bytes));
                bytes
            })
            .collect();
        Self {
            state,
            areas,
            at_next_write: None,
        }
    }

    /// The member `name` of `block`.
    fn output(&self, block: &str, name: &str) -> Value {
        let at = self.locate(block).expect("the block");
        let at = self.member(&at, name).expect("its member");
        self.read_at(&at).expect("its value")
    }

    /// One scan of the program, which calls each block: its count of calls is one more.
    fn scan(&mut self) {
        for block in BLOCKS {
            let Value::UDInt(calls) = self.output(block, "Calls") else {
                panic!("the count of calls is a UDINT");
            };
            let at = self.locate(block).expect("the block");
            let at = self.member(&at, "Calls").expect("its count of calls");
            write_place(self, at.place, at.type_index, &Value::UDInt(calls + 1))
                .expect("the count of calls");
        }
    }
}

impl ProgramMemory for Memory {
    fn image(&self) -> Image<'_> {
        ProgramMemory::image(&self.state)
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        let area = &self.areas[usize::from(id) - 1];
        let Some(bytes) = area.get(offset..offset + out.len()) else {
            return false;
        };
        out.copy_from_slice(bytes);
        true
    }

    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        let area = &mut self.areas[usize::from(id) - 1];
        let Some(bytes) = area.get_mut(offset..offset + data.len()) else {
            return false;
        };
        bytes.copy_from_slice(data);
        true
    }

    fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
        unreachable!("the subsystem writes no process image")
    }
}

impl ProgramRead for Memory {
    fn program_image(&self) -> Image<'_> {
        self.image()
    }

    fn read_at(&self, at: &Located) -> Result<Value, RuntimeError> {
        read_place(self, at.place, at.type_index)
    }

    fn read_bytes(&self, area: u8, offset: usize, out: &mut [u8]) -> bool {
        self.read_area(area, offset, out)
    }
}

impl ProgramWrite for Memory {
    fn write_at(&mut self, at: &Located, value: &Value) -> Result<(), RuntimeError> {
        if let Some(act) = self.at_next_write.take() {
            act();
        }
        write_place(self, at.place, at.type_index, value)
    }

    fn write_bytes(&mut self, area: u8, offset: usize, data: &[u8]) -> bool {
        self.write_area(area, offset, data)
    }
}

/// Runs scans until the subsystem listens on the port: false when another socket took it first.
fn listens(sockets: &mut SocketSubsystem, memory: &mut Memory) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        memory.scan();
        sockets.apply(memory, false);
        let records = sockets.take_records();
        if records.iter().any(|record| record.kind == Kind::Listening) {
            return true;
        }
        if records
            .iter()
            .any(|record| record.error == Some(Cause::PortInUse))
        {
            return false;
        }
        assert!(Instant::now() < deadline, "the port listens within 10 s");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Connects two clients to `port` and gives them once both have their blocks: a third finds none, and
/// the port, which takes its clients one after the other, closes it.
fn two_clients(port: u16) -> [TcpStream; 2] {
    let connect = || TcpStream::connect(("127.0.0.1", port)).expect("the client connects");
    let clients = [connect(), connect()];
    let mut third = connect();
    third
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    assert!(
        !matches!(third.read(&mut [0; 1]), Ok(1..)),
        "the third client is turned away"
    );
    clients
}

/// Specification 49 §5 item 1: the writes before one scan show the clients that had connected when
/// the first of them began. Two clients connect as the runtime writes `first`, which showed none:
/// the first client is `first`'s and the second `second`'s, whose turn comes next. So neither
/// block shows a client in this scan, and both do in the next, each its own. Catches a scan that
/// shows the second client without the first, so that a program takes them in the wrong order.
#[test]
fn clients_that_come_while_the_blocks_are_written_show_together_in_the_next_scan() {
    for _ in 0..10 {
        // port-retry-ok: the loop runs the test again on a fresh port when one was taken.
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|port| port.local_addr())
            .expect("a free port")
            .port();
        let mut harness = TestHarness::from_sources(&[ALARM, COMM, &program(port)]).unwrap();
        // The program's own runtime may listen on no port; its first scan enables both blocks.
        harness.cycle();
        let mut memory = Memory::of(harness.runtime().snapshot().expect("the program's memory"));
        let mut sockets = SocketSubsystem::default();
        let entry: ListenEntry = format!("127.0.0.1:{port}").parse().expect("a listen entry");
        sockets.set_allow_list(SocketAllowList::new(Vec::new(), vec![entry]));
        if !listens(&mut sockets, &mut memory) {
            continue;
        }

        let (sender, connected) = mpsc::channel();
        memory.at_next_write = Some(Box::new(move || {
            sender.send(two_clients(port)).expect("the test waits");
        }));
        memory.scan();
        sockets.apply(&mut memory, false);
        let clients = connected.try_recv().expect("they connected in the scan");
        let shown = |memory: &Memory| BLOCKS.map(|block| memory.output(block, "ClientPort"));
        assert_eq!(shown(&memory), [Value::UInt(0), Value::UInt(0)]);

        memory.scan();
        sockets.apply(&mut memory, false);
        let ports = clients.map(|client| client.local_addr().expect("its address").port());
        assert_eq!(shown(&memory), ports.map(Value::UInt));
        return;
    }
    panic!("another socket took each of ten chosen ports");
}
