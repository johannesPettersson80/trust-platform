//! Supervisor decisions. The restart limiter and backoff tests moved from trust-runtime
//! (`scheduler/runner_loop.rs` and `scheduler/runner_loop/restart_generation_backoff_tests.rs`).

use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use trust_runtime_core::error::ExecutionLimitKind;
use trust_runtime_core::watchdog::WatchdogAction;

use super::*;

fn watchdog(enabled: bool, action: WatchdogAction) -> WatchdogPolicy {
    WatchdogPolicy {
        enabled,
        timeout: Duration::from_millis(10),
        action,
    }
}

fn limit() -> RuntimeError {
    RuntimeError::ExecutionLimit {
        kind: ExecutionLimitKind::AllocationBytes,
        used: 1,
        requested: 2,
        limit: 2,
    }
}

#[test]
fn automatic_restart_limiter_escalates_after_retry_budget() {
    let mut limiter = AutomaticRestartLimiter::default();
    let reason = RuntimeError::IoTransport("persistent failure".into());

    assert_eq!(limiter.next_attempt(&reason), Ok(1));
    assert_eq!(limiter.next_attempt(&reason), Ok(2));
    assert_eq!(limiter.next_attempt(&reason), Ok(3));
    let err = limiter
        .next_attempt(&reason)
        .expect_err("fourth persistent failure should escalate");

    assert!(matches!(
        err,
        RuntimeError::RestartLimitExceeded { attempts: 3, .. }
    ));
    assert_eq!(
        err.to_string(),
        "automatic restart limit exceeded after 3 attempts: i/o transport error 'persistent failure'"
    );
    assert!(
        limiter.next_attempt(&reason).is_err(),
        "the budget stays spent"
    );

    limiter.reset();
    assert_eq!(
        limiter.next_attempt(&reason),
        Ok(1),
        "a reset starts a new budget"
    );
}

#[test]
fn automatic_restart_backoff_is_bounded_and_monotonic() {
    let first = automatic_restart_backoff(Duration::from_millis(1), 1);
    let second = automatic_restart_backoff(Duration::from_millis(1), 2);
    let capped = automatic_restart_backoff(Duration::from_secs(60), 10);

    assert!(first.as_nanos() > 0);
    assert!(second >= first);
    assert_eq!(capped.as_nanos(), AUTOMATIC_RESTART_BACKOFF_CAP_NANOS);
}

/// Spec 11 §6.6: the backoff base is clamped to the inclusive range from one millisecond through
/// one second, so a zero or sub-millisecond cycle interval waits one millisecond and a long cycle
/// interval waits one second.
#[test]
fn automatic_restart_backoff_base_is_clamped_to_one_millisecond_through_one_second() {
    assert_eq!(
        automatic_restart_backoff(Duration::ZERO, 1).as_nanos(),
        1_000_000
    );
    assert_eq!(
        automatic_restart_backoff(Duration::from_nanos(1), 1).as_nanos(),
        1_000_000
    );
    assert_eq!(
        automatic_restart_backoff(Duration::from_secs(60), 1).as_nanos(),
        1_000_000_000
    );
}

/// Spec 11 §6.6: later automatic attempts increase exponentially from the base, and the resulting
/// delay never exceeds one second.
#[test]
fn automatic_restart_backoff_doubles_per_attempt_and_stops_at_one_second() {
    let delays: Vec<i64> = (1..=5)
        .map(|attempt| automatic_restart_backoff(Duration::from_millis(10), attempt).as_nanos())
        .collect();
    assert_eq!(
        delays,
        vec![10_000_000, 20_000_000, 40_000_000, 80_000_000, 160_000_000]
    );
    assert_eq!(
        automatic_restart_backoff(Duration::from_millis(600), 2).as_nanos(),
        1_000_000_000
    );
}

/// Spec 11 §6.6: every consecutive retry delay is nonzero, monotonic non-decreasing and within the
/// one millisecond to one second bounds, for any configured cycle interval.
#[test]
fn automatic_restart_backoff_is_nonzero_monotonic_and_bounded_for_every_attempt() {
    for interval in [
        Duration::ZERO,
        Duration::from_nanos(1),
        Duration::from_millis(1),
        Duration::from_millis(250),
        Duration::from_secs(1),
        Duration::from_secs(60),
    ] {
        let interval_ns = interval.as_nanos();
        let mut previous = 0_i64;
        for attempt in 1..=12 {
            let delay = automatic_restart_backoff(interval, attempt).as_nanos();
            assert!(
                (1_000_000..=1_000_000_000).contains(&delay),
                "delay {delay} ns is outside 1 ms..=1 s for cycle interval {interval_ns} ns, attempt {attempt}"
            );
            assert!(
                delay >= previous,
                "delay {delay} ns fell below the previous attempt's {previous} ns for cycle interval {interval_ns} ns"
            );
            previous = delay;
        }
    }
}

/// The judgement of `error` with the outputs' part `apply_safe_state` of its `action`.
fn judged(error: RuntimeError, action: FaultAction, apply_safe_state: bool) -> JudgedFault {
    JudgedFault {
        error,
        decision: FaultDecision {
            action,
            apply_safe_state,
        },
    }
}

/// Specification 11 §6.6: an expired deadline and an execution limit follow the watchdog's action alone:
/// `halt` and `safe_halt` make the outputs safe, `restart` leaves them as they are. A timeout is reported
/// as the watchdog's, a limit as itself. Each case names a fault policy that asks for something else.
#[test]
fn watchdog_errors_follow_the_watchdog_action() {
    for error in [
        RuntimeError::WatchdogTimeout,
        RuntimeError::ExecutionTimeout,
    ] {
        for (action, policy, expected) in [
            (
                WatchdogAction::Restart,
                FaultPolicy::SafeHalt,
                judged(RuntimeError::WatchdogTimeout, FaultAction::Restart, false),
            ),
            (
                WatchdogAction::Halt,
                FaultPolicy::Restart,
                judged(RuntimeError::WatchdogTimeout, FaultAction::Halt, true),
            ),
            (
                WatchdogAction::SafeHalt,
                FaultPolicy::Halt,
                judged(RuntimeError::WatchdogTimeout, FaultAction::SafeHalt, true),
            ),
        ] {
            assert_eq!(
                judge_fault(watchdog(true, action), policy, error.clone()),
                expected,
                "{error:?} under {action:?} and {policy:?}"
            );
        }
    }
    for (action, expected) in [
        (
            WatchdogAction::Restart,
            judged(limit(), FaultAction::Restart, false),
        ),
        (
            WatchdogAction::SafeHalt,
            judged(limit(), FaultAction::SafeHalt, true),
        ),
    ] {
        assert_eq!(
            judge_fault(watchdog(true, action), FaultPolicy::Halt, limit()),
            expected,
            "an execution limit keeps its own error"
        );
    }
}

/// Specification 11 §6.6: every other error follows the fault policy: `restart` leaves the outputs as they
/// are, `safe_halt` makes them safe and `halt` keeps them. A contained panic never restarts, so that the
/// policy `restart` makes its outputs safe. A disabled watchdog leaves a timeout to the fault policy.
#[test]
fn other_errors_follow_the_fault_policy_and_a_panic_never_restarts() {
    let division = RuntimeError::DivisionByZero;
    for (policy, action, safe) in [
        (FaultPolicy::Restart, FaultAction::Restart, false),
        (FaultPolicy::Halt, FaultAction::Halt, false),
        (FaultPolicy::SafeHalt, FaultAction::SafeHalt, true),
    ] {
        assert_eq!(
            judge_fault(
                watchdog(true, WatchdogAction::Restart),
                policy,
                division.clone()
            ),
            judged(division.clone(), action, safe),
            "{policy:?}"
        );
    }
    let panic = RuntimeError::ResourcePanic("boom".into());
    let fault = judge_fault(
        watchdog(true, WatchdogAction::Restart),
        FaultPolicy::Restart,
        panic.clone(),
    );
    assert_eq!(fault, judged(panic, FaultAction::SafeHalt, true));
    assert!(!fault.restarts());
    let timeout = judge_fault(
        watchdog(false, WatchdogAction::Halt),
        FaultPolicy::Restart,
        RuntimeError::WatchdogTimeout,
    );
    assert!(
        timeout.restarts(),
        "a disabled watchdog leaves it to the policy"
    );
}

#[test]
fn an_overrun_needs_an_enabled_watchdog_and_more_than_its_timeout() {
    let ten_ms = core::time::Duration::from_millis(10);
    let over = core::time::Duration::from_nanos(10_000_001);
    let overrun =
        |enabled, elapsed| watchdog_overrun(watchdog(enabled, WatchdogAction::Halt), elapsed);
    assert!(!overrun(false, over));
    assert!(!overrun(true, ten_ms), "exactly the timeout is within it");
    assert!(overrun(true, over));
    assert!(
        overrun(true, core::time::Duration::MAX),
        "an elapsed time beyond the nanosecond range saturates"
    );
    // 2^63 ns fits 64 unsigned bits but no `i64`: it saturates too.
    assert!(
        overrun(true, core::time::Duration::new(9_223_372_036, 854_775_808)),
        "an elapsed time of 2^63 ns saturates"
    );
}

#[test]
fn a_stop_leaves_stopped_or_faulted_with_the_first_failure() {
    let safe = RuntimeError::IoTransport("safe output rejected".into());
    let retain = RuntimeError::IoTransport("retain store full".into());
    let cases = vec![
        (Ok(()), Ok(()), (ResourceState::Stopped, None)),
        (
            Err(safe.clone()),
            Ok(()),
            (ResourceState::Faulted, Some(safe.clone())),
        ),
        (
            Ok(()),
            Err(retain.clone()),
            (ResourceState::Faulted, Some(retain.clone())),
        ),
        (
            Err(safe.clone()),
            Err(retain),
            (ResourceState::Faulted, Some(safe)),
        ),
    ];
    for (safe_state, retain_save, expected) in cases {
        assert_eq!(stop_outcome(safe_state, retain_save), expected);
    }
}
