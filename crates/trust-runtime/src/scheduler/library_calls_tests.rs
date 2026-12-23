//! The library code of a hosted resource at a stop and at a restart (specification 44 NX-29, NX-32 and
//! NX-33; specification 11 section 6.6): a Stop that does not return in time, and the faults that end
//! operations outside a cycle.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration as StdDuration;

use trust_plc_abi::kernel::{LibEntry, StandIn};
use trust_plc_abi::library::LibCx;
use trust_plc_abi::FaultCode;
use trust_runtime_core::error::StableErrorCode;
use trust_runtime_core::fault::{FaultSite, LibraryPart};
use trust_runtime_core::native::library_code::{CallWatch, Idle};

use super::operation_hang_tests::{watchdog, Resource, Setup, DRIVEN, SAFE};
use super::{ResourceRunner, ResourceState, StdClock};
use crate::debug::{DebugControl, RuntimeEvent};
use crate::error::RuntimeError;
use crate::harness::TestHarness;
use crate::runtime::communication_worker::stand_ins::{gated, install, wait_until, Gate};
use crate::value::Duration;
use crate::watchdog::{WatchdogAction, WatchdogPolicy};
use crate::{CompiledRuntime, RestartMode};

/// The resource whose program has the operation `O` and the Stop `S`, after its first scan.
fn resource<O: StandIn, S: StandIn>(watchdog: WatchdogPolicy) -> Resource {
    let entries = [LibEntry::standing_in::<O>(), LibEntry::standing_in::<S>()];
    let resource = Resource::with_library(entries, Setup::under(watchdog));
    wait_until("the program drives its output", || {
        resource.last_output() == Some(DRIVEN)
    });
    resource
}

/// Asks for a warm restart and waits until the supervisor has declared the scan thread hung in it.
fn hang_in_a_restart(resource: &Resource) {
    *resource.restart.lock().expect("the restart signal") = Some(RestartMode::Warm);
    wait_for_the_hang(resource);
}

fn wait_for_the_hang(resource: &Resource) {
    wait_until("the resource is faulted", || {
        resource.handle.state() == ResourceState::Faulted
    });
    let hung = resource.control.hung_call();
    assert_eq!(hung.as_deref(), Some("resource scan thread"));
}

gated!(HungAtAStop, HUNG_AT_A_STOP);

/// NX-33 with specification 34 STATE-08: a Stop that does not return holds the stop up, but not the
/// safe outputs, which the drivers got before. Once it has returned, the stop goes on to its end and has
/// failed, and a restart starts the program again. Catches a machine that runs on until its connections
/// have closed, a hang that nobody reports, and a stop that a late call leaves half done.
#[test]
fn a_hung_stop_holds_a_stop_up_with_its_outputs_safe() {
    let resource = resource::<Idle, HungAtAStop>(watchdog(WatchdogAction::Halt));

    resource.control.stop_program();
    wait_for_the_hang(&resource);
    assert_eq!(resource.last_output(), Some(SAFE));
    HUNG_AT_A_STOP.open();
    wait_until("the Stop has returned", || {
        resource.control.hung_call().is_none()
    });

    assert_eq!(resource.handle.state(), ResourceState::Faulted);
    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::WatchdogTimeout));
    // A restart that was asked for before the stop ended goes with it.
    wait_until("a restart starts the program", || {
        resource.ask_for_a_restart();
        resource.handle.state() == ResourceState::Running
    });
    resource.stop();
}

gated!(HungBeforeAHalt, HUNG_BEFORE_A_HALT);

/// NX-33: a restart whose Stop returned only after the supervisor had declared the scan thread hung is
/// done, and the watchdog's action applies to the program that it started: here the safe outputs and a
/// halt. Catches a program that runs on though its watchdog is to halt it.
#[test]
fn a_hung_stop_at_a_restart_ends_in_the_watchdogs_action() {
    let resource = resource::<Idle, HungBeforeAHalt>(watchdog(WatchdogAction::SafeHalt));

    hang_in_a_restart(&resource);
    assert_eq!(resource.last_output(), Some(DRIVEN));
    HUNG_BEFORE_A_HALT.open();

    wait_until("the safe outputs are driven", || {
        resource.last_output() == Some(SAFE)
    });
    wait_until("the restart is done", || {
        resource
            .restart
            .lock()
            .expect("the restart signal")
            .is_none()
    });
    assert_eq!(resource.handle.state(), ResourceState::Faulted);
    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::WatchdogTimeout));
    resource.stop();
}

/// Restarts the resource of the Stop `S`, which waits at `gate` until the scan thread is declared hung,
/// in the state `before`, and checks that it has the state again after it.
fn restart_through_a_hang<S: StandIn>(gate: &Gate, before: ResourceState) {
    let resource = resource::<Idle, S>(watchdog(WatchdogAction::Restart));
    if before == ResourceState::Paused {
        resource.control.pause().expect("the pause is queued");
        wait_until("the resource is paused", || {
            resource.handle.state() == before
        });
    }

    hang_in_a_restart(&resource);
    gate.open();

    wait_until("the resource goes on", || resource.handle.state() == before);
    assert_eq!(resource.handle.last_error(), None);
    assert_eq!(resource.control.hung_call(), None);
    resource.stop();
}

gated!(HungWhileRunning, HUNG_WHILE_RUNNING);
gated!(HungWhilePaused, HUNG_WHILE_PAUSED);

/// NX-33: the watchdog's action `restart` is the restart that hung: the resource goes on as it was, also
/// a paused one. Catches a resource that shows the hang's fault while its program runs.
#[test]
fn a_hung_stop_at_a_restart_is_the_restart_that_its_watchdog_asks_for() {
    restart_through_a_hang::<HungWhileRunning>(&HUNG_WHILE_RUNNING, ResourceState::Running);
    restart_through_a_hang::<HungWhilePaused>(&HUNG_WHILE_PAUSED, ResourceState::Paused);
}

/// A watchdog that makes the outputs safe, and leaves time to ask for a restart before it does.
fn patient_watchdog() -> WatchdogPolicy {
    WatchdogPolicy {
        timeout: Duration::from_millis(250),
        ..watchdog(WatchdogAction::SafeHalt)
    }
}

/// Waits until `resource` is safe and faulted by its watchdog, and ends it.
fn is_halted_safely(resource: Resource, gate: &Gate) {
    wait_until("the safe outputs are driven", || {
        resource.last_output() == Some(SAFE)
    });
    wait_until("the resource is faulted", || {
        resource.handle.state() == ResourceState::Faulted
    });
    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::WatchdogTimeout));
    gate.open();
    resource.stop();
}

gated!(HoldsARestartUp, HOLDS_A_RESTART_UP);

/// NX-33: a restart waits for the operation that runs, and is abandoned when that one does not return: the
/// watchdog acts as it does between two scans, whatever the fault policy is. Catches outputs that stay on
/// at a program that no longer runs.
#[test]
fn a_restart_that_a_hung_operation_holds_up_ends_in_the_watchdogs_action() {
    let resource = resource::<HoldsARestartUp, Idle>(patient_watchdog());
    HOLDS_A_RESTART_UP.wait_for_a_call();

    *resource.restart.lock().expect("the restart signal") = Some(RestartMode::Warm);

    is_halted_safely(resource, &HOLDS_A_RESTART_UP);
}

gated!(HoldsARecoveryUp, HOLDS_A_RECOVERY_UP);

/// NX-33: so does an automatic restart, though the fault that it was to recover from left the outputs as
/// they were. Here the driver fails at its first image, while the operation runs. Catches a fault whose
/// recovery never comes and that nobody makes safe.
#[test]
fn an_automatic_restart_that_a_hung_operation_holds_up_ends_in_the_watchdogs_action() {
    let entries = [
        LibEntry::standing_in::<HoldsARecoveryUp>(),
        LibEntry::standing_in::<Idle>(),
    ];
    let setup = Setup {
        fails_beside: Some(&HOLDS_A_RECOVERY_UP),
        ..Setup::under(patient_watchdog())
    };

    let resource = Resource::with_library(entries, setup);

    is_halted_safely(resource, &HOLDS_A_RECOVERY_UP);
}

gated!(HoldsTheLastRestartUp, HOLDS_THE_LAST_RESTART_UP);

/// NX-33 and specification 11 section 6.6: the watchdog's action `restart` makes the outputs safe once no
/// restart runs any more. The log still names the operation that held the recovery up. Catches a hang that
/// the log leaves out, and a machine whose outputs stay on after the last restart was given up.
#[test]
fn a_recovery_that_a_hung_operation_holds_up_has_a_fault_that_names_it() {
    let debug = DebugControl::new();
    let setup = Setup {
        fails_beside: Some(&HOLDS_THE_LAST_RESTART_UP),
        debug: Some(&debug),
        ..Setup::under(watchdog(WatchdogAction::Restart))
    };
    let entries = [
        LibEntry::standing_in::<HoldsTheLastRestartUp>(),
        LibEntry::standing_in::<Idle>(),
    ];
    let resource = Resource::with_library(entries, setup);

    wait_until("the resource is faulted", || {
        resource.handle.state() == ResourceState::Faulted
    });

    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::WatchdogTimeout));
    assert_eq!(resource.last_output(), Some(SAFE));
    let events = debug.drain_runtime_events();
    let last = events.iter().rev().find_map(|event| match event {
        RuntimeEvent::Fault { fault, .. } => Some(fault),
        _ => None,
    });
    let last = last.expect("a fault");
    assert_eq!(last.code, StableErrorCode::RuntimeWatchdogTimeout);
    let FaultSite::Library { part, family, .. } = last.site else {
        panic!("the fault names no library code: {:?}", last.site);
    };
    assert_eq!((part, family), (LibraryPart::Operation, 0));
    HOLDS_THE_LAST_RESTART_UP.open();
    resource.stop();
}

/// NX-33: a call that returns after its deadline is late though no supervisor saw it; the deadline is
/// the watchdog's timeout, and a disabled watchdog sets none. Catches a slow Stop that only a hang would
/// report.
#[test]
fn a_call_that_returns_after_its_deadline_is_late() {
    let late = |enabled, timeout| {
        let mut runtime = CompiledRuntime::without_program("RESOURCE").expect("an empty program");
        runtime.set_watchdog_policy(WatchdogPolicy {
            enabled,
            timeout: Duration::from_millis(timeout),
            action: WatchdogAction::Halt,
        });
        let runner = ResourceRunner::new(runtime, StdClock::new(), Duration::from_millis(5));
        let calls = runner.library_calls();
        calls.call_starts();
        std::thread::sleep(StdDuration::from_millis(5));
        let late = calls.call_returned();
        assert!(!calls.declared_hung());
        late
    };

    assert!(late(true, 1));
    assert!(!late(true, 60_000));
    assert!(!late(false, 1));
}

/// Set once the resource is paused; the operation then faults.
static PAUSED: AtomicBool = AtomicBool::new(false);
static FAULTED: AtomicBool = AtomicBool::new(false);

/// An operation that runs every millisecond and divides by zero once [`PAUSED`] is set.
struct FaultsWhilePaused;

impl StandIn for FaultsWhilePaused {
    fn call(cx: &mut LibCx) -> u32 {
        if PAUSED.load(Ordering::SeqCst) {
            FAULTED.store(true, Ordering::SeqCst);
            return FaultCode::DivisionByZero as u32;
        }
        cx.deadline_ns = cx.now_ns + 1_000_000;
        0
    }
}

/// NX-29 and NX-32: the operations run on while the resource is paused, so the fault of one waits for an
/// exchange point that never comes: the stop decides it, and the stopped program keeps it as its root
/// fault. Catches a fault that a stop drops.
#[test]
fn a_fault_that_ended_an_operation_of_a_paused_program_stays_after_its_stop() {
    let resource = resource::<FaultsWhilePaused, Idle>(watchdog(WatchdogAction::Halt));
    resource.control.pause().expect("the pause is queued");
    wait_until("the resource is paused", || {
        resource.handle.state() == ResourceState::Paused
    });

    PAUSED.store(true, Ordering::SeqCst);
    wait_until("the operation faults", || FAULTED.load(Ordering::SeqCst));
    assert_eq!(resource.handle.last_error(), None);
    resource.control.stop_program();

    wait_until("the resource stops", || {
        resource.handle.state() == ResourceState::Stopped
    });
    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::DivisionByZero));
    resource.stop();
}

/// The operation `$name`, which divides by zero, and its calls so far, `$calls`.
macro_rules! divides {
    ($name:ident, $calls:ident) => {
        static $calls: AtomicU32 = AtomicU32::new(0);

        struct $name;

        impl StandIn for $name {
            fn call(_: &mut LibCx) -> u32 {
                $calls.fetch_add(1, Ordering::SeqCst);
                FaultCode::DivisionByZero as u32
            }
        }
    };
}

/// A program after its first scan, with the events it reports, whose `operations` have each divided by
/// zero since, as `calls` counts them.
fn divided(operations: &[LibEntry], calls: &AtomicU32) -> (CompiledRuntime, DebugControl) {
    let mut runtime = TestHarness::from_source("PROGRAM Main\nEND_PROGRAM\n")
        .expect("the program compiles")
        .into_runtime();
    let debug = DebugControl::new();
    runtime.set_debug_control(debug.clone());
    let names = vec!["operation"; operations.len()];
    install(
        &mut runtime,
        operations,
        &names,
        LibEntry::standing_in::<Idle>(),
    );
    runtime.execute_cycle().expect("the first scan runs");
    let expected = u32::try_from(operations.len()).expect("a few operations");
    wait_until("the operations run", || {
        calls.load(Ordering::SeqCst) == expected
    });
    (runtime, debug)
}

/// How many faults `debug` has as events.
fn faults(debug: &DebugControl) -> usize {
    let events = debug.drain_runtime_events();
    let faults = events
        .iter()
        .filter(|event| matches!(event, RuntimeEvent::Fault { .. }));
    faults.count()
}

divides!(DividesInACycle, DIVIDED_IN_A_CYCLE);

/// NX-32: of the faults of two operations that one exchange point decides, the first ends the cycle and
/// the second is an event. Catches a second fault that reaches no log.
#[test]
fn each_fault_that_an_exchange_point_decides_is_an_event() {
    let operations = [LibEntry::standing_in::<DividesInACycle>(); 2];
    let (mut runtime, debug) = divided(&operations, &DIVIDED_IN_A_CYCLE);

    assert_eq!(runtime.execute_cycle(), Err(RuntimeError::DivisionByZero));

    assert_eq!(faults(&debug), 2);
}

divides!(DividesBeforeARestart, DIVIDED_BEFORE_A_RESTART);

/// NX-29 and NX-32: a restart decides the faults that its program's operations ended with, logs them and
/// is the recovery from them: the operation, which the program that ran calls no more, runs again. Catches
/// a fault that the restart forgets, and connections that nobody serves after it.
#[test]
fn a_restart_logs_the_fault_that_it_recovers_from() {
    let operations = [LibEntry::standing_in::<DividesBeforeARestart>()];
    let (mut runtime, debug) = divided(&operations, &DIVIDED_BEFORE_A_RESTART);

    runtime
        .restart(RestartMode::Cold)
        .expect("the program restarts");

    assert_eq!(faults(&debug), 1);
    assert!(!runtime.faulted());
    runtime.execute_cycle().expect("the program runs");
    wait_until("the operation runs again", || {
        DIVIDED_BEFORE_A_RESTART.load(Ordering::SeqCst) == 2
    });
}
