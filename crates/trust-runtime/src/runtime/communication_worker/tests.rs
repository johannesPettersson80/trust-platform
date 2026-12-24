//! The communication worker's contract (specification 44 NX-27 and NX-33), with stand-ins for the
//! operations and the worker's own thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Weak};
use std::thread::ThreadId;

use trust_plc_abi::kernel::{Executable, LibEntry, StandIn};
use trust_plc_abi::library::{reason, LibCx};
use trust_runtime_core::native::library_code::{FamilyFault, LibraryFault};

use super::stand_ins::{gated, library, wait_until, SOON};
use super::*;

/// A worker, the program whose operations are called `names`, and what tells whether that program's
/// module is still mapped.
fn program(
    names: &[&str],
) -> (
    CommunicationWorker,
    Box<dyn OperationWorker>,
    Weak<Executable>,
) {
    let worker = CommunicationWorker::default();
    let (code, mapped) = HostCode::empty();
    let names = names.iter().map(|&name| name.into()).collect();
    let program = worker
        .serving(code, HostMonotonicClock::default(), names)
        .expect("the worker starts");
    (worker, program, mapped)
}

/// Declares the hang of the operation that runs, once the call is overdue.
fn declare(worker: &CommunicationWorker) -> HungOperation {
    let mut hung = None;
    wait_until("the call is declared hung", || {
        worker.declare_hung(Duration::from_millis(1), |operation| {
            hung = Some(operation.clone());
        })
    });
    hung.expect("the declaration names the operation")
}

/// The calls of [`Ticks`]: the reasons, the clock and the thread of each.
static TICKS: Mutex<Vec<(u32, i64, ThreadId)>> = Mutex::new(Vec::new());

/// An operation that asks for two more calls, each 1 ms after the last.
struct Ticks;

impl StandIn for Ticks {
    fn call(cx: &mut LibCx) -> u32 {
        if let Ok(mut calls) = TICKS.lock() {
            calls.push((cx.call, cx.now_ns, std::thread::current().id()));
            if calls.len() < 3 {
                cx.deadline_ns = cx.now_ns + 1_000_000;
            }
        }
        0
    }
}

/// NX-27: on a computer the operations run on the worker, one call at a time, while the scan thread,
/// here the test's, does nothing: the first call at once and each later one when its deadline has
/// passed on the clock of the program's cycle. The thread ends with its resource. Catches operations
/// that run only when a scan looks for them, and a deadline that another clock reads.
#[test]
fn an_operation_runs_between_two_exchange_points_without_the_scan() {
    let (worker, mut program, _) = program(&["ticks"]);
    program.run(library(&[LibEntry::standing_in::<Ticks>()]));
    wait_until("the operation ran three times", || {
        TICKS.lock().expect("the calls").len() == 3
    });

    let library = program.quiesce();

    let calls = TICKS.lock().expect("the calls").clone();
    let reasons: Vec<u32> = calls.iter().map(|call| call.0).collect();
    assert_eq!(reasons, [reason::FIRST, reason::DEADLINE, reason::DEADLINE]);
    assert!(calls[1].1 >= calls[0].1 + 1_000_000, "{calls:?}");
    assert!(calls[2].1 >= calls[1].1 + 1_000_000, "{calls:?}");
    assert_eq!(calls[0].2, calls[2].2, "one thread runs them");
    assert_ne!(calls[0].2, std::thread::current().id());
    assert_eq!(library.next_operation_ns(), None);

    let shared = Arc::downgrade(worker.shared());
    drop((program, worker));
    wait_until("the thread ends", || shared.upgrade().is_none());
}

gated!(Held, HELD);

/// NX-27: a quiescing waits for the call that runs and starts no other, though the operation has
/// work left, which it does after the exchange point. Catches an exchange that begins while the
/// operation still writes the family's state, and one that waits as long as there is work.
#[test]
fn a_quiescing_waits_for_the_call_that_runs_and_starts_no_other() {
    let (_worker, mut program, _) = program(&["held"]);
    program.run(library(&[LibEntry::standing_in::<Held>()]));
    HELD.wait_for_a_call();

    let (quiesced, returned) = mpsc::channel();
    let scan = std::thread::spawn(move || {
        let library = program.quiesce();
        quiesced.send(()).expect("the test waits");
        library
    });
    let early = returned.recv_timeout(Duration::from_millis(50));
    HELD.open();

    assert!(early.is_err(), "the scan waits while the call runs");
    returned.recv_timeout(SOON).expect("the call has returned");
    let library = scan.join().expect("the scan");
    assert_eq!(HELD.calls(), 1);
    assert_eq!(library.next_operation_ns(), Some(i64::MIN));
}

/// An operation that takes 20 ms.
struct Slow;

impl StandIn for Slow {
    fn call(_: &mut LibCx) -> u32 {
        std::thread::sleep(Duration::from_millis(20));
        0
    }
}

/// NX-33: a call that returns after its deadline, before the supervisor declared it hung, is the
/// watchdog's fault of the operation, which the next exchange point raises; with the watchdog
/// disabled it is none. Catches a late operation that nobody hears of.
#[test]
fn a_call_that_returns_late_is_the_watchdogs_fault() {
    let faults = |timeout| {
        let (worker, mut program, _) = program(&["slow"]);
        worker.set_timeout(timeout);
        program.run(library(&[LibEntry::standing_in::<Slow>()]));
        wait_until("the call runs", || worker.shared().lock().running.is_some());
        program.quiesce().held_faults().to_vec()
    };

    let late = faults(Some(Duration::from_millis(1)));

    let overdue = FamilyFault {
        family: 0,
        part: trust_runtime_core::fault::LibraryPart::Operation,
        fault: LibraryFault {
            instance: None,
            code: 0,
            error: RuntimeError::WatchdogTimeout,
        },
    };
    assert_eq!(late, [overdue]);
    assert_eq!(faults(None), []);
}

/// Whether [`Deep`] was called.
static DEEP: AtomicBool = AtomicBool::new(false);

/// An operation that uses the worker's stack of 2 MiB down to the 128 KiB that stay free below its end.
struct Deep;

impl StandIn for Deep {
    fn call(_: &mut LibCx) -> u32 {
        DEEP.store(true, Ordering::SeqCst);
        trust_test_support::stack::use_stack((2 << 20) - 128 * 1024);
        0
    }
}

/// NX-33: the worker checks the end of its stack after every call, so an operation that reached it is a
/// fault of its family, `StackOverflow` (14), which the next exchange point raises. Catches a worker
/// whose stack has no end that is checked.
#[test]
fn an_operation_that_reaches_the_end_of_the_workers_stack_is_a_fault() {
    let (_worker, mut program, _) = program(&["deep"]);
    program.run(library(&[LibEntry::standing_in::<Deep>()]));
    wait_until("the operation is called", || DEEP.load(Ordering::SeqCst));

    let overflow = FamilyFault {
        family: 0,
        part: trust_runtime_core::fault::LibraryPart::Operation,
        fault: LibraryFault {
            instance: None,
            code: 14,
            error: RuntimeError::StackOverflow,
        },
    };
    assert_eq!(program.quiesce().held_faults(), [overflow]);
}

gated!(Stuck, STUCK);
gated!(Other, OTHER);

/// NX-33: a call that still runs one check interval after its deadline is declared once, with its
/// name; the scan that quiesces then goes on without the family's memory; and no operation runs
/// again, also after the call returned late. Catches a call declared at its deadline, when it can
/// still return as a late one, a scan that waits for ever, a hang that the late return clears, a late
/// return that gives the program back what it gave up, with a second fault, and another family's
/// operation called beside the hung one.
#[test]
fn a_call_that_does_not_return_is_declared_and_no_operation_runs_again() {
    let (worker, mut program, _) = program(&["the first", "the other"]);
    worker.set_timeout(Some(Duration::from_millis(10)));
    program.run(library(&[
        LibEntry::standing_in::<Stuck>(),
        LibEntry::standing_in::<Other>(),
    ]));
    STUCK.wait_for_a_call();
    std::thread::sleep(Duration::from_millis(20));
    let early = worker.declare_hung(SOON, |_| {});
    assert!(!early, "its deadline has passed, the interval has not");

    let hung = declare(&worker);

    let name = SmolStr::from("the first");
    assert_eq!(hung, HungOperation { family: 0, name });
    assert!(!worker.declare_hung(Duration::ZERO, |_| {}), "only once");
    let library = program.quiesce();
    assert_eq!(library.families(), 2);
    program.run(library);

    STUCK.open();
    wait_until("the thread ends", || {
        Arc::strong_count(worker.shared()) == 1
    });
    assert_eq!(worker.hung(), Some(hung));
    assert_eq!((STUCK.calls(), OTHER.calls()), (1, 0));
    assert_eq!(program.quiesce().held_faults(), []);
}

gated!(Unreturned, UNRETURNED);

/// NX-33: the module stays mapped as long as a hung call can run its code, also when the program and
/// its resource are gone, and no longer. Catches a call that returns into unmapped memory.
#[test]
fn a_module_stays_mapped_while_a_hung_call_runs_in_it() {
    let (worker, mut program, mapped) = program(&["unreturned"]);
    worker.set_timeout(Some(Duration::from_millis(1)));
    program.run(library(&[LibEntry::standing_in::<Unreturned>()]));
    UNRETURNED.wait_for_a_call();
    declare(&worker);

    drop(program.quiesce());
    drop((program, worker));

    let while_it_runs = mapped.upgrade().is_some();
    UNRETURNED.open();
    assert!(while_it_runs);
    wait_until("the module is unmapped", || mapped.upgrade().is_none());
}

gated!(Unwatched, UNWATCHED);

/// NX-33: with the watchdog disabled a call has no deadline, so that none is declared hung. Catches a
/// disabled watchdog's timeout of 0 taken for a deadline that has passed.
#[test]
fn without_the_watchdog_no_call_is_declared() {
    let (worker, mut program, _) = program(&["unwatched"]);
    program.run(library(&[LibEntry::standing_in::<Unwatched>()]));
    UNWATCHED.wait_for_a_call();
    std::thread::sleep(Duration::from_millis(5));

    let declared = worker.declare_hung(Duration::ZERO, |_| {});

    UNWATCHED.open();
    assert!(!declared);
}

gated!(WatchedLater, WATCHED_LATER);

/// NX-33: the call that runs when the watchdog is enabled has its timeout from then on, and one that runs
/// when it is disabled has no deadline any more. Another timeout is for the calls after it. Catches a stop
/// that waits for ever for a call that began without the watchdog, and a healthy call that a shorter
/// timeout makes a hang.
#[test]
fn the_call_that_runs_follows_the_watchdog_and_not_its_timeout() {
    let (worker, mut program, _) = program(&["watched later"]);
    program.run(library(&[LibEntry::standing_in::<WatchedLater>()]));
    WATCHED_LATER.wait_for_a_call();
    let deadline = || {
        let state = worker.shared().lock();
        state.running.as_ref().and_then(|running| running.deadline)
    };

    let before = Instant::now();
    worker.set_timeout(Some(SOON));
    let enabled = deadline();
    worker.set_timeout(Some(Duration::ZERO));
    let shorter = deadline();
    worker.set_timeout(None);
    let disabled = deadline();

    WATCHED_LATER.open();
    assert!(enabled >= Some(before + SOON), "{enabled:?}");
    assert_eq!(shorter, enabled);
    assert_eq!(disabled, None);
}
