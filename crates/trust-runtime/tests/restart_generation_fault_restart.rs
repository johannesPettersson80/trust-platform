//! Automatic restarts of a faulted resource under `FaultPolicy::Restart` (spec 11 §6.6): bounded
//! to three attempts, one scan each, and never for a contained panic; and the outputs once no restart
//! follows.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};

use trust_runtime::error::RuntimeError;
use trust_runtime::harness::{CompileSession, TestHarness};
use trust_runtime::io::{IoAddress, IoDriver, IoSafeState};
use trust_runtime::scheduler::{Clock, ResourceHandle, ResourceRunner, ResourceState};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::{Duration, Value};
use trust_runtime::watchdog::FaultPolicy;
use trust_runtime::{CompiledRuntime, RestartMode};

/// A program with one input bit, so the input image has the byte the driver reads.
const ONE_INPUT: &str = "
VAR_GLOBAL
    sensor AT %IX0.0 : BOOL;
END_VAR

PROGRAM Main
END_PROGRAM
";

#[derive(Clone, Debug)]
struct StepClock {
    inner: Arc<Mutex<Duration>>,
}

impl StepClock {
    fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Duration::ZERO)),
        }
    }
}

impl Clock for StepClock {
    fn now(&self) -> Duration {
        *self.inner.lock().expect("step clock lock")
    }

    fn sleep_until(&self, deadline: Duration) {
        *self.inner.lock().expect("step clock lock") = deadline;
    }

    fn wake(&self) {}
}

#[derive(Debug)]
struct PersistentFailingReadDriver {
    reads: Arc<AtomicUsize>,
}

impl IoDriver for PersistentFailingReadDriver {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Err(RuntimeError::IoTransport(
            "persistent input transport failure".into(),
        ))
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
}

#[derive(Debug)]
struct PanickingReadDriver {
    reads: Arc<AtomicUsize>,
}

impl IoDriver for PanickingReadDriver {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        panic!("intentional restart-generation panic from input driver");
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
}

fn runtime_with_input_driver(policy: FaultPolicy, driver: Box<dyn IoDriver>) -> CompiledRuntime {
    let mut runtime = TestHarness::from_source(ONE_INPUT)
        .expect("the one-input program compiles")
        .into_runtime();
    runtime.set_fault_policy(policy);
    runtime.add_io_driver("restart-generation-input", driver);
    runtime
}

/// Waits until the resource has faulted, and fails with its state if it never does. The fault comes
/// after the panic hook, which prints a backtrace where `RUST_BACKTRACE` is set, as in CI; on the
/// Windows runners it had not come within 2 s (2 December 2026, #944 and #947, where the whole test
/// took 16 s), as on macOS before `runtime_panic_trace_cases` waited 30 s (24 November 2026). The
/// wait ends as soon as the resource faults, so its bound only limits a resource that never does.
fn wait_for_fault<C>(handle: &ResourceHandle<C>)
where
    C: Clock + Clone,
{
    let deadline = Instant::now() + StdDuration::from_secs(30);
    while handle.state() != ResourceState::Faulted {
        assert!(
            Instant::now() < deadline,
            "the resource did not fault within 30 s; state={:?}, error={:?}",
            handle.state(),
            handle.last_error()
        );
        std::thread::sleep(StdDuration::from_millis(1));
    }
}

/// Spec 11 §6.6: a persistent non-panic cycle fault under FaultPolicy::Restart escalates after three automatic restart attempts with a RestartLimitExceeded error that names the unresolved fault.
#[test]
fn persistent_cycle_fault_escalates_to_restart_limit_after_three_attempts() {
    let reads = Arc::new(AtomicUsize::new(0));
    let runtime = runtime_with_input_driver(
        FaultPolicy::Restart,
        Box::new(PersistentFailingReadDriver { reads }),
    );
    let runner = ResourceRunner::new(runtime, StepClock::new(), Duration::from_millis(1));
    let mut handle = runner
        .spawn("restart-limit-cycle-fault")
        .expect("spawn runner");
    wait_for_fault(&handle);
    assert_eq!(handle.state(), ResourceState::Faulted);
    handle.stop();
    handle.join().expect("runner join");

    // A shutdown of the Faulted resource stops it, and its fault stays in `last_error` until the
    // next start (specification 34 STATE-08; the owner, 23 October 2026).
    assert_eq!(handle.state(), ResourceState::Stopped);
    match handle
        .last_error()
        .expect("restart escalation should set last_error")
    {
        RuntimeError::RestartLimitExceeded { attempts, reason } => {
            assert_eq!(attempts, 3);
            assert!(
                reason.contains("persistent input transport failure"),
                "restart root reason should name the unresolved fault, got {reason}"
            );
        }
        other => panic!("expected RestartLimitExceeded, got {other:?}"),
    }
}

/// Spec 34 §9 STATE-06 and spec 11 §6.6: a failed automatic restart leaves the resource faulted, and no scan runs outside the bounded sequence: one failing scan, then exactly one scan after each of the three restarts.
#[test]
fn failed_restart_sequence_stays_faulted_with_exactly_one_scan_per_attempt() {
    let reads = Arc::new(AtomicUsize::new(0));
    let runtime = runtime_with_input_driver(
        FaultPolicy::Restart,
        Box::new(PersistentFailingReadDriver {
            reads: Arc::clone(&reads),
        }),
    );
    let runner = ResourceRunner::new(runtime, StepClock::new(), Duration::from_millis(1));
    let mut handle = runner
        .spawn("state06-restart-sequence")
        .expect("spawn runner");
    wait_for_fault(&handle);
    assert_eq!(handle.state(), ResourceState::Faulted);
    handle.stop();
    handle.join().expect("runner join");

    // A shutdown of the Faulted resource stops it, and its fault stays in `last_error` until the
    // next start (specification 34 STATE-08; the owner, 23 October 2026).
    assert_eq!(handle.state(), ResourceState::Stopped);
    assert_eq!(
        reads.load(Ordering::SeqCst),
        4,
        "one failing scan plus one scan after each of the three restart attempts"
    );
}

/// Spec 11 §6.6: a contained ResourcePanic is never automatically restarted; it remains the visible fault and starts no restart attempt.
#[test]
fn contained_resource_panic_is_never_retried_under_the_restart_policy() {
    let reads = Arc::new(AtomicUsize::new(0));
    let runtime = runtime_with_input_driver(
        FaultPolicy::Restart,
        Box::new(PanickingReadDriver {
            reads: Arc::clone(&reads),
        }),
    );
    let runner = ResourceRunner::new(runtime, StepClock::new(), Duration::from_millis(1));
    let mut handle = runner.spawn("panic-not-restarted").expect("spawn runner");
    wait_for_fault(&handle);
    assert_eq!(handle.state(), ResourceState::Faulted);
    handle.stop();
    handle.join().expect("runner join");

    // A shutdown of the Faulted resource stops it, and its fault stays in `last_error` until the
    // next start (specification 34 STATE-08; the owner, 23 October 2026).
    assert_eq!(handle.state(), ResourceState::Stopped);
    assert!(
        matches!(handle.last_error(), Some(RuntimeError::ResourcePanic(_))),
        "a contained panic must stay a ResourcePanic"
    );
    assert_eq!(
        reads.load(Ordering::SeqCst),
        1,
        "a panic must not start any restart attempt"
    );
}

/// The program's output, and the safe value of the same output.
const DRIVEN: u8 = 1;
const SAFE: u8 = 2;

/// Drives [`DRIVEN`]. A scan faults while the input byte is 2 or 3, and `FB_init`, so a restart, while it
/// is 1 or 3: a restart carries the input image over.
const FAULTS_BY_INPUT: &str = "
FUNCTION_BLOCK FB_Starts
VAR
    ratio : INT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
VAR
    fed : INT;
END_VAR
fed := BYTE_TO_INT(%IB0);
ratio := 10 / ((1 - fed) * (3 - fed));
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Lamps AT %QB0 : BYTE;
    starts : FB_Starts;
    fed : INT;
    ratio : INT;
END_VAR
Lamps := 1;
fed := BYTE_TO_INT(%IB0);
ratio := 10 / ((2 - fed) * (3 - fed));
END_PROGRAM
";

/// Feeds the input byte, and notes the first byte of each output image it drives.
struct FedDevice {
    fed: Arc<AtomicU8>,
    driven: Arc<Mutex<Vec<u8>>>,
}

impl IoDriver for FedDevice {
    fn read_inputs(&mut self, inputs: &mut [u8]) -> Result<(), RuntimeError> {
        inputs[0] = self.fed.load(Ordering::SeqCst);
        Ok(())
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.driven.lock().expect("the outputs").push(outputs[0]);
        Ok(())
    }
}

/// Runs [`FAULTS_BY_INPUT`] under `policy` until it drives its output, feeds it `fed`, asks for a cold
/// restart when `restart`, and gives the output and the error of the resource once it is faulted.
fn output_and_error_of_the_fault(
    policy: FaultPolicy,
    fed: u8,
    restart: bool,
) -> (Option<u8>, Option<RuntimeError>) {
    let session = CompileSession::from_source(FAULTS_BY_INPUT)
        .with_conversion_profile(ConversionProfile::Codesys);
    let mut runtime = TestHarness::from_session(session)
        .expect("the program compiles")
        .into_runtime();
    runtime.set_fault_policy(policy);
    let input = Arc::new(AtomicU8::new(0));
    let driven = Arc::new(Mutex::new(Vec::new()));
    let device = FedDevice {
        fed: Arc::clone(&input),
        driven: Arc::clone(&driven),
    };
    runtime.add_io_driver("fed", Box::new(device));
    let lamps = IoAddress::parse("%QB0").expect("an address");
    runtime.set_io_safe_state(IoSafeState {
        outputs: vec![(lamps, Value::Byte(SAFE))],
    });
    let signal = Arc::new(Mutex::new(None));
    let mut handle = ResourceRunner::new(runtime, StepClock::new(), Duration::from_millis(1))
        .with_restart_signal(Arc::clone(&signal))
        .spawn("outputs-after-the-last-restart")
        .expect("the resource starts");
    let last = || driven.lock().expect("the outputs").last().copied();
    let deadline = Instant::now() + StdDuration::from_secs(30);
    while last() != Some(DRIVEN) {
        assert!(Instant::now() < deadline, "the program drives no output");
        std::thread::sleep(StdDuration::from_millis(1));
    }

    input.store(fed, Ordering::SeqCst);
    if restart {
        // The restart finds the input in the image once a scan has read it.
        let scans = driven.lock().expect("the outputs").len() + 2;
        while driven.lock().expect("the outputs").len() < scans {
            assert!(Instant::now() < deadline, "the program scans no more");
            std::thread::sleep(StdDuration::from_millis(1));
        }
        *signal.lock().expect("the restart signal") = Some(RestartMode::Cold);
    }
    wait_for_fault(&handle);
    let outcome = (last(), handle.last_error());
    handle.stop();
    handle.join().expect("the scan thread ends");
    outcome
}

/// Spec 11 §6.6, "The outputs are safe once no restart follows": after the third automatic restart, and
/// after an automatic restart that fails. Catches the outputs of a machine that stay on for good although
/// `io.toml` gives them safe values (checklist G893).
#[test]
fn the_outputs_are_safe_once_no_automatic_restart_follows() {
    let (output, error) = output_and_error_of_the_fault(FaultPolicy::Restart, 2, false);
    assert_eq!(output, Some(SAFE));
    let spent = RuntimeError::RestartLimitExceeded {
        attempts: 3,
        reason: "division by zero".into(),
    };
    assert_eq!(error, Some(spent));

    let (output, error) = output_and_error_of_the_fault(FaultPolicy::Restart, 3, false);
    assert_eq!(output, Some(SAFE));
    assert_eq!(error, Some(RuntimeError::DivisionByZero));
}

/// Spec 11 §6.6: a `restart` on request that fails faults the running program, and the policy decides
/// about the outputs: `halt` keeps them, `safe_halt` and `restart` make them safe. Catches outputs that
/// stay on after a program that did not start again, and `halt` made a `safe_halt`.
#[test]
fn the_policy_decides_about_the_outputs_of_a_restart_that_fails() {
    for (policy, expected) in [
        (FaultPolicy::Halt, DRIVEN),
        (FaultPolicy::SafeHalt, SAFE),
        (FaultPolicy::Restart, SAFE),
    ] {
        let (output, error) = output_and_error_of_the_fault(policy, 1, true);
        assert_eq!(output, Some(expected), "{policy:?}");
        assert_eq!(error, Some(RuntimeError::DivisionByZero), "{policy:?}");
    }
}
