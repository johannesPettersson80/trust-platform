use std::sync::{Arc, Mutex};

use super::{
    Clock, ProgramLoader, ResourceRunner, ResourceState, ScaledClock, StartedProgram, StdClock,
};
use crate::value::Duration;
use crate::watchdog::HangAction;
use crate::{CompiledRuntime, RestartMode};

#[test]
fn scaled_clock_clamps_zero_to_one() {
    let clock = ScaledClock::new(0);
    assert_eq!(clock.scale(), 1);
}

#[test]
fn scaled_clock_sleeps_faster_than_std_clock() {
    let std_clock = StdClock::new();
    let std_deadline = Duration::from_millis(200);
    let std_start = std::time::Instant::now();
    std_clock.sleep_until(std_deadline);
    let std_elapsed = std_start.elapsed();

    let scaled_clock = ScaledClock::new(20);
    let scaled_deadline = Duration::from_millis(20);
    let scaled_start = std::time::Instant::now();
    scaled_clock.sleep_until(scaled_deadline);
    let scaled_elapsed = scaled_start.elapsed();

    assert!(std_elapsed >= std::time::Duration::from_millis(10));
    assert!(scaled_elapsed < std_elapsed);
}

#[test]
fn scaled_clock_now_is_monotonic() {
    let clock = ScaledClock::new(10);
    let first = clock.now();
    std::thread::sleep(std::time::Duration::from_millis(2));
    let second = clock.now();
    assert!(second.as_nanos() >= first.as_nanos());
}

/// Waits until `condition` holds, and fails with `what` after ten seconds instead of hanging.
fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !condition() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A loader that puts the program that does nothing into the slot and starts it in the mode of the
/// restart, as the loader of a launch starts the installed program, and records the modes it was
/// asked for.
fn recording_loader(modes: Arc<Mutex<Vec<RestartMode>>>) -> ProgramLoader {
    Box::new(move |slot, mode| {
        modes.lock().expect("recorded modes").push(mode);
        let mut installed = CompiledRuntime::without_program("INSTALLED")?;
        installed.restart(mode)?;
        *slot = installed;
        Ok(StartedProgram {
            cycle_interval: Duration::from_millis(1),
            time_scale: 1,
            simulation: None,
            hang_action: HangAction::default(),
        })
    })
}

/// The runner of a resource that holds no program, with the loader that `modes` records.
fn runner_without_a_program(
    signal: &Arc<Mutex<Option<RestartMode>>>,
    modes: &Arc<Mutex<Vec<RestartMode>>>,
) -> ResourceRunner<StdClock> {
    ResourceRunner::new(
        CompiledRuntime::without_program("RESOURCE").expect("the program that does nothing"),
        StdClock::new(),
        Duration::from_millis(1),
    )
    .with_restart_signal(Arc::clone(signal))
    .with_program_loader(recording_loader(Arc::clone(modes)))
    .without_program("missing program.tpi", None)
}

/// Specification 11 §6.8, the first bullet, and 34 STATE-08: the resource of a project that holds no
/// program starts `Stopped` with no fault, as after a `shutdown`, and loads nothing until a
/// `restart`; that restart goes through the loader in its mode and starts the program, so the
/// resource runs. Catches a resource that starts `Running` the program that does nothing, one that
/// starts faulted, one whose restart does not reload (`reload_required` unset), and a control that
/// does not report why the resource holds no program.
#[test]
fn a_resource_without_a_program_starts_stopped_and_loads_the_installed_program_at_its_first_restart(
) {
    let signal = Arc::new(Mutex::new(None));
    let modes = Arc::new(Mutex::new(Vec::new()));
    let mut handle = runner_without_a_program(&signal, &modes)
        .spawn("without-a-program")
        .expect("spawn the resource");
    let control = handle.control();

    wait_until("the stopped state", || {
        control.state() == ResourceState::Stopped
    });
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(control.state(), ResourceState::Stopped);
    assert!(control.last_error().is_none(), "no program is no fault");
    assert_eq!(control.missing_program(), Some("missing program.tpi"));
    assert!(
        modes.lock().expect("recorded modes").is_empty(),
        "nothing loads before the first restart"
    );

    *signal.lock().expect("restart signal") = Some(RestartMode::Cold);
    wait_until("the running state", || {
        control.state() == ResourceState::Running
    });
    assert_eq!(*modes.lock().expect("recorded modes"), [RestartMode::Cold]);
    assert!(control.last_error().is_none());

    handle.stop();
    handle.join().expect("the scan thread ends");
}

/// Specification 34 STATE-08: an exit request ends the scan thread of a resource that holds no
/// program, which has no program to stop, so the resource ends `Stopped` with no fault, which is
/// the exit status 0 of the process. Catches a thread that waits for a restart that the exit does not
/// wake, and an exit that records a fault for the program that never started.
#[test]
fn an_exit_request_ends_a_resource_without_a_program_stopped_and_without_a_fault() {
    let signal = Arc::new(Mutex::new(None));
    let modes = Arc::new(Mutex::new(Vec::new()));
    let mut handle = runner_without_a_program(&signal, &modes)
        .spawn("without-a-program-exit")
        .expect("spawn the resource");
    let control = handle.control();
    wait_until("the stopped state", || {
        control.state() == ResourceState::Stopped
    });

    handle.stop();
    handle.join().expect("the scan thread ends");

    assert_eq!(handle.state(), ResourceState::Stopped);
    assert!(handle.last_error().is_none());
    assert!(
        modes.lock().expect("recorded modes").is_empty(),
        "the exit loads no program"
    );
}

/// Specification 34 STATE-08: a restart that was queued before the resource without a program
/// started, while its state read `Ready`, had no program to restart, and a stop drops the restart
/// queued for the program it stops, so the resource drops it: it waits `Stopped` with no fault and
/// loads nothing. Catches a resource that loads the installed program, which is no program yet,
/// for a request that came too early, and so faults at its start.
#[test]
fn a_restart_queued_before_a_resource_without_a_program_starts_is_dropped() {
    let signal = Arc::new(Mutex::new(Some(RestartMode::Cold)));
    let modes = Arc::new(Mutex::new(Vec::new()));
    let mut handle = runner_without_a_program(&signal, &modes)
        .spawn("without-a-program-early-restart")
        .expect("spawn the resource");
    let control = handle.control();

    wait_until("the stopped state", || {
        control.state() == ResourceState::Stopped
    });
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(control.state(), ResourceState::Stopped);
    assert!(control.last_error().is_none());
    assert!(modes.lock().expect("recorded modes").is_empty());
    assert_eq!(*signal.lock().expect("restart signal"), None);

    handle.stop();
    handle.join().expect("the scan thread ends");
}
