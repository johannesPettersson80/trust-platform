//! The operations of a program's library code beside the program (specification 44 NX-27 and NX-33),
//! with the program of `library_program`: a device's loop runs them between the scans and while the
//! debugger holds one, and a computer's worker gets them between the exchange points.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::json;
use trust_plc_abi::kernel::WITHOUT_DEBUGGER;
use trust_plc_abi::library::reason::{DEADLINE, FIRST, MORE};
use trust_runtime_core::cycle::{CycleHooks, CyclePhase};
use trust_runtime_core::deployment::ControlMode;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_image::FlatImages;
use trust_runtime_core::native::library_code::LibraryCode;
use trust_runtime_core::native::variables::{CompiledAccessPoint, CompiledVariables};
use trust_runtime_core::native::KERNEL_FUNCTIONS;
use trust_runtime_core::ports::MonotonicInstant;
use trust_runtime_core::value::{Duration, Value};

use super::tests::{started, Clock, Driven, Drivers};
use super::CompiledCycle;
use crate::runner::cycle::ResourceCycle;
use crate::runner::{OperationWorker, Runner};
use crate::tests::library_program::{image, program, Module, ASKS, OPERATED};
use crate::tests::runner_platform::TestPlatform;
use crate::tests::runner_ports::{ms, TestClock, TestLink, TestWait};

/// The cycle of the program of `library_program`.
pub(super) type Cycle<'i> = CompiledCycle<'i, Clock, Drivers, Module>;

pub(super) type Loop<'i> = Runner<TestLink, TestWait, Cycle<'i>, TestPlatform, TestClock>;

/// The loop of the program in `bytes`, whose debugger it can use, before its first pass, on a clock
/// that goes on while the loop waits.
fn device(bytes: &[u8]) -> (Loop<'_>, TestLink, TestWait, Rc<RefCell<Driven>>) {
    let (cycle, driven, _) = started(program(bytes, &KERNEL_FUNCTIONS), Vec::new());
    let (runner, link, wait) = device_of(cycle);
    (runner, link, wait, driven)
}

/// The loop of `cycle`, as [`device`] gives it.
pub(super) fn device_of(cycle: Cycle<'_>) -> (Loop<'_>, TestLink, TestWait) {
    let clock = TestClock::default();
    let link = TestLink::new(4_096, clock.clone());
    let wait = TestWait::new(clock.clone());
    wait.advance_time();
    let platform = TestPlatform {
        debug_enabled: true,
        control_mode: ControlMode::Debug,
        ..TestPlatform::default()
    };
    let runner = Runner::new(link.clone(), wait.clone(), cycle, platform, clock, 64);
    (runner, link, wait)
}

fn passes(runner: &mut Loop<'_>, count: usize) {
    for _ in 0..count {
        runner.run_pass().expect("the test wait does not fail");
    }
}

/// The calls of the operation so far: the reasons and the milliseconds of each.
pub(super) fn operated() -> Vec<(u32, i64)> {
    OPERATED.with_borrow(|calls| {
        calls
            .iter()
            .map(|&(reasons, at)| (reasons, at / 1_000_000))
            .collect()
    })
}

pub(super) const AGAIN_AFTER_4_MS: (Option<i64>, bool) = (Some(4_000_000), false);

/// NX-27: on a device the loop runs an operation between the scans, for the first time after the
/// program's first exchange point and then when its deadline has passed, for which the loop's wait
/// ends. Worked by hand: the scan at power-on and the one at 10 ms, and an operation that is to run 4 ms
/// after each of its calls. Catches an operation that waits for the next scan, whose peer would get its
/// answer up to a cycle late, and one that a scan calls without a reason.
#[test]
fn a_devices_loop_runs_an_operation_between_the_scans_at_its_deadline() {
    let bytes = image();
    let (mut runner, _, wait, driven) = device(&bytes);
    ASKS.set(AGAIN_AFTER_4_MS);

    passes(&mut runner, 5);

    let calls = [(FIRST, 0), (DEADLINE, 4), (DEADLINE, 8), (DEADLINE, 12)];
    assert_eq!(operated(), calls);
    assert_eq!(wait.take_deadlines(), [4, 8, 10, 12, 16].map(ms));
    assert_eq!(driven.borrow().outputs.len(), 2);
}

/// NX-27 with specification 34 PORT-05: an operation that always has work left runs again at once, one
/// call in a pass for each of the program's families, and the loop's other work goes on beside it. Catches
/// a loop that stays with the operation until it has none left, so that the control link gets no answer
/// and the hardware watchdog resets the device.
#[test]
fn an_operation_with_work_left_does_not_keep_the_loop() {
    let bytes = image();
    let (mut runner, link, wait, _) = device(&bytes);
    ASKS.set((None, true));

    passes(&mut runner, 2);
    link.send(&json!({"id": 1, "type": "status"}));
    passes(&mut runner, 1);

    assert_eq!(operated(), [(FIRST, 0), (MORE, 0), (MORE, 0)]);
    assert_eq!(wait.take_deadlines(), [0, 0, 0].map(ms));
    assert_eq!(link.take_replies()[0]["ok"], json!(true));
}

/// NX-27: an operation runs "through the debugger's hold". Worked by hand: the breakpoint on the
/// program's one statement holds the scan at 20 ms until `resume` at 30 ms; at 29 ms the operation has run
/// at 20, 24 and 28 ms too, and the held scan has not driven its outputs. Catches a loop that leaves the
/// operations while its scan is held, so that every connection of a program at a breakpoint is lost.
#[test]
fn the_operations_run_on_while_the_debugger_holds_a_scan() {
    let bytes = image();
    let (mut runner, link, wait, driven) = device(&bytes);
    ASKS.set(AGAIN_AFTER_4_MS);
    let request = |at, request: serde_json::Value| {
        let link = link.clone();
        wait.at(ms(at), move || link.send(&request));
    };
    let lines = json!({"source": "main.st", "lines": [0]});
    request(
        12,
        json!({"id": 1, "type": "breakpoints.set", "params": lines}),
    );
    let seen = Rc::new(RefCell::new(None));
    let (at_29, outputs) = (Rc::clone(&seen), Rc::clone(&driven));
    wait.at(ms(29), move || {
        *at_29.borrow_mut() = Some((operated(), outputs.borrow().outputs.len()));
    });
    request(30, json!({"id": 2, "type": "resume"}));

    while seen.borrow().is_none() {
        passes(&mut runner, 1);
    }

    let calls = [0, 4, 8, 12, 16, 20, 24, 28];
    let calls = calls.map(|at| (if at == 0 { FIRST } else { DEADLINE }, at));
    assert_eq!(seen.take(), Some((calls.to_vec(), 2)));
    let replies = link.take_replies();
    assert!(
        replies.iter().all(|reply| reply["ok"] == json!(true)),
        "{replies:?}"
    );
    assert_eq!((replies.len(), driven.borrow().outputs.len()), (2, 3));
}

/// The observer of a cycle that nobody watches.
struct Unobserved;

impl CycleHooks for Unobserved {}

/// A computer's worker that runs nothing: it notes what the cycle asks of it, and keeps the library
/// code meanwhile.
#[derive(Default)]
pub(super) struct Worker {
    pub(super) asked: Arc<Mutex<Vec<&'static str>>>,
    hung: Arc<AtomicBool>,
    library: LibraryCode,
}

impl OperationWorker for Worker {
    fn run(&mut self, library: LibraryCode) {
        self.asked.lock().unwrap().push("run");
        assert_eq!(library.families(), 1, "it gets the program's library code");
        self.library = library;
    }

    fn quiesce(&mut self) -> LibraryCode {
        self.asked.lock().unwrap().push("quiesce");
        core::mem::take(&mut self.library)
    }

    fn is_hung(&self) -> bool {
        self.hung.load(Ordering::Relaxed)
    }
}

/// NX-27 and NX-32: a computer's worker runs the operations from the end of an exchange point to the
/// next one, for which it is quiesced, also after an exchange that ended with a fault, and until the
/// program goes. The loop runs none of them. Worked by hand: `Limit` above 100 makes the third exchange
/// divide by zero. Catches an exchange beside a running operation, both writing the family's state,
/// connections that a fault of the program ends, and an operation that runs on for a program that another
/// one has replaced.
#[test]
fn a_worker_runs_the_operations_between_the_exchange_points() {
    let bytes = image();
    let (mut cycle, _, _) = started(program(&bytes, &WITHOUT_DEBUGGER), Vec::new());
    let worker = Worker::default();
    let asked = Arc::clone(&worker.asked);
    let asked = move || core::mem::take(&mut *asked.lock().unwrap());
    cycle.set_operation_worker(Box::new(worker));
    let mut scan = |ms, limit| {
        let limit = Value::USInt(limit);
        let program = cycle.program_mut();
        let written = program.write_named("Main.Client.Limit", &limit);
        assert_eq!(written, Ok(()));
        let result = cycle.run_scan(Duration::from_millis(ms), None, &mut Unobserved);
        let operations = cycle.operations().expect("the program's operations");
        operations.run_due(&TestClock::default());
        assert_eq!((operations.next_due(), operated()), (None, vec![]));
        result
    };

    assert_eq!((scan(0, 0), asked()), (Ok(()), vec!["run"]));
    assert_eq!((scan(10, 0), asked()), (Ok(()), vec!["quiesce", "run"]));
    let faulted = Err(RuntimeError::DivisionByZero);
    assert_eq!((scan(20, 150), asked()), (faulted, vec!["quiesce", "run"]));

    drop(cycle);
    assert_eq!(asked(), ["quiesce"]);
}

/// The observer of a scan during whose phase `at` it `happens` that no device may take its values, and which
/// notes whether the scan gave its values to the links, as a computer's observer does before the outputs.
struct EndsAt<F> {
    at: CyclePhase,
    happens: F,
    linked: bool,
}

impl<F: FnMut()> CycleHooks for EndsAt<F> {
    fn on_compiled_phase(
        &mut self,
        phase: CyclePhase,
        _: Duration,
        _: &FlatImages,
    ) -> Result<(), RuntimeError> {
        if phase == self.at {
            (self.happens)();
        }
        Ok(())
    }

    fn on_compiled_access(
        &mut self,
        point: CompiledAccessPoint,
        _: Duration,
        _: &mut dyn CompiledVariables,
    ) -> Result<(), RuntimeError> {
        self.linked |= point == CompiledAccessPoint::LinkOutputs;
        Ok(())
    }
}

/// NX-33: once the supervisor has declared a call of an operation hung, no output image is committed. The
/// scan that runs then ends with the watchdog's fault: for a hang declared while its task runs, or after
/// the check that follows its tasks, before its values reach a link, and for one declared after all its
/// other work before it drives its outputs. Catches a machine that goes on with outputs computed without
/// its communication, a message or a tag that carries the values of a failed scan, and outputs driven after
/// the resource was faulted.
#[test]
fn no_output_is_committed_once_an_operation_hangs() {
    let bytes = image();
    let declared = [
        (CyclePhase::TaskStart(0), false),
        (CyclePhase::BeforeOutputSample, false),
        (CyclePhase::AfterOutputSample, true),
    ];
    for (at, linked) in declared {
        let (mut cycle, driven, _) = started(program(&bytes, &WITHOUT_DEBUGGER), Vec::new());
        let worker = Worker::default();
        let hung = Arc::clone(&worker.hung);
        cycle.set_operation_worker(Box::new(worker));
        let first = cycle.run_scan(Duration::ZERO, None, &mut Unobserved);
        assert_eq!(first, Ok(()));

        let mut hangs = EndsAt {
            at,
            happens: || hung.store(true, Ordering::Relaxed),
            linked: false,
        };
        let second = cycle.run_scan(Duration::from_millis(10), None, &mut hangs);

        assert_eq!(second, Err(RuntimeError::WatchdogTimeout), "{at:?}");
        assert_eq!(hangs.linked, linked, "{at:?}");
        assert!(hung.load(Ordering::Relaxed), "{at:?}");
        assert_eq!(driven.borrow().outputs.len(), 1, "{at:?}");
    }
}

/// Specification 11 §6.6: a scan whose deadline passes gives its values to no device after it, also when the
/// time went into its work after its tasks, such as saving the retained values. Its deadline is at 4 ms here,
/// and the clock goes to 5 ms in the phase named. Catches a tag or a command that the scan of a program about
/// to fault hands to a link, and outputs that it drives after the links took theirs.
#[test]
fn a_scan_whose_deadline_passes_after_its_tasks_commands_no_device() {
    let bytes = image();
    let passes = [
        (CyclePhase::BeforeOutputSample, false),
        (CyclePhase::AfterOutputSample, true),
    ];
    for (at, linked) in passes {
        let (mut cycle, driven, time) = started(program(&bytes, &WITHOUT_DEBUGGER), Vec::new());
        let mut late = EndsAt {
            at,
            happens: || time.set(5_000),
            linked: false,
        };
        let deadline = MonotonicInstant::from_micros(4_000);

        let scan = cycle.run_scan(Duration::ZERO, Some(deadline), &mut late);

        assert_eq!(scan, Err(RuntimeError::ExecutionTimeout), "{at:?}");
        assert_eq!(late.linked, linked, "{at:?}");
        assert!(driven.borrow().outputs.is_empty(), "{at:?}");
    }
}
