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

/// Without a connection the program changes its value from 7 to 8. Catches the 7 that the last connection
/// wrote, written again in place of the 8 or after it.
#[test]
fn a_new_connection_writes_the_newest_value_alone() {
    let mut rig = Rig::new();
    rig.device_starts_again();
    rig.program_gives(8.0);

    rig.connects_again();
    assert_eq!(rig.device_holds(), Some(Value::Real(8.0)));

    rig.turn();
    assert_eq!(rig.device_holds(), Some(Value::Real(8.0)));
    assert_eq!(rig.bridge.pending_write("setpoint"), None);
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
