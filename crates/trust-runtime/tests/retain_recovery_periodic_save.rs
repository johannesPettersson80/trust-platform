//! Spec 11 §6.7 retain fail-closed policy at the installed-runtime level, with the retain writer
//! of checklist G414: a due periodic save does not make the scan wait for the storage; a failed
//! write fails the next scan that takes its end before physical outputs are committed, does not
//! advance the save cadence, and a later scan retries the save. The dirty flag itself is not
//! observable here.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration as WallTime, Instant};

use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::io::IoDriver;
use trust_runtime::retain::RetainStore;
use trust_runtime::value::{Duration, Value};
use trust_runtime::{RestartMode, RetainSnapshot};

const SOURCE: &str = r#"
VAR_GLOBAL RETAIN kept : INT := INT#1; END_VAR
VAR_GLOBAL lamp AT %QX0.0 : BOOL; END_VAR
PROGRAM Main
kept := kept + INT#1;
lamp := TRUE;
END_PROGRAM
"#;

/// Fails the first `failures` store calls, then publishes the stored `kept` value.
struct FlakyStore {
    calls: Arc<AtomicUsize>,
    failures: usize,
    stored_kept: Arc<Mutex<Option<Value>>>,
}

impl RetainStore for FlakyStore {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        Ok(RetainSnapshot::default())
    }

    fn store(&self, snapshot: &RetainSnapshot) -> Result<(), RuntimeError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if call <= self.failures {
            return Err(RuntimeError::RetainStore(
                "injected periodic save failure".into(),
            ));
        }
        *self.stored_kept.lock().expect("stored value lock") =
            snapshot.values().get("kept").cloned();
        Ok(())
    }
}

/// Records every output image the runtime commits to a physical driver.
struct RecordingDriver {
    writes: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl IoDriver for RecordingDriver {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        Ok(())
    }

    fn write_outputs(&mut self, outputs: &[u8]) -> Result<(), RuntimeError> {
        self.writes
            .lock()
            .expect("driver writes lock")
            .push(outputs.to_vec());
        Ok(())
    }
}

/// How long a test waits for the retain writer before it fails.
const WAIT_LIMIT: WallTime = WallTime::from_secs(10);

/// Waits until `done` holds, polling every millisecond, for at most [`WAIT_LIMIT`].
fn wait_until(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < WAIT_LIMIT, "{what} did not happen");
        std::thread::sleep(WallTime::from_millis(1));
    }
}

/// A harness of [`SOURCE`] whose output images go to the returned list.
fn harness_with_outputs() -> (TestHarness, Arc<Mutex<Vec<Vec<u8>>>>) {
    let mut harness = TestHarness::from_source(SOURCE).expect("compile retain periodic fixture");
    let writes = Arc::new(Mutex::new(Vec::new()));
    harness.runtime_mut().add_io_driver(
        "recorder",
        Box::new(RecordingDriver {
            writes: writes.clone(),
        }),
    );
    (harness, writes)
}

/// Spec 11 §6.7, "Retain-store failures use the following fail-closed transaction policy": a
/// failed write "is taken at the next scan's checkpoint, which fails with
/// `RuntimeError::RetainStore` before physical outputs are committed", and "the values stay dirty,
/// so a later save retries"; the cadence restarts from a successful save. Worked by hand: `kept`
/// starts at 1 and every scan adds 1. The scan at t = 10 ms, due, makes `kept` 2, commits its
/// outputs and begins the write, which fails. How many scans run before one takes the failure
/// depends on the writer thread, so the test counts them: after `ok` scans that returned Ok, the
/// failing scan's body has run too, so `kept` is 2 + `ok` and `ok` output images are committed.
/// The warm restart in memory keeps `kept`; the next scan at t = 10 ms is still due, because the
/// failed write did not move the cadence, makes `kept` 3 + `ok` and writes it. At t = 15 ms no save
/// is due; at t = 20 ms one is. Catches a failure that no scan reports, a failing scan that commits
/// its outputs, a failed write that advances the cadence or clears the dirty mark, and a cadence
/// that does not restart from the successful save.
#[test]
fn a_failed_periodic_write_fails_the_next_scan_before_its_outputs_and_a_later_scan_retries() {
    let (mut harness, writes) = harness_with_outputs();
    let calls = Arc::new(AtomicUsize::new(0));
    let stored_kept = Arc::new(Mutex::new(None));
    harness
        .runtime_mut()
        .set_retain_store(
            Some(Box::new(FlakyStore {
                calls: calls.clone(),
                failures: 1,
                stored_kept: stored_kept.clone(),
            })),
            Some(Duration::from_millis(10)),
        )
        .expect("the retain file is set");

    // The store was configured at t = 0 with a 10 ms interval, so the scan at t = 10 ms is due.
    harness.advance_time(Duration::from_millis(10));
    harness
        .runtime_mut()
        .execute_cycle()
        .expect("the due scan does not wait for its save");
    {
        let committed = writes.lock().expect("driver writes lock");
        assert_eq!(committed.len(), 1, "the due scan commits its outputs");
        assert_eq!(committed[0].first().copied(), Some(1), "with the lamp on");
    }
    wait_until("the writer's failed attempt", || {
        calls.load(Ordering::SeqCst) == 1
    });

    // The scans go on until one takes the failed write's end.
    let mut ok = 1;
    let started = Instant::now();
    let failed = loop {
        match harness.runtime_mut().execute_cycle() {
            Ok(()) => ok += 1,
            Err(error) => break error,
        }
        assert!(started.elapsed() < WAIT_LIMIT, "no scan took the failure");
        std::thread::sleep(WallTime::from_millis(1));
    };
    assert_eq!(
        failed,
        RuntimeError::RetainStore("injected periodic save failure".into())
    );
    assert_eq!(
        writes.lock().expect("driver writes lock").len(),
        ok,
        "the scan that takes the failure commits no outputs"
    );
    assert!(
        harness.runtime().faulted(),
        "the failed save is latched as the resource fault"
    );
    assert!(
        matches!(
            harness.runtime().last_fault(),
            Some(RuntimeError::RetainStore(_))
        ),
        "latched fault must be the RetainStore error, got {:?}",
        harness.runtime().last_fault()
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1, "one save attempt so far");
    assert_eq!(
        *stored_kept.lock().expect("stored value lock"),
        None,
        "a failed save must not publish a snapshot"
    );
    let kept = 2 + i16::try_from(ok).expect("a small count");
    assert_eq!(
        harness.runtime().read_variable("kept"),
        Ok(Value::Int(kept))
    );

    // The operator restarts the faulted resource warm, which keeps `kept`. The failed write did
    // not move the last save time, so a scan at the same t = 10 ms is still due and writes again.
    harness
        .restart(RestartMode::Warm)
        .expect("the warm restart clears the latched fault");
    harness
        .runtime_mut()
        .execute_cycle()
        .expect("the retried periodic save begins");
    wait_until("the retried save", || {
        stored_kept.lock().expect("stored value lock").is_some()
    });
    assert_eq!(calls.load(Ordering::SeqCst), 2, "the next save retries");
    assert_eq!(
        *stored_kept.lock().expect("stored value lock"),
        Some(Value::Int(kept + 1)),
        "the retried save publishes the value of the scan that captured it"
    );
    assert_eq!(
        harness.runtime().read_variable("kept"),
        Ok(Value::Int(kept + 1))
    );
    {
        let committed = writes.lock().expect("driver writes lock");
        assert_eq!(
            committed.len(),
            ok + 1,
            "the retrying scan commits its outputs"
        );
        assert_eq!(
            committed.last().and_then(|image| image.first()).copied(),
            Some(1),
            "the retrying scan commits the program's TRUE output"
        );
    }

    // The successful save restarts the cadence at its scan, t = 10 ms. The writer passes the
    // write's end on after the store returned; once it has, a scan at t = 15 ms is not due.
    std::thread::sleep(WallTime::from_millis(50));
    harness.advance_time(Duration::from_millis(5));
    for _ in 0..2 {
        harness
            .runtime_mut()
            .execute_cycle()
            .expect("scan inside the save cadence");
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "no save is attempted inside the interval after a successful save"
    );
    // At t = 20 ms the interval has elapsed and `kept` changed, so a scan writes again.
    harness.advance_time(Duration::from_millis(5));
    let started = Instant::now();
    while calls.load(Ordering::SeqCst) < 3 {
        harness
            .runtime_mut()
            .execute_cycle()
            .expect("scan after the save cadence");
        assert!(started.elapsed() < WAIT_LIMIT, "no save after the cadence");
        std::thread::sleep(WallTime::from_millis(1));
    }
}

/// What a held file has seen.
#[derive(Default)]
struct Held {
    /// Whether writes pass; until then each write waits.
    open: bool,
    /// The writes that reached the file.
    reached: usize,
    /// The `kept` of each snapshot written, in order.
    kept: Vec<Value>,
}

/// A retain file that holds each write until the test opens it.
#[derive(Clone, Default)]
struct HeldFile {
    held: Arc<(Mutex<Held>, Condvar)>,
}

impl HeldFile {
    fn open(&self) {
        self.held.0.lock().expect("the file's lock").open = true;
        self.held.1.notify_all();
    }

    /// The writes that reached the file and the `kept` values written.
    fn seen(&self) -> (usize, Vec<Value>) {
        let held = self.held.0.lock().expect("the file's lock");
        (held.reached, held.kept.clone())
    }
}

impl RetainStore for HeldFile {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        Ok(RetainSnapshot::default())
    }

    fn store(&self, snapshot: &RetainSnapshot) -> Result<(), RuntimeError> {
        let mut held = self.held.0.lock().expect("the file's lock");
        held.reached += 1;
        let (mut held, timeout) = self
            .held
            .1
            .wait_timeout_while(held, WAIT_LIMIT, |held| !held.open)
            .expect("the file's lock");
        if timeout.timed_out() {
            return Err(RuntimeError::RetainStore(
                "the file was never opened".into(),
            ));
        }
        let kept = snapshot.values().get("kept").cloned();
        held.kept.push(kept.expect("the snapshot holds kept"));
        Ok(())
    }
}

/// Spec 11 §6.7: "A due periodic save does not make a scan wait for the storage" and "A requested
/// stop waits for the write in flight and then writes the newest values". Worked by hand: the
/// scans at t = 10, 20 and 30 ms make `kept` 2, 3 and 4. The 10 ms scan is due and returns while
/// the file holds its write; the 20 and 30 ms scans, due as well, run while it is held and
/// capture nothing. Once the file opens, it receives 2; the stop then writes the newest value, 4.
/// Catches a scan that writes the retain file itself, which waits until the file gives up and
/// fails, and a stop that does not write the newest values.
#[test]
fn a_due_save_does_not_make_the_scan_wait_and_a_stop_writes_the_newest_values() {
    let (mut harness, writes) = harness_with_outputs();
    let file = HeldFile::default();
    harness
        .runtime_mut()
        .set_retain_store(
            Some(Box::new(file.clone())),
            Some(Duration::from_millis(10)),
        )
        .expect("the retain file is set");
    for scan in 1..=3 {
        harness.advance_time(Duration::from_millis(10));
        harness
            .runtime_mut()
            .execute_cycle()
            .expect("the scan does not wait for the held write");
        assert_eq!(writes.lock().expect("driver writes lock").len(), scan);
    }
    wait_until("the first write reaching the file", || file.seen().0 == 1);
    assert_eq!(file.seen(), (1, vec![]), "the write is still held");
    file.open();
    harness
        .runtime_mut()
        .save_retain_store()
        .expect("the stop saves the newest values");
    assert_eq!(file.seen(), (2, vec![Value::Int(2), Value::Int(4)]));
}
