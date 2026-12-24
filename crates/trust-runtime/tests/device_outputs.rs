//! What the devices of `io.toml` hold when the program leaves them alone: behind a link that it
//! switched off (specification 42, §4 item 6), and at addresses that an online change removed
//! (specification 44 §12.2); and what the tools' reads show of the process images when a cycle fails or a
//! force ends in it (specification 11, "Live Values").
//!
//! The tests build programs, so they need the toolchain of specification 44 §4.6 at
//! `TRUST_TOOLCHAIN`.

use std::sync::{Arc, Mutex};

use trust_runtime::config::IoConfig;
use trust_runtime::debug::{DebugControl, RuntimeEvent};
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::io::{IoAddress, IoDriver, IoSafeState, IoSnapshotEntry, IoSnapshotValue};
use trust_runtime::value::{Duration, Value};
use trust_runtime::watchdog::FaultPolicy;

const ALARM: &str = include_str!("../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../libraries/comm/src/comm.st");

/// Runs `Main` as `P1`, every 10 ms.
const CONFIG: &str = "
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The program `Main` with the declarations `variables` and the statements `body`.
fn program(variables: &str, body: &str) -> String {
    format!("PROGRAM Main\nVAR\n{variables}\nEND_VAR\n{body}\nEND_PROGRAM\n{CONFIG}")
}

/// What a device was asked, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Read,
    Write(Vec<u8>),
    Safe(Vec<u8>),
}
use Asked::{Read, Safe, Write};

/// A device whose driver exchanges as many bytes as `inputs` has, each way, whatever the program
/// declares: like the GPIO and the EtherCAT driver and the lines of a chip, it refuses an image that
/// is shorter.
#[derive(Clone)]
struct Device {
    inputs: Arc<Mutex<Vec<u8>>>,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Device {
    fn new(inputs: &[u8]) -> Self {
        Self {
            inputs: Arc::new(Mutex::new(inputs.to_vec())),
            asked: Arc::default(),
        }
    }

    /// The inputs that it gives from now on, as many as before.
    fn gives(&self, inputs: &[u8]) {
        *self.inputs.lock().expect("the inputs") = inputs.to_vec();
    }

    fn note(&self, image: usize, asked: Asked) -> Result<(), RuntimeError> {
        self.asked.lock().expect("the log").push(asked);
        if image < self.inputs.lock().expect("the inputs").len() {
            return Err(RuntimeError::IoDriver("the image is too short".into()));
        }
        Ok(())
    }

    /// What it was asked since the last call.
    fn take(&self) -> Vec<Asked> {
        std::mem::take(&mut *self.asked.lock().expect("the log"))
    }
}

impl IoDriver for Device {
    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
        self.note(inputs.len(), Read)?;
        let given = self.inputs.lock().expect("the inputs");
        inputs[..given.len()].copy_from_slice(&given);
        Ok(())
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.note(outputs.len(), Write(outputs.to_vec()))
    }

    fn write_safe_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.note(outputs.len(), Safe(outputs.to_vec()))
    }
}

/// `sources` running with `devices`, the device at place n behind the link `modbus_tcp:<n>`, with the
/// safe state that sets the output `safe` and the fault policy `safe_halt`.
fn start(sources: &[&str], devices: &[&Device], safe: &str) -> TestHarness {
    let mut harness = TestHarness::from_sources(sources).expect("the program builds");
    let runtime = harness.runtime_mut();
    for (place, device) in devices.iter().enumerate() {
        let link = format!("modbus_tcp:{place}");
        runtime.add_io_driver_with_link("modbus-tcp", link, Box::new((*device).clone()));
    }
    let address = IoAddress::parse(safe).expect("an output");
    runtime.set_io_safe_state(IoSafeState {
        outputs: vec![(address, Value::Bool(true))],
    });
    runtime.set_fault_policy(FaultPolicy::SafeHalt);
    harness
}

/// One scan, 10 ms after the last.
fn scan(harness: &mut TestHarness) -> Result<(), RuntimeError> {
    harness.advance_time(Duration::from_millis(10));
    harness.runtime_mut().execute_cycle()
}

/// Specification 44 §12.2 (checklist G891): the drivers' images get no shorter in an online change, and
/// an output that the changed program no longer has keeps its level until a safe state names it. The
/// program drives `Lamp` at `%QX0.1`, and `Horn` at `%QX1.0` from the input `Gate` at `%IX1.0`, which is
/// on: the device takes `02 01`. The change removes `Horn` and `Gate`: the device goes on, with 2 bytes
/// each way, and takes `02 01` still. A second change divides by zero: the safe state, which names
/// `%QX1.1`, gives the device `02 03`. Catches the images cut to the changed program's one byte, at
/// which the GPIO driver, the EtherCAT driver and a chip's lines failed the next scan, and the safe
/// state that switched `Horn` off without naming it.
#[test]
fn an_online_change_that_removes_the_last_input_and_output_leaves_the_device_both() {
    let device = Device::new(&[0, 1]);
    let whole = program(
        "Lamp AT %QX0.1 : BOOL; Horn AT %QX1.0 : BOOL; Gate AT %IX1.0 : BOOL;",
        "Lamp := TRUE; Horn := Gate;",
    );
    let mut plc = start(&[&whole], &[&device], "%QX1.1");
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![2, 1])]);

    let shorter = program("Lamp AT %QX0.1 : BOOL;", "Lamp := TRUE;");
    plc.reload_source(&shorter).expect("the change applies");
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![2, 1])]);

    let failing = program(
        "Lamp AT %QX0.1 : BOOL; None, Share : INT;",
        "Lamp := TRUE; Share := 100 / None;",
    );
    plc.reload_source(&failing).expect("the change applies");
    assert_eq!(scan(&mut plc), Err(RuntimeError::DivisionByZero));
    assert_eq!(device.take(), [Read, Safe(vec![2, 3])]);
}

/// Specification 42 §4 item 6 (checklist G888): a stop or a fault gives a device behind a switched-off
/// link the outputs that it took last with the safe values over them. `Lamp` at bit 0 is on in the
/// first two scans and `Pump` at bit 1 from the third on; the second scan switches the link of the first
/// device off, so that the runtime writes it no more from the third on. The fault of the fifth scan
/// drives `Valve` at bit 2, the safe value. The first device took `01` last and gets `05`; the second,
/// whose link stays on, took `02` last and gets `06`; the third, whose link was off from the start, never
/// took an output and gets `04`. Catches the program's present outputs given to every device, which
/// started a pump behind a switched-off link when the program stopped.
#[test]
fn a_safe_state_gives_a_switched_off_device_what_it_took_last() {
    let devices = [Device::new(&[]), Device::new(&[]), Device::new(&[])];
    let source = program(
        "Lamp AT %QX0.0 : BOOL; Pump AT %QX0.1 : BOOL; Valve AT %QX0.2 : BOOL;\n\
         Scans, None : INT; Field : Comm.Link;\n\
         Never : Comm.Link := (Name := 'modbus_tcp:2', Enable := FALSE);",
        "Scans := Scans + 1;\n\
         Lamp := Scans < 3;\n\
         Pump := Scans >= 3;\n\
         Field(Name := 'modbus_tcp:0', Enable := Scans < 2);\n\
         Never();\n\
         IF Scans = 5 THEN Scans := Scans / None; END_IF;",
    );
    let [switched_off, on, never] = &devices;
    let mut plc = start(
        &[ALARM, COMM, &source],
        &[switched_off, on, never],
        "%QX0.2",
    );
    for _ in 1..5 {
        assert_eq!(scan(&mut plc), Ok(()));
    }
    assert_eq!(scan(&mut plc), Err(RuntimeError::DivisionByZero));

    let outputs = |device: &Device| {
        let mut asked = device.take();
        asked.retain(|asked| *asked != Read);
        asked
    };
    let write = |byte: u8| Write(vec![byte]);
    assert_eq!(
        outputs(switched_off),
        [write(1), write(1), Safe(vec![0b101])]
    );
    assert_eq!(
        outputs(on),
        [write(1), write(1), write(2), write(2), Safe(vec![0b110])]
    );
    assert_eq!(outputs(never), [Safe(vec![0b100])]);
}

/// Specification 42 §4 item 6: a link is off while a block naming it has `Enable` FALSE. The program
/// switches the link off, so that the second scan leaves the device alone; an online change to a
/// program without the block, and without the library, then switches it on: the next scan reads and
/// writes the device again. Catches checklist G941: a device that stayed without outputs until the
/// next start, with nothing left in the program to switch it on.
#[test]
fn a_link_is_on_again_once_an_online_change_removed_the_block_that_switched_it_off() {
    let device = Device::new(&[]);
    let switching = program(
        "Lamp AT %QX0.0 : BOOL; Field : Comm.Link;",
        "Lamp := TRUE; Field(Name := 'modbus_tcp:0', Enable := FALSE);",
    );
    let mut plc = start(&[ALARM, COMM, &switching], &[&device], "%QX0.2");
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![1])]);
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), []);

    let without = program("Lamp AT %QX0.0 : BOOL;", "Lamp := FALSE;");
    plc.reload_source(&without).expect("the change applies");
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![0])]);
}

/// Specification 42 §4 item 6: the switch counts before the drivers read their inputs. `Motor` at
/// `%QX0.0` follows the permission at `%IX0.0`. The program switches the link off for the second and the
/// third scan, while the permission goes from TRUE to FALSE; the fourth scan reads it before it writes the
/// outputs, so that the device is given `00` and never `01` again. Catches the switch that counted after
/// the inputs: the fourth scan wrote `01`, the motor's output worked out from the permission of the first
/// scan, and the second scan still read a device that was off.
#[test]
fn a_link_that_is_on_again_reads_its_inputs_before_it_writes() {
    let device = Device::new(&[1]);
    let source = program(
        "Permit AT %IX0.0 : BOOL; Motor AT %QX0.0 : BOOL; Scans : INT; Field : Comm.Link;",
        "Scans := Scans + 1; Motor := Permit;\n\
         Field(Name := 'modbus_tcp:0', Enable := Scans >= 3);",
    );
    let mut plc = start(&[ALARM, COMM, &source], &[&device], "%QX0.7");
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![1])]);
    device.gives(&[0]);
    for _ in 2..=3 {
        assert_eq!(scan(&mut plc), Ok(()));
        assert_eq!(device.take(), []);
    }
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![0])]);
}

/// Specification 42 §4 item 6: what a driver took last counts until it has taken a whole cycle's outputs
/// again. The device takes `Pump` FALSE in the first scan, which switches its link off; in the second and
/// the third the program has `Pump` TRUE. An online change then removes the block, so that the link is on,
/// and divides by zero before the outputs go out: the safe state, which names `%QX0.1` alone, gives the
/// device `02`. Catches the driver's own outputs forgotten as soon as the link is on: `03`, a pump that the
/// stop starts.
#[test]
fn a_cycle_that_fails_right_after_the_switch_on_leaves_the_device_its_outputs() {
    let device = Device::new(&[]);
    let switching = program(
        "Pump AT %QX0.0 : BOOL; Field : Comm.Link; Scans : INT;",
        "Scans := Scans + 1; Pump := Scans > 1;\n\
         Field(Name := 'modbus_tcp:0', Enable := FALSE);",
    );
    let mut plc = start(&[ALARM, COMM, &switching], &[&device], "%QX0.1");
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![0])]);
    for _ in 2..=3 {
        assert_eq!(scan(&mut plc), Ok(()));
        assert_eq!(device.take(), []);
    }
    let failing = program(
        "Pump AT %QX0.0 : BOOL; None, Share : INT;",
        "Share := 100 / None;",
    );
    plc.reload_source(&failing).expect("the change applies");
    assert_eq!(scan(&mut plc), Err(RuntimeError::DivisionByZero));
    assert_eq!(device.take(), [Read, Safe(vec![0b10])]);
}

/// Specification 34 STATE-02: a program starts only when its outputs can take every value of the safe
/// state. `%QB0` holds a byte, so the word 1 is refused at the start. Catches a computer that found out at
/// the fault, when the outputs should have become safe.
#[test]
fn a_start_refuses_a_safe_value_that_its_output_does_not_take() {
    let mut plc = TestHarness::from_source(&program("Lamps AT %QB0 : BYTE;", "Lamps := 3;"))
        .expect("the program builds");
    let safe = |value: Value| IoConfig {
        drivers: Vec::new(),
        safe_state: IoSafeState {
            outputs: vec![(IoAddress::parse("%QB0").expect("an output"), value)],
        },
    };
    let runtime = plc.runtime_mut();
    let project = std::path::Path::new(".");
    assert!(runtime
        .add_io_config(&safe(Value::Word(1)), project)
        .is_err());
    assert_eq!(
        runtime.add_io_config(&safe(Value::Byte(1)), project),
        Ok(())
    );
}

/// Specification 44 §12.2 with §13.3: an address past the changed program's images is none of its addresses, so
/// a tool's write and force there are refused. `Horn` at `%QX1.0` is on when a change removes it, and a tool then
/// writes and forces FALSE there: the device still takes `00 01`, and both are reported as refused. (`Far` makes
/// the inputs as long as the device's.) Catches a
/// tool that switches off, in the bytes that the drivers alone still have, an output that keeps its level until
/// a safe state names it.
#[test]
fn a_tool_neither_writes_nor_forces_an_output_that_a_change_removed() {
    let device = Device::new(&[0, 0]);
    let whole = program(
        "Far AT %IX1.7 : BOOL; Lamp AT %QX0.1 : BOOL; Horn AT %QX1.0 : BOOL;",
        "Horn := TRUE;",
    );
    let mut plc = start(&[&whole], &[&device], "%QX0.7");
    let debug = DebugControl::new();
    plc.runtime_mut().set_debug_control(debug.clone());
    assert_eq!(scan(&mut plc), Ok(()));
    let shorter = program(
        "Far AT %IX1.7 : BOOL; Lamp AT %QX0.1 : BOOL;",
        "Lamp := FALSE;",
    );
    plc.reload_source(&shorter).expect("the change applies");
    let _ = (device.take(), debug.drain_runtime_events());

    let horn = IoAddress::parse("%QX1.0").expect("an output");
    debug.enqueue_io_write(horn.clone(), Value::Bool(false));
    let forced = debug.try_force_io(horn, Value::Bool(false));
    assert_eq!(scan(&mut plc), Ok(()));

    assert!(forced.is_ok());
    assert_eq!(device.take(), [Read, Write(vec![0, 1])]);
    let refused = |event: &RuntimeEvent| matches!(event, RuntimeEvent::WriteRejected { .. });
    let events = debug.drain_runtime_events();
    assert_eq!(events.iter().filter(|event| refused(event)).count(), 2);
}

/// Specification 44 §12.2: the drivers' images get no shorter in an online change, the inputs neither. The device
/// gives `Gate` at `%IX1.0` TRUE in the first scan, whose block then switches its link off. One change removes
/// `Gate` and the next brings it back: the image still holds the TRUE that the device gave last. (`Far` makes the
/// outputs as long as the device's.) Catches an input
/// image cut at the first change and grown with zeros at the second: a permission that falls without the device.
#[test]
fn an_input_that_two_changes_removed_and_restored_holds_what_its_device_gave_last() {
    let device = Device::new(&[0, 1]);
    let version = |variables: &str, body: &str| {
        program(
            &format!("{variables} Far AT %QX1.7 : BOOL; Seen : BOOL; Field : Comm.Link;"),
            &format!("{body}\nField(Name := 'modbus_tcp:0', Enable := FALSE);"),
        )
    };
    let whole = version(
        "Low AT %IX0.0 : BOOL; Gate AT %IX1.0 : BOOL;",
        "Seen := Gate;",
    );
    let without = version("Low AT %IX0.0 : BOOL;", "Seen := Low;");
    let mut plc = start(&[ALARM, COMM, &whole], &[&device], "%QX0.7");
    let seen = |plc: &TestHarness| plc.runtime().read_variable("P1.Seen");
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(seen(&plc), Ok(Value::Bool(true)));

    for (sources, expected) in [
        ([ALARM, COMM, &without], false),
        ([ALARM, COMM, &whole], true),
    ] {
        plc.reload_sources(&sources).expect("the change applies");
        assert_eq!(scan(&mut plc), Ok(()));
        assert_eq!(seen(&plc), Ok(Value::Bool(expected)));
    }
}

/// Gives 1, 2 and 3 in the first three scans, and refuses the outputs of the third.
struct RefusesTheThird(u8);

impl IoDriver for RefusesTheThird {
    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
        self.0 += 1;
        inputs[0] = self.0;
        Ok(())
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        if self.0 == 3 {
            return Err(RuntimeError::IoDriver("no answer".into()));
        }
        Ok(())
    }

    fn write_safe_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
}

/// The byte at the one entry of `entries`.
fn byte(entries: &[IoSnapshotEntry]) -> Option<u8> {
    match entries {
        [IoSnapshotEntry {
            value: IoSnapshotValue::Value(Value::Byte(byte)),
            ..
        }] => Some(*byte),
        _ => None,
    }
}

/// Specification 11, "Safe state in the reads": after a cycle that failed, `io.list` and `io.read` show the last scan
/// that completed, with the safe outputs. The program copies the device's 1, 2 and 3 to its marker and its output, and
/// the device refuses the outputs of the third scan: the reads show the second scan, whose number is 1 since the first
/// has 0, with 2 at `%IB0` and at `%MB0`, and the
/// output that the device took last, 2 with the force at `%QX0.6`, with the safe value at `%QX0.7`: 194. Catches reads
/// that give the inputs and the memory of the cycle that failed as those of the scan before it, and a force that the
/// reads still mark after the safe state ended it.
#[test]
fn the_reads_after_a_failed_cycle_show_the_last_completed_scan() {
    let source = program(
        "Level AT %IB0 : BYTE; Mark AT %MB0 : BYTE; Lamps AT %QB0 : BYTE;",
        "Mark := Level; Lamps := Level;",
    );
    let mut plc = start(&[&source], &[], "%QX0.7");
    let runtime = plc.runtime_mut();
    runtime.add_io_driver("device", Box::new(RefusesTheThird(0)));
    let debug = DebugControl::new();
    runtime.set_debug_control(debug.clone());
    let forced = IoAddress::parse("%QX0.6").expect("an output");
    assert!(debug
        .try_force_io(forced.clone(), Value::Bool(true))
        .is_ok());
    for _ in 1..=2 {
        assert_eq!(scan(&mut plc), Ok(()));
    }
    let reads = debug.latest_io_snapshot().expect("a scan completed");
    assert_eq!(reads.forced, [forced]);
    let failed = scan(&mut plc);

    assert_eq!(failed, Err(RuntimeError::IoDriver("no answer".into())));
    let reads = debug.latest_io_snapshot().expect("a scan completed");
    assert_eq!((reads.scan, reads.safe_state), (Some(1), true));
    // The device keeps the forced bit, 64, of the last scan beside its 2 and the safe 128. The safe state
    // ended the force, so nothing is marked.
    assert_eq!(
        [&reads.inputs, &reads.memory, &reads.outputs].map(|entries| byte(entries)),
        [Some(2), Some(2), Some(194)]
    );
    assert!(reads.forced.is_empty(), "{:?}", reads.forced);
}

/// Releases the force at `%QX0.1` while a scan reads the inputs.
struct ReleasesInTheRead(DebugControl);

impl IoDriver for ReleasesInTheRead {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        let lamp = IoAddress::parse("%QX0.1").expect("an output");
        self.0.release_io(&lamp);
        Ok(())
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
}

/// Specification 11, "Live Values", with specification 44 §13.3: the reads mark the addresses whose forces held in the
/// scan that they show. The release comes while the scan reads its inputs, so the force holds to the end of this scan
/// and the reads mark it; the next scan has none. Catches a forced value that the reads show as the program's own.
#[test]
fn the_reads_mark_a_force_that_was_released_during_their_scan() {
    let source = program("Lamp AT %QX0.1 : BOOL;", "Lamp := FALSE;");
    let mut plc = start(&[&source], &[], "%QX0.7");
    let debug = DebugControl::new();
    let runtime = plc.runtime_mut();
    runtime.set_debug_control(debug.clone());
    runtime.add_io_driver("device", Box::new(ReleasesInTheRead(debug.clone())));
    let lamp = IoAddress::parse("%QX0.1").expect("an output");
    let forced = debug.try_force_io(lamp.clone(), Value::Bool(true));
    assert!(forced.is_ok());

    for (marked, lit) in [(vec![lamp], true), (Vec::new(), false)] {
        assert_eq!(scan(&mut plc), Ok(()));
        let reads = debug.latest_io_snapshot().expect("a scan completed");
        assert_eq!(reads.forced, marked);
        let output = reads.outputs.first().map(|entry| &entry.value);
        assert!(
            matches!(output, Some(IoSnapshotValue::Value(Value::Bool(bit))) if *bit == lit),
            "{output:?}"
        );
    }
}
