//! The resource loop's scans (specification 34, STATE-03 to STATE-08): what a scan records, what
//! follows a failed or overrunning scan by the shared supervisor decisions, how a stop fails, and
//! that the loop waits instead of spinning (PORT-03), with the board probe on the compiled cycle.

use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use serde_json::{json, Value};
use smol_str::SmolStr;
use trust_runtime_core::error::{ExecutionLimitKind, RuntimeError};
use trust_runtime_core::ports::PortError;
use trust_runtime_core::retain::{RestartMode, RetainApplyEvent};
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::value;
use trust_runtime_core::watchdog::{FaultPolicy, WatchdogAction, WatchdogPolicy};

use super::RetainSource;
use crate::tests::runner_ports::{ms, CycleCall, Fixture, TestPlatform, TestRunner, WaitCall};

fn request(id: u64, kind: &str) -> Value {
    json!({"id": id, "type": kind})
}

fn warm_restart(id: u64) -> Value {
    json!({"id": id, "type": "restart", "params": {"mode": "warm"}})
}

fn scan(at: u64, deadline: Option<u64>) -> CycleCall {
    CycleCall::Scan {
        now: ms(at),
        deadline: deadline.map(ms),
    }
}

fn latch(error: &RuntimeError) -> CycleCall {
    CycleCall::Latch(error.to_string())
}

fn restart_from(source: RetainSource) -> CycleCall {
    CycleCall::Restart {
        mode: RestartMode::Warm,
        source,
    }
}

fn timing(at: u64) -> CycleCall {
    CycleCall::TaskTiming(ms(at))
}

fn watchdog(action: WatchdogAction) -> WatchdogPolicy {
    WatchdogPolicy {
        enabled: true,
        timeout: value::Duration::from_millis(5),
        action,
    }
}

fn events(fixture: &Fixture, runner: &mut TestRunner<'_>) -> Value {
    fixture.call(runner, &request(900, "events.tail"))["result"]["events"].clone()
}

#[test]
fn a_scan_records_the_events_and_metrics_that_trust_runtime_records() {
    let fixture = Fixture::board_probe();
    fixture.script.borrow_mut().scan_time = ms(1);
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    fixture.pass_at(&mut runner, 10);
    fixture.clock.set(ms(12));
    assert_eq!(
        events(&fixture, &mut runner),
        json!([]),
        "two clean scans record no event: the store keeps none of the events that every scan \
         makes (specification 11, the event store); their timing is in `tasks.stats` and the \
         metrics below"
    );
    let task_stats = fixture.call(&mut runner, &request(1, "tasks.stats"));
    assert_eq!(
        task_stats["result"],
        json!({
            "tasks": [{
                "name": "Scan",
                "min_ms": 0.0,
                "avg_ms": 0.0,
                "max_ms": 0.0,
                "last_ms": 0.0,
                "overruns": 0,
            }],
            "rust_pous": [],
            "profiling_enabled": true,
            "top_contributors": [{
                "key": "program:Plant",
                "kind": "program",
                "name": "Plant",
                "avg_cycle_ms": 0.0,
                "cycle_pct": 0.0,
                "last_ms": 0.0,
                "last_cycle_pct": 0.0,
            }],
        })
    );
    let status = fixture.call(&mut runner, &request(2, "status"));
    let metrics = &status["result"]["metrics"];
    assert_eq!(
        metrics["cycle_ms"],
        json!({
            "min": 1.0,
            "avg": 1.0,
            "max": 1.0,
            "last": 1.0,
            "p50": 1.0,
            "p95": 1.0,
            "p99": 1.0,
            "window_samples": 2,
        }),
        "a scan's duration is its time on the monotonic clock"
    );
    assert_eq!(metrics["faults"], json!(0));
    assert_eq!(metrics["overruns"], json!(0));
}

#[test]
fn a_failing_scan_halts_the_program_until_a_restart_recovers_it() {
    let fixture = Fixture::board_probe();
    fixture
        .script
        .borrow_mut()
        .failing_scans
        .push_back(RuntimeError::DivisionByZero);
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.take_calls(),
        [scan(0, None), latch(&RuntimeError::DivisionByZero)],
        "fault policy halt: the cycle latches the fault and the outputs stay as they are"
    );
    assert_eq!(runner.resource_state(), ResourceState::Faulted);
    assert_eq!(runner.last_error(), Some(RuntimeError::DivisionByZero));

    fixture.clock.set(ms(1));
    let status = fixture.call(&mut runner, &request(1, "status"));
    assert_eq!(status["result"]["state"], json!("faulted"));
    assert_eq!(status["result"]["fault"], json!("division by zero"));
    assert_eq!(status["result"]["metrics"]["faults"], json!(1));
    let faults = fixture.call(&mut runner, &request(2, "faults"));
    assert_eq!(
        faults["result"]["faults"],
        json!([{"type": "fault", "error": "division by zero", "time_ns": 0}])
    );
    let health = fixture.call(&mut runner, &request(3, "health"));
    assert_eq!(health["result"]["ok"], json!(false));
    fixture.pass_at(&mut runner, 30);
    assert_eq!(
        fixture.take_calls(),
        [] as [CycleCall; 0],
        "a faulted program runs no scan"
    );

    let reply = fixture.call_at(&mut runner, 31, &warm_restart(4));
    assert_eq!(reply["result"], json!({"status": "restart queued"}));
    assert_eq!(
        runner.resource_state(),
        ResourceState::Faulted,
        "the restart waits for the faulted wait's next poll"
    );
    fixture.pass_at(&mut runner, 40);
    assert_eq!(
        fixture.take_calls(),
        [
            restart_from(RetainSource::Memory),
            timing(40),
            scan(40, None)
        ],
        "the poll's restart recovers the program, which scans at once"
    );
    assert_eq!(runner.resource_state(), ResourceState::Running);
    assert_eq!(runner.last_error(), None);
    let status = fixture.call(&mut runner, &request(5, "status"));
    assert_eq!(status["result"]["fault"], Value::Null);
}

/// Specification 10 §4.8: the initialization of a restart in place reads the time at which the program goes
/// on, here the boundary at 10 ms, and that of a start after a stop zero. Catches checklist G937: an `FB_init`
/// that keeps `TIME()` at a restart finds hours gone by at the first scan.
#[test]
fn a_restart_initializes_the_program_at_the_time_that_it_goes_on_with() {
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let _ = fixture.call_at(&mut runner, 3, &warm_restart(1));
    fixture.pass_at(&mut runner, 10);
    let shutdown = json!({"id": 2, "type": "shutdown"});
    let _ = fixture.call_at(&mut runner, 15, &shutdown);
    fixture.pass_at(&mut runner, 20);
    assert_eq!(runner.resource_state(), ResourceState::Stopped);
    let _ = fixture.call_at(&mut runner, 27, &warm_restart(3));
    assert_eq!(fixture.script.borrow().restarted_at, [ms(10), ms(0)]);
}

#[test]
fn a_failed_restart_faults_a_running_program_and_keeps_a_faulted_one_faulted() {
    // A restart in place reads no checkpoint (specification 11 §6.7); it fails when the program's
    // restart faults, as its warm-start initialization can (specification 44 §6.7).
    let failed = RuntimeError::Overflow;

    let fixture = Fixture::board_probe();
    fixture
        .script
        .borrow_mut()
        .failing_restarts
        .push_back(failed.clone());
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let _ = fixture.take_calls();
    let _ = fixture.call_at(&mut runner, 3, &warm_restart(1));
    fixture.pass_at(&mut runner, 10);
    assert_eq!(runner.resource_state(), ResourceState::Faulted);
    assert_eq!(runner.last_error(), Some(failed.clone()));
    assert_eq!(
        fixture.take_calls(),
        [restart_from(RetainSource::Memory), latch(&failed)],
        "the failed restart is the program's fault, whose policy `halt` keeps the outputs, and no scan runs"
    );

    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.failing_scans.push_back(RuntimeError::DivisionByZero);
        script.failing_restarts.push_back(failed.clone());
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let _ = fixture.call_at(&mut runner, 3, &warm_restart(1));
    fixture.pass_at(&mut runner, 10);
    assert_eq!(runner.resource_state(), ResourceState::Faulted);
    assert_eq!(
        runner.last_error(),
        Some(failed),
        "the new error replaces the root fault"
    );
    // It is a fault of its own, which the log names, newest first, and the metrics count beside the scan's.
    let faults = fixture.call(&mut runner, &request(3, "faults"));
    let logged: Vec<&Value> = faults["result"]["faults"]
        .as_array()
        .expect("the faults")
        .iter()
        .map(|fault| &fault["error"])
        .collect();
    let both = [RuntimeError::Overflow, RuntimeError::DivisionByZero];
    assert_eq!(
        logged,
        both.map(|error| json!(error.to_string())).each_ref()
    );
    let status = fixture.call(&mut runner, &request(4, "status"));
    assert_eq!(status["result"]["metrics"]["faults"], json!(2));
    let _ = fixture.call(&mut runner, &warm_restart(2));
    fixture.pass_at(&mut runner, 20);
    assert_eq!(runner.resource_state(), ResourceState::Running);
}

#[test]
fn safe_halt_applies_the_safe_outputs_and_reports_their_failure_with_its_root() {
    let offline = RuntimeError::ControlError(SmolStr::new("output driver offline"));
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.fault_policy = FaultPolicy::SafeHalt;
        script.failing_scans.push_back(RuntimeError::DivisionByZero);
        script.safe_outputs_error = Some(offline.clone());
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.take_calls(),
        [
            scan(0, None),
            latch(&RuntimeError::DivisionByZero),
            CycleCall::SafeOutputs,
        ]
    );
    assert_eq!(
        runner.last_error(),
        Some(RuntimeError::SafeStateFailed {
            root: SmolStr::new("division by zero"),
            error: SmolStr::new(offline.to_string()),
        })
    );
    fixture.clock.set(ms(1));
    assert_eq!(
        events(&fixture, &mut runner),
        json!([
            {"type": "fault", "error": "division by zero", "time_ns": 0},
            {
                "type": "safe_state_failed",
                "root": "division by zero",
                "error": offline.to_string(),
                "time_ns": 0,
            },
        ])
    );
}

#[test]
fn fault_policy_restart_restarts_in_place_with_backoff_until_the_budget_is_spent() {
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.fault_policy = FaultPolicy::Restart;
        for _ in 0..4 {
            script.failing_scans.push_back(RuntimeError::DivisionByZero);
        }
    }
    let mut runner = fixture.runner();
    let divide = latch(&RuntimeError::DivisionByZero);
    let in_memory = restart_from(RetainSource::Memory);
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.take_calls(),
        [scan(0, None), divide.clone(), in_memory.clone()]
    );
    assert_eq!(runner.resource_state(), ResourceState::Running);
    // The backoff starts at the cycle interval and doubles with each restart in a row.
    for (not_due, due, backoff) in [(9, 10, 20), (29, 30, 40)] {
        fixture.pass_at(&mut runner, not_due);
        assert_eq!(
            fixture.take_calls(),
            [] as [CycleCall; 0],
            "the backoff runs until {due} ms"
        );
        fixture.pass_at(&mut runner, due);
        assert_eq!(
            fixture.take_calls(),
            [
                timing(due),
                scan(due, None),
                divide.clone(),
                in_memory.clone()
            ],
            "the tasks' timing begins with the first scan, after the backoff (specification 10 §4.3)"
        );
        let waits: Vec<WaitCall> = fixture.wait.take_calls();
        assert_eq!(
            waits.last().map(|call| call.deadline),
            Some(ms(due + backoff))
        );
    }
    fixture.pass_at(&mut runner, 70);
    assert_eq!(
        fixture.take_calls(),
        [timing(70), scan(70, None), divide, CycleCall::SafeOutputs],
        "no restart follows, so the outputs are made safe (specification 11 §6.6)"
    );
    assert_eq!(runner.resource_state(), ResourceState::Faulted);
    assert_eq!(
        runner.last_error(),
        Some(RuntimeError::RestartLimitExceeded {
            attempts: 3,
            reason: SmolStr::new("division by zero"),
        })
    );
    let status = fixture.call(&mut runner, &request(1, "status"));
    assert_eq!(status["result"]["metrics"]["faults"], json!(4));
}

/// Specification 11 §6.6: a restart that fails is not tried again, so the outputs are made safe under
/// `safe_halt` and `restart`, and stay under `halt`, for one on request; the policy's own restart that
/// fails makes them safe. The failure of the safe outputs is reported with the restart's. While the
/// watchdog is enabled, its action alone decides about an initialization that exceeds its execution limit.
/// Catches a machine that stays on after its program did not start again.
#[test]
fn a_restart_that_fails_makes_the_outputs_safe_unless_the_policy_keeps_them() {
    let failed = RuntimeError::Overflow;
    let too_long = RuntimeError::ExecutionLimit {
        kind: ExecutionLimitKind::Work,
        used: 1_000_000,
        requested: 1,
        limit: 1_000_000,
    };
    let in_memory = restart_from(RetainSource::Memory);
    let off = WatchdogPolicy::default();
    let safe_halt = watchdog(WatchdogAction::SafeHalt);
    for (policy, watchdog, failed, safe) in [
        (FaultPolicy::Halt, off, &failed, false),
        (FaultPolicy::SafeHalt, off, &failed, true),
        (FaultPolicy::Restart, off, &failed, true),
        (FaultPolicy::Halt, off, &too_long, false),
        (FaultPolicy::Halt, safe_halt, &too_long, true),
        (FaultPolicy::Halt, safe_halt, &failed, false),
    ] {
        let fixture = Fixture::board_probe();
        fixture.script.borrow_mut().fault_policy = policy;
        fixture.script.borrow_mut().watchdog = watchdog;
        let mut runner = fixture.runner();
        fixture.pass_at(&mut runner, 0);
        let _ = fixture.take_calls();
        let failing = [failed.clone()];
        fixture.script.borrow_mut().failing_restarts.extend(failing);
        let _ = fixture.call_at(&mut runner, 3, &warm_restart(1));
        fixture.pass_at(&mut runner, 10);
        let mut expected = vec![in_memory.clone(), latch(failed)];
        expected.extend(safe.then_some(CycleCall::SafeOutputs));
        assert_eq!(fixture.take_calls(), expected, "{policy:?} {failed}");
        assert_eq!(runner.last_error().as_ref(), Some(failed), "{policy:?}");
    }

    let offline = RuntimeError::ControlError(SmolStr::new("output driver offline"));
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.fault_policy = FaultPolicy::Restart;
        script.failing_scans.push_back(RuntimeError::DivisionByZero);
        script.failing_restarts.push_back(failed.clone());
        script.safe_outputs_error = Some(offline.clone());
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let expected = [
        scan(0, None),
        latch(&RuntimeError::DivisionByZero),
        in_memory,
        latch(&failed),
        CycleCall::SafeOutputs,
    ];
    assert_eq!(fixture.take_calls(), expected);
    assert_eq!(runner.resource_state(), ResourceState::Faulted);
    assert_eq!(
        runner.last_error(),
        Some(RuntimeError::SafeStateFailed {
            root: SmolStr::new(failed.to_string()),
            error: SmolStr::new(offline.to_string()),
        })
    );
}

#[test]
fn a_clean_scan_renews_the_automatic_restart_budget() {
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.fault_policy = FaultPolicy::Restart;
        script.failing_scans.push_back(RuntimeError::DivisionByZero);
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    fixture.pass_at(&mut runner, 10);
    let _ = fixture.take_calls();
    let _ = fixture.wait.take_calls();
    fixture
        .script
        .borrow_mut()
        .failing_scans
        .push_back(RuntimeError::DivisionByZero);
    fixture.pass_at(&mut runner, 20);
    assert_eq!(
        fixture.take_calls(),
        [
            scan(20, None),
            latch(&RuntimeError::DivisionByZero),
            restart_from(RetainSource::Memory),
        ]
    );
    assert_eq!(
        fixture.wait.take_calls().last().map(|call| call.deadline),
        Some(ms(30)),
        "after a clean scan the next automatic restart is the first again, with the shortest \
         backoff"
    );
}

#[test]
fn an_overrunning_scan_follows_the_watchdog_action() {
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.watchdog = watchdog(WatchdogAction::SafeHalt);
        script.scan_time = ms(6);
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.take_calls(),
        [
            scan(0, Some(5)),
            latch(&RuntimeError::WatchdogTimeout),
            CycleCall::SafeOutputs,
        ],
        "the scan returned after its 5 ms budget: watchdog timeout with safe outputs"
    );
    assert_eq!(runner.resource_state(), ResourceState::Faulted);
    assert_eq!(runner.last_error(), Some(RuntimeError::WatchdogTimeout));
    assert_eq!(
        events(&fixture, &mut runner),
        json!([{"type": "fault", "error": "watchdog timeout", "time_ns": 0}]),
        "the watchdog's fault, at the scan's time, is the scan's only event"
    );

    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.watchdog = watchdog(WatchdogAction::Restart);
        script.scan_time = ms(6);
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.take_calls(),
        [
            scan(0, Some(5)),
            latch(&RuntimeError::WatchdogTimeout),
            restart_from(RetainSource::Memory),
        ],
        "watchdog action restart: the outputs stay as they are, and a warm restart follows"
    );
    assert_eq!(runner.resource_state(), ResourceState::Running);
    assert_eq!(
        events(&fixture, &mut runner),
        json!([{"type": "fault", "error": "watchdog timeout", "time_ns": 0}]),
        "the log says why the program started again"
    );
    assert_eq!(
        fixture.wait.take_calls().last().map(|call| call.deadline),
        Some(ms(16))
    );
    fixture.pass_at(&mut runner, 16);
    assert_eq!(
        fixture.take_calls()[..2],
        [timing(16), scan(16, Some(21))],
        "the tasks' timing begins with the scan, not with the restart at 6 ms"
    );
}

/// Specification 11 §6.6: a fault is judged once, before an output is made safe, and an expired deadline by
/// the watchdog's action alone. So it is one fault, a watchdog timeout, whose action `safe_halt` makes the
/// outputs safe though the fault policy is `halt`. Catches a fault that the log names twice.
#[test]
fn a_scan_the_cycle_stops_at_its_deadline_is_one_fault_that_the_watchdog_judges() {
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.watchdog = watchdog(WatchdogAction::SafeHalt);
        script.stall = ms(6);
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.take_calls(),
        [
            scan(0, Some(5)),
            latch(&RuntimeError::WatchdogTimeout),
            CycleCall::SafeOutputs,
        ]
    );
    assert_eq!(runner.last_error(), Some(RuntimeError::WatchdogTimeout));
    let faults = fixture.call(&mut runner, &request(1, "faults"));
    assert_eq!(
        faults["result"]["faults"],
        json!([{"type": "fault", "error": "watchdog timeout", "time_ns": 0}])
    );
}

/// Specification 11 §6.6: between the attempts of the watchdog's `restart` the outputs keep the last scan's
/// values, whatever the fault policy says. Catches outputs that go to their safe values before the first
/// attempt, and an output that refuses its safe value and so takes the restart away.
#[test]
fn the_watchdogs_restart_leaves_the_outputs_to_the_program_whatever_the_fault_policy_is() {
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.watchdog = watchdog(WatchdogAction::Restart);
        script.fault_policy = FaultPolicy::SafeHalt;
        script.safe_outputs_error = Some(RuntimeError::IoDriver("the module is offline".into()));
        script.stall = ms(6);
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.take_calls(),
        [
            scan(0, Some(5)),
            latch(&RuntimeError::WatchdogTimeout),
            restart_from(RetainSource::Memory),
        ]
    );
    assert_eq!(runner.resource_state(), ResourceState::Running);
    assert_eq!(runner.last_error(), None);
}

#[test]
fn a_stop_attempts_both_steps_and_faults_with_the_first_failure() {
    let offline = RuntimeError::ControlError(SmolStr::new("output driver offline"));
    let busy = RuntimeError::RetainStore(SmolStr::new("flash busy"));
    for (safe_outputs, retain, expected) in [
        (Some(offline.clone()), Some(busy.clone()), offline.clone()),
        (None, Some(busy.clone()), busy.clone()),
    ] {
        let fixture = Fixture::board_probe();
        {
            let mut script = fixture.script.borrow_mut();
            script.safe_outputs_error = safe_outputs;
            script.retain_error = retain;
        }
        let mut runner = fixture.runner();
        fixture.pass_at(&mut runner, 0);
        let _ = fixture.take_calls();
        let reply = fixture.call(&mut runner, &request(1, "shutdown"));
        assert_eq!(reply["result"], json!({"status": "stopping"}));
        fixture.pass_at(&mut runner, 10);
        assert_eq!(
            fixture.take_calls(),
            [CycleCall::SafeOutputs, CycleCall::SaveRetain]
        );
        assert_eq!(runner.resource_state(), ResourceState::Faulted);
        assert_eq!(runner.last_error(), Some(expected));
    }
}

#[test]
fn the_retained_values_a_start_dropped_are_the_new_programs_first_events() {
    // Specification 34 STATE-08 and specification 11 §6.7: a warm start after a stop restores the
    // checkpoint the stop saved, as a new trust-runtime process does, so the retained values the
    // restore dropped are the first events of the program it starts, at its logical time zero. A
    // warm restart in place restores no checkpoint and drops none. Catches events recorded at the
    // stopped program's time, or lost with its records.
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    fixture.pass_at(&mut runner, 10);
    let _ = fixture.call_at(&mut runner, 12, &request(1, "shutdown"));
    fixture.pass_at(&mut runner, 20);
    assert_eq!(runner.resource_state(), ResourceState::Stopped);
    fixture.script.borrow_mut().restart_events = alloc::vec![RetainApplyEvent::Orphan {
        name: SmolStr::new("old_total"),
    }];
    let _ = fixture.call_at(&mut runner, 23, &warm_restart(2));
    assert_eq!(runner.resource_state(), ResourceState::Running);
    let newest = fixture.call(
        &mut runner,
        &json!({"id": 3, "type": "events.tail", "params": {"limit": 3}}),
    );
    assert_eq!(
        newest["result"]["events"],
        json!([
            {"type": "retain_orphan_dropped", "name": "old_total", "time_ns": 0},
        ]),
        "the start's events begin the new program's records, at its time zero"
    );
}

#[test]
fn the_loop_waits_for_its_next_scan_or_a_wake_and_never_spins() {
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    for at in [0, 3, 7] {
        fixture.pass_at(&mut runner, at);
    }
    assert_eq!(
        fixture.wait.take_calls(),
        [WaitCall {
            deadline: ms(10),
            sleeps: true,
        }; 3],
        "every pass waits once, for the next scan, and sleeps when nothing woke it"
    );

    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner_with(TestPlatform {
        wake_during_idle: Some(fixture.wait.clone()),
        ..TestPlatform::default()
    });
    fixture.pass_at(&mut runner, 0);
    assert_eq!(
        fixture.wait.take_calls(),
        [WaitCall {
            deadline: ms(10),
            sleeps: false,
        }],
        "a wake after the token was read makes the wait return at once (PORT-03)"
    );

    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let _ = fixture.call(&mut runner, &request(1, "shutdown"));
    fixture.pass_at(&mut runner, 10);
    let _ = fixture.wait.take_calls();
    for at in [100, 1_000] {
        fixture.pass_at(&mut runner, at);
    }
    assert_eq!(
        fixture.wait.take_calls(),
        [
            WaitCall {
                deadline: ms(1_100),
                sleeps: true,
            },
            WaitCall {
                deadline: ms(2_000),
                sleeps: true,
            },
        ],
        "a stopped device sleeps until the link wakes it or the watchdog needs feeding"
    );
}

#[test]
fn run_serves_until_a_port_fails_and_returns_the_failure() {
    let fixture = Fixture::board_probe();
    let mut runner = fixture.runner();
    let failure = PortError { code: 7, device: 1 };
    fixture.wait.fail_next(failure);
    assert_eq!(runner.run(), failure);
    assert_eq!(
        fixture.take_scan_times(),
        [0],
        "the pass ran its scan before its wait failed"
    );
}

#[test]
fn a_scan_held_longer_than_its_timeout_does_not_fault() {
    // Spec 11 §6.6 and spec 34 STATE-07: a hold is no active time. A scan that does 2 ms of work
    // and then holds for 20 ms, against a 5 ms timeout, is no overrun: its active time is 22 ms of
    // wall time less the 20 ms held, 2 ms. Wrong behaviour caught: a loop that measures wall time
    // (22 ms) faults the resource when the scan ends.
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.watchdog = watchdog(WatchdogAction::SafeHalt);
        script.stall = ms(2);
        script.held = ms(20);
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    assert_eq!(fixture.take_calls(), [scan(0, Some(5))]);
    let status = fixture.call(&mut runner, &request(1, "status"));
    assert_eq!(
        runner.resource_state(),
        ResourceState::Running,
        "the held scan is no overrun, so the program keeps running"
    );
    assert_eq!(status["result"]["metrics"]["overruns"], json!(0));
    assert_eq!(status["result"]["metrics"]["faults"], json!(0));
}

#[test]
fn the_cycle_metric_excludes_held_time() {
    // Spec 34 STATE-07 and spec 11 §6.6: a scan's cycle time is its active time: 2 ms of work and
    // 3 ms after a 50 ms hold, so 5 ms. Wrong behaviour caught: a metric of wall time records 55 ms.
    let fixture = Fixture::board_probe();
    {
        let mut script = fixture.script.borrow_mut();
        script.stall = ms(2);
        script.held = ms(50);
        script.scan_time = ms(3);
    }
    let mut runner = fixture.runner();
    fixture.pass_at(&mut runner, 0);
    let status = fixture.call(&mut runner, &request(1, "status"));
    let cycle_ms = &status["result"]["metrics"]["cycle_ms"];
    assert_eq!(
        cycle_ms["last"],
        json!(5.0),
        "the scan's active time is 5 ms"
    );
    assert_eq!(
        cycle_ms["max"],
        json!(5.0),
        "the one scan is the largest cycle"
    );
}
