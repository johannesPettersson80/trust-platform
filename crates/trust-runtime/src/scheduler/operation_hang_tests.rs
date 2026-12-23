//! A resource whose library code has an operation that does not return (specification 44 NX-33): the
//! supervisor's thread, the scan loop and the debugger's hold together.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use trust_plc_abi::kernel::{LibEntry, StandIn};
use trust_runtime_core::native::library_code::Idle;
use trust_runtime_services::runner::OperationWorker;

use super::{
    ResourceCommand, ResourceControl, ResourceHandle, ResourceRunner, ResourceState,
    SchedulerPolicies, StartedProgram, StdClock,
};
use crate::debug::DebugControl;
use crate::error::RuntimeError;
use crate::harness::TestHarness;
use crate::io::{IoAddress, IoDriver, IoSafeState};
use crate::metrics::RuntimeMetrics;
use crate::runtime::communication_worker::stand_ins::{gated, install, lend, wait_until, Gate};
use crate::value::{Duration, Value};
use crate::watchdog::{FaultPolicy, HangAction, WatchdogAction, WatchdogPolicy};
use crate::{CompiledRuntime, RestartMode};

/// The program's output, and the safe value of the same output.
pub(super) const DRIVEN: u8 = 1;
pub(super) const SAFE: u8 = 2;

/// The name of the operation in a message.
const OPERATION: &str = "operation of the family 'sockets' of the library 'Comm'";

/// A watchdog of 50 ms with `action`.
pub(super) fn watchdog(action: WatchdogAction) -> WatchdogPolicy {
    WatchdogPolicy {
        enabled: true,
        timeout: Duration::from_millis(50),
        action,
    }
}

/// How the resource of a test runs.
pub(super) struct Setup<'a> {
    pub(super) watchdog: WatchdogPolicy,
    pub(super) fault_policy: FaultPolicy,
    pub(super) interval: Duration,
    pub(super) debug: Option<&'a DebugControl>,
    /// Where the operation waits beside whose first call the driver fails at its first image, which
    /// faults the program.
    pub(super) fails_beside: Option<&'static Gate>,
    /// Where the driver waits with its first image, which holds the first scan.
    pub(super) waits_at: Option<&'static Gate>,
}

impl Setup<'_> {
    /// A resource with `watchdog` that scans every 5 ms and is to restart after a fault.
    pub(super) fn under(watchdog: WatchdogPolicy) -> Self {
        Self {
            watchdog,
            fault_policy: FaultPolicy::Restart,
            interval: Duration::from_millis(5),
            debug: None,
            fails_beside: None,
            waits_at: None,
        }
    }
}

/// A driver that notes the first byte of each output image it drives, a safe one too, and fails or waits
/// as [`Setup::fails_beside`] and [`Setup::waits_at`] say.
struct Outputs {
    driven: Arc<Mutex<Vec<u8>>>,
    fails_beside: Option<&'static Gate>,
    waits_at: Option<&'static Gate>,
}

impl IoDriver for Outputs {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        Ok(())
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        if let Some(operation) = self.fails_beside.take() {
            operation.wait_for_a_call();
            return Err(RuntimeError::IoDriver("no device".into()));
        }
        if let Some(gate) = self.waits_at.take() {
            gate.pass();
        }
        self.driven.lock().expect("the outputs").push(outputs[0]);
        Ok(())
    }
}

/// A running resource with a program that drives [`DRIVEN`], and with library code that stands in for
/// the program's own.
pub(super) struct Resource {
    pub(super) handle: ResourceHandle<StdClock>,
    pub(super) control: ResourceControl<StdClock>,
    outputs: Arc<Mutex<Vec<u8>>>,
    metrics: Arc<Mutex<RuntimeMetrics>>,
    pub(super) restart: Arc<Mutex<Option<RestartMode>>>,
}

impl Resource {
    /// The resource whose program has the operation `S`, and a Stop that does nothing.
    fn start<S: StandIn>(setup: Setup<'_>) -> Self {
        let entries = [
            LibEntry::standing_in::<S>(),
            LibEntry::standing_in::<Idle>(),
        ];
        Self::with_library(entries, setup)
    }

    /// The resource whose program has the operation and the Stop `entries`.
    pub(super) fn with_library([operation, stop]: [LibEntry; 2], setup: Setup<'_>) -> Self {
        let source =
            "PROGRAM Main\nVAR\n Lamps AT %QB0 : BYTE;\nEND_VAR\nLamps := 1;\nEND_PROGRAM\n";
        let mut runtime = TestHarness::from_source(source)
            .expect("the program compiles")
            .into_runtime();
        let outputs = Arc::new(Mutex::new(Vec::new()));
        let driver = Outputs {
            driven: Arc::clone(&outputs),
            fails_beside: setup.fails_beside,
            waits_at: setup.waits_at,
        };
        runtime.add_io_driver("outputs", Box::new(driver));
        let lamps = IoAddress::parse("%QB0").expect("an address");
        runtime.set_io_safe_state(IoSafeState {
            outputs: vec![(lamps, Value::Byte(SAFE))],
        });
        runtime.set_fault_policy(setup.fault_policy);
        runtime.set_watchdog_policy(setup.watchdog);
        let metrics = Arc::new(Mutex::new(RuntimeMetrics::new()));
        runtime.set_metrics_sink(Arc::clone(&metrics));
        if let Some(debug) = setup.debug {
            runtime.set_debug_control(debug.clone());
        }
        install(&mut runtime, &[operation], &[OPERATION], stop);
        let restart = Arc::new(Mutex::new(None));
        let handle = ResourceRunner::new(runtime, StdClock::new(), setup.interval)
            .with_restart_signal(Arc::clone(&restart))
            .spawn("operation-hang")
            .expect("the resource starts");
        Self {
            control: handle.control(),
            handle,
            outputs,
            metrics,
            restart,
        }
    }

    pub(super) fn last_output(&self) -> Option<u8> {
        self.outputs.lock().expect("the outputs").last().copied()
    }

    /// How often the safe outputs were driven.
    pub(super) fn safe_outputs(&self) -> usize {
        let driven = self.outputs.lock().expect("the outputs");
        driven.iter().filter(|output| **output == SAFE).count()
    }

    /// How many faults the program's counters have.
    pub(super) fn counted_faults(&self) -> usize {
        let metrics = self.metrics.lock().expect("the counters").snapshot();
        usize::try_from(metrics.faults).expect("a few faults")
    }

    /// Asks for a warm restart, as the control plane does, and waits until the scan thread took it.
    pub(super) fn ask_for_a_restart(&self) {
        *self.restart.lock().expect("the restart signal") = Some(RestartMode::Warm);
        wait_until("the scan thread takes the restart", || {
            self.restart.lock().expect("the restart signal").is_none()
        });
    }

    /// Gives the resource `watchdog`, as `config.set` does.
    fn set_watchdog(&self, watchdog: WatchdogPolicy) {
        let policies = SchedulerPolicies {
            watchdog,
            fault_policy: FaultPolicy::Halt,
            retain_save_interval: None,
        };
        let policies = ResourceCommand::UpdateSchedulerPolicies(policies);
        assert_eq!(self.control.send_command(policies), Ok(()));
    }

    fn end(self, gate: &Gate) {
        gate.open();
        self.stop();
    }

    pub(super) fn stop(mut self) {
        self.handle.stop();
        self.handle.join().expect("the scan thread ends");
    }
}

gated!(Halts, HALTS);

/// NX-33: an operation that does not return faults the resource while no scan waits for it. The scan
/// thread then drives the safe outputs, as the watchdog's action says, and a restart is refused: the
/// program stays faulted with the watchdog's fault. Catches a scan loop that runs on beside a hung
/// call, and one that starts the program again.
#[test]
fn a_hung_operation_drives_the_safe_outputs_and_no_restart_runs() {
    let resource = Resource::start::<Halts>(Setup::under(watchdog(WatchdogAction::SafeHalt)));

    wait_until("the safe outputs are driven", || {
        resource.last_output() == Some(SAFE)
    });

    assert_eq!(resource.handle.state(), ResourceState::Faulted);
    let hung = resource.control.hung_call();
    assert_eq!(hung.as_deref(), Some(OPERATION));
    resource.ask_for_a_restart();
    assert_eq!(resource.handle.state(), ResourceState::Faulted);
    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::WatchdogTimeout));
    assert_eq!(resource.last_output(), Some(SAFE));
    resource.end(&HALTS);
}

gated!(Restarts, RESTARTS);

/// NX-33: no automatic restart runs beside a hung call, though the watchdog's action and the fault
/// policy ask for one: the restart is refused with the watchdog's fault, which the resource keeps, and
/// it scans no more. Its outputs are safe, as no restart follows (specification 11 section 6.6). Catches
/// three warm restarts that each run library code again, and outputs that stay on for good.
#[test]
fn no_automatic_restart_runs_beside_a_hung_operation() {
    let resource = Resource::start::<Restarts>(Setup::under(watchdog(WatchdogAction::Restart)));
    wait_until("the resource is faulted", || {
        resource.handle.state() == ResourceState::Faulted
    });

    resource.ask_for_a_restart();

    let driven = resource.outputs.lock().expect("the outputs").len();
    std::thread::sleep(StdDuration::from_millis(50));
    assert_eq!(resource.outputs.lock().expect("the outputs").len(), driven);
    assert_eq!(resource.last_output(), Some(SAFE));
    assert_eq!(resource.handle.state(), ResourceState::Faulted);
    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::WatchdogTimeout));
    resource.end(&RESTARTS);
}

gated!(Halted, HALTED);

/// NX-33: the operations run on while the debugger holds a scan, so one can hang meanwhile: the hold
/// ends, the held scan commits no output, and the safe outputs are driven. Catches a resource that
/// stays held, with no output made safe, until someone resumes it, and the outputs of the held scan
/// driven after the fault.
#[test]
fn a_hung_operation_ends_the_debuggers_hold_and_the_held_scan_drives_nothing() {
    let debug = DebugControl::new();
    let resource = {
        // The pause is asked for before the first scan, which is so held at its first statement.
        let paused = debug.clone();
        paused.compiled_debugger().pause();
        Resource::start::<Halted>(Setup {
            debug: Some(&debug),
            ..Setup::under(watchdog(WatchdogAction::SafeHalt))
        })
    };

    wait_until("the resource is faulted and safe", || {
        resource.last_output() == Some(SAFE)
    });

    assert_eq!(debug.hold_label(), None);
    assert_eq!(resource.handle.state(), ResourceState::Faulted);
    let driven = resource.outputs.lock().expect("the outputs").clone();
    assert!(!driven.contains(&DRIVEN), "{driven:?}");
    resource.end(&HALTED);
}

gated!(InALongCycle, IN_A_LONG_CYCLE);

/// NX-33: the scan thread drives the safe outputs at its first chance, however long the program's cycle
/// is, here a minute. Catches outputs that stay on until the next cycle.
#[test]
fn a_hung_operation_drives_the_safe_outputs_before_the_next_cycle() {
    let resource = Resource::start::<InALongCycle>(Setup {
        interval: Duration::from_millis(60_000),
        ..Setup::under(watchdog(WatchdogAction::SafeHalt))
    });

    wait_until("the safe outputs are driven", || {
        resource.last_output() == Some(SAFE)
    });

    resource.end(&IN_A_LONG_CYCLE);
}

gated!(BesideAFault, BESIDE_A_FAULT);

/// NX-33: the operations run on while the resource waits faulted, so a watchdog that is enabled there
/// supervises them, also the call that runs already: it is declared hung, and a restart is refused, whose
/// fault then replaces the root fault. Catches a stop and a restart that wait for ever for a call that
/// nobody supervises.
#[test]
fn a_watchdog_that_a_faulted_resource_gets_supervises_its_operations() {
    let resource = Resource::start::<BesideAFault>(Setup {
        fault_policy: FaultPolicy::Halt,
        fails_beside: Some(&BESIDE_A_FAULT),
        ..Setup::under(WatchdogPolicy {
            enabled: false,
            ..watchdog(WatchdogAction::Halt)
        })
    });
    wait_until("the resource is faulted", || {
        resource.handle.state() == ResourceState::Faulted
    });
    let root = resource.handle.last_error();
    assert!(matches!(root, Some(RuntimeError::IoDriver(_))), "{root:?}");

    resource.set_watchdog(watchdog(WatchdogAction::Halt));

    wait_until("the operation is declared hung", || {
        resource.control.hung_call().as_deref() == Some(OPERATION)
    });
    assert_eq!(resource.handle.last_error(), root);
    resource.ask_for_a_restart();
    let fault = resource.handle.last_error();
    assert_eq!(fault, Some(RuntimeError::WatchdogTimeout));
    resource.end(&BESIDE_A_FAULT);
}

gated!(BesideAScan, BESIDE_A_SCAN);
static FIRST_SCAN: Gate = Gate::closed();

/// NX-33: a watchdog that a running resource gets supervises its operations at once, since the scan that
/// follows in the same pass waits for the one that runs. The first scan is held until the watchdog is
/// asked for, beside the operation's first call. Catches a supervisor that starts in the next pass, which
/// never comes: the scan waits for ever for a call that nobody declares hung.
#[test]
fn a_watchdog_that_a_running_resource_gets_supervises_the_scan_that_follows() {
    let resource = Resource::start::<BesideAScan>(Setup {
        waits_at: Some(&FIRST_SCAN),
        ..Setup::under(WatchdogPolicy {
            enabled: false,
            ..watchdog(WatchdogAction::SafeHalt)
        })
    });
    FIRST_SCAN.wait_for_a_call();
    BESIDE_A_SCAN.wait_for_a_call();

    resource.set_watchdog(watchdog(WatchdogAction::SafeHalt));
    FIRST_SCAN.open();

    wait_until("the safe outputs are driven", || {
        resource.last_output() == Some(SAFE)
    });
    let hung = resource.control.hung_call();
    assert_eq!(hung.as_deref(), Some(OPERATION));
    resource.end(&BESIDE_A_SCAN);
}

/// Runs the operation `S`, which stands in for one of `runtime`'s library code, until it is declared
/// hung.
fn hang<S: StandIn>(runtime: &CompiledRuntime) -> Box<dyn OperationWorker> {
    let worker = runtime.communication_worker();
    worker.set_timeout(Some(StdDuration::from_millis(1)));
    let program = lend::<S>(worker, OPERATION);
    wait_until("the call is declared hung", || {
        worker.declare_hung(StdDuration::from_millis(1), |_| {})
    });
    program
}

gated!(Kept, KEPT);

/// NX-33: a program starts and an online change begins only while no call of an operation hangs, since
/// either would run library code beside it. Catches a restart that the control plane let through
/// before the hang was declared.
#[test]
fn no_program_starts_or_changes_beside_a_hung_operation() {
    let mut runtime = CompiledRuntime::without_program("RESOURCE").expect("an empty program");
    let _program = hang::<Kept>(&runtime);

    let restarted = runtime.restart(RestartMode::Cold);
    let changed = runtime.apply_online_change_bytes(&[]);

    KEPT.open();
    assert_eq!(restarted, Err(RuntimeError::WatchdogTimeout));
    assert_eq!(changed, Err(RuntimeError::WatchdogTimeout));
}

gated!(UnderNoWatchdog, UNDER_NO_WATCHDOG);

/// NX-33: a resource whose watchdog is disabled gives an operation no deadline, whatever timeout its
/// policy names. Catches a resource that faults on a slow connection though its watchdog is off.
#[test]
fn a_disabled_watchdogs_timeout_is_no_deadline() {
    let mut runtime = CompiledRuntime::without_program("RESOURCE").expect("an empty program");
    runtime.set_watchdog_policy(WatchdogPolicy {
        enabled: false,
        timeout: Duration::from_millis(1),
        action: WatchdogAction::Halt,
    });
    let worker = runtime.communication_worker();
    let _program = lend::<UnderNoWatchdog>(worker, OPERATION);
    UNDER_NO_WATCHDOG.wait_for_a_call();
    std::thread::sleep(StdDuration::from_millis(5));

    let declared = worker.declare_hung(StdDuration::ZERO, |_| {});

    UNDER_NO_WATCHDOG.open();
    assert!(!declared);
}

gated!(Outlives, OUTLIVES);

/// NX-33: a program that is loaded in place of another uses the resource's worker, the one that its
/// supervisor checks; and after a hang no program is loaded, not even asked for. Catches a hang of the
/// new program's operation that nobody declares, and a load that forgets the old program's.
#[test]
fn a_program_loaded_in_place_keeps_the_resources_worker() {
    let loads = Arc::new(Mutex::new(0));
    let loaded = Arc::clone(&loads);
    let without_program = || CompiledRuntime::without_program("RESOURCE");
    let mut runner = ResourceRunner::new(
        without_program().expect("an empty program"),
        StdClock::new(),
        Duration::from_millis(1),
    )
    .with_program_loader(Box::new(move |slot, _| {
        *loaded.lock().expect("the loads") += 1;
        *slot = without_program()?;
        Ok(StartedProgram {
            cycle_interval: Duration::from_millis(1),
            time_scale: 1,
            simulation: None,
            hang_action: HangAction::default(),
        })
    }));
    let supervised = runner.runtime.communication_worker().clone();
    runner.reload_required = true;
    runner
        .restart_or_reload(RestartMode::Cold)
        .expect("the program is loaded");

    let _program = hang::<Outlives>(&runner.runtime);
    runner.reload_required = true;
    let again = runner.restart_or_reload(RestartMode::Cold);

    OUTLIVES.open();
    assert!(supervised.hung().is_some());
    assert_eq!(again, Err(RuntimeError::WatchdogTimeout));
    assert_eq!(*loads.lock().expect("the loads"), 1);
}
