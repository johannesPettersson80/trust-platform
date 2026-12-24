//! The supervisor's decisions in a resource's scan loop (specification 11, §6.6): what follows a
//! cycle error or a watchdog overrun, the bounded automatic restart and its backoff, and the state
//! a stop request leaves.
//!
//! The platform runs the loop, the waits, the restarts and the fault actions; these functions
//! decide which of them happen.

use alloc::string::ToString;

use smol_str::SmolStr;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::value::Duration;
use trust_runtime_core::watchdog::{FaultAction, FaultDecision, FaultPolicy, WatchdogPolicy};

/// Automatic restarts in a row before the fault escalates to `RestartLimitExceeded`.
pub const AUTOMATIC_RESTART_MAX_ATTEMPTS: u32 = 3;

/// Shortest automatic restart backoff in nanoseconds: one millisecond.
pub const AUTOMATIC_RESTART_BACKOFF_FLOOR_NANOS: i64 = 1_000_000;

/// Longest automatic restart backoff in nanoseconds: one second.
pub const AUTOMATIC_RESTART_BACKOFF_CAP_NANOS: i64 = 1_000_000_000;

/// Poll period of the faulted wait: a faulted resource takes a restart or a stop at the end of
/// each period, so the wait never spins (specification 11, §6.6).
pub const FAULTED_WAIT_POLL: core::time::Duration = core::time::Duration::from_millis(10);

/// Counts the automatic restarts in a row.
#[derive(Debug, Default)]
pub struct AutomaticRestartLimiter {
    attempts: u32,
}

impl AutomaticRestartLimiter {
    /// Starts a new budget, after a cycle that ran cleanly or a recovery.
    pub fn reset(&mut self) {
        self.attempts = 0;
    }

    /// Counts one more automatic restart for `reason` and returns its number, from 1.
    ///
    /// # Errors
    ///
    /// `RuntimeError::RestartLimitExceeded`, naming `reason`, once
    /// [`AUTOMATIC_RESTART_MAX_ATTEMPTS`] restarts were made in a row.
    pub fn next_attempt(&mut self, reason: &RuntimeError) -> Result<u32, RuntimeError> {
        if self.attempts >= AUTOMATIC_RESTART_MAX_ATTEMPTS {
            return Err(RuntimeError::RestartLimitExceeded {
                attempts: self.attempts,
                reason: SmolStr::new(reason.to_string()),
            });
        }
        self.attempts += 1;
        Ok(self.attempts)
    }
}

/// The wait before automatic restart `attempt`, counted from 1.
///
/// The base is the cycle interval clamped to one millisecond through one second; it doubles with
/// each later attempt and never exceeds one second.
#[must_use]
pub fn automatic_restart_backoff(cycle_interval: Duration, attempt: u32) -> Duration {
    let base = cycle_interval.as_nanos().clamp(
        AUTOMATIC_RESTART_BACKOFF_FLOOR_NANOS,
        AUTOMATIC_RESTART_BACKOFF_CAP_NANOS,
    );
    let multiplier = 1_i64 << attempt.saturating_sub(1).min(8);
    Duration::from_nanos(
        base.saturating_mul(multiplier)
            .min(AUTOMATIC_RESTART_BACKOFF_CAP_NANOS),
    )
}

/// The fault of a cycle that ended with an error, as the resource latches it, and what follows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgedFault {
    /// The error to latch and to report.
    pub error: RuntimeError,
    /// What becomes of the outputs, and with [`FaultAction::Restart`] an automatic warm restart; when
    /// the budget is spent or the restart fails, the resource faults and waits for recovery.
    pub decision: FaultDecision,
}

impl JudgedFault {
    /// Whether an automatic restart follows. The fault then left the outputs as they were.
    #[must_use]
    pub fn restarts(&self) -> bool {
        self.decision.action == FaultAction::Restart
    }
}

/// Judges the `error` that ended a cycle, once, before an output is made safe (specification 11 §6.6).
///
/// With the watchdog enabled, a timeout or an execution limit follows the watchdog's action alone,
/// whatever the fault policy is: a limit keeps its own error, a timeout becomes `WatchdogTimeout`. Any
/// other error follows the fault policy, a contained panic without its automatic restart.
#[must_use]
pub fn judge_fault(
    watchdog: WatchdogPolicy,
    fault_policy: FaultPolicy,
    error: RuntimeError,
) -> JudgedFault {
    let expired = matches!(
        error,
        RuntimeError::WatchdogTimeout | RuntimeError::ExecutionTimeout
    );
    if watchdog.enabled && (expired || matches!(error, RuntimeError::ExecutionLimit { .. })) {
        return JudgedFault {
            error: if expired {
                RuntimeError::WatchdogTimeout
            } else {
                error
            },
            decision: FaultDecision::from_watchdog(watchdog.action),
        };
    }
    let decision = FaultDecision::from_fault_policy(fault_policy);
    let decision = match error {
        RuntimeError::ResourcePanic(_) => decision.without_restart(),
        _ => decision,
    };
    JudgedFault { error, decision }
}

/// Whether a cycle that returned after it was active for `active_elapsed` overran the timeout of an
/// enabled watchdog: it then faults with `WatchdogTimeout`, as [`judge_fault`] judges it.
#[must_use]
pub fn watchdog_overrun(watchdog: WatchdogPolicy, active_elapsed: core::time::Duration) -> bool {
    // The nanoseconds in 64 bits, saturating beyond `i64` as the 128-bit count did: a chip
    // multiplies 128 bits in software at every scan (checklist P1-6).
    let elapsed = active_elapsed
        .as_secs()
        .checked_mul(1_000_000_000)
        .and_then(|nanos| nanos.checked_add(u64::from(active_elapsed.subsec_nanos())))
        .and_then(|nanos| i64::try_from(nanos).ok())
        .unwrap_or(i64::MAX);
    watchdog.enabled && elapsed > watchdog.timeout.as_nanos()
}

/// The state a stop request leaves after the safe state and the retain save both ran: `Stopped`,
/// or `Faulted` with the first failure.
///
/// A stop request ends the scan at once, so a failure here is recorded without the faulted wait.
#[must_use]
pub fn stop_outcome(
    safe_state: Result<(), RuntimeError>,
    retain_save: Result<(), RuntimeError>,
) -> (ResourceState, Option<RuntimeError>) {
    match safe_state.and(retain_save) {
        Ok(()) => (ResourceState::Stopped, None),
        Err(error) => (ResourceState::Faulted, Some(error)),
    }
}

#[cfg(test)]
mod contract_tests;
