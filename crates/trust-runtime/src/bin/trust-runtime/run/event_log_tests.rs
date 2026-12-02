//! The event log's wait at the exit (specification 11, the runtime's structured logging): the
//! events that the resource records until its thread ends are logged before `runtime_exit`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use trust_runtime::debug::{DebugControl, RuntimeEvent};

use super::EventLog;

/// The start of cycle `cycle`, an event the scan records.
fn cycle_start(cycle: u64) -> RuntimeEvent {
    RuntimeEvent::CycleStart {
        cycle,
        time: trust_runtime::value::Duration::from_millis(0),
    }
}

/// The cycle numbers of the events that `taken` holds, in the order taken.
fn cycles(taken: &Mutex<Vec<RuntimeEvent>>) -> Vec<u64> {
    taken
        .lock()
        .expect("the taken events")
        .iter()
        .map(|event| match event {
            RuntimeEvent::CycleStart { cycle, .. } => *cycle,
            other => panic!("an event that was not sent: {other:?}"),
        })
        .collect()
}

#[test]
fn the_exit_waits_until_the_event_log_has_taken_every_event_the_resource_sent() {
    // Specification 11: the events that the resource records until its thread ends are logged
    // before `runtime_exit`. Two events wait for a log that takes each in 100 ms when the exit
    // begins; `finish` ends the stream and returns once both are taken, in order. Catches an exit
    // that goes on while events still wait (until 2 December 2026 the log's thread was detached,
    // so the stop's `runtime_safe_state_applied` could be lost: G381) and one that never ends the
    // stream, so the log waits for further events until the limit.
    let debug = DebugControl::new();
    let taken = Arc::new(Mutex::new(Vec::new()));
    let log = EventLog::start(&debug, {
        let taken = Arc::clone(&taken);
        move |event| {
            std::thread::sleep(Duration::from_millis(100));
            taken.lock().expect("the taken events").push(event);
        }
    });
    debug.push_runtime_event(cycle_start(1));
    debug.push_runtime_event(cycle_start(2));
    assert!(
        log.finish(&debug, Duration::from_secs(10)),
        "the log takes every event and ends"
    );
    assert_eq!(cycles(&taken), vec![1, 2]);
}
