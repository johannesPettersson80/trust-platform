//! The library code of the loop's program at a stop, at a restart and after a fault (specification 44
//! NX-29 and NX-32), as trust-runtime handles it on a computer (`runtime/compiled/operations.rs`).

use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::fault::FaultSite;
use trust_runtime_core::native::fault_place::fault_site;
use trust_runtime_core::native::library_code::{FamilyFault, Nowhere, Unwatched};
use trust_runtime_core::ports::{ControlLink, MonotonicClock, RunnerWait};
use trust_runtime_core::trace::TraceEnd;
use trust_runtime_core::watchdog::FaultDecision;

use super::{Operations, ResourceCycle, Runner, RunnerPlatform};
use crate::events::RuntimeEvent;
use crate::resource::supervisor::judge_fault;

impl<L, W, Y, P, C> Runner<L, W, Y, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    Y: ResourceCycle,
    P: RunnerPlatform,
    C: MonotonicClock + Clone,
{
    /// Quiesces the operations of the program's library code for a stop or a restart, and decides the
    /// faults that they ended with. The first is the program's, unless the program has faulted already:
    /// it is recorded, `decision` acts on the outputs, that of the shared rules without one
    /// ([`judge_fault`]), and it comes back as the resource reports it.
    pub(super) fn settle_library(
        &mut self,
        decision: Option<FaultDecision>,
    ) -> Option<RuntimeError> {
        let faulted = self.cycle.faulted();
        let settled = self.cycle.operations_mut()?.settle(faulted);
        let fault = settled.err().map(|fault| {
            // It ends the flight recorder's recording (specification 48 RU-59).
            self.end_trace(TraceEnd::Faulted);
            let site = self.library_fault_site(&fault);
            let watchdog = self.cycle.watchdog().normalized_for_runtime();
            let judged = judge_fault(watchdog, self.cycle.fault_policy(), fault.fault.error);
            self.apply_fault_at(judged.error, site, decision.unwrap_or(judged.decision))
        });
        self.record_later_library_faults();
        fault
    }

    /// Ends the run of the program's library code at a stop, once the outputs are safe.
    ///
    /// # Errors
    ///
    /// The first fault of a family's Stop, unless the program has faulted already: a failure of the
    /// stop.
    pub(super) fn end_library_run(&mut self) -> Result<(), RuntimeError> {
        let faulted = self.cycle.faulted();
        let time = self.program_time;
        let Some(operations) = self.cycle.operations_mut() else {
            return Ok(());
        };
        // The hardware watchdog resets a device whose Stop does not return (NX-33).
        let ended = operations.end_run(&self.clock, time, faulted, &Unwatched, &mut Nowhere);
        let result = ended.map_err(|fault| {
            self.record_library_fault(&fault);
            fault.fault.error
        });
        self.record_later_library_faults();
        result
    }

    /// Makes the library code of a program that has just started again ready for its new run, and ends
    /// the last run first when no stop has. A fault of a family's Stop is an event: the restart is the
    /// recovery from it.
    pub(super) fn restart_library(&mut self) {
        let _ = self.end_library_run();
        if let Some(operations) = self.cycle.operations_mut() {
            operations.start_again();
        }
    }

    /// Records the faults of library code that came after the program's own, which change nothing else.
    pub(super) fn record_later_library_faults(&mut self) {
        while let Some(fault) = self
            .cycle
            .operations_mut()
            .and_then(Operations::later_fault)
        {
            self.record_library_fault(&fault);
        }
    }

    fn record_library_fault(&self, fault: &FamilyFault) {
        let site = self.library_fault_site(fault);
        let event = RuntimeEvent::program_fault(&fault.fault.error, site, self.program_time);
        self.shell.records.push_event(event);
    }

    fn library_fault_site(&self, fault: &FamilyFault) -> FaultSite {
        self.cycle
            .variables_memory()
            .map_or(FaultSite::None, |memory| {
                fault_site(&memory.image(), fault.raised(), self.cycle.generation())
            })
    }
}
