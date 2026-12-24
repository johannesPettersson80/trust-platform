//! What makes a program's outputs safe when it halts (specification 11 section 6.6): the safe state that
//! a fault's policy asks for, and the one of a program that nothing starts again by itself.

use smol_str::SmolStr;
use trust_runtime_core::fault::FaultSite;
use trust_runtime_services::resource::supervisor::judge_fault;
use trust_runtime_services::runner::ResourceCycle;

use super::{observer, CompiledRuntime, FaultDecision, RuntimeError, RuntimeEvent};
use crate::io::IoAddress;
use crate::value::Value;
use crate::watchdog::{FaultAction, FaultPolicy};

impl CompiledRuntime {
    /// Latches `error`, applies `decision`'s output action and records the fault.
    pub(super) fn apply_fault(
        &mut self,
        error: RuntimeError,
        decision: FaultDecision,
    ) -> RuntimeError {
        self.apply_fault_at(error, FaultSite::None, decision)
    }

    /// Where the program raised the fault that ended its last scan or call (specification 34 MEM-05).
    pub(super) fn program_fault_site(&self) -> FaultSite {
        self.site_of(self.cycle.raised_fault())
    }

    /// [`Self::apply_fault`] for a fault that the program raised at `site`, which the fault's
    /// event keeps (specification 11, the fault entry).
    pub(super) fn apply_fault_at(
        &mut self,
        error: RuntimeError,
        site: FaultSite,
        decision: FaultDecision,
    ) -> RuntimeError {
        let hang = self.is_hang(&error, &site);
        let reported = self.latch_fault(&error, decision);
        if hang {
            self.reported_hang = Some(reported.clone());
        }
        if let Some(debug) = &self.debug {
            debug.push_runtime_event(RuntimeEvent::program_fault(&error, site, self.current_time));
        }
        reported
    }

    /// Reports a physical watchdog expiration through the common fault path.
    pub fn watchdog_timeout(&mut self) -> RuntimeError {
        self.apply_fault(RuntimeError::WatchdogTimeout, self.watchdog.decision())
    }

    /// Reports a panic of the scan thread, which follows the fault policy as every other fault does, without
    /// an automatic restart (specification 11 §6.6).
    pub fn resource_panic(&mut self, message: impl Into<SmolStr>) -> RuntimeError {
        self.fault_in_cycle(RuntimeError::ResourcePanic(message.into()), FaultSite::None)
    }

    /// Reports a simulation fault with the fault policy.
    pub fn simulation_fault(&mut self, message: impl Into<SmolStr>) -> RuntimeError {
        self.apply_fault(
            RuntimeError::SimulationFault(message.into()),
            FaultDecision::from_fault_policy(self.fault_policy),
        )
    }

    /// Latches the `error` of the scan that the program ran last, or of what ran in its place, raised at
    /// `site`, and gives the error to report. The shared rules judge it once ([`judge_fault`]), so an expired
    /// deadline follows the watchdog's action alone, whatever the fault policy is.
    pub(crate) fn fault_in_cycle(&mut self, error: RuntimeError, site: FaultSite) -> RuntimeError {
        let fault = judge_fault(self.watchdog.policy(), self.fault_policy, error);
        self.apply_fault_at(fault.error, site, fault.decision)
    }

    /// The error to report for the `error` that ended a cycle, and whether an automatic restart follows. The
    /// scan latched its fault already; that of an overrun or of a step of the simulation, which no scan saw,
    /// is latched here. What follows was decided with its outputs when it was latched, so that a policy
    /// that a command has changed since is for later faults.
    pub(crate) fn follow_fault(&mut self, error: RuntimeError) -> (RuntimeError, bool) {
        let reported = if self.faulted() {
            error
        } else {
            self.fault_in_cycle(error, FaultSite::None)
        };
        (reported, self.restarts_after_fault)
    }

    /// Drives the safe outputs of `[[io.safe_state]]`: each safe value into the output image, and
    /// every driver from it (specification 34 STATE-02).
    ///
    /// # Errors
    ///
    /// The first failure among the drivers.
    pub fn apply_io_safe_state(&mut self) -> Result<(), RuntimeError> {
        if let Some(debug) = &self.debug {
            debug.clear_runtime_mutations();
        }
        let result = self.cycle.apply_safe_outputs();
        // The safe image has no identify bit. Identify goes on (specification 11, "Identify"): the
        // waits of a stopped or faulted resource tick it, and an output with a safe value keeps it.
        self.note_safe_state_delivered();
        let outputs = result?;
        self.publish_safe_state(outputs);
        Ok(())
    }

    /// The safe state drove `outputs`: Live Values and `io.read` answer with the outputs as
    /// driven, marked as the safe state, with the last completed scan's number, and the event records
    /// them (specification 11, "Safe state in the reads"). A safe state without outputs drove nothing.
    fn publish_safe_state(&mut self, outputs: Vec<(IoAddress, Value)>) {
        if outputs.is_empty() {
            return;
        }
        let Some(debug) = self.debug.clone() else {
            return;
        };
        // Before a scan has completed the reads have no snapshot, and the safe state makes none.
        if let Some(last) = debug.latest_io_snapshot() {
            debug.push_io_snapshot(observer::safe_state_snapshot(
                last,
                &self.bindings,
                &self.binding_names,
                self.cycle.images(),
                &debug,
            ));
        }
        debug.push_runtime_event(RuntimeEvent::SafeStateApplied {
            outputs: outputs
                .into_iter()
                .map(|(address, value)| (address, smol_str::format_smolstr!("{value:?}")))
                .collect(),
            time: self.current_time,
        });
    }

    /// Drives the safe outputs for the fault `error`, and gives the error to report: `error`, or that and
    /// the failure of the safe outputs.
    pub(super) fn safe_state_for(&mut self, error: &RuntimeError) -> RuntimeError {
        let Err(safe_error) = self.apply_io_safe_state() else {
            return error.clone();
        };
        let (root, safe_error) = (error.to_string(), safe_error.to_string());
        if let Some(debug) = &self.debug {
            debug.push_runtime_event(RuntimeEvent::SafeStateFailed {
                root: root.clone(),
                error: safe_error.clone(),
                time: self.current_time,
            });
        }
        RuntimeError::SafeStateFailed {
            root: root.into(),
            error: safe_error.into(),
        }
    }

    /// Latches and counts the fault `error`, applies `decision`'s output action and gives the error to
    /// report. The caller logs it.
    pub(super) fn latch_fault(
        &mut self,
        error: &RuntimeError,
        decision: FaultDecision,
    ) -> RuntimeError {
        if let Some(debug) = &self.debug {
            debug.clear_runtime_mutations();
        }
        self.cycle.latch_fault(error.clone());
        self.clients_stopped();
        self.restarts_after_fault = decision.action == FaultAction::Restart;
        let reported = if decision.apply_safe_state {
            self.safe_state_for(error)
        } else {
            error.clone()
        };
        self.metrics.record_fault();
        reported
    }

    /// Applies the watchdog's action to the program that a restart has started, a library's Stop of which
    /// returned only after the supervisor had declared the scan thread hung (specification 44 NX-33), and
    /// gives the error to report. The restart has logged the fault with its family ([`Self::end_run`]).
    pub(crate) fn halted_by_a_late_stop(&mut self) -> RuntimeError {
        self.latch_fault(&RuntimeError::WatchdogTimeout, self.watchdog.decision())
    }

    /// Makes the outputs of a faulted program safe, whose automatic restarts are spent, as `limit` says,
    /// and gives the error to report.
    pub(crate) fn restarts_are_spent(&mut self, limit: &RuntimeError) -> RuntimeError {
        self.safe_state_for(limit)
    }

    /// Counts the watchdog's fault of a library's Stop that the restart it ran in recovered from, which the
    /// restart has logged ([`Self::end_run`]).
    pub(crate) fn count_a_late_stop(&self) {
        self.metrics.record_fault();
    }

    /// Records the fault `error` of a program that it halts for good, such as that of a restart that failed,
    /// and gives the error to report. The shared rules judge it, and the outputs are safe after an
    /// `automatic` restart, as nothing tries it again.
    pub(crate) fn halts_with(&mut self, error: RuntimeError, automatic: bool) -> RuntimeError {
        let policy = if automatic {
            FaultPolicy::Restart
        } else {
            self.fault_policy
        };
        let fault = judge_fault(self.watchdog.policy(), policy, error);
        let site = self.program_fault_site();
        self.apply_fault_at(fault.error, site, fault.decision.without_restart())
    }
}
