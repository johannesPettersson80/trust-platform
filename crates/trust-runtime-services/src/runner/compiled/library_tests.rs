//! The exchange point of a compiled program's cycle (specification 44 NX-26 and NX-32), its place in
//! a cycle trace and in a fault entry, with the program of `library_program`: its exchange counts up
//! `Received` of `Main.Client`, which `Main` then copies.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use serde_json::json;
use trust_plc_abi::kernel::WITHOUT_DEBUGGER;
use trust_runtime_core::cycle::CycleHooks;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::fault::{FaultSite, LibraryPart};
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::fault_place::{fault_site, RaisedFault};
use trust_runtime_core::native::library_code::{Publication, Staged};
use trust_runtime_core::native::variables::{CompiledAccessPoint, CompiledVariables};
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::trace::replay::ReplayedFault;
use trust_runtime_core::trace::{
    decode, encode, Change, ChangeKind, ChangeRef, ChangeSource, CycleFault, CycleFaultSite,
};
use trust_runtime_core::value::{Duration, Value};

use super::tests::{started, Clock, Driven, Drivers};
use super::trace_tests::{exchange, file_of, recording, reply};
use super::CompiledCycle;
use crate::runner::cycle::{ResourceCycle, RetainSource};
use crate::tests::library_program::{image, program, Module};
use crate::tests::runner_platform::TestPlatform;

type Cycle<'i> = CompiledCycle<'i, Clock, Drivers, Module>;

/// The cycle of the program in `bytes`, started, with what its drivers drove.
fn cycle(bytes: &[u8]) -> (Cycle<'_>, Rc<RefCell<Driven>>) {
    let (cycle, driven, _) = started(program(bytes, &WITHOUT_DEBUGGER), Vec::new());
    (cycle, driven)
}

/// The observer of a cycle that a trace records: each access point, each change of the library code
/// and each record it publishes, in their order. At the cycle start it writes `Main.Client.Limit`.
#[derive(Default)]
struct Events {
    seen: Vec<String>,
    limit: Option<u8>,
}

impl CycleHooks for Events {
    fn on_compiled_access(
        &mut self,
        point: CompiledAccessPoint,
        _now: Duration,
        variables: &mut dyn CompiledVariables,
    ) -> Result<(), RuntimeError> {
        self.seen.push(format!("{point:?}"));
        match self.limit.take() {
            Some(limit) => variables.write_named("Main.Client.Limit", &Value::USInt(limit)),
            None => Ok(()),
        }
    }

    fn records_changes(&self) -> bool {
        true
    }

    fn on_library_change(&mut self, change: &ChangeRef<'_>) {
        self.seen.push(match change {
            ChangeRef::VariableWrite { path, value, .. } => format!("{path} := {value:?}"),
            ChangeRef::PartWrite {
                path,
                offset,
                bytes,
                ..
            } => format!("{path} from {offset} := {bytes:?}"),
            other => panic!("no change of library code: {other:?}"),
        });
    }

    fn publication(&mut self) -> Option<&mut dyn Publication> {
        Some(self)
    }
}

impl Publication for Events {
    fn begin(&mut self, first: bool, time: Duration) {
        let which = if first { "the first" } else { "a later" };
        let ms = time.as_nanos() / 1_000_000;
        self.seen.push(format!("{which} publication at {ms} ms"));
    }

    fn record(&mut self, family: u32, record: Staged<'_>) {
        let Staged {
            instance, record, ..
        } = record;
        self.seen
            .push(format!("family {family} {instance:?}: {record:?}"));
    }

    fn end(&mut self) {
        self.seen.push("published".into());
    }
}

/// NX-26: the exchange point lies after the inputs and before the first task, so the program sees in
/// a cycle what its library code received before it: the exchange's count of 1 makes `Main.Count` 1
/// and sets `%QX0.1` (0b10) in the same scan, and that of 2 clears it. Its changes come one by one,
/// then what it staged, at the cycle's logical time. Catches an exchange after the tasks, whose
/// count the program shows one scan late (0, then 1), one before the inputs, and one that runs once
/// for the program and not once a cycle.
#[test]
fn library_code_exchanges_between_the_inputs_and_the_tasks() {
    let bytes = image();
    let (mut cycle, driven) = cycle(&bytes);
    let mut events = Events::default();

    cycle
        .run_scan(Duration::ZERO, None, &mut events)
        .expect("the scan runs");

    let first = [
        "CycleStart",
        "AfterInputs",
        "Main.Client.Received := [1]",
        "Main.Telegram from 1 := [1]",
        "the first publication at 0 ms",
        "family 0 Some(0): [1]",
        "published",
        "AfterExchange",
        "TaskStart(Some(0))",
        "TaskEnd(Some(0))",
        "BeforeOutputs",
        "LinkOutputs",
    ];
    assert_eq!(events.seen, first);

    events.seen.clear();
    cycle
        .run_scan(Duration::from_millis(10), None, &mut events)
        .expect("the scan runs");

    assert_eq!(
        events.seen[2..7],
        [
            "Main.Client.Received := [2]",
            "Main.Telegram from 1 := [2]",
            "a later publication at 10 ms",
            "family 0 Some(0): [2]",
            "published",
        ]
    );
    assert_eq!(driven.borrow().outputs, [vec![0b10], vec![0]]);
    let count = cycle.program().read_named("Main.Count");
    assert_eq!(count, Ok(Value::USInt(2)));
}

/// Specification 44 §13.3: a force holds over what library code wrote in its exchange (NX-26), so the
/// program reads the forced value. The exchange of the scan at 20 ms counts the forced `Received` of 7
/// up to 8; `Main` still reads 7, whose lowest bit sets `%QX0.1` (0b10), as the count of 1 did at 0 ms
/// and that of 2 did not at 10 ms. Catches forces that are applied before the exchange only: every tool
/// then shows 7 while the program runs on 8.
#[test]
fn a_force_holds_over_what_library_code_wrote() {
    let bytes = image();
    let (cycle, driven) = cycle(&bytes);
    let (mut runner, link, wait) = recording(cycle, TestPlatform::default());
    let force = json!({"target": "global:Main.Client.Received", "value": "7"});
    let requests = vec![
        (12, json!({"id": 2, "type": "var.force", "params": force})),
        (25, json!({"id": 3, "type": "status"})),
    ];

    let replies = exchange(&mut runner, &link, &wait, requests);

    let forced = &reply(&replies, 2)["result"];
    assert_eq!(forced, &json!({"status": "forced"}), "{replies:?}");
    assert_eq!(driven.borrow().outputs, [vec![0b10], vec![0], vec![0b10]]);
}

/// NX-32: a fault of an exchange is the program's. The cycle ends before its tasks: nothing is
/// published, no task runs and no output is driven. What the exchange wrote before it stays and is
/// recorded, and the fault's site is the family, the part and the instance. Catches a scan that
/// goes on after its library code failed, a trace that misses the cycle's last writes, and a fault
/// record that names the program's last statement.
#[test]
fn a_fault_of_an_exchange_ends_the_cycle_before_its_tasks() {
    let bytes = image();
    let (mut cycle, driven) = cycle(&bytes);
    let mut events = Events {
        limit: Some(150),
        ..Events::default()
    };

    let result = cycle.run_scan(Duration::ZERO, None, &mut events);

    assert_eq!(result, Err(RuntimeError::DivisionByZero));
    let expected = [
        "CycleStart",
        "AfterInputs",
        "Main.Client.Received := [1]",
        "Main.Telegram from 1 := [1]",
    ];
    assert_eq!(events.seen, expected);
    assert_eq!(driven.borrow().outputs, Vec::<Vec<u8>>::new());
    let value = |path| cycle.program().read_named(path);
    assert_eq!(value("Main.Client.Received"), Ok(Value::USInt(1)));
    assert_eq!(value("Main.Count"), Ok(Value::USInt(0)));
    let site = fault_site(
        &cycle.program().image(),
        cycle.raised_fault(),
        Generation(4),
    );
    let expected = FaultSite::Library {
        part: LibraryPart::Exchange,
        family: 0,
        instance: 0,
        generation: Generation(4),
    };
    assert_eq!(site, expected);
}

/// The observer of a cycle whose inputs fail before its exchange point, as ADS's may.
struct FailedInputs;

impl CycleHooks for FailedInputs {
    fn on_compiled_access(
        &mut self,
        point: CompiledAccessPoint,
        _now: Duration,
        _variables: &mut dyn CompiledVariables,
    ) -> Result<(), RuntimeError> {
        match point {
            CompiledAccessPoint::AfterInputs => Err(RuntimeError::IoDriver("no answer".into())),
            _ => Ok(()),
        }
    }
}

/// NX-32: a fault of library code is that of the cycle it ended. The next cycle, whose inputs fail
/// before its exchange point, has raised none, and neither has a program that was restarted. Catches
/// a driver's fault, or that of a method called before the first scan, which is reported at the place
/// in the library where an earlier cycle failed.
#[test]
fn a_fault_of_library_code_ends_with_its_cycle() {
    let bytes = image();
    let faulted = || {
        let (mut cycle, _) = cycle(&bytes);
        let mut events = Events {
            limit: Some(150),
            ..Events::default()
        };
        let result = cycle.run_scan(Duration::ZERO, None, &mut events);
        assert_eq!(result, Err(RuntimeError::DivisionByZero));
        let raised = cycle.raised_fault();
        assert!(matches!(raised, RaisedFault::Library { .. }), "{raised:?}");
        cycle
    };

    let mut scanned = faulted();
    let failed = scanned.run_scan(Duration::from_millis(10), None, &mut FailedInputs);
    let mut restarted = faulted();
    restarted
        .restart(RestartMode::Cold, RetainSource::Memory, Duration::ZERO)
        .expect("the program starts again");

    assert_eq!(failed, Err(RuntimeError::IoDriver("no answer".into())));
    assert_eq!(scanned.raised_fault(), RaisedFault::None);
    assert_eq!(restarted.raised_fault(), RaisedFault::None);
}

/// Specification 48 RU-60: a replay runs no library code, since what the exchanges wrote is among the
/// trace's changes, and raises the fault that one of them ended a cycle with where the runtime
/// raised it, so that the cycle runs no task. After the runtime's first cycle `Received` is 1 and
/// `Main` has copied it; the replay writes 7 as the trace would. The program's own record of the fault
/// then is the recorded one, which the next cycle ends. Catches a replay whose own exchange counts on
/// (8), one that runs the task of a cycle that had none, and a simulator that says that the fault came
/// from outside the program.
#[test]
fn a_replay_runs_no_library_code_and_raises_the_recorded_fault_before_the_tasks() {
    let bytes = image();
    let (mut cycle, _) = cycle(&bytes);
    let now = Duration::from_millis(10);
    let mut replay = |received: u8, fault: Option<&ReplayedFault>| {
        let mut events = Events::default();
        let received = Value::USInt(received);
        cycle
            .program_mut()
            .write_named("Main.Client.Received", &received)
            .expect("the change is written");
        let result = cycle.replay_scan(now, &[(0, now)], &[], fault, &mut events);
        let value = |path| cycle.program().read_named(path);
        let values = [value("Main.Client.Received"), value("Main.Count")];
        (result, events.seen, values, cycle.raised_fault())
    };

    let (result, seen, values, raised) = replay(7, None);

    assert_eq!((result, raised), (Ok(()), RaisedFault::None));
    assert_eq!(values, [Ok(Value::USInt(7)), Ok(Value::USInt(7))]);
    let expected = [
        "CycleStart",
        "AfterInputs",
        "AfterExchange",
        "TaskStart(Some(0))",
        "TaskEnd(Some(0))",
        "BeforeOutputs",
        "LinkOutputs",
    ];
    assert_eq!(seen, expected);

    let recorded = ReplayedFault {
        error: RuntimeError::DivisionByZero,
        raised: RaisedFault::Library {
            code: 1,
            part: LibraryPart::Exchange,
            family: 0,
            instance: Some(0),
        },
    };
    let (result, seen, values, raised) = replay(9, Some(&recorded));

    assert_eq!(result, Err(RuntimeError::DivisionByZero));
    assert_eq!(raised, recorded.raised);
    assert_eq!(values, [Ok(Value::USInt(9)), Ok(Value::USInt(7))]);
    assert_eq!(seen, ["CycleStart", "AfterInputs"]);
    assert_eq!(replay(9, None).3, RaisedFault::None);
}

/// Specification 48 RU-59 and C.6 and specification 11's fault entry, on a device's loop: a recording
/// keeps what the library code wrote as a link's changes, after the changes from outside, and a fault of
/// it as the last cycle's, with its family, its part and its instance and without images. Worked by
/// hand: the scan at power-on counts 1 before the recording begins; the one at 10 ms counts 2; `set`
/// of `Main.Client.Limit` to 150 at 12 ms reaches the scan at 20 ms, whose exchange counts 3 and then
/// divides by zero. Its fault entry names the same place in words. Catches changes of the library
/// code that a replay would miss, a scan's place for its fault, and a served file that lacks the
/// tables that name it, which would not be the bytes that Appendix C gives the trace.
#[test]
fn a_recording_keeps_the_library_codes_changes_and_the_fault_that_ended_its_last_cycle() {
    let bytes = image();
    let (cycle, _) = cycle(&bytes);
    let (mut runner, link, wait) = recording(cycle, TestPlatform::default());
    let limit = json!({"target": "global:Main.Client.Limit", "value": "150"});
    let requests = vec![
        (12, json!({"id": 2, "type": "set", "params": limit})),
        (25, json!({"id": 3, "type": "faults"})),
        (
            26,
            json!({"id": 4, "type": "trace.read", "params": {"trace": 1}}),
        ),
    ];

    let replies = exchange(&mut runner, &link, &wait, requests);

    assert_eq!(reply(&replies, 2)["ok"], json!(true), "{replies:?}");
    assert_eq!(
        reply(&replies, 3)["result"]["faults"][0],
        json!({"type": "fault", "error": "division by zero", "library": "Comm",
            "family": "sockets", "part": "exchange", "block": "TcpClient",
            "instance": "Main.Client", "time_ns": 20_000_000})
    );
    let state = &reply(&replies, 4)["result"];
    let ended = (&state["state"], &state["reason"], &state["cycles"]);
    assert_eq!(ended, (&json!("ended"), &json!("faulted"), &json!(2)));

    let file = file_of(&mut runner, &link, state);
    let trace = decode(&file).expect("the served file decodes").trace;
    assert!(encode(&trace) == file, "Appendix C's bytes of the trace");
    let written = |source, path: &str, value| Change {
        source,
        kind: ChangeKind::VariableWrite {
            path: path.into(),
            type_name: "USINT".into(),
            value: vec![value],
        },
    };
    let telegram = |value| Change {
        source: ChangeSource::Link,
        kind: ChangeKind::PartWrite {
            path: "Main.Telegram".into(),
            type_name: "ARRAY[0..7] OF BYTE".into(),
            offset: 1,
            bytes: vec![value],
        },
    };
    let received = "Main.Client.Received";
    let [first, last] = &trace.cycles[..] else {
        panic!("two cycles: {trace:?}");
    };
    assert_eq!(
        first.changes,
        [written(ChangeSource::Link, received, 2), telegram(2)]
    );
    assert_eq!(
        (&first.inputs[..], &first.outputs[..]),
        (&[0][..], &[0][..])
    );
    assert_eq!(first.fault, None);
    assert_eq!(
        last.changes,
        [
            written(ChangeSource::ControlLink, "Main.Client.Limit", 150),
            written(ChangeSource::Link, received, 3),
            telegram(3),
        ]
    );
    let site = CycleFaultSite::Library {
        part: LibraryPart::Exchange,
        family: 0,
        instance: 0,
    };
    assert_eq!(last.fault, Some(CycleFault { code: 1, site }));
    assert!(last.activations.is_empty(), "no task ran: {last:?}");
    assert_eq!((last.inputs.len(), last.outputs.len()), (0, 0));
}

/// §10.4: `status` counts the library area with the persistent block. The program's figure is 208 bytes, 120 of
/// them areas; its family has 24 bytes of records, a queue of 24 and the kernel's 72, another 120. Catches a
/// status that says a program needs less memory than its device keeps for it.
#[test]
fn the_status_counts_the_library_area() {
    let bytes = image();
    let (cycle, _) = cycle(&bytes);
    let memory = cycle.program_memory().expect("the cycle knows its figure");
    assert_eq!(memory.figure.persistent_block, 240);
    assert_eq!(memory.bytes(), 328);
}
