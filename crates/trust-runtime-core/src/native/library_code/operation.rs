//! The operations of a program's families (specification 44 NX-27): when each is to run, its call
//! outside the scans, and the fault that the kernel holds until the next quiescing (NX-32).
//!
//! A call takes its family's memory with it and gives it back at its end, so whoever makes the call
//! needs nothing else of the program: a computer's communication worker makes it while the scan runs,
//! and nothing can reach the memory of a call that does not return (NX-33).

use trust_plc_abi::kernel::LibEntry;
use trust_plc_abi::library::{part, reason};

use super::{
    FamilyCode, FamilyFault, FamilyMemory, Invocation, LibraryCode, LibraryFault, Returned,
};
use crate::error::RuntimeError;
use crate::fault::LibraryPart;

/// A call of a family's operation that is to run, with the family's memory.
#[must_use = "the family's memory goes back to its library code when the call has ended"]
pub struct OperationCall {
    entry: LibEntry,
    /// Why the kernel calls, one bit each ([`reason`]).
    reasons: u32,
    memory: FamilyMemory,
}

impl OperationCall {
    /// The index of its family in `FAMILIES`.
    #[must_use]
    pub fn family(&self) -> u32 {
        self.memory.index()
    }

    /// Makes the call at `now_ns` on the runtime's monotonic clock.
    pub fn run(mut self, now_ns: i64) -> OperationEnd {
        let invocation = Invocation {
            part: part::OPERATION,
            call: self.reasons,
            instance: None,
            now_ns,
            logical_ns: 0,
        };
        let result = self.memory.family().call(self.entry, invocation, None);
        OperationEnd {
            memory: self.memory,
            result,
        }
    }
}

/// The end of a call of an operation: what it gave back, or the fault that ended it, and its family's
/// memory.
#[must_use = "the family's memory goes back to its library code"]
pub struct OperationEnd {
    memory: FamilyMemory,
    result: Result<Returned, LibraryFault>,
}

impl OperationEnd {
    /// The end of a call that returned after its deadline, before the supervisor declared it hung:
    /// the watchdog's fault of the operation (NX-33), or the call's own fault, which came first.
    pub fn after_its_deadline(mut self) -> Self {
        self.result = self.result.and(Err(LibraryFault::overdue()));
        self
    }
}

impl LibraryFault {
    /// The watchdog's fault of a part's call, which has no code of the module's (NX-32, NX-33).
    pub(super) fn overdue() -> Self {
        Self {
            instance: None,
            code: 0,
            error: RuntimeError::WatchdogTimeout,
        }
    }
}

impl FamilyFault {
    /// The watchdog's fault of the operation of the family `family`.
    fn overdue(family: u32) -> Self {
        Self {
            family,
            part: LibraryPart::Operation,
            fault: LibraryFault::overdue(),
        }
    }
}

impl FamilyCode {
    /// When its operation is to run, on the runtime's monotonic clock: at once with a reason, or
    /// else at its deadline.
    fn due(&self) -> Option<i64> {
        if self.ended || self.memory.is_none() {
            None
        } else if self.reasons != 0 {
            Some(i64::MIN)
        } else {
            self.deadline_ns
        }
    }
}

impl LibraryCode {
    /// When the next operation is to run, on the runtime's monotonic clock: `i64::MIN` for at once,
    /// and `None` when none is to run before the next exchange.
    #[must_use]
    pub fn next_operation_ns(&self) -> Option<i64> {
        self.families.iter().filter_map(FamilyCode::due).min()
    }

    /// The call of the next operation that is to run at `now_ns`. The families take turns, so that
    /// one that always has work left does not keep the others waiting.
    pub fn next_operation(&mut self, now_ns: i64) -> Option<OperationCall> {
        let count = self.families.len();
        let index = (0..count)
            .map(|step| (self.turn + step) % count)
            .find(|&index| self.families[index].due().is_some_and(|due| due <= now_ns))?;
        let family = &mut self.families[index];
        let mut reasons = core::mem::take(&mut family.reasons);
        if family
            .deadline_ns
            .is_some_and(|deadline| deadline <= now_ns)
        {
            reasons |= reason::DEADLINE;
        }
        self.turn = index + 1;
        Some(OperationCall {
            entry: family.operation,
            reasons,
            memory: family.memory.take()?,
        })
    }

    /// Takes back the memory of the family whose operation ended with `end`, and notes when it is to
    /// run next, or holds its fault for the next quiescing.
    pub fn operation_ended(&mut self, end: OperationEnd) {
        let index = end.memory.index();
        let Some(family) = self.families.get_mut(index as usize) else {
            return;
        };
        family.memory = Some(end.memory);
        match end.result {
            Ok(returned) => {
                family.deadline_ns = returned.deadline_ns;
                if returned.more {
                    family.reasons |= reason::MORE;
                }
            }
            Err(fault) => {
                family.ended = true;
                self.held.push(FamilyFault {
                    family: index,
                    part: LibraryPart::Operation,
                    fault,
                });
            }
        }
    }

    /// Decides the faults of the quiesced operations (NX-32), each once, at an exchange point, at a
    /// stop and before a restart: the first is the program's, unless the program has `faulted` already,
    /// and the others wait for [`Self::later_fault`]. The watchdog's fault of an operation whose call did
    /// not return comes before those that an operation ended with, since the supervisor faulted the
    /// resource for it before this quiescing ended (NX-33).
    ///
    /// # Errors
    ///
    /// The program's fault.
    pub fn decide_operations(&mut self, faulted: bool) -> Result<(), FamilyFault> {
        let mut families = (0..).zip(&mut self.families);
        let hung = families.find(|(_, family)| family.memory.is_none() && !family.ended);
        if let Some((index, family)) = hung {
            family.ended = true;
            self.held.insert(0, FamilyFault::overdue(index));
        }
        let first = (!faulted && !self.held.is_empty()).then(|| self.held.remove(0));
        self.later.append(&mut self.held);
        first.map_or(Ok(()), Err)
    }
}

/// Test support only: a part that does nothing.
#[cfg(any(test, feature = "test-support"))]
pub struct Idle;

#[cfg(any(test, feature = "test-support"))]
impl trust_plc_abi::kernel::StandIn for Idle {
    fn call(_: &mut trust_plc_abi::library::LibCx) -> u32 {
        0
    }
}

#[cfg(any(test, feature = "test-support"))]
impl LibraryCode {
    /// Test support only: the library code of a family for each of `operations`, without an instance
    /// and with the Stop `stop`, after its program's first exchange point: for the tests of the
    /// threads that run them.
    #[must_use]
    pub fn of_operations(operations: &[LibEntry], stop: LibEntry) -> Self {
        let family = |(index, &operation)| FamilyCode {
            memory: Some(FamilyMemory::without_instances(index)),
            exchange: LibEntry::standing_in::<Idle>(),
            operation,
            lifecycle: stop,
            reasons: reason::FIRST,
            deadline_ns: None,
            ended: false,
        };
        Self {
            families: (0..).zip(operations).map(family).collect(),
            running: true,
            ..Self::default()
        }
    }

    /// Test support only: the faults of operations that the next quiescing decides.
    #[must_use]
    pub fn held_faults(&self) -> &[FamilyFault] {
        &self.held
    }
}

#[cfg(test)]
#[path = "operation_tests.rs"]
mod tests;
