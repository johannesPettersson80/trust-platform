//! What makes a program's outputs safe when it halts (specification 11 section 6.6): the safe state that
//! a fault's policy asks for, and the one of a program that nothing starts again by itself.

use super::{CompiledRuntime, FaultDecision, RuntimeError, RuntimeEvent};
use crate::watchdog::FaultPolicy;

impl CompiledRuntime {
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

    /// Makes the outputs of a faulted program safe, whose automatic restarts are spent, as `limit` says,
    /// and gives the error to report.
    pub(crate) fn restarts_are_spent(&mut self, limit: &RuntimeError) -> RuntimeError {
        self.safe_state_for(limit)
    }

    /// Records the fault `error` of a program that it halts for good, such as that of a restart that failed,
    /// and gives the error to report. The outputs follow the fault policy, and are safe after an
    /// `automatic` restart, as nothing tries it again.
    pub(crate) fn halts_with(&mut self, error: RuntimeError, automatic: bool) -> RuntimeError {
        let policy = if automatic {
            FaultPolicy::Restart
        } else {
            self.fault_policy
        };
        let site = self.program_fault_site();
        let decision = FaultDecision::from_fault_policy(policy).without_restart();
        self.apply_fault_at(error, site, decision)
    }
}
