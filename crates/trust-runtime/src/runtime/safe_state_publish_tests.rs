//! The safe state of a stop or a fault is what the reads between scans show (specification 11,
//! "Safe state in the reads"; checklist G228): Live Values and `io.read` answer with the outputs as
//! the safe state drove them, marked as the safe state, with the number of the last scan that
//! completed, and the event `safe_state_applied` records each output with its value. Before a scan has
//! completed they answer with no snapshot.

use std::time::{Duration as Time, Instant};

use trust_runtime_core::error::ExecutionLimitKind;

use crate::debug::{DebugControl, RuntimeEvent};
use crate::error::RuntimeError;
use crate::harness::TestHarness;
use crate::io::{IoAddress, IoSafeState, IoSnapshot, IoSnapshotValue};
use crate::retain::full_disk::FullDisk;
use crate::value::{Duration, Value};
use crate::watchdog::{FaultPolicy, WatchdogAction, WatchdogPolicy};

/// A program that drives its lamp on.
const LAMP_ON: &str = "PROGRAM Main
VAR
    Lamp AT %QX0.0 : BOOL;
END_VAR
    Lamp := TRUE;
END_PROGRAM
";

/// The value `snapshot` shows for the output `%QX0.0`.
fn lamp(snapshot: &IoSnapshot) -> Value {
    output(snapshot, "%QX0.0")
}

/// The value `snapshot` shows for the output `address`.
fn output(snapshot: &IoSnapshot, address: &str) -> Value {
    let output = IoAddress::parse(address).expect("the address parses");
    let entry = snapshot
        .outputs
        .iter()
        .find(|entry| entry.address == output)
        .unwrap_or_else(|| panic!("the snapshot shows {address}: {snapshot:?}"));
    match &entry.value {
        IoSnapshotValue::Value(value) => value.clone(),
        other => panic!("a value, not {other:?}"),
    }
}

/// The program `source` with the lamp's safe value `FALSE`, and its Live Values.
fn with_a_safe_lamp(source: &str) -> (TestHarness, DebugControl) {
    let mut harness = TestHarness::from_source(source).expect("the program compiles");
    let debug = DebugControl::new();
    let runtime = harness.runtime_mut();
    runtime.set_debug_control(debug.clone());
    runtime.set_io_safe_state(IoSafeState {
        outputs: vec![(
            IoAddress::parse("%QX0.0").expect("the address parses"),
            Value::Bool(false),
        )],
    });
    (harness, debug)
}

/// Catches the G228 finding on a computer: after a stop's safe state the published snapshot still
/// showed the program's last scan (`%QX0.0 TRUE`) although the drivers had the safe image
/// (`FALSE`), nothing marked it, and no event recorded the safe state.
#[test]
fn a_stops_safe_state_is_what_the_reads_show_and_an_event_records() {
    let (mut harness, debug) = with_a_safe_lamp(LAMP_ON);
    let runtime = harness.runtime_mut();
    runtime.set_current_time(Duration::from_millis(10));
    runtime.execute_cycle().expect("the cycle runs");
    let scan = debug.latest_io_snapshot().expect("the scan's snapshot");
    assert_eq!(lamp(&scan), Value::Bool(true));
    assert!(!scan.safe_state, "a scan's snapshot has no mark");
    let _ = debug.drain_runtime_events();

    runtime
        .apply_io_safe_state()
        .expect("the safe state is applied");
    let after = debug
        .latest_io_snapshot()
        .expect("the safe state's snapshot");
    assert_eq!(lamp(&after), Value::Bool(false), "the outputs as driven");
    assert!(after.safe_state, "marked as the safe state");
    assert_eq!(after.scan, scan.scan, "the last completed scan's number");
    let applied: Vec<_> = debug
        .drain_runtime_events()
        .into_iter()
        .filter_map(|event| match event {
            RuntimeEvent::SafeStateApplied { outputs, .. } => Some(outputs),
            _ => None,
        })
        .collect();
    assert_eq!(
        applied,
        [vec![(
            IoAddress::parse("%QX0.0").expect("the address parses"),
            smol_str::SmolStr::new("Bool(false)"),
        )]]
    );
}

/// The program divides by zero in its first scan, after it switched its lamp on, and `safe_halt` makes the
/// outputs safe. Catches the reads showing the values of a scan that did not complete.
#[test]
fn the_safe_state_of_a_failed_first_scan_shows_no_values() {
    let (mut harness, debug) = with_a_safe_lamp(
        "PROGRAM Main
VAR
    Lamp AT %QX0.0 : BOOL;
    Zero : INT;
END_VAR
    Lamp := TRUE;
    Zero := 1 / Zero;
END_PROGRAM
",
    );
    let runtime = harness.runtime_mut();
    runtime.set_fault_policy(FaultPolicy::SafeHalt);
    runtime
        .execute_cycle()
        .expect_err("the first scan divides by zero");

    assert!(debug.latest_io_snapshot().is_none());
    let applied = |event: &RuntimeEvent| matches!(event, RuntimeEvent::SafeStateApplied { .. });
    assert!(debug.drain_runtime_events().iter().any(applied));
}

/// The outputs at hierarchical addresses, which no driver takes, keep the last completed scan's values.
/// `Count` is the number of the scan at `%QW1.2.4`. A save of the retained values fails, and the next scan
/// ends with that error after its program has run. Catches the number of the scan that failed in the reads.
#[test]
fn a_safe_state_keeps_the_last_scans_value_at_a_hierarchical_output() {
    let (mut harness, debug) = with_a_safe_lamp(
        "PROGRAM Main
VAR
    Lamp AT %QX0.0 : BOOL;
    Count AT %QW1.2.4 : INT;
END_VAR
VAR RETAIN
    Kept : INT;
END_VAR
    Lamp := TRUE;
    Kept := Kept + 1;
    Count := Kept;
END_PROGRAM
",
    );
    let runtime = harness.runtime_mut();
    runtime.set_fault_policy(FaultPolicy::SafeHalt);
    runtime
        .set_retain_store(Some(Box::new(FullDisk)), Some(Duration::from_millis(10)))
        .expect("the store is taken");
    let deadline = Instant::now() + Time::from_secs(20);
    let mut completed = 0;
    let errors = loop {
        harness.advance_time(Duration::from_millis(10));
        let errors = harness.cycle().errors;
        if !errors.is_empty() {
            break errors;
        }
        completed += 1;
        assert!(Instant::now() < deadline, "no save failed");
        std::thread::sleep(Time::from_millis(1));
    };
    assert_eq!(
        errors,
        [RuntimeError::RetainStore("the disk is full".into())]
    );
    assert!(completed > 0, "a scan completed before the save failed");

    let after = debug
        .latest_io_snapshot()
        .expect("the safe state's snapshot");
    assert!(after.safe_state);
    assert_eq!(lamp(&after), Value::Bool(false));
    assert_eq!(output(&after, "%QW1.2.4"), Value::Int(completed));
}

/// A program that takes the place of another, as a restart after a stop loads it, has no snapshot until its
/// own first scan has completed. Catches reads that show the inputs and outputs of the program before it.
#[test]
fn a_program_loaded_in_place_of_another_shows_no_io_of_that_one() {
    let (mut harness, debug) = with_a_safe_lamp(LAMP_ON);
    harness
        .runtime_mut()
        .execute_cycle()
        .expect("the cycle runs");
    assert!(debug.latest_io_snapshot().is_some());

    let mut next = TestHarness::from_source(LAMP_ON).expect("the program compiles");
    let runtime = next.runtime_mut();
    runtime.set_debug_control(debug.clone());
    assert!(debug.latest_io_snapshot().is_none());
    runtime.execute_cycle().expect("the cycle runs");
    let first = debug.latest_io_snapshot().expect("its first scan");
    assert_eq!(lamp(&first), Value::Bool(true));
}

/// Specification 11 §6.6: a contained panic is judged as every other fault is: `halt` keeps the outputs,
/// and `safe_halt` and `restart` drive the safe ones, since no restart follows a panic. Catches a panic
/// that makes the outputs safe though the project says that a fault leaves them.
#[test]
fn a_contained_panic_follows_the_fault_policy() {
    for (policy, kept) in [
        (FaultPolicy::Halt, true),
        (FaultPolicy::SafeHalt, false),
        (FaultPolicy::Restart, false),
    ] {
        let (mut harness, debug) = with_a_safe_lamp(LAMP_ON);
        let runtime = harness.runtime_mut();
        runtime.set_fault_policy(policy);
        runtime.execute_cycle().expect("the cycle runs");

        let reported = runtime.resource_panic("a test panic");

        assert_eq!(reported, RuntimeError::ResourcePanic("a test panic".into()));
        let after = debug.latest_io_snapshot().expect("a snapshot");
        assert_eq!(
            (lamp(&after), after.safe_state),
            (Value::Bool(kept), !kept),
            "{policy:?}"
        );
    }
}

/// Specification 11 §6.6, "Watchdog policy": while the watchdog is enabled, its action alone decides about
/// an exceeded execution limit, also that of a restart that failed; the fault policy, here `halt`, decides
/// about every other fault, and about the limit while the watchdog is off. Catches outputs that stay on
/// after a restart that overran though the watchdog's action is `safe_halt`.
#[test]
fn the_fault_of_a_failed_restart_follows_the_rule_of_its_kind() {
    let limit = || RuntimeError::ExecutionLimit {
        kind: ExecutionLimitKind::Work,
        used: 10,
        requested: 1,
        limit: 10,
    };
    for (enabled, error, kept) in [
        (false, limit(), true),
        (true, limit(), false),
        (true, RuntimeError::DivisionByZero, true),
    ] {
        let (mut harness, debug) = with_a_safe_lamp(LAMP_ON);
        let runtime = harness.runtime_mut();
        runtime.set_fault_policy(FaultPolicy::Halt);
        runtime.set_watchdog_policy(WatchdogPolicy {
            enabled,
            timeout: Duration::from_millis(60_000),
            action: WatchdogAction::SafeHalt,
        });
        runtime.execute_cycle().expect("the cycle runs");

        let reported = runtime.halts_with(error.clone(), false);

        assert_eq!(reported, error);
        let after = debug.latest_io_snapshot().expect("a snapshot");
        assert_eq!(
            (lamp(&after), after.safe_state),
            (Value::Bool(kept), !kept),
            "{error:?}, watchdog enabled: {enabled}"
        );
    }
}
