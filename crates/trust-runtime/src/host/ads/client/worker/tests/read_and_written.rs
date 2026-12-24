//! The points that the device and the program share (specification 11, "Points that are read and
//! written"): the scans, the client's turns and the device's notifications, each in a fixed order.

use std::collections::BTreeMap;

use super::*;
use crate::ads::MockAdsTransport;
use crate::runtime::NamedGlobals;

/// The `read_write` point `command` of the type `REAL`, whose global starts at 5, at a device that
/// holds 40.
struct Rig {
    globals: NamedGlobals,
    bridge: AdsConnectionBridge,
    worker: AdsConnectionWorker<MockAdsTransport>,
    now_ms: u64,
}

impl Rig {
    /// The client is connected, and a scan gave the program the device's 40.
    fn new(mode: UpdateMode) -> Self {
        let access = PointAccess::ReadWrite;
        let command = binding(point("command", "MAIN.Command", access, mode));
        let symbol = symbol_for_binding(&command, 0).expect("the point's symbol");
        let (bridge, worker) =
            AdsConnectionBridge::with_transport(MockAdsTransport::new(vec![symbol]), vec![command])
                .expect("the bridge");
        let mut rig = Self {
            globals: NamedGlobals(BTreeMap::from([("command", Value::Real(5.0))])),
            bridge,
            worker,
            now_ms: 0,
        };
        rig.bridge.program_started(&mut rig.globals);
        rig.device_sets(40.0);
        rig.turn();
        if mode == UpdateMode::Notify {
            rig.notify(40.0);
        }
        assert_eq!(rig.scan(None), 40.0);
        rig
    }

    /// The device's own program sets its value to `value`.
    fn device_sets(&mut self, value: f32) {
        let device = self.worker.transport_mut();
        device.set_value("command", Value::Real(value), PointQuality::good(0));
    }

    fn device_holds(&self) -> f32 {
        real(self.worker.transport().value("command"))
    }

    /// The client's turn, in which it reads the device and then writes.
    fn turn(&mut self) {
        self.now_ms += 1;
        self.worker.tick(self.now_ms).expect("the client's turn");
    }

    /// The device notifies `value`, and the client takes it in its turn.
    fn notify(&mut self, value: f32) {
        let device = self.worker.transport_mut();
        device
            .emit_notification("command", Value::Real(value), PointQuality::good(0))
            .expect("the point's subscription");
        self.turn();
    }

    /// One scan, in which the program sets the global to `sets`, if to anything. What it found there.
    fn scan(&mut self, sets: Option<f32>) -> f32 {
        self.now_ms += 1;
        self.bridge
            .apply_inputs_compiled(&mut self.globals, self.now_ms)
            .expect("the inputs");
        let found = real(self.globals.0.get("command"));
        if let Some(value) = sets {
            self.globals.0.insert("command", Value::Real(value));
        }
        self.bridge
            .capture_outputs_compiled(&mut self.globals, self.now_ms)
            .expect("the outputs");
        found
    }

    fn quality(&self) -> PointQuality {
        let status = self.bridge.status("command");
        status.expect("the point's status").quality
    }
}

fn real(value: Option<&Value>) -> f32 {
    match value {
        Some(Value::Real(value)) => *value,
        other => panic!("no REAL: {other:?}"),
    }
}

/// The client reads 40, then writes the program's 1, and the next scan comes before it reads again. The
/// program finds its 1, takes it back to 40, and the device gets the 40. Catches checklist G926: the 40
/// of before the write put back over the 1, so that the program's own 40 is no change and the device
/// keeps 1 for good.
#[test]
fn a_command_that_is_taken_back_before_the_next_reading_reaches_the_device() {
    let mut rig = Rig::new(UpdateMode::Poll);
    assert_eq!(rig.scan(Some(1.0)), 40.0);
    assert_eq!(rig.scan(None), 1.0);
    rig.turn();
    assert_eq!(rig.device_holds(), 1.0);
    assert_eq!(rig.scan(Some(40.0)), 1.0);
    rig.turn();
    assert_eq!(rig.device_holds(), 40.0);
    assert_eq!(rig.scan(None), 40.0);

    rig.device_sets(41.0);
    rig.turn();
    assert_eq!(rig.scan(None), 41.0);
    assert_eq!(rig.bridge.pending_write("command"), None);
}

/// The program sets 1 in every scan, also in the one between the write and the next reading. Only the
/// first is a change. Catches checklist G926: the old value put back in each scan, over which the 1 is a
/// new change.
#[test]
fn a_command_that_is_given_in_every_scan_is_written_once() {
    let mut rig = Rig::new(UpdateMode::Poll);
    rig.scan(Some(1.0));
    rig.turn();
    for _ in 0..5 {
        assert_eq!(rig.scan(Some(1.0)), 1.0);
        assert_eq!(rig.bridge.pending_write("command"), None);
        rig.turn();
    }
}

/// The device answers the write of 1, and then come its notifications of 40 and 7, of which the client
/// cannot tell whether they are older than the write. The program keeps its 1 until the client reads the
/// device once, 200 ms after the answer: 7. From then on a notification counts again: 8. Catches a value
/// of before the write that comes back, a value that the device's program sets in that time and that
/// never comes in, and a point in notify mode that is read in every turn.
#[test]
fn a_notification_of_before_a_write_does_not_come_back() {
    let mut rig = Rig::new(UpdateMode::Notify);
    assert_eq!(rig.scan(Some(1.0)), 40.0);
    rig.turn();
    assert_eq!(rig.device_holds(), 1.0);
    let answered = rig.now_ms;
    for late in [40.0, 7.0] {
        rig.notify(late);
        assert_eq!(rig.scan(None), 1.0);
    }
    rig.device_sets(7.0);
    rig.now_ms = answered + 190;
    rig.turn();
    assert_eq!(rig.scan(None), 1.0);
    assert_eq!(rig.worker.transport().sumup_read_batches(), 0);

    // The answer took at most the seconds until now.
    rig.now_ms = answered + 5_000;
    rig.turn();
    assert_eq!(rig.scan(None), 7.0);
    rig.notify(8.0);
    assert_eq!(rig.scan(None), 8.0);
    assert_eq!(rig.worker.transport().sumup_read_batches(), 1);
}

/// The one read is due 200 ms after the answer. Starting the wait at 10 ms would read too soon
/// when the worker only gets the answer at 500 ms.
#[test]
fn the_wait_for_a_notification_read_starts_at_the_answer() {
    let mut rig = Rig::new(UpdateMode::Notify);
    rig.scan(Some(1.0));
    rig.worker
        .tick_with_clock(10, || 500)
        .expect("the write succeeds");
    rig.worker.tick(699).expect("still settling");
    assert_eq!(rig.worker.transport().sumup_read_batches(), 0);
    rig.worker.tick(700).expect("the reading is due");
    assert_eq!(rig.worker.transport().sumup_read_batches(), 1);
}

/// Notifications count again after one read, even when it fails. A queued 40 must not displace
/// the written 1, and retrying the failed read would hide the next notification of 8.
#[test]
fn a_failed_read_ends_the_wait_for_notifications() {
    let mut rig = Rig::new(UpdateMode::Notify);
    rig.scan(Some(1.0));
    rig.turn();
    let device = rig.worker.transport_mut();
    device.set_value(
        "command",
        Value::Real(0.0),
        PointQuality::error(500, "busy"),
    );
    device
        .emit_notification("command", Value::Real(40.0), PointQuality::good(10))
        .expect("a queued notification");
    rig.now_ms = 5_000;
    rig.turn();
    assert_eq!(rig.quality().state, QualityState::Error);
    assert_eq!(
        rig.bridge.shared.snapshot().values["command"],
        Value::Real(1.0)
    );
    rig.notify(8.0);
    assert_eq!(rig.worker.transport().sumup_read_batches(), 1);
    assert_eq!(rig.scan(None), 8.0);
}

/// A restart drops the 1 that waits: the point has the quality of its last reading again, the start's 5
/// is never written, and the device's 40 replaces it. Catches a command of before the restart that goes
/// out after it, checklist G917's initial value at the device, and a point that says that a write waits
/// although none does.
#[test]
fn a_restart_drops_a_waiting_write_and_takes_the_devices_value() {
    let mut rig = Rig::new(UpdateMode::Poll);
    rig.scan(Some(1.0));
    assert_eq!(rig.quality().detail.as_deref(), Some("ADS write pending"));
    rig.globals.0.insert("command", Value::Real(5.0));
    rig.bridge.program_started(&mut rig.globals);
    assert_eq!(rig.quality().state, QualityState::Good);
    assert_eq!(rig.scan(None), 40.0);
    rig.turn();
    assert_eq!(rig.device_holds(), 40.0);
    assert_eq!(rig.scan(None), 40.0);
}

/// The failed poll must survive replacement of the waiting command and a restart. Otherwise
/// the first scan takes the old 40 as good before the device has given another reading.
#[test]
fn dropping_a_replacement_write_keeps_the_failed_reading() {
    let mut rig = Rig::new(UpdateMode::Poll);
    rig.scan(Some(1.0));
    rig.device_sets(f32::NAN);
    rig.now_ms = 10;
    rig.worker.poll_reads(rig.now_ms).expect("a point error");
    let failed = rig.quality();
    assert_eq!(failed.state, QualityState::Error);
    assert_eq!(failed.last_update_ms, Some(10));

    rig.scan(Some(2.0));
    assert_eq!(rig.bridge.pending_write("command"), Some(Value::Real(2.0)));
    rig.globals.0.insert("command", Value::Real(5.0));
    rig.bridge.program_started(&mut rig.globals);
    assert_eq!(rig.quality(), failed);
    assert_eq!(rig.scan(None), 5.0);
    rig.device_sets(8.0);
    rig.turn();
    assert_eq!(rig.scan(None), 8.0);
}

/// A tool's change after a restart counts before the first scan. The cached 40 must not replace
/// the tool's 7 or prevent it from reaching the device.
#[test]
fn a_tools_first_write_after_a_restart_reaches_the_device() {
    let mut rig = Rig::new(UpdateMode::Poll);
    rig.globals.0.insert("command", Value::Real(5.0));
    rig.bridge.program_started(&mut rig.globals);
    rig.globals.0.insert("command", Value::Real(7.0));
    assert_eq!(rig.scan(None), 7.0);
    rig.turn();
    assert_eq!(rig.device_holds(), 7.0);
}

/// The device has the program's 1, loses its connection and starts again with 40. Catches a new connection
/// that writes the program's value once more, as it does for a point that is only written: the two share
/// this one, and the device's counts.
#[test]
fn a_new_connection_takes_the_devices_value() {
    let mut rig = Rig::new(UpdateMode::Poll);
    rig.scan(Some(1.0));
    rig.turn();
    assert_eq!(rig.device_holds(), 1.0);

    rig.worker.mark_reconnecting(rig.now_ms, "no route");
    rig.device_sets(40.0);
    rig.now_ms = rig.worker.next_reconnect_after_ms.expect("a next attempt");
    rig.turn();

    assert_eq!(rig.scan(None), 40.0);
    rig.turn();
    assert_eq!(rig.device_holds(), 40.0);
}
