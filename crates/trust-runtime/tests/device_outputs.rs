//! What the devices of `io.toml` hold when the program leaves them alone: behind a link that it
//! switched off (specification 42, §4 item 6), and at addresses that an online change removed
//! (specification 44 §12.2).
//!
//! The tests build programs, so they need the toolchain of specification 44 §4.6 at
//! `TRUST_TOOLCHAIN`.

use std::sync::{Arc, Mutex};

use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::io::{IoAddress, IoDriver, IoSafeState};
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
    inputs: Vec<u8>,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Device {
    fn new(inputs: &[u8]) -> Self {
        Self {
            inputs: inputs.to_vec(),
            asked: Arc::default(),
        }
    }

    fn note(&self, image: usize, asked: Asked) -> Result<(), RuntimeError> {
        self.asked.lock().expect("the log").push(asked);
        if image < self.inputs.len() {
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
        inputs[..self.inputs.len()].copy_from_slice(&self.inputs);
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
    // The runtime reads the inputs of the second scan before it looks at the block.
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read]);
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), []);

    let without = program("Lamp AT %QX0.0 : BOOL;", "Lamp := FALSE;");
    plc.reload_source(&without).expect("the change applies");
    // The link is on from the point after the inputs on.
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Write(vec![0])]);
    assert_eq!(scan(&mut plc), Ok(()));
    assert_eq!(device.take(), [Read, Write(vec![0])]);
}
