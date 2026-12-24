//! The operations of a program's families (specification 44 NX-27, NX-32 and NX-33), on the exchange
//! tests' program of two families. Both have one stand-in for their operation, which notes each call
//! and does what the test sets. Every expected value is worked out from the specification.

use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use trust_plc_abi::kernel::StandIn;
use trust_plc_abi::library::{LibCx, NO_INSTANCE};
use trust_plc_abi::FaultCode;

use super::*;
use crate::native::library_code::exchange::tests::{
    code_with, point, two_families, Memory, Notes, Reports, Wakes,
};
use crate::native::library_code::Unwatched;

/// What a call of an operation does.
#[derive(Clone, Copy, Default)]
struct Does {
    /// After how many nanoseconds it wants to run again.
    again_after: Option<i64>,
    more: bool,
    fault: Option<FaultCode>,
}

std::thread_local! {
    /// The calls of the operations: the family, the reasons and the monotonic clock of each.
    static CALLS: RefCell<Vec<(u32, u32, i64)>> = const { RefCell::new(Vec::new()) };
    /// What the operation of each family does.
    static DOES: RefCell<[Does; 2]> = const {
        RefCell::new([Does { again_after: None, more: false, fault: None }; 2])
    };
}

struct Operation;

impl StandIn for Operation {
    fn call(cx: &mut LibCx) -> u32 {
        assert_eq!((cx.part, cx.instance, cx.logical_ns), (2, NO_INSTANCE, 0));
        CALLS.with_borrow_mut(|calls| calls.push((cx.family, cx.call, cx.now_ns)));
        let does = DOES.with_borrow(|does| does[cx.family as usize]);
        if let Some(after) = does.again_after {
            cx.deadline_ns = cx.now_ns + after;
        }
        cx.more = u32::from(does.more);
        cx.fault.stmt = 0;
        does.fault.map_or(0, |fault| fault as u32)
    }
}

fn does(family: usize, what: Does) {
    DOES.with_borrow_mut(|does| does[family] = what);
}

/// Runs the operations that are due at `now_ns`, at most `most` calls, and gives the calls.
fn run(library: &mut LibraryCode, now_ns: i64, most: usize) -> Vec<(u32, u32, i64)> {
    for _ in 0..most {
        let Some(call) = library.next_operation(now_ns) else {
            break;
        };
        library.operation_ended(call.run(now_ns));
    }
    CALLS.with_borrow_mut(core::mem::take)
}

/// A program whose first exchange point is done, at the logical time 20, and whose operations have had
/// their first calls. Its second family gives its operation work at each exchange.
fn started() -> (Memory, LibraryCode) {
    let mut memory = Memory::new(two_families);
    let mut library = code_with::<Reports, Wakes, Operation, Idle>(&memory);
    let first = point(&mut library, &mut memory, 20, &mut Notes::default());
    assert_eq!(first, Ok(()));
    run(&mut library, 0, 2);
    (memory, library)
}

/// NX-27: no operation runs before the program's first exchange point. After it each has its first
/// call with bit 3 (8), and with bit 2 (4) where the exchange set `wake`; then only a new reason
/// calls one again. Catches an operation that runs before its blocks were read, one that never gets
/// its first call, a reason that goes to another family and one that is not taken back.
#[test]
fn an_operation_runs_after_the_first_exchange_point_and_then_with_a_reason() {
    let mut memory = Memory::new(two_families);
    let mut library = code_with::<Reports, Wakes, Operation, Idle>(&memory);
    assert_eq!(library.next_operation_ns(), None);
    assert!(library.next_operation(i64::MAX).is_none());

    let mut exchange = |library: &mut LibraryCode, time| {
        let result = point(library, &mut memory, time, &mut Notes::default());
        assert_eq!(result, Ok(()));
    };
    exchange(&mut library, 20);
    assert_eq!(library.next_operation_ns(), Some(i64::MIN), "at once");
    assert_eq!(run(&mut library, 7, 9), [(0, 8, 7), (1, 12, 7)]);
    assert_eq!(library.next_operation_ns(), None);

    exchange(&mut library, 40);
    assert_eq!(run(&mut library, 9, 9), [(1, 4, 9)]);
}

/// NX-27: an operation runs again when the deadline that it wrote last has passed, with bit 1 (2), and
/// not before. A call for another reason takes the deadline along when it has passed, and else its
/// own deadline, or none, replaces the older one. Catches a deadline that comes early or never, and
/// one that outlives a later call.
#[test]
fn an_operation_runs_again_when_its_deadline_has_passed() {
    let (mut memory, mut library) = started();
    let mut exchange = |library: &mut LibraryCode, time| {
        let result = point(library, &mut memory, time, &mut Notes::default());
        assert_eq!(result, Ok(()));
    };
    let again = |after| Does {
        again_after: after,
        ..Does::default()
    };

    does(1, again(Some(50)));
    exchange(&mut library, 40);
    assert_eq!(run(&mut library, 100, 9), [(1, 4, 100)]);
    assert_eq!(library.next_operation_ns(), Some(150));
    assert_eq!(run(&mut library, 149, 9), []);
    assert_eq!(run(&mut library, 150, 9), [(1, 2, 150)]);
    assert_eq!(library.next_operation_ns(), Some(200));

    // Woken after its deadline, it gets both reasons at once.
    exchange(&mut library, 60);
    assert_eq!(run(&mut library, 201, 9), [(1, 6, 201)]);

    // Woken before it, it gets only that one, and now it writes no deadline.
    does(1, again(None));
    exchange(&mut library, 80);
    assert_eq!(run(&mut library, 210, 9), [(1, 4, 210)]);
    assert_eq!(library.next_operation_ns(), None);
}

/// NX-27: an operation that writes `more` is called again at once with bit 5 (32), and the families
/// take turns, so that the other one's work does not wait for its end. Catches work that is left until
/// something else calls the operation, and a family that keeps the others from the network.
#[test]
fn an_operation_with_work_left_runs_again_and_lets_the_others_have_their_turn() {
    let (mut memory, mut library) = started();
    let more = Does {
        more: true,
        ..Does::default()
    };
    does(0, more);
    does(1, more);
    // Its second family's exchange wakes its operation, and the first family's gets no reason.
    let result = point(&mut library, &mut memory, 40, &mut Notes::default());
    assert_eq!(result, Ok(()));
    assert_eq!(
        run(&mut library, 50, 3),
        [(1, 4, 50), (1, 32, 50), (1, 32, 50)]
    );

    library.families[0].reasons = reason::WAKE;
    assert_eq!(
        run(&mut library, 60, 4),
        [(0, 4, 60), (1, 32, 60), (0, 32, 60), (1, 32, 60)]
    );
}

/// The division by zero of the instance 0 in the operation of the family `family`.
fn divided(family: u32) -> FamilyFault {
    FamilyFault {
        family,
        part: LibraryPart::Operation,
        fault: LibraryFault {
            instance: Some(0),
            code: FaultCode::DivisionByZero as u32,
            error: RuntimeError::DivisionByZero,
        },
    }
}

/// NX-32: a fault of an operation takes effect at the next exchange point, which then calls no
/// exchange and publishes nothing, and the kernel calls that operation no more. The other family's goes
/// on, as every operation does through a fault of the program (NX-27). Catches a program that runs on
/// without the operation that its blocks need, an exchange with the state of a faulted operation, and
/// a fault that comes a second time.
#[test]
fn a_fault_of_an_operation_ends_the_next_exchange_point() {
    let (mut memory, mut library) = started();
    let counts = memory.counts();
    let mut notes = Notes::default();
    does(
        1,
        Does {
            fault: Some(FaultCode::DivisionByZero),
            more: true,
            ..Does::default()
        },
    );
    does(
        0,
        Does {
            again_after: Some(10),
            ..Does::default()
        },
    );
    for family in &mut library.families {
        family.reasons = reason::WAKE;
    }
    assert_eq!(run(&mut library, 100, 9), [(0, 4, 100), (1, 4, 100)]);

    let result = point(&mut library, &mut memory, 40, &mut notes);

    assert_eq!(result, Err(divided(1)));
    assert_eq!(memory.counts(), counts, "no exchange");
    assert_eq!(notes.take(), Vec::<alloc::string::String>::new());
    library.families[1].reasons = reason::WAKE;
    assert_eq!(run(&mut library, 110, 9), [(0, 2, 110)]);
    assert_eq!(point(&mut library, &mut memory, 60, &mut notes), Ok(()));
}

/// NX-32: "Of several faults of operations that one quiescing holds, the first raised is the
/// program's", and the later ones wait, each once, for the runtime's events. Catches a second fault that
/// hides the root one, one that nobody hears of, and one that is told again.
#[test]
fn the_first_of_two_faults_of_operations_is_the_programs() {
    let (mut memory, mut library) = started();
    let faults = Does {
        fault: Some(FaultCode::DivisionByZero),
        ..Does::default()
    };
    does(0, faults);
    does(1, faults);
    // The second family's operation faults first.
    library.families[1].reasons = reason::WAKE;
    run(&mut library, 100, 9);
    library.families[0].reasons = reason::WAKE;
    run(&mut library, 110, 9);

    let result = point(&mut library, &mut memory, 40, &mut Notes::default());

    assert_eq!(result, Err(divided(1)));
    assert_eq!(library.later_fault(), Some(divided(0)));
    assert_eq!(library.later_fault(), None);
}

/// NX-33: a call that returned after its deadline is the watchdog's fault of the operation, with code
/// 0 and no instance, held as any fault of an operation; a fault that the call itself ended with stays
/// that fault. Catches a late call that passes for a good one.
#[test]
fn a_call_that_returned_after_its_deadline_is_a_watchdogs_fault() {
    let late = |fault| {
        let (mut memory, mut library) = started();
        does(
            1,
            Does {
                fault,
                ..Does::default()
            },
        );
        library.families[1].reasons = reason::WAKE;
        let call = library.next_operation(100).expect("a call is due");
        library.operation_ended(call.run(100).after_its_deadline());
        point(&mut library, &mut memory, 40, &mut Notes::default())
    };
    let overdue = FamilyFault {
        family: 1,
        part: LibraryPart::Operation,
        fault: LibraryFault {
            instance: None,
            code: 0,
            error: RuntimeError::WatchdogTimeout,
        },
    };
    assert_eq!(late(None), Err(overdue));
    assert_eq!(late(Some(FaultCode::DivisionByZero)), Err(divided(1)));
}

/// NX-33: at a quiescing that ended because the supervisor declared a call hung, the exchange point
/// gives the watchdog's fault of that operation, whatever fault of another one is held, and calls no
/// exchange. The end of the run then publishes what the other families hold, touches nothing of the
/// hung one's and gives its fault no second time. Catches a program that goes on without the operation,
/// and a kernel that reads the memory that the call can still reach.
#[test]
fn a_call_that_did_not_return_ends_the_exchange_point_and_keeps_its_memory() {
    let (mut memory, mut library) = started();
    let counts = memory.counts();
    let mut notes = Notes::default();
    does(
        1,
        Does {
            fault: Some(FaultCode::DivisionByZero),
            ..Does::default()
        },
    );
    library.families[1].reasons = reason::WAKE;
    run(&mut library, 100, 9);
    library.families[0].reasons = reason::WAKE;
    let hung = library.next_operation(110).expect("a call is due");
    assert_eq!(hung.family(), 0);
    let other = library.families[1].memory.as_mut().expect("its memory");
    assert!(other.family().queue.stage(0, 1, &[9]));

    let result = point(&mut library, &mut memory, 40, &mut notes);

    assert_eq!(result, Err(FamilyFault::overdue(0)));
    assert_eq!(memory.counts(), counts, "no exchange");
    assert_eq!(notes.take(), Vec::<alloc::string::String>::new());
    assert_eq!(library.later_fault(), Some(divided(1)));
    assert_eq!(library.decide_operations(true), Ok(()));
    assert_eq!(library.later_fault(), None);
    let time = crate::value::Duration::from_nanos(50);
    let ended = library.end_run(150, time, true, &Unwatched, &mut notes);
    assert_eq!(ended, Ok(()));
    assert_eq!(notes.take(), vec!["at 50", "1 Some(0) 1 [9]", "done"]);
    drop(hung);
}
