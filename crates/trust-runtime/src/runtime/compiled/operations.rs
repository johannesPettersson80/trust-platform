//! The operations of a compiled program's library code on a computer (specification 44 NX-27 and
//! NX-33): the resource's communication worker runs them under the program's watchdog, and a call
//! that did not return faults the resource for as long as its process runs.

use trust_runtime_core::fault::{FaultSite, LibraryPart};
use trust_runtime_core::native::fault_place::{fault_site, RaisedFault};
use trust_runtime_services::runner::ResourceCycle;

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

    /// Has `operations`, which stand in for those of library code, run beside this program.
    #[cfg(test)]
    pub(crate) fn set_operations_for_test(
        &mut self,
        operations: Box<dyn trust_runtime_services::runner::OperationWorker>,
    ) {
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
        let raised = RaisedFault::Library {
            code: 0,
            part: LibraryPart::Operation,
            family: self.worker.hung()?.family,
            instance: None,
        };
        let generation = self.cycle.generation();
        Some(fault_site(&self.image.image(), raised, generation))
    }

    /// The watchdog's fault of the operation whose call did not return, raised between two scans;
    /// `None` without one, and once the program is faulted.
    pub(crate) fn operation_hang(&mut self) -> Option<RuntimeError> {
        if self.faulted() {
            return None;
        }
        let site = self.hung_operation_site()?;
        let decision = FaultDecision::from_fault_policy(self.fault_policy);
        Some(self.apply_fault_at(RuntimeError::WatchdogTimeout, site, decision))
    }
}
