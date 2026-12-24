//! What follows a fault that no scan latched, and one that a command follows (specification 11 §6.6). The
//! tests build a program, which needs the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::{Arc, Mutex};

use trust_runtime_services::method_call::{MethodCall, MethodCallRefusal};

use super::*;
use crate::debug::{DebugControl, RuntimeEvent};
use crate::harness::{CompileSession, SourceFile, TestHarness};
use crate::metrics::RuntimeMetrics;
use crate::runtime::communication_worker::stand_ins::wait_until;
use crate::stdlib::conversions::ConversionProfile;
use crate::value::Value;
use crate::watchdog::{FaultPolicy, WatchdogAction, WatchdogPolicy};

/// An instance whose method divides by zero.
const FAILS: &str = "
INTERFACE IRun
METHOD Run : INT
END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Motor IMPLEMENTS IRun
VAR
    Zero : INT;
END_VAR
METHOD PUBLIC Run : INT
    Run := 1 / Zero;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Motor : FB_Motor;
END_VAR
END_PROGRAM
";

/// A runner of the program [`FAILS`] on the wall clock, with its Live Values and its counters.
fn runner() -> (
    ResourceRunner<StdClock>,
    DebugControl,
    Arc<Mutex<RuntimeMetrics>>,
) {
    let mut runtime = TestHarness::from_source(FAILS)
        .expect("the program compiles")
        .into_runtime();
    let debug = DebugControl::new();
    runtime.set_debug_control(debug.clone());
    let metrics = Arc::new(Mutex::new(RuntimeMetrics::new()));
    runtime.set_metrics_sink(Arc::clone(&metrics));
    let runner = ResourceRunner::new(runtime, StdClock::new(), Duration::from_millis(1));
    (runner, debug, metrics)
}

/// The stable codes of the faults that `debug` logged (specification 44, Appendix A).
fn logged(debug: &DebugControl) -> Vec<String> {
    let code = |event: &RuntimeEvent| match event {
        RuntimeEvent::Fault { fault, .. } => Some(fault.code.as_str().to_string()),
        _ => None,
    };
    let events = debug.drain_runtime_events();
    events.iter().filter_map(code).collect()
}

/// Specification 11 §6.6, "Watchdog policy": a cycle that returns after the watchdog's time is a fault as any
/// other, also when the action restarts the program: latched, logged and counted once. The first cycle
/// returns after 250 ms with a timeout of 200 ms. Catches a program that starts again, its counters and
/// states at their starting values, with nothing in the log that says why.
#[test]
fn an_overrun_that_restarts_the_program_is_logged_and_counted_once() {
    let (mut runner, debug, metrics) = runner();
    runner.program_mut().set_watchdog_policy(WatchdogPolicy {
        enabled: true,
        timeout: Duration::from_millis(200),
        action: WatchdogAction::Restart,
    });
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(ResourceState::Boot));
    let last_error = Arc::new(Mutex::new(None));
    let supervision = Arc::new(supervisor::ScanSupervision::new(
        Arc::clone(&state),
        Arc::clone(&last_error),
    ));
    let ends = Arc::clone(&stop);
    let mut generations = Vec::new();
    let ran = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&ran);
    run_resource_loop_core(
        runner,
        stop,
        state,
        Arc::clone(&last_error),
        supervision,
        move |runtime| {
            generations.push(runtime.generation());
            if generations.len() == 1 {
                thread::sleep(std::time::Duration::from_millis(250));
            } else {
                recover_mutex_lock(seen.lock()).append(&mut generations);
                ends.store(true, Ordering::SeqCst);
            }
            Ok(())
        },
    );

    let ran = recover_mutex_lock(ran.lock()).clone();
    assert_eq!(ran.len(), 2);
    assert_ne!(ran[0], ran[1], "the program restarted");
    assert_eq!(logged(&debug), ["runtime_watchdog_timeout"]);
    assert_eq!(recover_mutex_lock(metrics.lock()).snapshot().faults, 1);
    assert_eq!(*recover_mutex_lock(last_error.lock()), None);
}

/// What the loop of a running resource shares with the control plane and the supervisor.
struct Shared {
    stop: AtomicBool,
    state: Arc<Mutex<ResourceState>>,
    last_error: Arc<Mutex<Option<RuntimeError>>>,
    supervision: Arc<supervisor::ScanSupervision>,
}

impl Shared {
    fn running() -> Self {
        let state = Arc::new(Mutex::new(ResourceState::Running));
        let last_error = Arc::new(Mutex::new(None));
        let supervision = supervisor::ScanSupervision::new(state.clone(), last_error.clone());
        Self {
            // A resource that halted would leave its faulted wait at once.
            stop: AtomicBool::new(true),
            state,
            last_error,
            supervision: Arc::new(supervision),
        }
    }

    fn of_the_loop(&self) -> LoopShared<'_> {
        LoopShared {
            stop: &self.stop,
            state: &self.state,
            last_error: &self.last_error,
            supervision: &self.supervision,
        }
    }
}

/// The command that calls the method of [`FAILS`], and where its answer arrives.
fn failing_call() -> (
    ResourceCommand,
    std::sync::mpsc::Receiver<Result<Value, MethodCallRefusal>>,
) {
    let (respond_to, answer) = std::sync::mpsc::channel();
    let call = Box::new(MethodCall {
        instance: "Main.Motor".into(),
        interface: "IRun".into(),
        method: "Run".into(),
        inputs: Vec::new(),
        literals: Vec::new(),
    });
    (ResourceCommand::CallMethod { call, respond_to }, answer)
}

/// Specification 11 §6.6, "Watchdog policy": what follows a fault is decided with its outputs, when it is
/// latched. A method divides by zero under the policy `restart`, which leaves the outputs as they are, and
/// the command after it sets `safe_halt`: the program still restarts, and the new policy is for later faults.
/// Catches a program that halts with its outputs on, since the old policy left them and the new one came too
/// late for them.
#[test]
fn a_policy_set_after_a_fault_does_not_change_what_follows_it() {
    let (mut runner, debug, _) = runner();
    runner.program_mut().set_fault_policy(FaultPolicy::Restart);
    let (sender, commands) = command_channel();
    runner.command_rx = Some(commands);
    let (call, answer) = failing_call();
    let watchdog = runner.program().watchdog_policy();
    let policies = SchedulerPolicies {
        watchdog,
        fault_policy: FaultPolicy::SafeHalt,
        retain_save_interval: None,
    };
    for command in [call, ResourceCommand::UpdateSchedulerPolicies(policies)] {
        try_queue(&sender, command).expect("room in the queue");
    }
    let shared = Shared::running();
    let shared = shared.of_the_loop();
    let fault = drain_commands(&mut runner, &shared, &mut false).expect("the method faulted");
    assert!(answer.recv().expect("the call is answered").is_err());

    let mut restarts = AutomaticRestartLimiter::default();
    let next = handle_cycle_error(&mut runner, &shared, &mut restarts, fault);

    assert_eq!(next, Next::Continue);
    assert!(!runner.program().faulted());
    assert_eq!(runner.program().fault_policy(), FaultPolicy::SafeHalt);
    assert_eq!(logged(&debug), ["runtime_division_by_zero"]);
}

/// The image of the program `source` for an online change.
fn image(source: &str) -> Vec<u8> {
    let work = trust_test_support::unique_temp_path("trust-change-after-a-fault");
    let options = crate::native::Options {
        target: crate::native::Target::this_cpu().expect("this computer's CPU"),
        hooks: true,
    };
    let toolchain = crate::native::Toolchain::find().expect("the toolchain");
    let built = crate::native::build(&[SourceFile::new(source)], &options, &toolchain, &work);
    let _ = std::fs::remove_dir_all(&work);
    built.expect("the program compiles").image
}

/// Specification 11 §6.6 and §6.7.1: an online change that follows a fault in one boundary gives the resource
/// a program without that fault, as one in the faulted wait does. A method divides by zero, and the change
/// after it corrects the method: the program goes on, running or paused as it was, and the fault stays in the
/// log and in the counters. Catches a corrected program that the loop halts for the fault of the one before.
#[test]
fn an_online_change_after_a_fault_in_one_boundary_goes_on() {
    let corrected = image(&FAILS.replace("1 / Zero", "7 + Zero"));
    for (paused, state) in [
        (false, ResourceState::Running),
        (true, ResourceState::Paused),
    ] {
        let (mut runner, debug, metrics) = runner();
        let (sender, commands) = command_channel();
        runner.command_rx = Some(commands);
        let (call, answer) = failing_call();
        let (respond_to, changed) = std::sync::mpsc::channel();
        let change = ResourceCommand::ReloadBytecode {
            bytes: corrected.clone(),
            claim: ReloadClaim::default(),
            respond_to,
        };
        for command in [call, change] {
            try_queue(&sender, command).expect("room in the queue");
        }
        let shared = Shared::running();

        let fault = drain_commands(&mut runner, &shared.of_the_loop(), &mut { paused });

        assert!(answer.recv().expect("the call is answered").is_err());
        assert_eq!(changed.recv(), Ok(Ok(())));
        assert_eq!((fault, runner.program().last_fault()), (None, None));
        assert_eq!(*recover_mutex_lock(shared.state.lock()), state);
        assert_eq!(logged(&debug), ["runtime_division_by_zero"]);
        assert_eq!(recover_mutex_lock(metrics.lock()).snapshot().faults, 1);
    }
}

/// Specification 11 §6.6: a `restart` that fails faults a faulted program anew: the fault is logged, counted and
/// the one that the resource shows. The first scan indexes an array past its end, and `FB_init` divides by zero
/// once that scan has run. Catches a failed recovery that nobody finds in the log.
#[test]
fn a_restart_that_fails_replaces_the_fault_that_it_was_to_recover_from() {
    let source = "
VAR_GLOBAL RETAIN
    Scanned : INT;
END_VAR
FUNCTION_BLOCK FB_Starts
VAR
    Ratio : INT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
Ratio := 10 / (1 - Scanned);
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    Starts : FB_Starts;
    Values : ARRAY[0..2] OF INT;
END_VAR
Scanned := 1;
Values[Scanned + 2] := 1;
END_PROGRAM
";
    let session =
        CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
    let mut runtime = TestHarness::from_session(session)
        .expect("the program compiles")
        .into_runtime();
    let debug = DebugControl::new();
    runtime.set_debug_control(debug.clone());
    let metrics = Arc::new(Mutex::new(RuntimeMetrics::new()));
    runtime.set_metrics_sink(Arc::clone(&metrics));
    let restart = Arc::new(Mutex::new(None));
    let mut handle = ResourceRunner::new(runtime, StdClock::new(), Duration::from_millis(5))
        .with_restart_signal(Arc::clone(&restart))
        .spawn("a-restart-that-fails")
        .expect("the resource starts");
    wait_until("the scan faults", || {
        handle.state() == ResourceState::Faulted
    });
    let scan = handle.last_error();
    assert!(
        matches!(scan, Some(RuntimeError::IndexOutOfBounds { index: 3, .. })),
        "{scan:?}"
    );

    *recover_mutex_lock(restart.lock()) = Some(crate::RestartMode::Warm);
    wait_until("the restart has run", || {
        recover_mutex_lock(restart.lock()).is_none()
    });

    assert_eq!(handle.state(), ResourceState::Faulted);
    assert_eq!(handle.last_error(), Some(RuntimeError::DivisionByZero));
    let faults = ["runtime_index_out_of_bounds", "runtime_division_by_zero"];
    assert_eq!(logged(&debug), faults);
    assert_eq!(recover_mutex_lock(metrics.lock()).snapshot().faults, 2);
    handle.stop();
    handle.join().expect("the scan thread ends");
}
