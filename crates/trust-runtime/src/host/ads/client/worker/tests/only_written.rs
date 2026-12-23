//! The points that the runtime only writes, at a new connection (specification 11, "Points that are read and
//! written").

use std::collections::BTreeMap;

use super::*;
use crate::ads::MockAdsTransport;
use crate::runtime::NamedGlobals;

/// The `write` point `setpoint` of the type `REAL` at a device whose own value of it is 0.
struct Rig {
    globals: NamedGlobals,
    bridge: AdsConnectionBridge,
    worker: AdsConnectionWorker<MockAdsTransport>,
    now_ms: u64,
}

impl Rig {
    /// The client is connected, and the device has the program's 7.
    fn new() -> Self {
        let setpoint = binding(point(
            "setpoint",
            "MAIN.Setpoint",
            PointAccess::Write,
            UpdateMode::Poll,
        ));
        let symbol = symbol_for_binding(&setpoint, 0).expect("the point's symbol");
        let transport = MockAdsTransport::new(vec![symbol]);
        let (bridge, worker) =
            AdsConnectionBridge::with_transport(transport, vec![setpoint]).expect("the bridge");
        let mut rig = Self {
            globals: NamedGlobals(BTreeMap::new()),
            bridge,
            worker,
            now_ms: 0,
        };
        rig.program_gives(7.0);
        rig.turn();
        assert_eq!(rig.device_holds(), Some(Value::Real(7.0)));
        rig
    }

    fn program_gives(&mut self, value: f32) {
        self.globals.0.insert("setpoint", Value::Real(value));
        self.now_ms += 1;
        self.bridge
            .capture_outputs_compiled(&mut self.globals, self.now_ms)
            .expect("the outputs");
    }

    fn turn(&mut self) {
        self.now_ms += 1;
        self.worker.tick(self.now_ms).expect("the client's turn");
    }

    /// The connection breaks, and the device starts with its own 0.
    fn device_starts_again(&mut self) {
        self.worker.mark_reconnecting(self.now_ms, "no route");
        let device = self.worker.transport_mut();
        device.set_value("setpoint", Value::Real(0.0), PointQuality::good(0));
    }

    /// The client's first turn after its wait for the next attempt.
    fn connects_again(&mut self) {
        self.now_ms = self.worker.next_reconnect_after_ms.expect("a next attempt");
        self.turn();
    }

    fn device_holds(&self) -> Option<Value> {
        self.worker.transport().value("setpoint").cloned()
    }

    fn quality(&self) -> QualityState {
        let status = self.bridge.status("setpoint");
        status.expect("the point's status").quality.state
    }
}

/// The program gave its 7 long ago and changes nothing. Catches a device that keeps its own starting value
/// until the program's next change, and a point that stays `Stale` though its connection works.
#[test]
fn a_new_connection_gives_the_device_the_programs_value_again() {
    let mut rig = Rig::new();
    rig.device_starts_again();
    assert_eq!(rig.quality(), QualityState::Stale);

    rig.connects_again();

    assert_eq!(rig.device_holds(), Some(Value::Real(7.0)));
    assert_eq!(rig.quality(), QualityState::Good);
}

/// Only the newest value goes out once on reconnect. Checking the device's last value alone misses
/// a second write of 8 or a replay of 7 before the 8.
#[test]
fn a_new_connection_writes_the_newest_value_alone() {
    let (mut globals, mut bridge, mut worker) = output_fixture(Value::Real(7.0));
    bridge.capture_outputs_compiled(&mut globals, 1).expect("7");
    worker.tick(2).expect("the first write");
    assert_eq!(worker.transport().sent, [Value::Real(7.0)]);
    worker.mark_reconnecting(3, "no route");
    worker.transport_mut().sent.clear();
    globals.0.insert("out", Value::Real(8.0));
    bridge.capture_outputs_compiled(&mut globals, 4).expect("8");

    worker.tick(2_003).expect("the reconnect");
    assert_eq!(worker.transport().sent, [Value::Real(8.0)]);

    worker.tick(2_004).expect("the next turn");
    assert_eq!(worker.transport().sent, [Value::Real(8.0)]);
    assert_eq!(bridge.pending_write("out"), None);
}

/// The program's last value is no finite number, which is never written. Catches the 7 of before, which the
/// program no longer gives, written to the device of the new connection.
#[test]
fn a_new_connection_writes_no_value_that_the_program_took_back() {
    let mut rig = Rig::new();
    rig.program_gives(f32::NAN);
    rig.device_starts_again();

    rig.connects_again();

    assert_eq!(rig.device_holds(), Some(Value::Real(0.0)));
}

/// The device starts again while the program is faulted. Catches the 7 of before the fault, sent to a device
/// that was just switched on, and a value that stays behind once the program runs. The device that was still
/// connected takes the 8 of the last scan.
#[test]
fn a_device_that_connects_while_the_program_stands_still_waits_for_a_scan() {
    let mut rig = Rig::new();
    rig.program_gives(8.0);
    rig.bridge.program_stopped();
    rig.turn();
    assert_eq!(rig.device_holds(), Some(Value::Real(8.0)));

    rig.device_starts_again();
    rig.connects_again();
    rig.turn();
    assert_eq!(rig.device_holds(), Some(Value::Real(0.0)));
    assert_eq!(rig.quality(), QualityState::Stale);

    rig.program_gives(8.0);
    rig.turn();
    assert_eq!(rig.device_holds(), Some(Value::Real(8.0)));
    assert_eq!(rig.quality(), QualityState::Good);
}
