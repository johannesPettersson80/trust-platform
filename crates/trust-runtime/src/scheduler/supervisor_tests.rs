//! Hosted hang supervision's tests (specification 11 section 6.6, "Hosted hang supervision").

use trust_plc_abi::kernel::StandIn;
use trust_runtime_services::runner::OperationWorker;

use super::*;
use crate::runtime::communication_worker::stand_ins::{gated, lend, wait_until, Gate};

fn supervision() -> ScanSupervision {
    ScanSupervision::new(
        Arc::new(Mutex::new(ResourceState::Running)),
        Arc::new(Mutex::new(None)),
    )
}

/// The hold view of a resource without a debugger: no hold, none ended.
fn no_hold() -> (bool, StdDuration) {
    (false, StdDuration::ZERO)
}

#[test]
fn overdue_published_cycle_is_declared_hung_and_faulted() {
    let supervision = supervision();
    let start = Instant::now();
    std::thread::sleep(StdDuration::from_millis(20));
    supervision.publish(start, Duration::from_millis(1), StdDuration::ZERO);

    let mut declared = None;
    assert!(supervision.declare_hang_if_overdue(no_hold, &mut declared));
    assert!(supervision.hung_call().is_some());
    assert_eq!(
        *recover_mutex_lock(supervision.state.lock()),
        ResourceState::Faulted
    );
    assert_eq!(
        *recover_mutex_lock(supervision.last_error.lock()),
        Some(RuntimeError::WatchdogTimeout)
    );
}

/// Specification 11 §6.6 and specification 34 STATE-08: a resource that is faulted already, such as one
/// whose library code a stop ends, is hung too and keeps its root fault. Catches a watchdog's fault that
/// hides why the program had failed.
#[test]
fn a_hang_of_a_faulted_resource_keeps_its_root_fault() {
    let supervision = supervision();
    *recover_mutex_lock(supervision.state.lock()) = ResourceState::Faulted;
    set_last_error(&supervision.last_error, RuntimeError::DivisionByZero);
    let start = Instant::now();
    std::thread::sleep(StdDuration::from_millis(20));
    supervision.publish(start, Duration::from_millis(1), StdDuration::ZERO);

    assert!(supervision.declare_hang_if_overdue(no_hold, &mut None));

    assert!(supervision.hung_call().is_some());
    let fault = recover_mutex_lock(supervision.last_error.lock()).clone();
    assert_eq!(fault, Some(RuntimeError::DivisionByZero));
}

/// Specification 11 §6.6, "Hosted hang supervision": the report on standard error is no part of the
/// supervision. The test runs itself again with an error stream that nobody reads, as the runtime's is
/// once the program that started it has ended. Catches a supervisor that ends with a panic over its own
/// report, so that `hang_action = "abort"` never ends the process.
#[test]
fn a_hang_is_declared_although_nobody_reads_the_error_stream() {
    const AGAIN: &str = "TRUST_TEST_HANG_WITHOUT_A_READER";
    if std::env::var_os(AGAIN).is_some() {
        let supervision = supervision();
        let start = Instant::now();
        std::thread::sleep(StdDuration::from_millis(20));
        supervision.publish(start, Duration::from_millis(1), StdDuration::ZERO);
        assert!(supervision.declare_hang_if_overdue(no_hold, &mut None));
        return;
    }
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    let test = concat!(
        module_path!(),
        "::a_hang_is_declared_although_nobody_reads_the_error_stream"
    );
    let (_, test) = test.split_once("::").expect("the crate's name before it");
    let output = std::process::Command::new(std::env::current_exe().expect("the tests' program"))
        .args([test, "--exact", "--nocapture"])
        .env(AGAIN, "1")
        .stderr(writer)
        .output()
        .expect("the tests' program runs again");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

#[test]
fn one_stalled_cycle_is_declared_once() {
    let supervision = supervision();
    let start = Instant::now();
    std::thread::sleep(StdDuration::from_millis(20));
    supervision.publish(start, Duration::from_millis(1), StdDuration::ZERO);

    let mut declared = None;
    assert!(supervision.declare_hang_if_overdue(no_hold, &mut declared));
    assert!(!supervision.declare_hang_if_overdue(no_hold, &mut declared));
}

#[test]
fn cycle_inside_its_budget_is_not_declared() {
    let supervision = supervision();
    supervision.publish(
        Instant::now(),
        Duration::from_millis(10_000),
        StdDuration::ZERO,
    );

    let mut declared = None;
    assert!(!supervision.declare_hang_if_overdue(no_hold, &mut declared));
    assert!(supervision.hung_call().is_none());
}

#[test]
fn withdrawn_cycle_is_never_declared_and_clears_hung() {
    let supervision = supervision();
    let start = Instant::now();
    std::thread::sleep(StdDuration::from_millis(20));
    supervision.publish(start, Duration::from_millis(1), StdDuration::ZERO);
    let mut declared = None;
    assert!(supervision.declare_hang_if_overdue(no_hold, &mut declared));

    assert!(supervision.withdraw(), "it had been declared hung");

    assert!(!supervision.withdraw(), "it has returned");
    assert!(
        supervision.hung_call().is_none(),
        "a returned call is no longer hung"
    );
    let mut later = None;
    assert!(!supervision.declare_hang_if_overdue(no_hold, &mut later));
}

/// Wrong behaviour caught: the check reads the hold view before the clock, so a hold that
/// begins while the supervisor waits between the two readings counts as active time, and a
/// debugger pause faults the resource. A preempted supervisor waits so; on a loaded Windows
/// runner the supervisor faulted a case of `DEBUG_PAUSE_001`, a 100 ms pause against a 20 ms
/// timeout.
#[test]
fn a_hold_that_begins_during_a_check_never_counts_as_active_time() {
    let supervision = supervision();
    supervision.publish(Instant::now(), Duration::from_millis(10), StdDuration::ZERO);
    // The view as read just before the scan thread's hold began: no hold, none ended. The
    // supervisor then waits 50 ms, five timeouts, while the hold lasts.
    let view_read_before_the_hold = || {
        let view = no_hold();
        std::thread::sleep(StdDuration::from_millis(50));
        view
    };

    let mut declared = None;
    assert!(
        !supervision.declare_hang_if_overdue(view_read_before_the_hold, &mut declared),
        "the hold's time is not active time"
    );
    assert!(supervision.hung_call().is_none());
    assert_eq!(
        *recover_mutex_lock(supervision.state.lock()),
        ResourceState::Running
    );
}

#[test]
fn check_interval_follows_quarter_of_timeout_within_bounds() {
    assert_eq!(
        check_interval_for(100_000_000),
        StdDuration::from_millis(25)
    );
    assert_eq!(check_interval_for(1), StdDuration::from_millis(1));
    assert_eq!(
        check_interval_for(60_000_000_000),
        StdDuration::from_millis(100)
    );
}

gated!(Stuck, STUCK);
gated!(StuckLater, STUCK_LATER);

/// The supervision of `worker`'s calls, once the operation `S` runs on it with a deadline of 1 ms.
fn supervising<S: StandIn>(gate: &Gate) -> (ScanSupervision, Box<dyn OperationWorker>) {
    let worker = CommunicationWorker::default();
    worker.set_timeout(Some(StdDuration::from_millis(1)));
    let program = lend::<S>(
        &worker,
        "operation of the family 'sockets' of the library 'Comm'",
    );
    gate.wait_for_a_call();
    (supervision().with_worker(worker), program)
}

/// Specification 44 NX-33: the call of an operation that does not return faults the resource, whose
/// refusals then name it, and it stays declared whatever the scan thread does. Catches a hang that
/// ends with the scan's next cycle, or with a recovery that a hung scan thread allows.
#[test]
fn an_operation_that_does_not_return_stays_hung_when_the_scan_goes_on() {
    let (supervision, _program) = supervising::<Stuck>(&STUCK);
    assert_eq!(supervision.hung_call(), None);

    wait_until("the call is declared hung", || {
        supervision.declare_operation_if_overdue()
    });

    supervision.publish(
        Instant::now(),
        Duration::from_millis(10_000),
        StdDuration::ZERO,
    );
    supervision.withdraw();
    supervision.clear_hung();
    STUCK.open();
    assert_eq!(
        *recover_mutex_lock(supervision.state.lock()),
        ResourceState::Faulted
    );
    assert_eq!(
        *recover_mutex_lock(supervision.last_error.lock()),
        Some(RuntimeError::WatchdogTimeout)
    );
    assert_eq!(
        supervision.hung_call().as_deref(),
        Some("operation of the family 'sockets' of the library 'Comm'")
    );
}

/// Specification 44 NX-32 and specification 34 STATE-08: the operations run on while the program is
/// faulted, and a call that does not return then changes nothing of the root fault. Catches a
/// division by zero that `status` shows as a watchdog timeout.
#[test]
fn an_operation_that_hangs_beside_a_fault_keeps_the_root_fault() {
    let (supervision, _program) = supervising::<StuckLater>(&STUCK_LATER);
    set_last_error(&supervision.last_error, RuntimeError::DivisionByZero);
    *recover_mutex_lock(supervision.state.lock()) = ResourceState::Faulted;

    wait_until("the call is declared hung", || {
        supervision.declare_operation_if_overdue()
    });

    STUCK_LATER.open();
    assert_eq!(
        *recover_mutex_lock(supervision.last_error.lock()),
        Some(RuntimeError::DivisionByZero)
    );
}
