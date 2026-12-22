//! Specification 42: the runtime fills every `Comm.Link` of the program at the start of each scan
//! from the link its `Name` names.

use std::sync::{Arc, Mutex};

use trust_runtime::debug::DebugControl;
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::hmi::member_paths::{member_value, MemberPath};
use trust_runtime::io::{IoDriver, IoDriverHealth};
use trust_runtime::value::{Duration, Value};

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");
const PROGRAM: &str = r#"
USING Comm;

PROGRAM Main
VAR
    Field : Link;
    Missing : Link;
    Spare : Link;
END_VAR
    Field(Name := 'modbus_tcp:0', AlarmDelay := T#1s);
    Missing(Name := 'mqtt:7', AlarmDelay := T#1s);
    Spare(Name := 'mqtt:1', AlarmDelay := T#1s);
END_PROGRAM

CONFIGURATION Config
RESOURCE Res ON PLC
TASK Fast(INTERVAL := T#100ms, PRIORITY := 1);
PROGRAM Main WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"#;

/// A driver whose health the test sets.
struct TestDriver(Arc<Mutex<IoDriverHealth>>);

impl IoDriver for TestDriver {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
    fn health(&self) -> IoDriverHealth {
        self.0.lock().expect("health").clone()
    }
}

struct Plant {
    harness: TestHarness,
    health: Arc<Mutex<IoDriverHealth>>,
}

impl Plant {
    fn new() -> Self {
        Self::with_program(PROGRAM)
    }

    fn with_program(program: &str) -> Self {
        let mut harness = TestHarness::from_sources(&[ALARM, COMM, program]).expect("compiles");
        let health = Arc::new(Mutex::new(IoDriverHealth::Ok));
        harness.runtime_mut().add_io_driver_with_link(
            "modbus-tcp",
            "modbus_tcp:0",
            Box::new(TestDriver(health.clone())),
        );
        harness.runtime_mut().add_disabled_link("mqtt:1");
        Self { harness, health }
    }

    fn scans(&mut self, count: usize) {
        for _ in 0..count {
            self.harness.advance_time(Duration::from_millis(100));
            let result = self.harness.cycle();
            assert!(result.errors.is_empty(), "{:?}", result.errors);
        }
    }

    fn set(&self, health: IoDriverHealth) {
        *self.health.lock().expect("health") = health;
    }

    /// The value at `Main.<path>`, as the last scan left it.
    fn read(&self, path: &str) -> Value {
        let path = MemberPath::parse(&format!("Main.{path}")).expect("a path");
        self.harness
            .runtime()
            .with_program_view(|program| member_value(&path, program))
            .unwrap_or_else(|| panic!("{path:?} exists"))
    }

    /// An enumerated value's name, a text's content or a value's words.
    fn word(&self, path: &str) -> String {
        match self.read(path) {
            Value::Enum(value) => value.variant_name().to_string(),
            Value::String(text) => text.to_string(),
            other => format!("{other:?}"),
        }
    }

    fn flag(&self, path: &str) -> bool {
        matches!(self.read(path), Value::Bool(true))
    }

    fn time_ms(&self, path: &str) -> i64 {
        match self.read(path) {
            Value::Time(duration) => duration.as_millis(),
            other => panic!("{path} is a time: {other:?}"),
        }
    }
}

#[test]
fn a_link_follows_its_driver_through_its_states() {
    let mut plant = Plant::new();
    plant.scans(2);
    assert_eq!(plant.word("Field.State"), "Connected");
    assert!(plant.flag("Field.Connected") && plant.flag("Field.Known"));
    assert_eq!(plant.time_ms("Field.LastGoodAge"), 0, "data is exchanged");

    plant.set(IoDriverHealth::Faulted {
        error: "timeout after 500 ms".into(),
    });
    plant.scans(1);
    assert_eq!(plant.word("Field.State"), "Failed");
    assert!(!plant.flag("Field.Connected"));
    assert_eq!(plant.word("Field.LastError"), "timeout after 500 ms");
    assert_eq!(
        plant.time_ms("Field.StateTime"),
        0,
        "the state just changed"
    );
    plant.scans(3);
    assert_eq!(
        plant.time_ms("Field.StateTime"),
        300,
        "three scans in the state"
    );
    assert_eq!(
        plant.time_ms("Field.LastGoodAge"),
        400,
        "data was last exchanged four scans ago"
    );

    plant.set(IoDriverHealth::Degraded {
        error: "input not fresh".into(),
    });
    plant.scans(1);
    assert_eq!(plant.word("Field.State"), "Degraded");
    assert!(
        plant.flag("Field.Connected"),
        "a degraded link exchanges data"
    );

    plant.set(IoDriverHealth::Ok);
    plant.scans(1);
    assert_eq!(plant.word("Field.State"), "Connected");
    assert_eq!(
        plant.word("Field.LastError"),
        "input not fresh",
        "the latest error is kept"
    );
}

#[test]
fn an_unknown_link_and_a_disabled_one_read_as_such() {
    let mut plant = Plant::new();
    plant.scans(2);
    assert_eq!(plant.word("Missing.State"), "Unknown");
    assert!(!plant.flag("Missing.Known"));
    assert_eq!(
        plant.word("Missing.LastError"),
        "no link mqtt:7 in this runtime"
    );
    plant.scans(3);
    assert_eq!(
        plant.time_ms("Missing.StateTime"),
        300,
        "unknown since the runtime first looked"
    );
    assert_eq!(
        plant.time_ms("Missing.LastGoodAge"),
        300,
        "no data since the runtime first looked"
    );
    assert_eq!(plant.word("Spare.State"), "Disabled");
    assert!(plant.flag("Spare.Known") && !plant.flag("Spare.Connected"));
    assert!(
        plant.flag("Spare.Disabled"),
        "switched off in its configuration"
    );
    assert!(
        !plant.flag("Missing.Disabled"),
        "an unknown link is not switched off"
    );
}

#[test]
fn a_failed_link_raises_its_alarm_after_its_delay() {
    let mut plant = Plant::new();
    plant.scans(2);
    plant.set(IoDriverHealth::Faulted {
        error: "connection refused".into(),
    });
    plant.scans(5);
    assert!(
        !plant.flag("Field.LinkFailed.Active"),
        "not before the delay"
    );
    plant.scans(7);
    assert!(
        plant.flag("Field.LinkFailed.Active"),
        "after one second failed"
    );
    assert_eq!(
        plant.word("Field.LinkFailed.Message"),
        "modbus_tcp:0 failed"
    );
}

#[test]
fn a_link_without_data_raises_its_alarm_unless_it_is_switched_off() {
    // A misnamed link delivers no data, as a failed one does (specification 42, §4); a disabled
    // link is switched off on purpose.
    let mut plant = Plant::new();
    plant.scans(15);
    assert!(
        plant.flag("Missing.LinkFailed.Active"),
        "an unknown link raises its alarm"
    );
    assert_eq!(plant.word("Missing.LinkFailed.Message"), "mqtt:7 failed");
    assert!(
        !plant.flag("Spare.LinkFailed.Active"),
        "a disabled link raises none"
    );
    assert!(
        !plant.flag("Field.LinkFailed.Active"),
        "a connected link raises none"
    );
}

/// A program that shows what it reads of a link block and of a socket block. The socket's host is
/// not allowed, since the runtime has no `[runtime.sockets]`, so the socket is never connected.
const READS_BLOCKS: &str = r#"
USING Comm;

PROGRAM Main
VAR
    Field : Link;
    Station : TcpClient;
    Rx : ARRAY[0..3] OF BYTE;
    Tx : ARRAY[0..3] OF BYTE;
    FieldUp : BOOL;
    StationUp : BOOL;
END_VAR
    Field(Name := 'modbus_tcp:0');
    Station(Enable := TRUE, Host := '127.0.0.1', Port := 45000, RxBuffer := Rx, TxBuffer := Tx);
    FieldUp := Field.Connected;
    StationUp := Station.Connected;
END_PROGRAM

CONFIGURATION Config
RESOURCE Res ON PLC
TASK Fast(INTERVAL := T#100ms, PRIORITY := 1);
PROGRAM Main WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"#;

/// Specification 11 §6.9.2 and specification 44 §13.3: a force holds over a link, so the program
/// reads the forced value of a block's output, whatever the runtime wrote there from the link. The
/// driver is healthy, so the link gives `Connected` TRUE, and the socket is refused, so its block
/// gives FALSE. Forced the other way, the program reads FALSE and TRUE; released, it reads the
/// links again. Catches a runtime that writes the links after the forces: every tool then shows the
/// forced value while the program acts on the link's.
#[test]
fn a_force_holds_over_what_the_links_write_into_the_blocks() {
    let mut plant = Plant::with_program(READS_BLOCKS);
    let debug = DebugControl::new();
    plant.harness.runtime_mut().set_debug_control(debug.clone());
    let read = |plant: &Plant| (plant.flag("FieldUp"), plant.flag("StationUp"));
    plant.scans(2);
    assert_eq!(read(&plant), (true, false), "the links' values");

    for (output, value) in [("Field.Connected", false), ("Station.Connected", true)] {
        debug
            .try_force_global(format!("Main.{output}"), Value::Bool(value))
            .expect("the force is accepted");
    }
    plant.scans(1);
    assert_eq!(read(&plant), (false, true), "the forced values");
    plant.scans(3);
    assert_eq!(read(&plant), (false, true), "the forces hold");
    assert_eq!(
        (
            plant.flag("Field.Connected"),
            plant.flag("Station.Connected")
        ),
        (false, true),
        "what the tools show between the scans"
    );

    for output in ["Field.Connected", "Station.Connected"] {
        debug.release_global(&format!("Main.{output}"));
    }
    plant.scans(1);
    assert_eq!(read(&plant), (true, false), "the links' values again");
}
