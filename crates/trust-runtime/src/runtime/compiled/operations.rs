//! The library code of a compiled program on a computer, beside its cycles. The resource's
//! communication worker runs its operations under the program's watchdog, and a call that did not
//! return faults the resource for as long as its process runs (specification 44 NX-27 and NX-33). A stop
//! and a restart end the program's run (NX-29).

use trust_runtime_core::fault::{FaultSite, LibraryPart};
use trust_runtime_core::native::fault_place::{fault_site, RaisedFault};
use trust_runtime_core::native::library_code::{CallWatch, FamilyFault, Nowhere};
use trust_runtime_services::events::RuntimeEvent;
use trust_runtime_services::resource::supervisor::judge_fault;
use trust_runtime_services::runner::{Operations, ResourceCycle};

use super::{CompiledRuntime, HostCycle, PhysicalDuration};
use crate::error::RuntimeError;
use crate::metrics::HostMonotonicClock;
use crate::runtime::communication_worker::CommunicationWorker;
use crate::watchdog::FaultDecision;

/// Has `worker` run the operations of the program of `cycle`, which runs on `clock`.
///
/// # Errors
///
/// As [`CommunicationWorker::for_program`].
pub(super) fn operate(
    cycle: &mut HostCycle,
    worker: &CommunicationWorker,
    clock: HostMonotonicClock,
) -> Result<(), RuntimeError> {
    let program = cycle.program();
    if let Some(operations) = worker.for_program(&program.image(), program.code(), clock)? {
        cycle.set_operation_worker(operations);
    }
    Ok(())
}

impl CompiledRuntime {
    /// The worker that runs the operations of the program's library code.
    pub(crate) const fn communication_worker(&self) -> &CommunicationWorker {
        &self.worker
    }

    /// Has `worker` run the program's operations from its next exchange point on: a program that is
    /// loaded in place of another takes the resource's.
    ///
    /// # Errors
    ///
    /// As [`CommunicationWorker::for_program`].
    pub(crate) fn set_communication_worker(
        &mut self,
        worker: CommunicationWorker,
    ) -> Result<(), RuntimeError> {
        operate(&mut self.cycle, &worker, self.clock)?;
        self.worker = worker;
        self.supervise_operations();
        Ok(())
    }

    /// Gives the program `library`, which stands in for its library code and whose operations
    /// `operations` runs.
    #[cfg(test)]
    pub(crate) fn set_library_for_test(
        &mut self,
        library: trust_runtime_core::native::library_code::LibraryCode,
        operations: Box<dyn trust_runtime_services::runner::OperationWorker>,
    ) {
        self.cycle.set_library_for_test(library);
        self.cycle.set_operation_worker(operations);
    }

    /// Gives each call of an operation the watchdog's timeout.
    pub(super) fn supervise_operations(&self) {
        let policy = self.watchdog.policy();
        let timeout = u64::try_from(policy.timeout.as_nanos()).unwrap_or(0);
        self.worker.set_timeout(
            policy
                .enabled
                .then(|| PhysicalDuration::from_nanos(timeout)),
        );
    }

    /// Refuses a start, a restart and an online change once a call of an operation did not return:
    /// they would run library code beside it.
    ///
    /// # Errors
    ///
    /// The watchdog's fault, which the resource then keeps.
    pub(crate) fn refuse_beside_a_hung_operation(&self) -> Result<(), RuntimeError> {
        match self.worker.hung() {
            Some(_) => Err(RuntimeError::WatchdogTimeout),
            None => Ok(()),
        }
    }

    /// The place of the operation whose call did not return, once the supervisor declared it.
    pub(super) fn hung_operation_site(&self) -> Option<FaultSite> {
        Some(self.site_of(RaisedFault::Library {
            code: 0,
            part: LibraryPart::Operation,
            family: self.worker.hung()?.family,
            instance: None,
        }))
    }

    /// The place of a fault that the program raised.
    pub(super) fn site_of(&self, raised: RaisedFault) -> FaultSite {
        fault_site(&self.image.image(), raised, self.cycle.generation())
    }

    /// Quiesces the operations for a stop or a restart, and decides the faults that they ended with.
    /// The first is the program's, unless the program has faulted already: it is recorded, `decision`
    /// acts on the outputs, that of the shared rules without one ([`judge_fault`]), and it comes back as
    /// the resource reports it.
    pub(crate) fn settle_library(
        &mut self,
        decision: Option<FaultDecision>,
    ) -> Option<RuntimeError> {
        let faulted = self.faulted();
        let settled = self.cycle.operations_mut()?.settle(faulted);
        let fault = settled.err().map(|fault| {
            // It ends the flight recorder's recording (specification 48 RU-59).
            self.fault_flight();
            let site = self.site_of(fault.raised());
            let judged = judge_fault(self.watchdog.policy(), self.fault_policy, fault.fault.error);
            self.apply_fault_at(judged.error, site, decision.unwrap_or(judged.decision))
        });
        self.record_later_library_faults();
        fault
    }

    /// Ends the program's run at a stop, once the outputs are safe, and at a restart, once the program
    /// has started again: its library code, whose calls `watch` times, and then the connections of its
    /// blocks ([`Self::close_sockets`]).
    ///
    /// # Errors
    ///
    /// The first fault of a family's Stop, unless the program has faulted already.
    pub(crate) fn end_run(&mut self, watch: &dyn CallWatch) -> Result<(), RuntimeError> {
        // The S7 workers learn of the stop first, for the connections that the families' Stop closes
        // (specification 44 NX-29).
        self.s7.begin_stop();
        let faulted = self.faulted();
        let time = self.current_time;
        let ended = self.cycle.operations_mut().map_or(Ok(()), |operations| {
            operations.end_run(&self.clock, time, faulted, watch, &mut Nowhere)
        });
        let result = ended.map_err(|fault| {
            self.record_library_fault(&fault);
            fault.fault.error
        });
        self.record_later_library_faults();
        self.close_sockets();
        result
    }

    /// Records the faults of library code that came after the program's own, which change nothing else
    /// (specification 44 NX-32).
    pub(super) fn record_later_library_faults(&mut self) {
        while let Some(fault) = self
            .cycle
            .operations_mut()
            .and_then(Operations::later_fault)
        {
            self.record_library_fault(&fault);
        }
    }

    /// Whether `error`, raised at `site`, is the watchdog's fault of the operation whose call did not return.
    pub(super) fn is_hang(&self, error: &RuntimeError, site: &FaultSite) -> bool {
        *error == RuntimeError::WatchdogTimeout && self.hung_operation_site().as_ref() == Some(site)
    }

    /// Logs `fault`. That of the operation whose call did not return is the resource's, also when the
    /// program has faulted already: it is logged and counted once, whoever waits for the operation.
    fn record_library_fault(&mut self, fault: &FamilyFault) {
        let (error, site) = (&fault.fault.error, self.site_of(fault.raised()));
        if self.is_hang(error, &site) {
            if self.reported_hang.is_some() {
                return;
            }
            self.reported_hang = Some(error.clone());
            self.metrics.record_fault();
        }
        if let Some(debug) = &self.debug {
            let event = RuntimeEvent::program_fault(error, site, self.current_time);
            debug.push_runtime_event(event);
        }
    }

    /// The watchdog's fault of the operation whose call did not return, raised between two scans;
    /// `None` without one, and once the program is faulted.
    pub(crate) fn operation_hang(&mut self) -> Option<RuntimeError> {
        if self.faulted() {
            return None;
        }
        let site = self.hung_operation_site()?;
        Some(self.fault_in_cycle(RuntimeError::WatchdogTimeout, site))
    }

    /// The same fault for a restart that waited for the operation, also when the restart was the recovery
    /// from another fault. No restart runs any more, so the outputs are safe whatever the watchdog's action
    /// is (specification 44 NX-33). The fault is recorded here unless it ended a cycle or a wait before.
    pub(crate) fn abandoned_restart(&mut self) -> Option<RuntimeError> {
        let site = self.hung_operation_site()?;
        let hang = RuntimeError::WatchdogTimeout;
        let Some(reported) = self.reported_hang.clone() else {
            let decision = self.watchdog.decision().without_restart();
            return Some(self.apply_fault_at(hang, site, decision));
        };
        // It is the program's fault now, in place of the one that the restart was to recover from.
        self.cycle.latch_fault(hang.clone());
        if self.safe_state_delivered {
            return Some(reported);
        }
        let reported = self.safe_state_for(&hang);
        self.reported_hang = Some(reported.clone());
        Some(reported)
    }
}
