//! The retain writer as specification 11 §6.7 describes it (checklist G414): a due save does not
//! make the scan wait for the storage, one write is in flight at a time and none is lost, a failed
//! write fails the next scan, and a stop or a replaced manager waits for the write in flight.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration as WallTime, Instant};

use trust_runtime_core::retain::capture::RetainCapture;
use trust_runtime_core::retain::codec::decode_snapshot_payload_v3;
use trust_runtime_services::runner::CycleRetain;

use crate::error::RuntimeError;
use crate::retain::{RetainManager, RetainStore};
use crate::runtime::RetainSnapshot;
use crate::value::{Duration, Value};

/// How long a closed gate holds a write before the store gives up: long enough that a scan that
/// waits for the write is caught, short enough that such a failure ends the test.
const GATE_LIMIT: WallTime = WallTime::from_secs(10);

/// What the gated store has seen.
#[derive(Default)]
struct Gate {
    /// Whether writes pass; a closed gate holds each write until it opens.
    open: bool,
    /// Whether the first write fails once it passes the gate.
    fail_first: bool,
    /// The writes that reached the store.
    entered: usize,
    /// The writes that ended, written or failed.
    ended: usize,
    /// The payloads written, in order.
    written: Vec<Vec<u8>>,
}

/// A retain store that holds each write at its gate until the test opens it and keeps what it
/// wrote; it loads the last payload written.
#[derive(Clone, Default)]
struct GatedStore {
    state: Arc<(Mutex<Gate>, Condvar)>,
}

impl GatedStore {
    fn gate(&self) -> MutexGuard<'_, Gate> {
        self.state.0.lock().expect("the gate's lock")
    }

    fn open(&self) {
        self.gate().open = true;
        self.state.1.notify_all();
    }

    /// Opens the gate from another thread after `delay`, while this thread waits elsewhere.
    fn open_after(&self, delay: WallTime) -> thread::JoinHandle<()> {
        let store = self.clone();
        thread::spawn(move || {
            thread::sleep(delay);
            store.open();
        })
    }

    /// Waits until `count` writes reached the store, or ended when `ended`.
    fn wait_for(&self, count: usize, ended: bool) {
        let gate = self.gate();
        let (gate, timeout) = self
            .state
            .1
            .wait_timeout_while(gate, GATE_LIMIT, |gate| {
                (if ended { gate.ended } else { gate.entered }) < count
            })
            .expect("the gate's lock");
        assert!(
            !timeout.timed_out(),
            "{count} writes did not {} (entered {}, ended {})",
            if ended { "end" } else { "reach the store" },
            gate.entered,
            gate.ended
        );
    }

    /// The `Total` of each payload written, in order.
    fn totals(&self) -> Vec<Value> {
        self.gate()
            .written
            .iter()
            .map(|payload| total(payload))
            .collect()
    }
}

impl RetainStore for GatedStore {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        let mut snapshot = RetainSnapshot::default();
        if let Some(payload) = self.gate().written.last() {
            let loaded = decode_snapshot_payload_v3(payload)?;
            for (name, value) in loaded.values() {
                snapshot.insert(name.clone(), value.clone());
            }
        }
        Ok(snapshot)
    }

    fn store(&self, _snapshot: &RetainSnapshot) -> Result<(), RuntimeError> {
        unreachable!("the manager's captures write payloads")
    }

    fn store_payload(&self, payload: &[u8]) -> Result<(), RuntimeError> {
        let mut gate = self.gate();
        gate.entered += 1;
        self.state.1.notify_all();
        let (mut gate, timeout) = self
            .state
            .1
            .wait_timeout_while(gate, GATE_LIMIT, |gate| !gate.open)
            .expect("the gate's lock");
        gate.ended += 1;
        self.state.1.notify_all();
        if timeout.timed_out() {
            return Err(RuntimeError::RetainStore("the gate never opened".into()));
        }
        if gate.fail_first && gate.ended == 1 {
            return Err(RuntimeError::RetainStore("synthetic write failure".into()));
        }
        gate.written.push(payload.to_vec());
        Ok(())
    }
}

/// The `Total` that a written payload holds.
fn total(payload: &[u8]) -> Value {
    decode_snapshot_payload_v3(payload)
        .expect("the payload decodes")
        .values()
        .get("Total")
        .cloned()
        .expect("the payload holds Total")
}

/// A manager over `store` that saves every 10 ms, its cadence started at 0.
fn manager(store: &GatedStore) -> RetainManager {
    let mut manager = RetainManager::default();
    manager.configure(Some(Box::new(store.clone())), Some(ms(10)), Duration::ZERO);
    manager
}

fn ms(value: i64) -> Duration {
    Duration::from_millis(value)
}

/// The scan at `now`, whose retained `Total` is `value`; `filled` counts the captures it made.
fn scan(
    manager: &mut RetainManager,
    now: i64,
    value: i32,
    filled: &mut usize,
) -> Result<(), RuntimeError> {
    manager.capture_with(ms(now), &mut |capture: &mut RetainCapture| {
        *filled += 1;
        let mut values = RetainSnapshot::default();
        values.insert("Total", Value::DInt(value));
        capture.stage_values(values.values())
    })
}

/// Scans at `now` until `done` holds for the scan's answer and the captures made, as later scans
/// would: the writer passes a write's end on after its store call returns, so the scan right after
/// the store's `ended` count may still find the write in flight. A scan that finds it in flight
/// captures nothing and changes nothing. `what` names the awaited scan in the failure message.
fn scan_until(
    what: &str,
    manager: &mut RetainManager,
    now: i64,
    value: i32,
    filled: &mut usize,
    done: impl Fn(&Result<(), RuntimeError>, usize) -> bool,
) -> Result<(), RuntimeError> {
    let started = Instant::now();
    loop {
        let result = scan(manager, now, value, filled);
        if done(&result, *filled) {
            return result;
        }
        assert!(result.is_ok(), "a scan failed: {result:?}");
        assert!(started.elapsed() < GATE_LIMIT, "{what} did not happen");
        thread::sleep(WallTime::from_millis(1));
    }
}

/// The scan at 10 ms makes a save due, and it returns while the store still holds the write;
/// the write ends once the gate opens. Catches a scan that writes the retain file itself, which
/// waits at the gate (and gives up after `GATE_LIMIT`), the delay specification 11 §6.7 removes.
#[test]
fn a_due_save_does_not_make_the_scan_wait_for_the_storage() {
    let store = GatedStore::default();
    let mut manager = manager(&store);
    let mut filled = 0;
    scan(&mut manager, 10, 1, &mut filled).expect("the scan does not wait for the write");
    store.wait_for(1, false);
    assert_eq!(store.gate().ended, 0, "the write is still at the gate");
    store.open();
    store.wait_for(1, true);
    assert_eq!(store.totals(), [Value::DInt(1)]);
}

/// While the 10 ms scan's image is written, the scans at 20 and 30 ms, at which a save is due,
/// capture nothing; once the write ends, the 40 ms scan captures and writes the newest value.
/// Written: 1, then 4. Catches a queue of every due image (1, 2, 3, 4), a capture while a write
/// is in flight (filled 4 times), and a due save lost after the write (1 alone).
#[test]
fn a_save_that_falls_due_during_a_write_waits_for_it_and_none_is_lost() {
    let store = GatedStore::default();
    let mut manager = manager(&store);
    let mut filled = 0;
    scan(&mut manager, 10, 1, &mut filled).expect("the 10 ms scan");
    store.wait_for(1, false);
    scan(&mut manager, 20, 2, &mut filled).expect("the 20 ms scan");
    scan(&mut manager, 30, 3, &mut filled).expect("the 30 ms scan");
    assert_eq!(filled, 1, "no capture while the write is in flight");
    store.open();
    store.wait_for(1, true);
    let captured = |_: &Result<(), RuntimeError>, filled: usize| filled == 2;
    scan_until(
        "the 40 ms capture",
        &mut manager,
        40,
        4,
        &mut filled,
        captured,
    )
    .expect("the 40 ms scan");
    store.wait_for(2, true);
    assert_eq!(store.totals(), [Value::DInt(1), Value::DInt(4)]);
}

/// The write of the 10 ms scan fails; the 20 ms scan fails with its error before its outputs,
/// and the values stay due, so the 30 ms scan writes them again. Catches a failure that no scan
/// reports, which would leave the retain file older than the operator believes, and a failed
/// write taken as written, which ends the retries.
#[test]
fn a_failed_write_fails_the_next_scan_and_the_values_stay_due() {
    let store = GatedStore::default();
    store.gate().fail_first = true;
    store.open();
    let mut manager = manager(&store);
    let mut filled = 0;
    scan(&mut manager, 10, 1, &mut filled).expect("the 10 ms scan begins the write");
    store.wait_for(1, true);
    let failed = |result: &Result<(), RuntimeError>, _: usize| result.is_err();
    let failure = scan_until("a scan failing", &mut manager, 20, 2, &mut filled, failed)
        .expect_err("the next scan fails");
    assert_eq!(filled, 1, "no capture while the failed write was in flight");
    assert_eq!(
        failure,
        RuntimeError::RetainStore("synthetic write failure".into())
    );
    scan(&mut manager, 30, 3, &mut filled).expect("the 30 ms scan writes again");
    store.wait_for(2, true);
    assert_eq!(store.totals(), [Value::DInt(3)]);
}

/// A stop while the 10 ms scan's image is at the gate waits for that write and then writes the
/// newest value; a due scan afterwards with the same value writes nothing, which the manager's
/// drop, waiting for any write begun, makes final. Written: 1, then 2. Catches a stop that does
/// not take the end of the write in flight: that write's end, taken later, would be recorded over
/// the stop's, and the same value would be written a third time.
#[test]
fn a_stop_waits_for_the_write_in_flight_and_then_writes_the_newest_values() {
    let store = GatedStore::default();
    let mut manager = manager(&store);
    let mut filled = 0;
    scan(&mut manager, 10, 1, &mut filled).expect("the 10 ms scan");
    store.wait_for(1, false);
    let opener = store.open_after(WallTime::from_millis(100));
    manager
        .save_with(ms(15), &mut |capture: &mut RetainCapture| {
            let mut values = RetainSnapshot::default();
            values.insert("Total", Value::DInt(2));
            capture.stage_values(values.values())
        })
        .expect("the stop saves");
    opener.join().expect("the gate opens");
    assert_eq!(store.totals(), [Value::DInt(1), Value::DInt(2)]);
    // A due scan after the stop captures; a manager that missed the first write's end captures
    // only once it takes that end, so it is polled for.
    let captured = |_: &Result<(), RuntimeError>, filled: usize| filled == 2;
    scan_until(
        "a capture after the stop",
        &mut manager,
        30,
        2,
        &mut filled,
        captured,
    )
    .expect("a due scan after the stop");
    drop(manager);
    assert_eq!(
        store.totals(),
        [Value::DInt(1), Value::DInt(2)],
        "an unchanged value is not written again"
    );
}

/// A manager dropped while its write is at the gate returns once that write has ended, so a
/// manager that replaces it never races it on the same file. Catches a writer thread left to
/// write after its manager is gone.
#[test]
fn a_replaced_manager_lets_its_write_end() {
    let store = GatedStore::default();
    let mut manager = manager(&store);
    let mut filled = 0;
    scan(&mut manager, 10, 1, &mut filled).expect("the 10 ms scan");
    store.wait_for(1, false);
    let opener = store.open_after(WallTime::from_millis(100));
    drop(manager);
    assert_eq!(store.totals(), [Value::DInt(1)], "the write ended first");
    opener.join().expect("the gate opens");
}
