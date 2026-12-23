//! The end of a run of the program and its next start (specification 44 NX-29, NX-32 and NX-33), on
//! the exchange tests' program of two families, whose lifecycle is one stand-in that notes each call.
//! Every expected value is worked out from the specification.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use trust_plc_abi::kernel::{StandIn, LIBRARY_API};
use trust_plc_abi::library::{form, reason, LibCx, NO_INSTANCE};
use trust_plc_abi::FaultCode;

use super::*;
use crate::error::RuntimeError;
use crate::native::library_code::exchange::tests::{
    code_with, point, two_families, Memory, Notes, Reports,
};
use crate::native::library_code::operation::Idle;

/// The transition of a Stop in the context of a lifecycle call (NX-25).
const STOP: u32 = 1;

std::thread_local! {
    /// The calls of the lifecycle: the family, the transition, the monotonic clock and the logical time.
    static STOPS: RefCell<Vec<(u32, u32, i64, i64)>> = const { RefCell::new(Vec::new()) };
    /// Whether the Stop of each family ends with a division by zero of its instance.
    static FAULTS: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
}

/// A Stop that notes its call, stages an event, its family's index, and ends as [`FAULTS`] says.
struct Stop;

impl StandIn for Stop {
    fn call(cx: &mut LibCx) -> u32 {
        assert_eq!((cx.part, cx.instance), (3, NO_INSTANCE));
        STOPS.with_borrow_mut(|calls| {
            calls.push((cx.family, cx.call, cx.now_ns, cx.logical_ns));
        });
        let event = cx.family.to_ne_bytes()[0];
        let staged = (LIBRARY_API.stage)(cx, NO_INSTANCE, form::EVENT, &raw const event, 1);
        assert_eq!(staged, 0, "there is room for the record");
        cx.fault.stmt = 0;
        if FAULTS.get()[cx.family as usize] {
            FaultCode::DivisionByZero as u32
        } else {
            0
        }
    }
}

fn stops() -> Vec<(u32, u32, i64, i64)> {
    STOPS.with_borrow_mut(core::mem::take)
}

/// A program that no exchange point has reached yet, and its library code.
fn started() -> (Memory, LibraryCode) {
    let memory = Memory::new(two_families);
    let library = code_with::<Reports, Reports, Idle, Stop>(&memory);
    (memory, library)
}

/// A program after its first exchange point, at the logical time 20, whose operations wait for their
/// first call.
fn running() -> (Memory, LibraryCode) {
    let (mut memory, mut library) = started();
    let first = point(&mut library, &mut memory, 20, &mut Notes::default());
    assert_eq!(first, Ok(()));
    (memory, library)
}

/// The end of the run of a program without a fault, at the logical time 50 and at 150 on the monotonic
/// clock, under `watch`, with what it made visible.
fn end(library: &mut LibraryCode, watch: &dyn CallWatch) -> (Result<(), FamilyFault>, Vec<String>) {
    let mut notes = Notes::default();
    let ended = library.end_run(150, Duration::from_nanos(50), false, watch, &mut notes);
    (ended, notes.take())
}

/// The division by zero of the instance 0 in the Stop of the family `family`.
fn divided(family: u32) -> FamilyFault {
    FamilyFault {
        family,
        part: LibraryPart::Lifecycle,
        fault: LibraryFault {
            instance: Some(0),
            code: FaultCode::DivisionByZero as u32,
            error: RuntimeError::DivisionByZero,
        },
    }
}

/// NX-29 and NX-28: the end of a run calls every family's Stop once, in the order of `FAMILIES`, and
/// then publishes what they left, at the run's logical time. No operation runs after it, though each
/// has a reason. A second end, as the restart or the replacement of a program that has stopped, does
/// nothing. Catches a family that keeps its connections, events of the Stop that are lost, an operation
/// that opens a connection again after the Stop, and two Stops of one run.
#[test]
fn the_end_of_a_run_stops_every_family_once_and_publishes_what_it_left() {
    let (_memory, mut library) = running();
    assert_eq!(library.next_operation_ns(), Some(i64::MIN), "a reason");

    let (ended, published) = end(&mut library, &Unwatched);

    assert_eq!(ended, Ok(()));
    assert_eq!(stops(), [(0, STOP, 150, 0), (1, STOP, 150, 0)]);
    assert_eq!(published, ["at 50", "0 None 2 [0]", "1 None 2 [1]", "done"]);
    assert_eq!(library.next_operation_ns(), None);
    assert!(library.next_operation(i64::MAX).is_none());

    assert_eq!(end(&mut library, &Unwatched), (Ok(()), Vec::new()));
    assert_eq!(stops(), []);
}

/// NX-29: the end of a run leaves the library area zero, so that a program which an online change puts in
/// the place of a stopped one begins as at a start. Worked by hand: 7 in every byte of both families'
/// state, and a deadline. Catches connections that the Stop closed and that the next program takes for
/// open.
#[test]
fn the_end_of_a_run_leaves_the_library_area_zero() {
    let (_memory, mut library) = running();
    library.families[0].deadline_ns = Some(200);
    for family in &mut library.families {
        family.memory.as_mut().unwrap().family().state.fill(7);
    }

    assert_eq!(end(&mut library, &Unwatched).0, Ok(()));

    for family in &mut library.families {
        let state = family.memory.as_mut().unwrap().family().state;
        assert!(state.iter().all(|&byte| byte == 0));
        assert_eq!((family.reasons, family.deadline_ns), (0, None));
    }
    assert_eq!(library.first, FIRST_SINCE_START);
}

/// NX-29: a program that no exchange point has reached since it started gets no Stop and publishes
/// nothing. Catches the first start of a program, which restarts it, that stops what never ran, and one
/// that removes the links of the program that still shows them.
#[test]
fn a_program_that_never_exchanged_has_no_run_to_end() {
    let (_memory, mut library) = started();

    assert_eq!(end(&mut library, &Unwatched), (Ok(()), Vec::new()));

    assert_eq!(stops(), []);
}

/// NX-29: a restart begins with zeroed state also when the program has no run to end, such as one that an
/// online change put in the place of a stopped one, whose renumbering may have written into its state.
/// Worked by hand: 7 in every byte of both families' state. Catches a family that starts on what was
/// written before its start.
#[test]
fn a_program_without_a_run_starts_again_with_zeroed_state() {
    let (_memory, mut library) = started();
    for family in &mut library.families {
        family.memory.as_mut().unwrap().family().state.fill(7);
    }

    assert_eq!(end(&mut library, &Unwatched), (Ok(()), Vec::new()));
    library.start_again();

    for family in &mut library.families {
        let state = family.memory.as_mut().unwrap().family().state;
        assert!(state.iter().all(|&byte| byte == 0));
    }
}

/// NX-32: a Stop that ends with a fault does not keep the next family from its Stop, nor what was staged
/// from the drain. The first fault is the one that counts, and the other waits for the events. Catches a
/// connection that stays open because another family's Stop failed, and a second fault that nobody hears
/// of.
#[test]
fn a_fault_of_a_stop_keeps_no_other_family_from_its_stop() {
    let (_memory, mut library) = running();
    FAULTS.set([true; 2]);

    let (ended, published) = end(&mut library, &Unwatched);

    assert_eq!(ended, Err(divided(0)));
    assert_eq!(stops().len(), 2);
    assert_eq!(published.len(), 4);
    assert_eq!(library.later_fault(), Some(divided(1)));
    assert_eq!(library.later_fault(), None);
}

/// NX-32: a fault that comes after the program's own is an event and nothing else: neither one that an
/// operation held until the stop nor one of a Stop. Catches a stop of a faulted program that reports
/// the Stop's fault in place of the root one.
#[test]
fn a_fault_after_the_programs_own_is_only_an_event() {
    let (_memory, mut library) = running();
    FAULTS.set([true, false]);
    let held = FamilyFault {
        part: LibraryPart::Operation,
        ..divided(1)
    };
    library.held.push(held.clone());

    let decided = library.decide_operations(true);
    let time = Duration::from_nanos(50);
    let ended = library.end_run(150, time, true, &Unwatched, &mut Notes::default());

    assert_eq!((decided, ended), (Ok(()), Ok(())));
    assert_eq!(library.later_fault(), Some(held));
    assert_eq!(library.later_fault(), Some(divided(0)));
    assert_eq!(library.later_fault(), None);
}

/// A watch that finds every call late, with how many calls started and returned.
#[derive(Default)]
struct Late(Cell<(u32, u32)>);

impl CallWatch for Late {
    fn call_starts(&self) {
        let (started, returned) = self.0.get();
        assert_eq!(started, returned, "one call at a time");
        self.0.set((started + 1, returned));
    }

    fn call_returned(&self) -> bool {
        let (started, returned) = self.0.get();
        self.0.set((started, returned + 1));
        true
    }
}

/// NX-33: each Stop is a call that the watchdog times. One that returned after its deadline is the
/// watchdog's fault of the lifecycle, with code 0 and no instance; the fault that the call itself ended
/// with came first. Catches a Stop that nobody watches, and one that is late without a word, also behind
/// a fault of its own.
#[test]
fn a_stop_that_returned_after_its_deadline_is_a_watchdogs_fault() {
    let (_memory, mut library) = running();
    FAULTS.set([true, false]);
    let watch = Late::default();

    let (ended, _) = end(&mut library, &watch);

    assert_eq!(ended, Err(divided(0)));
    let overdue = |family| FamilyFault {
        family,
        part: LibraryPart::Lifecycle,
        fault: LibraryFault {
            instance: None,
            code: 0,
            error: RuntimeError::WatchdogTimeout,
        },
    };
    assert_eq!(library.later_fault(), Some(overdue(0)));
    assert_eq!(library.later_fault(), Some(overdue(1)));
    assert_eq!(library.later_fault(), None);
    assert_eq!(watch.0.get(), (2, 2));
}

/// NX-29 with NX-26 and NX-27: after a restart the families start as after the program's first start: the
/// state is zero, the next exchange point is the first, with bit 0 (which the stand-in stages), each
/// operation has its first call again, also one that a fault had ended, and a deadline of the last run
/// calls none. Catches a restarted program that goes on with connections of the last run, one whose links
/// the tools do not show, one whose operations never run again, and a deadline that outlives its run.
#[test]
fn a_restarted_program_gets_its_library_code_as_at_its_first_start() {
    let (mut memory, mut library) = running();
    library.families[0].deadline_ns = Some(200);
    library.families[1].ended = true;
    for family in &mut library.families {
        family.memory.as_mut().unwrap().family().state.fill(7);
    }
    assert_eq!(end(&mut library, &Unwatched).0, Ok(()));

    library.start_again();

    for family in &mut library.families {
        let state = family.memory.as_mut().unwrap().family().state;
        assert!(state.iter().all(|&byte| byte == 0));
    }
    assert_eq!(library.next_operation_ns(), None, "before the exchange");
    let mut notes = Notes::default();
    let first = point(&mut library, &mut memory, 60, &mut notes);
    assert_eq!(first, Ok(()));
    let published = notes.take();
    assert_eq!(published[0], "at 60, the first");
    assert_eq!(published[2], "0 Some(0) 1 [1]");
    for family in &library.families {
        let first_call = (reason::FIRST, None, false);
        let next = (family.reasons, family.deadline_ns, family.ended);
        assert_eq!(next, first_call);
    }
    assert_eq!(end(&mut library, &Unwatched).0, Ok(()));
    assert_eq!(stops().len(), 4, "this run ends too");
}

/// NX-33: the kernel reads and changes nothing that a call which did not return can still reach, so the
/// end of the run stops only the other families, and a new start gives that family nothing back. Catches a
/// Stop of a family whose memory the kernel no longer has.
#[test]
fn a_family_whose_operation_did_not_return_is_left_alone() {
    let (_memory, mut library) = running();
    let hung = library.next_operation(110).expect("a call is due");
    assert_eq!(hung.family(), 0);
    let decided = library.decide_operations(false);
    let decided = decided.map_err(|fault| fault.fault.error);
    assert_eq!(decided, Err(RuntimeError::WatchdogTimeout));

    let (ended, published) = end(&mut library, &Unwatched);
    library.start_again();

    assert_eq!(ended, Ok(()));
    assert_eq!(stops(), [(1, STOP, 150, 0)]);
    assert_eq!(published, ["at 50", "1 None 2 [1]", "done"]);
    assert!(library.families[0].memory.is_none());
    drop(hung);
}
