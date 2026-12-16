//! A debugger's write at a held scan of a compiled program (specification 44 §13.2): the hold
//! writes through the stop it lends to the reads, so the reads at the hold and the held statement
//! see the write, and a refused write leaves the memory as it was; and a device's loop takes
//! `debug.set` while it holds the scan, as trust-runtime does (specification 34: a board works
//! exactly like trust-runtime), and takes the steps of a diagnosis of a socket block while it holds
//! it (specification 34 PORT-05). The program is the stand-in debug body of the cycle's tests: at
//! 10 ms statement 0 counts `MAIN.COUNT` from 5 to 6, and statement 1, on line 2 of `main.st`,
//! copies the count's lowest bit to `MAIN.OUT`.

use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use serde_json::{json, Value as Json};
use trust_runtime_core::cycle::CycleHooks;
use trust_runtime_core::deployment::ControlMode;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::native::memory::{read_place, symbol_place};
use trust_runtime_core::native::reflect::Located;
use trust_runtime_core::native::KERNEL_FUNCTIONS;
use trust_runtime_core::value::{Duration, Value};

use super::super::tests::{cycle_with, image_of};
use crate::debug::expression::Names;
use crate::runner::cycle::ResourceCycle;
use crate::runner::debugger::{Boundary, StatementStart, StopPoints};
use crate::runner::diagnosis_contract_tests::{blocks_for, diagnose, refused, routed, LINK};
use crate::runner::hold::{CompiledHeld, HoldHandle, HoldPass};
use crate::runner::{DeviceLiveValues, Runner};
use crate::tests::runner_platform::TestPlatform;
use crate::tests::runner_ports::{ms, TestClock, TestLink, TestWait};

/// A hold at the statement on line 2 that writes each of `writes` to `MAIN.COUNT` through the held
/// scan, and records each write's result with the value the reads see after it.
struct WritingHold {
    writes: Vec<Value>,
    seen: RefCell<Vec<(Result<(), RuntimeError>, Value)>>,
}

impl HoldPass for WritingHold {
    fn scan_begins(&self) -> bool {
        true
    }

    fn at_statement(
        &self,
        _at: &StatementStart<'_>,
        _names: Option<&dyn Names>,
    ) -> Result<Boundary, RuntimeError> {
        Ok(Boundary::Hold)
    }

    fn hold_compiled(
        &self,
        _at: &StatementStart<'_>,
        view: &CompiledHeld<'_>,
    ) -> Result<(), RuntimeError> {
        let image = view.memory.image();
        let (index, _) = image
            .find_symbol("MAIN.COUNT")
            .expect("MAIN.COUNT has a symbol");
        let (place, type_index) = symbol_place(&image, index)?;
        for value in &self.writes {
            let written = view
                .writes
                .write_held(&Located { place, type_index }, value);
            let read = read_place(view.memory, place, type_index)?;
            self.seen.borrow_mut().push((written, read));
        }
        Ok(())
    }

    fn stop_points(&self) -> StopPoints {
        StopPoints {
            every: false,
            starts: vec![(0, (2, 1))],
        }
    }

    fn cells_free(&self) -> bool {
        true
    }
}

/// An observer that does nothing at the scan's boundaries.
struct Quiet;

impl CycleHooks for Quiet {}

#[test]
fn a_write_at_the_hold_reaches_the_held_statement_and_a_refused_one_changes_nothing() {
    // Specification 44 §13.2, worked by hand: at 0 ms, where the task is due at its start
    // (specification 10 §4.3), statement 0 counts 5 to 6 and the scan holds at statement 1. A BOOL is no USINT and is refused, and the reads at the hold still see
    // 6; 41 is written into the held scan at once and the reads see 41; when the hold ends,
    // statement 1 copies 41's lowest bit, 1, to `MAIN.OUT`. Catches a write that waits for the
    // hold's end (the reads at the hold would see 6), a write into a copy that the scan never sees
    // (`MAIN.OUT` would be 6 & 1 = 0), and a refused write that changed the count.
    let bytes = image_of(48, true);
    let hold = Rc::new(WritingHold {
        writes: vec![Value::Bool(true), Value::USInt(41)],
        seen: RefCell::new(Vec::new()),
    });
    let (mut cycle, _, _) = cycle_with(&bytes, Vec::new(), &KERNEL_FUNCTIONS);
    let pass: Rc<dyn HoldPass> = Rc::clone(&hold) as Rc<dyn HoldPass>;
    cycle.attach_hold(HoldHandle(pass));
    cycle
        .run_scan(Duration::ZERO, None, &mut Quiet)
        .expect("the scan runs");
    assert_eq!(
        *hold.seen.borrow(),
        [
            (Err(RuntimeError::TypeMismatch), Value::USInt(6)),
            (Ok(()), Value::USInt(41)),
        ]
    );
    assert_eq!(cycle.program().value("MAIN.COUNT"), Some(Value::USInt(41)));
    assert_eq!(cycle.program().value("MAIN.OUT"), Some(Value::USInt(1)));
}

/// The replies the link has sent, by their request's number.
fn reply(replies: &[Json], id: u64) -> Json {
    replies
        .iter()
        .find(|reply| reply["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("a reply to request {id}: {replies:?}"))
}

#[test]
fn a_device_loop_takes_a_write_while_it_holds_the_scan() {
    // Specification 34 (a board works exactly like trust-runtime) with specification 44 §13.2: a
    // breakpoint on line 2 holds the scan at 10 ms with the count at 6; `debug.set` of `MAIN.COUNT`
    // := 41, served by the loop during the hold at 15 ms, answers 41 written, and `resume` at 16 ms
    // releases the hold, so statement 1 copies 41's lowest bit, 1, to `MAIN.OUT`, which a read
    // between scans at 17 ms reports, before the scan at 20 ms. Catches a loop that queues the
    // write for the hold's end or refuses it (`MAIN.OUT` would be 6 & 1 = 0), and a reply sent
    // before the write was made (it would report 6).
    let bytes = image_of(48, true);
    let clock = TestClock::default();
    let link = TestLink::new(4_096, clock.clone());
    let wait = TestWait::new(clock.clone());
    let (cycle, _, _) = cycle_with(&bytes, Vec::new(), &KERNEL_FUNCTIONS);
    let platform = TestPlatform {
        debug_enabled: true,
        control_mode: ControlMode::Debug,
        ..TestPlatform::default()
    };
    let mut runner = Runner::new(
        link.clone(),
        wait.clone(),
        cycle,
        platform,
        clock.clone(),
        64,
    );
    runner.run_pass().expect("the test wait does not fail");
    link.send(&json!({
        "id": 1, "type": "breakpoints.set", "params": {"source": "main.st", "lines": [1]}
    }));
    runner.run_pass().expect("the test wait does not fail");
    let mut replies = link.take_replies();
    wait.advance_time();
    for (at, request) in [
        (
            15,
            json!({"id": 2, "type": "debug.set", "params": {"path": "MAIN.COUNT", "value": "41"}}),
        ),
        (16, json!({"id": 3, "type": "resume"})),
        (
            17,
            json!({"id": 4, "type": "debug.set", "params": {"path": "MAIN.OUT"}}),
        ),
    ] {
        let link = link.clone();
        wait.at(ms(at), move || link.send(&request));
    }
    // The breakpoint stays armed, so no pass may reach the scan at 20 ms, which would hold again.
    for _ in 0..8 {
        runner.run_pass().expect("the test wait does not fail");
        replies.extend(link.take_replies());
        if replies.iter().any(|reply| reply["id"] == 4) {
            break;
        }
    }
    assert_eq!(reply(&replies, 1)["ok"], json!(true), "{replies:?}");
    assert_eq!(
        reply(&replies, 2)["result"],
        json!({"path": "MAIN.COUNT", "type": "USINT", "value": "41", "written": true}),
        "{replies:?}"
    );
    assert_eq!(reply(&replies, 3)["ok"], json!(true), "{replies:?}");
    assert_eq!(
        reply(&replies, 4)["result"],
        json!({"path": "MAIN.OUT", "type": "USINT", "value": "1", "written": false}),
        "{replies:?}"
    );
}

#[test]
fn a_diagnosis_goes_on_while_the_loop_holds_the_scan_and_its_reply_comes_before_resume() {
    // Specification 34 PORT-05 ("A diagnosis of a socket block") with specification 44 §13.2: the
    // reply of a diagnosis is the one reply in flight, so the loop reads no request, `resume`
    // included, until it is written; a loop that holds a scan must therefore take the diagnosis's
    // steps inside the hold, or the debugger could never release the scan. By hand: a breakpoint on
    // line 1 holds the scan at 10 ms; the program's socket blocks are given at 11 ms; `comm.diagnose`
    // arrives at 12 ms, is read by the hold and begins: the route is answered in that pass, and the
    // test connection is asked and, as scripted, answered one poll later. The hold waits 5 ms
    // between two polls while a diagnosis runs (not its feed interval), so the answer is taken at
    // 17 ms, and the port's step took 17 - 12 = 5 ms. `resume` arrives at 40 ms, is read after the
    // diagnosis's reply and ends the hold. Catches a hold that never steps the diagnosis (the reply
    // is never written, `resume` never read and the hold never ends), and a reply written after
    // `resume`'s.
    let bytes = image_of(48, true);
    let clock = TestClock::default();
    let link = TestLink::new(4_096, clock.clone());
    let wait = TestWait::new(clock.clone());
    let (cycle, _, _) = cycle_with(&bytes, Vec::new(), &KERNEL_FUNCTIONS);
    let live = DeviceLiveValues::empty();
    let platform = TestPlatform {
        debug_enabled: true,
        control_mode: ControlMode::Debug,
        live_values: live.clone(),
        ..TestPlatform::default()
    };
    let mut runner = Runner::new(
        link.clone(),
        wait.clone(),
        cycle,
        platform,
        clock.clone(),
        64,
    );
    runner.run_pass().expect("the test wait does not fail");
    link.send(&json!({
        "id": 1, "type": "breakpoints.set", "params": {"source": "main.st", "lines": [1]}
    }));
    runner.run_pass().expect("the test wait does not fail");
    let mut replies = link.take_replies();
    wait.advance_time();
    wait.at(ms(11), move || {
        let _ = blocks_for(&live, [(0, routed()), (1, refused())]);
    });
    {
        let link = link.clone();
        wait.at(ms(12), move || link.send(&diagnose(2, LINK)));
    }
    {
        let link = link.clone();
        wait.at(ms(40), move || {
            link.send(&json!({"id": 3, "type": "resume"}));
        });
    }
    // The breakpoint stays armed, so the pass ends with the scan at 10 ms, released at 40 ms.
    for _ in 0..8 {
        runner.run_pass().expect("the test wait does not fail");
        replies.extend(link.take_replies());
        if replies.iter().any(|reply| reply["id"] == 3) {
            break;
        }
    }
    let order: Vec<Json> = replies.iter().map(|reply| reply["id"].clone()).collect();
    assert_eq!(order, [json!(1), json!(2), json!(3)], "{replies:?}");
    let report = reply(&replies, 2);
    assert_eq!(report["ok"], json!(true), "{replies:?}");
    let steps = &report["result"]["steps"];
    assert_eq!(
        steps[1],
        json!({"step": "route", "result": "10.0.1.7 from 10.0.1.20", "ok": true, "ms": 0}),
        "{replies:?}"
    );
    assert_eq!(steps[2]["step"], json!("port"), "{replies:?}");
    assert_eq!(steps[2]["ms"], json!(5), "{replies:?}");
    assert_eq!(reply(&replies, 3)["ok"], json!(true), "{replies:?}");
}
