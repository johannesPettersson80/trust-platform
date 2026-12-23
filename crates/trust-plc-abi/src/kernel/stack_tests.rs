//! The end of a program's stack (specification 44 §8.5), on a computer's thread. The expected codes are the
//! specification's: a call that keeps clear of the end returns its own code, one that reaches it returns 14,
//! `StackOverflow`.

use super::*;
use crate::kernel::{Entry, LibEntry, LibrarySink, StandIn, WITHOUT_DEBUGGER};
use crate::library::{Buffer, LibCx, NO_INSTANCE};
use crate::{Cx, FaultRecord};
use stack::use_stack;

/// The tests' shared function, by its file: the crate depends on none, the tools' tests included.
#[path = "../../../trust-test-support/src/stack.rs"]
mod stack;

const STACK_BYTES: usize = 2 << 20;

/// `StackOverflow`'s number (Appendix A).
const REACHED: u32 = 14;

/// What `body` gives on a thread of [`STACK_BYTES`] whose end is marked.
fn on_marked_stack<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = spawn_marked("scan".into(), STACK_BYTES, body).expect("the thread starts");
    thread.join().expect("the thread's stack holds the calls")
}

/// Uses the stack down to its marked end, which lies a reserve of 128 KiB above the thread's last byte.
fn reach_the_end() {
    use_stack(STACK_BYTES - 128 * 1024);
}

#[test]
fn a_call_that_reaches_the_end_of_its_stack_ends_with_the_fault() {
    // A computer gives a program 1 MiB of the 2 MiB (NX-15). Catches a check that calls a program faulty
    // that keeps its bound, one that a deep call passes, and one that judges the next call by the last.
    let codes = on_marked_stack(|| {
        [
            watched(|| {
                use_stack(1 << 20);
                7
            }),
            watched(|| {
                reach_the_end();
                7
            }),
            watched(|| 7),
        ]
    });
    assert_eq!(codes, [7, REACHED, 7]);
}

#[test]
fn what_runs_between_two_calls_is_no_programs() {
    // Catches a program that gets the fault for what the runtime itself did on the thread before.
    let code = on_marked_stack(|| {
        reach_the_end();
        watched(|| 7)
    });
    assert_eq!(code, 7);
}

#[test]
fn a_call_inside_another_is_judged_with_it() {
    // A library's operation that a held program's stack carries (NX-33). Catches an inner call that paints
    // the end anew, so that nobody hears that the outer one had reached it.
    let codes = on_marked_stack(|| {
        let mut inner = 0;
        let outer = watched(|| {
            reach_the_end();
            inner = watched(|| 7);
            7
        });
        (inner, outer)
    });
    assert_eq!(codes, (7, REACHED));
}

#[test]
fn a_thread_without_a_mark_judges_nothing() {
    // Catches a check that reads an end that no one gave it.
    assert_eq!(watched(|| 7), 7);
}

#[test]
fn a_thread_without_a_mark_runs_a_program_on_one_that_has_it() {
    // As the first start of a program, which runs before its scan thread. Catches a start that nobody judges
    // (the first call reaches the end), and a scan thread that hands its restarts to another thread.
    use std::thread;

    let here = thread::current().id();
    let run = || {
        let code = watched(|| {
            reach_the_end();
            7
        });
        (code, thread::current().id())
    };
    let (code, ran_on) = with_marked_stack(STACK_BYTES, run).expect("the thread starts");
    assert_eq!(code, REACHED);
    assert_ne!(ran_on, here);

    let (code, ran_on, scan) = on_marked_stack(move || {
        let (code, ran_on) = with_marked_stack(STACK_BYTES, run).expect("no thread starts");
        (code, ran_on, thread::current().id())
    });
    assert_eq!((code, ran_on), (REACHED, scan));
}

#[test]
fn a_panic_on_the_programs_stack_is_the_callers() {
    // Catches a load that goes on after its initialization panicked.
    let panicked = std::panic::catch_unwind(|| {
        with_marked_stack(STACK_BYTES, || -> u32 { panic!("the initialization") })
    });
    let panic = panicked.expect_err("the panic");
    assert_eq!(panic.downcast_ref(), Some(&"the initialization"));
}

/// An entry point that writes a fault record of its own, reaches the end of its stack and returns no
/// fault.
#[cfg(target_arch = "x86_64")]
extern "sysv64" fn reaching(cx: *mut Cx) -> u32 {
    reach(cx)
}

/// As above, in the calling convention of the other targets.
#[cfg(not(target_arch = "x86_64"))]
extern "C" fn reaching(cx: *mut Cx) -> u32 {
    reach(cx)
}

#[allow(unsafe_code)]
fn reach(cx: *mut Cx) -> u32 {
    // SAFETY: `Entry::call` passes its own context, which nothing else uses before the entry returns.
    unsafe { &mut *cx }.fault.stmt = 9;
    reach_the_end();
    0
}

struct Reaching;

impl StandIn for Reaching {
    fn call(cx: &mut LibCx) -> u32 {
        cx.fault.stmt = 2;
        reach_the_end();
        0
    }
}

struct NoCalls;

impl LibrarySink for NoCalls {
    fn read(&mut self, _: u32, _: u32, _: Option<&mut [u8]>) -> u32 {
        0
    }
    fn write(&mut self, _: u32, _: u32, _: Option<&[u8]>) -> u32 {
        0
    }
    fn buffer(&mut self, _: u32, _: u32, _: Option<&mut Buffer>) -> u32 {
        0
    }
    fn buffer_read(&mut self, _: Option<Buffer>, _: u32, _: Option<&mut [u8]>) -> u32 {
        0
    }
    fn buffer_write(&mut self, _: Option<Buffer>, _: u32, _: Option<&[u8]>) -> u32 {
        0
    }
    fn stage(&mut self, _: u32, _: u32, _: Option<&[u8]>) -> u32 {
        0
    }
    fn continues(&mut self, _: u32, _: Option<&mut u32>) -> u32 {
        0
    }
    fn answer(&mut self, _: Option<&[u8]>) -> u32 {
        0
    }
}

#[test]
fn the_fault_names_no_statement_and_no_instance() {
    // The kernel finds the overflow after the call. Catches a fault that is shown at the statement, or at
    // the instance, whose number stood in the record before.
    let (code, fault) = on_marked_stack(|| {
        let mut cx = Cx::new(&WITHOUT_DEBUGGER);
        (Entry::from_fn(reaching).call(&mut cx), cx.fault)
    });
    assert_eq!((code, fault), (REACHED, FaultRecord::default()));

    let (code, fault) = on_marked_stack(|| {
        let mut cx = LibCx::new(0, 0, 0);
        let code = LibEntry::standing_in::<Reaching>().call(&mut cx, &mut NoCalls);
        (code, cx.fault)
    });
    assert_eq!((code, fault.stmt), (REACHED, NO_INSTANCE));
}
