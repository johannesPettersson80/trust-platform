//! The end of a run of the program and the start of the next one in its place (specification 44
//! NX-29): the families' Stop, the drain of what they staged (NX-28), and the zeroed library area that
//! a restart gives them.

use trust_plc_abi::library::exchange::FIRST_SINCE_START;
use trust_plc_abi::library::{lifecycle, part};

use super::{FamilyFault, Invocation, LibraryCode, LibraryFault, Publication, Returned};
use crate::fault::LibraryPart;
use crate::value::Duration;

/// Watches each call of library code that the thread of the scans makes outside a cycle (NX-33).
pub trait CallWatch {
    /// A call starts.
    fn call_starts(&self);

    /// The call that started last has returned: whether its deadline had passed.
    fn call_returned(&self) -> bool;
}

/// The watch of a runtime without a supervisor: a chip's hardware watchdog resets it when a call
/// does not return.
pub struct Unwatched;

impl CallWatch for Unwatched {
    fn call_starts(&self) {}

    fn call_returned(&self) -> bool {
        false
    }
}

/// Makes `call` under `watch`: the first of its faults ([`faults_of`]).
pub(super) fn watched(
    watch: &dyn CallWatch,
    call: impl FnOnce() -> Result<Returned, LibraryFault>,
) -> Result<(), LibraryFault> {
    faults_of(watch, call).next().map_or(Ok(()), Err)
}

/// Makes `call` under `watch` and gives its faults: its own, and then the watchdog's when it returned
/// after its deadline (NX-33).
fn faults_of(
    watch: &dyn CallWatch,
    call: impl FnOnce() -> Result<Returned, LibraryFault>,
) -> impl Iterator<Item = LibraryFault> {
    watch.call_starts();
    let own = call().err();
    let late = watch.call_returned().then(LibraryFault::overdue);
    own.into_iter().chain(late)
}

impl LibraryCode {
    /// Ends the program's run at a stop or a restart, at the resource's logical time `time` and at
    /// `now_ns` on the runtime's monotonic clock, while the operations are quiesced: every family's
    /// Stop, in the order of `FAMILIES`, under `watch`, and then the drain; no operation runs after it.
    /// The library area is then zero, so that a program which an online change puts in the place of this
    /// one starts its families as at a start. A family whose operation did not return is left as it is,
    /// since the call can still reach its memory (NX-33). A run that has ended, and one that no exchange
    /// point has reached, have nothing to end.
    ///
    /// # Errors
    ///
    /// The first fault of a Stop, or the watchdog's for one that returned after its deadline, unless
    /// the program has `faulted` already; the others wait for [`Self::later_fault`].
    pub fn end_run(
        &mut self,
        now_ns: i64,
        time: Duration,
        faulted: bool,
        watch: &dyn CallWatch,
        publication: &mut dyn Publication,
    ) -> Result<(), FamilyFault> {
        if !core::mem::take(&mut self.running) {
            return Ok(());
        }
        let mut first = Ok(());
        for (index, family) in (0..).zip(&mut self.families) {
            family.ended = true;
            let Some(memory) = &mut family.memory else {
                continue;
            };
            let invocation = Invocation {
                part: part::LIFECYCLE,
                call: lifecycle::STOP,
                instance: None,
                now_ns,
                logical_ns: 0,
            };
            let stop = || memory.family().call(family.lifecycle, invocation, None);
            for fault in faults_of(watch, stop) {
                let fault = FamilyFault {
                    family: index,
                    part: LibraryPart::Lifecycle,
                    fault,
                };
                if first.is_ok() && !faulted {
                    first = Err(fault);
                } else {
                    self.later.push(fault);
                }
            }
        }
        self.publish(false, time, publication);
        self.forget_the_run();
        first
    }

    /// Makes the families ready for the run that a restart in place begins, once the last one has
    /// ended: they are as before the program's first cycle, and their operations may run again.
    /// Allocates nothing.
    pub fn start_again(&mut self) {
        self.forget_the_run();
        for family in &mut self.families {
            family.ended &= family.memory.is_none();
        }
    }

    /// Puts the families into their state before a program's first cycle: their area is zero, no
    /// operation has a reason or a deadline, and the next exchange point is the first since the start.
    fn forget_the_run(&mut self) {
        for family in &mut self.families {
            let Some(memory) = &mut family.memory else {
                continue;
            };
            memory.start_again();
            family.reasons = 0;
            family.deadline_ns = None;
        }
        self.first = FIRST_SINCE_START;
        self.turn = 0;
    }

    /// Takes the next fault of library code that came after the one that a call of this library code
    /// returned, in the order they were raised: a runtime records it as an event (NX-32).
    pub fn later_fault(&mut self) -> Option<FamilyFault> {
        (!self.later.is_empty()).then(|| self.later.remove(0))
    }
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
