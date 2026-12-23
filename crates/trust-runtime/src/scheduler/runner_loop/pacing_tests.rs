//! The cycle grid of the hosted scheduler (specification 10 §4.3; specification 34 CYCLE-03): a
//! wake that comes late does not move the next cycle. The tests build a program, which needs the
//! toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use trust_runtime_services::cycle_step::{StepRefusal, StepRequest};

use super::*;
use crate::debug::{DebugControl, RuntimeEvent};
use crate::harness::TestHarness;
use crate::io::IoAddress;
use crate::retain::RetainStore;
use crate::runtime::RetainSnapshot;

/// A clock whose sleep wakes 1 ms after its deadline, as a late wake of the operating system.
#[derive(Clone, Debug, Default)]
struct LateClock(Arc<Mutex<i64>>);

impl Clock for LateClock {
    fn now(&self) -> Duration {
        Duration::from_nanos(*recover_mutex_lock(self.0.lock()))
    }

    fn sleep_until(&self, deadline: Duration) {
        *recover_mutex_lock(self.0.lock()) = deadline.as_nanos() + 1_000_000;
    }

    fn wake(&self) {}
}

#[test]
fn a_late_wake_does_not_move_the_cycle_grid() {
    // Specification 10 §4.3 and specification 34 CYCLE-03: the resource samples its tasks on a
    // fixed grid of the cycle interval. Every sleep here wakes 1 ms late: the cycles start 1 ms
    // after each 10 ms boundary, never later. Catches pacing one interval after the cycle's
    // start, which drifts 1 ms per cycle (0, 11, 22, 33 ms) and loses a 10 ms activation every
    // ten cycles.
    let runtime = crate::harness::TestHarness::from_source("PROGRAM Main\nEND_PROGRAM\n")
        .expect("build the runner fixture")
        .into_runtime();
    let runner = ResourceRunner::new(runtime, LateClock::default(), Duration::from_millis(10));
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(ResourceState::Boot));
    let last_error = Arc::new(Mutex::new(None));
    let supervision = Arc::new(supervisor::ScanSupervision::new(
        Arc::clone(&state),
        Arc::clone(&last_error),
    ));
    let starts = Arc::new(Mutex::new(Vec::new()));
    let starts_of_cycles = Arc::clone(&starts);
    let stop_after = Arc::clone(&stop);
    run_resource_loop_core(
        runner,
        stop,
        state,
        last_error,
        supervision,
        move |runtime| {
            let mut starts = recover_mutex_lock(starts_of_cycles.lock());
            starts.push(runtime.current_time().as_millis());
            if starts.len() == 6 {
                stop_after.store(true, Ordering::SeqCst);
            }
            Ok(())
        },
    );
    assert_eq!(*recover_mutex_lock(starts.lock()), [0, 11, 21, 31, 41, 51]);
}

/// A clock whose sleeps wake at their deadlines, except the second, which wakes 15 ms late, as an
/// operating system that delays one wake by more than a cycle interval, and the third, which wakes
/// 6 ms late.
#[derive(Clone, Debug, Default)]
struct LateWakesClock {
    now: Arc<Mutex<i64>>,
    sleeps: Arc<Mutex<u32>>,
}

impl Clock for LateWakesClock {
    fn now(&self) -> Duration {
        Duration::from_nanos(*recover_mutex_lock(self.now.lock()))
    }

    fn sleep_until(&self, deadline: Duration) {
        let mut sleeps = recover_mutex_lock(self.sleeps.lock());
        *sleeps += 1;
        let late = match *sleeps {
            2 => 15_000_000,
            3 => 6_000_000,
            _ => 0,
        };
        *recover_mutex_lock(self.now.lock()) = deadline.as_nanos() + late;
    }

    fn wake(&self) {}
}

/// A clock whose sleeps wake at their deadlines; a test moves it on to make a cycle run long.
#[derive(Clone, Debug, Default)]
struct ExactClock(Arc<Mutex<i64>>);

impl Clock for ExactClock {
    fn now(&self) -> Duration {
        Duration::from_nanos(*recover_mutex_lock(self.0.lock()))
    }

    fn sleep_until(&self, deadline: Duration) {
        *recover_mutex_lock(self.0.lock()) = deadline.as_nanos();
    }

    fn wake(&self) {}
}

/// A program whose 10 ms task counts its runs.
const PERIODIC: &str = "
CONFIGURATION Plant
VAR_GLOBAL
    Runs : DINT;
END_VAR
RESOURCE Line ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION

PROGRAM Main
VAR_EXTERNAL
    Runs : DINT;
END_VAR
Runs := Runs + DINT#1;
END_PROGRAM
";

/// What the loop gave [`PERIODIC`] in its cycles.
#[derive(Debug, Default, PartialEq, Eq)]
struct Cycles {
    /// When each cycle started, in ms of the program's time.
    starts: Vec<i64>,
    /// How often the task had run since the program's last start when each cycle ended.
    runs: Vec<i32>,
    /// The activations that the task missed, as the log names them.
    missed: u64,
}

/// Runs six cycles of [`PERIODIC`] on `clock` in a resource of 10 ms that restarts its program after a
/// fault, calling `during` with the number of each cycle that ran, whose error is the cycle's.
fn six_cycles<C: Clock + Clone>(
    clock: C,
    during: impl Fn(usize) -> Result<(), RuntimeError>,
) -> Cycles {
    let mut runtime = crate::harness::TestHarness::from_source(PERIODIC)
        .expect("build the runner fixture")
        .into_runtime();
    runtime.set_fault_policy(crate::watchdog::FaultPolicy::Restart);
    let debug = crate::debug::DebugControl::new();
    runtime.set_debug_control(debug.clone());
    let runner = ResourceRunner::new(runtime, clock, Duration::from_millis(10));
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(ResourceState::Boot));
    let last_error = Arc::new(Mutex::new(None));
    let supervision = Arc::new(supervisor::ScanSupervision::new(
        Arc::clone(&state),
        Arc::clone(&last_error),
    ));
    let cycles = Arc::new(Mutex::new(Cycles::default()));
    let seen = Arc::clone(&cycles);
    let stop_after = Arc::clone(&stop);
    run_resource_loop_core(
        runner,
        stop,
        state,
        last_error,
        supervision,
        move |runtime| {
            let mut seen = recover_mutex_lock(seen.lock());
            seen.starts.push(runtime.current_time().as_millis());
            runtime.execute_cycle()?;
            let runs = runtime
                .read_variable("Runs")
                .expect("the count of the runs");
            let Value::DInt(runs) = runs else {
                panic!("the count is {runs:?}");
            };
            seen.runs.push(runs);
            for event in debug.drain_runtime_events() {
                if let crate::debug::RuntimeEvent::TaskOverrun { missed, .. } = event {
                    seen.missed += missed;
                }
            }
            if seen.starts.len() == 6 {
                stop_after.store(true, Ordering::SeqCst);
            }
            during(seen.starts.len())
        },
    );
    std::mem::take(&mut *recover_mutex_lock(cycles.lock()))
}

/// A clock that first reads 37 ms, as when a program's first cycle starts that long after its load,
/// while the runtime opens its services, and whose second sleep wakes 4 ms late.
#[derive(Clone, Debug)]
struct SlowStartClock {
    now: Arc<Mutex<i64>>,
    sleeps: Arc<Mutex<u32>>,
}

impl Default for SlowStartClock {
    fn default() -> Self {
        Self {
            now: Arc::new(Mutex::new(37_000_000)),
            sleeps: Arc::default(),
        }
    }
}

impl Clock for SlowStartClock {
    fn now(&self) -> Duration {
        Duration::from_nanos(*recover_mutex_lock(self.now.lock()))
    }

    fn sleep_until(&self, deadline: Duration) {
        let mut sleeps = recover_mutex_lock(self.sleeps.lock());
        *sleeps += 1;
        let late = if *sleeps == 2 { 4_000_000 } else { 0 };
        *recover_mutex_lock(self.now.lock()) = deadline.as_nanos() + late;
    }

    fn wake(&self) {}
}

#[test]
fn a_programs_time_begins_with_its_first_cycle() {
    // Specification 10 §4.3: a start begins the program's time, its tasks' timing and the grid at the
    // start of its first cycle. That cycle starts when the clock reads 37 ms, which is the program's
    // 0 ms; the cycles go on at 10, 24 (a wake 4 ms late), 30, 40 and 50 ms, and a 10 ms task is due
    // in every one and misses none. Catches a time that begins with the program's load: the first
    // cycle is then at 37 ms, and the task counts its deadlines of 0, 10 and 20 ms as missed, as the
    // nightly load test showed on a runner whose services took 168 ms to open (23 December 2026);
    // and a grid off the task's deadlines, whose late wake can pass the deadline of 30 ms, so that
    // the cycle after it finds the task not yet due (the macOS runs of `tutorial_ctl_commands.rs`,
    // 28 October 2026).
    let expected = Cycles {
        starts: vec![0, 10, 24, 30, 40, 50],
        runs: vec![1, 2, 3, 4, 5, 6],
        missed: 0,
    };
    assert_eq!(six_cycles(SlowStartClock::default(), |_| Ok(())), expected);
}

#[test]
fn a_wake_late_by_more_than_an_interval_skips_the_boundaries_it_missed() {
    // Specification 10 §4.3: a cycle that starts a whole interval or more after its nominal start
    // takes the last boundary of the grid at or before its start, so the grid stays on the tasks'
    // deadlines. On a 10 ms grid the cycles start at 0 and 10 ms; the wake for 20 ms comes at
    // 35 ms, a cycle on the boundary of 30 ms, and the wake for 40 ms comes 6 ms late. A 10 ms task
    // whose timing begins at the first cycle is then due in every cycle, the first included, and
    // counts the activation of 20 ms as missed.
    // Catches a grid that begins again at 35 ms: the 6 ms late wake then comes at 51 ms, past the
    // task's deadline of 50 ms, and the cycle of 55 ms finds the task not yet due yet counts as a
    // scan.
    let expected = Cycles {
        starts: vec![0, 10, 35, 46, 50, 60],
        runs: vec![1, 2, 3, 4, 5, 6],
        missed: 1,
    };
    assert_eq!(six_cycles(LateWakesClock::default(), |_| Ok(())), expected);
}

#[test]
fn a_cycle_that_overruns_its_interval_keeps_the_grid() {
    // Specification 10 §4.3: a cycle that ends after the next nominal start makes the next cycle
    // start at once, on the last boundary of the grid at or before its start. On a 10 ms grid the
    // cycle of 10 ms runs until 35 ms, past the boundaries of 20 and 30 ms: the next cycle starts
    // at once at 35 ms on the boundary of 30 ms, and the grid goes on at 40, 50 and 60 ms, where a
    // 10 ms task is due in every cycle and counts the activation of 20 ms as missed. Catches a grid
    // that goes on from the moment the overrun ended (45, 55 and 65 ms), which the following cycles
    // reach a little after their nominal starts, off the task's deadlines, so that one that wakes
    // just before a deadline finds the task not yet due yet counts as a scan (the macOS runs of
    // `computer_stopped_keeps_runtime_up.rs` and `runner_transcript_parity.rs`, 27 October 2026).
    let clock = ExactClock::default();
    let moved = clock.clone();
    let cycles = six_cycles(clock, move |cycle| {
        if cycle == 2 {
            *recover_mutex_lock(moved.0.lock()) = 35_000_000;
        }
        Ok(())
    });
    let expected = Cycles {
        starts: vec![0, 10, 35, 40, 50, 60],
        runs: vec![1, 2, 3, 4, 5, 6],
        missed: 1,
    };
    assert_eq!(cycles, expected);
}

#[test]
fn a_restart_begins_the_cycle_grid_again_at_its_first_cycle() {
    // Specification 10 §4.3: a restart begins the grid again at the start of its first cycle,
    // where the tasks' timing begins again. Every sleep wakes 1 ms late. The first three cycles start
    // at 0, 11 and 21 ms on the grid of 0; a warm restart asked for in the third is taken at the
    // next pass, whose cycle starts at 31 ms, so the next nominal starts are 41 and 51 ms, and the
    // late wakes start those cycles at 42 and 52 ms. Catches a restart that keeps the old grid (41
    // and 51 ms), whose first cycle after the restart's comes less than an interval after the
    // restart, before the restarted tasks are due (the transcript of
    // `runner_transcript_parity.rs`, 23 October 2026).
    let runtime = crate::harness::TestHarness::from_source("PROGRAM Main\nEND_PROGRAM\n")
        .expect("build the runner fixture")
        .into_runtime();
    let restart = Arc::new(Mutex::new(None));
    let runner = ResourceRunner::new(runtime, LateClock::default(), Duration::from_millis(10))
        .with_restart_signal(Arc::clone(&restart));
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(ResourceState::Boot));
    let last_error = Arc::new(Mutex::new(None));
    let supervision = Arc::new(supervisor::ScanSupervision::new(
        Arc::clone(&state),
        Arc::clone(&last_error),
    ));
    let starts = Arc::new(Mutex::new(Vec::new()));
    let starts_of_cycles = Arc::clone(&starts);
    let stop_after = Arc::clone(&stop);
    run_resource_loop_core(
        runner,
        stop,
        state,
        last_error,
        supervision,
        move |runtime| {
            let mut starts = recover_mutex_lock(starts_of_cycles.lock());
            starts.push(runtime.current_time().as_millis());
            if starts.len() == 3 {
                *recover_mutex_lock(restart.lock()) = Some(crate::RestartMode::Warm);
            }
            if starts.len() == 6 {
                stop_after.store(true, Ordering::SeqCst);
            }
            Ok(())
        },
    );
    assert_eq!(*recover_mutex_lock(starts.lock()), [0, 11, 21, 31, 42, 52]);
}

#[test]
fn an_automatic_restart_begins_the_tasks_timing_when_its_first_cycle_starts() {
    // Specification 10 §4.3: a recovery from a fault by a restart begins the tasks' timing, and the
    // grid with it, at the moment its first cycle starts. Every sleep wakes 1 ms late. The first
    // three cycles start at 0, 11 and 21 ms, and the third fails; the fault policy restarts the
    // program at 21 ms and waits its backoff of one cycle interval (specification 11 §6.6), until
    // 32 ms. The first cycle after the restart starts at 32 ms, where the timing begins, so the
    // next nominal starts are 42 and 52 ms, the late wakes start those cycles at 43 and 53 ms, and
    // a 10 ms task is due in the first cycle, its first deadline, and in the two after it, missing
    // none. Catches a restart that begins the timing when it ends, at 21 ms, before its backoff:
    // the grid of 21 ms puts those cycles at 42 and 52 ms, and its task counts the deadline of
    // 21 ms as missed in the first cycle (the Windows run of `runner_transcript_parity.rs`,
    // 29 October 2026, where the operating system held the scan thread between a restart's end and
    // its first cycle).
    let cycles = six_cycles(LateClock::default(), |cycle| {
        if cycle == 3 {
            return Err(RuntimeError::DivisionByZero);
        }
        Ok(())
    });
    let expected = Cycles {
        starts: vec![0, 11, 21, 32, 43, 53],
        runs: vec![1, 2, 3, 1, 2, 3],
        missed: 0,
    };
    assert_eq!(cycles, expected);
}

/// Specification 10 §4.8: `TIME()` in an initialization is the logical time that the program goes on with.
/// Here the last scan ran at 10 ms, the program was paused, and a restart comes when its time is 5010 ms:
/// `FB_init` reads 5010 ms. A restart that fails at 6000 ms leaves the program and its time as they were.
/// Catches an initialization that reads the time of the last scan, whose first scan then finds five seconds
/// gone by, and a time that a failed restart moved on.
#[test]
fn a_restart_in_place_initializes_the_program_at_the_time_of_the_restart() {
    let source = "
VAR_GLOBAL RETAIN
    asked : INT;
END_VAR
FUNCTION_BLOCK FB_Starts
VAR_OUTPUT
    Began : TIME;
END_VAR
VAR
    ratio : INT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
Began := TIME();
ratio := 10 / (1 - asked);
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    starts : FB_Starts;
END_VAR
END_PROGRAM
";
    let session = crate::harness::CompileSession::from_source(source)
        .with_conversion_profile(crate::stdlib::conversions::ConversionProfile::Codesys);
    let runtime = crate::harness::TestHarness::from_session(session)
        .expect("build the runner fixture")
        .into_runtime();
    let clock = ExactClock::default();
    let mut runner = ResourceRunner::new(runtime, clock.clone(), Duration::from_millis(10));
    // The program's first cycle starts when the clock reads 0.
    runner.take_grid_origin(Duration::ZERO);
    runner.runtime.set_current_time(Duration::from_millis(10));
    runner.runtime.execute_cycle().expect("a scan");
    let is_at = |runner: &ResourceRunner<ExactClock>, time| {
        let time = Duration::from_millis(time);
        let began = runner.runtime.read_variable("Main.starts.Began");
        assert_eq!(began, Ok(Value::Time(time)));
        assert_eq!(runner.runtime.current_time(), time);
    };

    clock.sleep_until(Duration::from_millis(5010));
    assert_eq!(runner.restart(crate::RestartMode::Warm), Ok(()));
    is_at(&runner, 5010);

    runner
        .runtime
        .write_variable("asked", &Value::Int(1))
        .expect("the write is taken");
    clock.sleep_until(Duration::from_millis(6000));
    let failed = runner.restart(crate::RestartMode::Warm);
    assert_eq!(failed, Err(RuntimeError::DivisionByZero));
    is_at(&runner, 5010);
}

#[test]
fn a_start_after_a_stop_begins_the_cycle_grid_again_at_its_first_cycle() {
    // Specification 10 §4.3 and specification 34 STATE-08: a start of the stopped program begins the
    // grid again at the start of its first cycle. Every sleep wakes 1 ms late, and the stopped wait
    // polls on its own, so the clock stands at 31 ms while the program is stopped. The first three
    // cycles start at 0, 11 and 21 ms; a `shutdown` asked for in the third stops the program at the
    // next pass, and a `restart` taken while it is stopped starts it at 31 ms, where its time begins at
    // zero, so its next nominal starts are 10 and 20 ms, and the late wakes start those cycles at 11 and
    // 21 ms. The runner has no loader, so it starts the program that it holds. Catches a start that
    // keeps the time of the program it stopped (31, 42 and 52 ms), its grid (10 and 20 ms), or the
    // boundary of the last cycle before the stop, which a long stop puts in the past and which then
    // starts a second cycle at once after the first.
    let runtime = crate::harness::TestHarness::from_source("PROGRAM Main\nEND_PROGRAM\n")
        .expect("build the runner fixture")
        .into_runtime();
    let restart = Arc::new(Mutex::new(None));
    let runner = ResourceRunner::new(runtime, LateClock::default(), Duration::from_millis(10))
        .with_restart_signal(Arc::clone(&restart));
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(ResourceState::Boot));
    let last_error = Arc::new(Mutex::new(None));
    let supervision = Arc::new(supervisor::ScanSupervision::new(
        Arc::clone(&state),
        Arc::clone(&last_error),
    ));
    let starts = Arc::new(Mutex::new(Vec::new()));
    let starts_of_cycles = Arc::clone(&starts);
    let stop_after = Arc::clone(&stop);
    let stop_program = Arc::clone(&supervision);
    std::thread::scope(|scope| {
        // Takes the place of the control plane: once the program reads Stopped, `restart cold`.
        let watched = Arc::clone(&state);
        let start = Arc::clone(&restart);
        scope.spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while *recover_mutex_lock(watched.lock()) != ResourceState::Stopped
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            *recover_mutex_lock(start.lock()) = Some(crate::RestartMode::Cold);
        });
        run_resource_loop_core(
            runner,
            stop,
            state,
            last_error,
            supervision,
            move |runtime| {
                let mut starts = recover_mutex_lock(starts_of_cycles.lock());
                starts.push(runtime.current_time().as_millis());
                if starts.len() == 3 {
                    stop_program.request_program_stop();
                }
                if starts.len() == 6 {
                    stop_after.store(true, Ordering::SeqCst);
                }
                Ok(())
            },
        );
    });
    assert_eq!(*recover_mutex_lock(starts.lock()), [0, 11, 21, 0, 11, 21]);
}

/// Specification 10 §4.3: the tasks' timing begins again with the first cycle after a restart, also when an
/// embedder ticks the cycles. The 10 ms task runs at 0 and 10 ms, where the program restarts, and the next
/// tick comes at 40 ms. Catches a timing that begins when the restart ends, whose task counts its deadlines of
/// 10, 20 and 30 ms as missed.
#[test]
fn a_tick_after_a_restart_begins_the_tasks_timing() {
    let mut runtime = TestHarness::from_source(PERIODIC)
        .expect("build the runner fixture")
        .into_runtime();
    let debug = DebugControl::new();
    runtime.set_debug_control(debug.clone());
    let clock = ManualClock::new();
    let mut runner = ResourceRunner::new(runtime, clock.clone(), Duration::from_millis(10));
    for time in [0, 10] {
        clock.set_time(Duration::from_millis(time));
        runner.tick().expect("a scan");
    }

    runner
        .restart(crate::RestartMode::Warm)
        .expect("the program restarts");
    clock.set_time(Duration::from_millis(40));
    runner.tick().expect("a scan");

    let runs = runner.runtime.read_variable("Runs");
    assert_eq!(runs, Ok(Value::DInt(1)));
    let events = debug.drain_runtime_events();
    let missed = |event: &RuntimeEvent| matches!(event, RuntimeEvent::TaskOverrun { .. });
    assert!(!events.iter().any(missed), "{events:?}");
}

/// A retain file that does not read.
#[derive(Debug)]
struct Damaged;

impl RetainStore for Damaged {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        Err(RuntimeError::RetainStore("the file is damaged".into()))
    }

    fn store(&self, _snapshot: &RetainSnapshot) -> Result<(), RuntimeError> {
        Ok(())
    }
}

/// Specification 34 STATE-08 and specification 11, "Safe state in the reads": a program that starts after a stop
/// begins its time at zero, and the reads show nothing of the run before until its first scan has completed. A
/// start that fails, here since the retain file does not read, leaves the stopped program as it was. The runner
/// has no loader, as in the simulator of VS Code. Catches a failed start that sets the program's time back, and
/// a started program whose reads show the last scan before the stop.
#[test]
fn a_start_after_a_stop_begins_anew_only_when_it_succeeds() {
    let mut runtime = TestHarness::from_source("PROGRAM Main\nEND_PROGRAM\n")
        .expect("build the runner fixture")
        .into_runtime();
    let debug = DebugControl::new();
    runtime.set_debug_control(debug.clone());
    let clock = ExactClock::default();
    let mut runner = ResourceRunner::new(runtime, clock.clone(), Duration::from_millis(10));
    runner.take_grid_origin(Duration::ZERO);
    let scan = Duration::from_millis(10);
    runner.runtime.set_current_time(scan);
    runner.runtime.execute_cycle().expect("a scan");
    runner
        .runtime
        .set_retain_store(Some(Box::new(Damaged)), None)
        .expect("the store is taken");
    runner.reload_required = true;
    clock.sleep_until(Duration::from_millis(500));

    let failed = runner.restart_or_reload(crate::RestartMode::Warm);

    let damaged = RuntimeError::RetainStore("the file is damaged".into());
    assert_eq!(failed, Err(damaged));
    assert_eq!(runner.runtime.current_time(), scan);
    assert!(debug.latest_io_snapshot().is_some());

    let started = runner.restart_or_reload(crate::RestartMode::Cold);

    assert_eq!(started, Ok(()));
    assert_eq!(runner.runtime.current_time(), Duration::ZERO);
    assert!(debug.latest_io_snapshot().is_none());
}

/// Specification 11 §6.8.1: the program's time never runs backwards across its steps, also after a step whose
/// scan ran and whose watched address then cannot be read: no variable of the program lies at `%MW1.2.9`. Catches
/// a step at 20 ms after the one at 30 ms.
#[test]
fn a_step_whose_reading_fails_has_moved_the_programs_time_on() {
    let runtime = TestHarness::from_source("PROGRAM Main\nEND_PROGRAM\n")
        .expect("build the runner fixture")
        .into_runtime();
    let clock = ExactClock::default();
    let mut runner = ResourceRunner::new(runtime, clock, Duration::from_millis(10));
    let mut steps = stepped::Steps::default();
    let mut step = |time, restart, watch: &[&str]| {
        let addresses = watch.iter().map(|text| {
            let address = IoAddress::parse(text).expect("the address parses");
            ((*text).into(), address)
        });
        let request = StepRequest {
            time: Duration::from_millis(time),
            restart,
            inputs: Vec::new(),
            direct_inputs: Vec::new(),
            watch: Vec::new(),
            watch_direct: addresses.collect(),
            run: None,
            io: false,
        };
        stepped::step(&mut runner, &request, &mut steps)
    };
    let first = step(10, Some(crate::RestartMode::Cold), &[]);
    assert!(first.is_ok(), "{first:?}");

    let unread = step(30, None, &["%MW1.2.9"]);

    assert!(
        matches!(unread, Err(StepRefusal::Read { .. })),
        "{unread:?}"
    );
    assert_eq!(step(20, None, &[]), Err(StepRefusal::TimeBefore));
    let next = step(30, None, &[]);
    assert!(next.is_ok(), "{next:?}");
}
