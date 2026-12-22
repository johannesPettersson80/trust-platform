//! The cyclic points of `s7.toml` against a CPU stand-in on this computer (specification 51 §5
//! item 7 and §8 item 2): a point binds a global of a compiled program, and the connection's link
//! records what it counted and the end of its connection when the runtime shuts down. The test
//! takes its expected values from the specification, worked out by hand, and names the rule it
//! holds. A connection runs on a worker thread in real time, so the test runs scans until what it
//! waits for shows, within a deadline.

#[path = "../src/host/s7/fake.rs"]
mod fake;

use std::thread;
use std::time::{Duration, Instant};

use fake::{Behaviour, FakeCpu, DATA_BLOCK};
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::harness::TestHarness;
use trust_runtime::s7::parse_s7_toml;
use trust_runtime::value::Value;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_services::events::S7Record;

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");
const S7: &str = include_str!("../../../libraries/comm/src/s7.st");

/// The program: the global that the point binds, with its quality, shown as an output.
const PROGRAM: &str = "
VAR_GLOBAL
    press1_speed : DINT;
    press1_speed_quality : Comm.S7Quality;
END_VAR

PROGRAM Main
VAR_EXTERNAL
    press1_speed : DINT;
END_VAR
VAR
    shown AT %QD0 : DINT;
END_VAR
    shown := press1_speed;
END_PROGRAM
";

/// A program holding [`PROGRAM`] and its runtime.
struct Plc {
    harness: TestHarness,
}

impl Plc {
    fn new() -> Self {
        let harness =
            TestHarness::from_sources(&[ALARM, COMM, S7, PROGRAM]).expect("the program builds");
        Self { harness }
    }

    /// Starts the connection `press1` to the stand-in at `port`, which `[runtime.sockets] connect`
    /// allows, with the point `press1_speed` that reads the `DINT` at `DB10.DBD4`; the cycle and
    /// the time before a new attempt are 10 ms and 100 ms.
    fn start(&mut self, port: u16) {
        let entry = format!("127.0.0.1:{port}")
            .parse::<ConnectEntry>()
            .expect("a connect entry");
        self.harness
            .runtime_mut()
            .set_socket_allow_list(SocketAllowList::new(vec![entry], Vec::new()));
        let text = format!(
            "[[connections]]\nname = \"press1\"\nhost = \"127.0.0.1\"\nport = {port}\nslot = 1\n\
             cycle_ms = 10\ntimeout_ms = 500\nretry_ms = 100\n\
             [[connections.points]]\nvar = \"press1_speed\"\naddress = \"DB10.DBD4\"\n\
             type = \"DINT\"\n"
        );
        let config = parse_s7_toml(&text).expect("an s7.toml");
        self.harness
            .runtime_mut()
            .start_s7_connections(&config)
            .expect("the connection starts");
    }

    fn get(&self, name: &str) -> Value {
        self.harness
            .try_get_output(name)
            .unwrap_or_else(|error| panic!("read {name}: {error}"))
    }

    fn dint(&self, name: &str) -> i32 {
        match self.get(name) {
            Value::DInt(value) => value,
            other => panic!("{name} is {other:?}"),
        }
    }

    /// The name of the quality at `name`.
    fn quality(&self, name: &str) -> String {
        match self.get(name) {
            Value::Enum(value) => value.variant_name().to_string(),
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
}

/// The bytes of data block 10 whose `DBD4` is `speed`, as the CPU holds it: big-endian.
fn data_block(speed: i32) -> Vec<u8> {
    let mut bytes = vec![0; 12];
    bytes[4..8].copy_from_slice(&speed.to_be_bytes());
    bytes
}

/// The S7 events that the event store holds, taken out of it.
fn s7_events(debug: &DebugControl) -> Vec<S7Record> {
    debug
        .drain_runtime_events()
        .into_iter()
        .filter_map(|event| match event {
            RuntimeEvent::S7 { record, .. } => Some(*record),
            _ => None,
        })
        .collect()
}

/// Specification 51 §5 item 7 and §8 item 2, worked by hand. Catches a runtime that shuts down
/// without telling the event store what its connection counted or that the connection ended, and a
/// stop's `closed` that is counted with the earlier one and so lost. The CPU hangs up, so the link
/// records `closed` with the cause `ClosedByPeer` or `ConnectionLost` at once; the connection that
/// opens 100 ms later is a second `connected` within the minute of the first, which the link counts
/// and does not record. The runtime then shuts down with that connection open, and the store holds,
/// in this order, `connected` with `repeats` 1, the counted event, and `closed` with the cause
/// `None` and the time the connection was open, recorded at once though the minute of the earlier
/// `closed` has not ended.
#[test]
fn a_runtime_that_shuts_down_records_what_its_connection_counted_and_its_end() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &data_block(1234));
    let mut plc = Plc::new();
    let debug = DebugControl::new();
    plc.harness.runtime_mut().set_debug_control(debug.clone());
    plc.start(cpu.port());
    plc.scan_until("the first value", |plc| plc.dint("press1_speed") == 1234);
    cpu.drop_connections();
    plc.scan_until("the second connection", |plc| {
        cpu.connections() == 2 && plc.quality("press1_speed_quality") == "Good"
    });
    let before = s7_events(&debug);
    let kinds: Vec<&str> = before.iter().map(|record| record.event).collect();
    assert_eq!(kinds, ["connected", "closed"], "{before:?}");
    assert_eq!(before[0].repeats, None);
    assert!(
        matches!(before[1].error, Some("ClosedByPeer" | "ConnectionLost")),
        "{:?}",
        before[1]
    );

    drop(plc);
    let after = s7_events(&debug);
    let kinds: Vec<&str> = after.iter().map(|record| record.event).collect();
    assert_eq!(kinds, ["connected", "closed"], "{after:?}");
    assert_eq!(after[0].repeats, Some(1));
    assert_eq!(after[0].pdu, Some(480));
    assert_eq!(after[1].error, Some("None"));
    assert_eq!(after[1].text, None);
    assert!(after[1].open_ms.is_some());
    assert!(after[1].bytes_in.is_some_and(|bytes| bytes > 0));
    assert!(after[1].bytes_out.is_some_and(|bytes| bytes > 0));
    assert_eq!(after[1].repeats, None);
}

/// Specification 11 §6.9.2: a force holds over a cyclic point, so the program reads the forced
/// value while the CPU gives another. The CPU holds 1234, which the program shows at `%QD0`; forced
/// to 7, `press1_speed` is 7 for the program too, though the CPU's value goes on to 5678; released,
/// the program shows 5678. Catches a runtime that writes the point after the forces: Live Values then
/// show 7 while the program runs on the CPU's value.
#[test]
fn a_force_holds_over_a_cyclic_point() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &data_block(1234));
    let mut plc = Plc::new();
    let debug = DebugControl::new();
    plc.harness.runtime_mut().set_debug_control(debug.clone());
    plc.start(cpu.port());
    plc.scan_until("the CPU's value reaches the output", |plc| {
        plc.dint("Main.shown") == 1234
    });

    debug
        .try_force_global("press1_speed", Value::DInt(7))
        .expect("the force is accepted");
    cpu.set(DATA_BLOCK, 10, &data_block(5678));
    // 300 ms, in which the CPU gives its new value many times.
    for _ in 0..60 {
        plc.scan();
        assert_eq!(
            (plc.dint("press1_speed"), plc.dint("Main.shown")),
            (7, 7),
            "the forced value, for the tools and the program"
        );
        thread::sleep(Duration::from_millis(5));
    }

    debug.release_global("press1_speed");
    plc.scan_until("the CPU's new value reaches the output", |plc| {
        plc.dint("Main.shown") == 5678
    });
}
