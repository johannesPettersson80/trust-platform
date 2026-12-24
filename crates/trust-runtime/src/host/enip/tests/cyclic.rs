//! Specification 50 §5, §8 and §9: the cyclic exchange of the points against a simulated
//! controller, as the scan sees it through the globals of a stand-in program.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_enip::cause::Cause;
use trust_enip::logix::{code, DataType};
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;
use trust_runtime_services::events::{EnipEvent, EnipRecord};

use super::super::fake::Controller;
use super::super::{start, Access, Binding, Bridge, EnipConnection, EnipPoint, Standing, Worker};
use super::tags::{dints, wait_until};
use crate::runtime::NamedGlobals;
use crate::value::{ArrayValue, EnumValue, Value};

/// One point of a rig: the global, its quality global, the tag and the global's type.
struct Point {
    var: &'static str,
    quality: &'static str,
    tag: &'static str,
    access: Access,
    shape: TypeShape,
    initial: Value,
}

fn dint_point(
    var: &'static str,
    quality: &'static str,
    tag: &'static str,
    access: Access,
) -> Point {
    Point {
        var,
        quality,
        tag,
        access,
        shape: TypeShape::Elementary(type_kind::DINT),
        initial: Value::DInt(-1),
    }
}

/// The timing of the connection, in milliseconds.
#[derive(Clone, Copy)]
struct Timing {
    cycle: u64,
    timeout: u64,
    retry: u64,
}

const NORMAL: Timing = Timing {
    cycle: 20,
    timeout: 1_000,
    retry: 100,
};

fn stale() -> Value {
    Value::Enum(Box::new(EnumValue::from_canonical_parts(
        SmolStr::new("Comm.PointQuality"),
        SmolStr::new("Stale"),
        0,
    )))
}

/// A connection started against the controller, with the globals of a stand-in program.
struct Rig {
    // The fields drop in this order: the worker ends its session before the controller goes.
    bridge: Bridge,
    worker: Worker,
    globals: NamedGlobals,
    controller: Controller,
}

impl Rig {
    fn new(controller: Controller, timing: Timing, points: &[Point]) -> Self {
        let connection = EnipConnection {
            name: String::from("line1"),
            host: String::from("127.0.0.1"),
            port: controller.port(),
            slot: 0,
            cycle: Duration::from_millis(timing.cycle),
            timeout: Duration::from_millis(timing.timeout),
            retry: Duration::from_millis(timing.retry),
            points: points
                .iter()
                .map(|point| EnipPoint {
                    var: point.var.to_string(),
                    tag: point.tag.to_string(),
                    ty: None,
                    access: point.access,
                })
                .collect(),
        };
        let bindings = points
            .iter()
            .map(|point| Binding::of(point.var, Some(point.quality), &point.shape))
            .collect();
        let mut globals = BTreeMap::new();
        for point in points {
            globals.insert(point.var, point.initial.clone());
            globals.insert(point.quality, stale());
        }
        let (mut bridge, worker) = start(connection, bindings).expect("the worker starts");
        let mut globals = NamedGlobals(globals);
        bridge.program_started(&mut globals);
        Self {
            bridge,
            worker,
            globals,
            controller,
        }
    }

    /// The scan's inputs: the runtime puts the values and the qualities into the globals.
    fn inputs(&mut self) {
        self.bridge
            .apply_inputs(&mut self.globals, None)
            .expect("inputs");
    }

    /// The scan's outputs: the runtime takes what the program wrote.
    fn outputs(&mut self) {
        self.bridge
            .capture_outputs(&mut self.globals)
            .expect("outputs");
    }

    /// The program writes a global.
    fn set(&mut self, var: &'static str, value: Value) {
        *self.globals.0.get_mut(var).expect("a global") = value;
    }

    fn get(&self, var: &str) -> Value {
        self.globals.0.get(var).expect("a global").clone()
    }

    /// The quality global's number: 0 `Stale`, 1 `Good`, 2 `Error`.
    fn quality(&self, quality: &str) -> i64 {
        match self.get(quality) {
            Value::Enum(value) => value.numeric_value(),
            other => panic!("not a quality: {other:?}"),
        }
    }

    /// Runs scans until `done` holds.
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        wait_until(what, || {
            self.inputs();
            self.outputs();
            done(self)
        });
    }
}

fn records(rig: &Rig) -> Vec<EnipRecord> {
    rig.bridge.take_records()
}

/// Catches a global that does not take what the controller holds, and a quality that is not
/// `Good` for a fresh value: `DINT` 1234 is the bytes `D2 04 00 00`; the global holds 1234 and
/// `speed_quality` the enumeration value 1, and then follows the controller's changes. The link
/// is `Connected` and says `<host>:<port> slot 0, 1 points, cycle 20 ms` (§9).
#[test]
fn a_read_point_follows_the_controllers_tag_and_is_good() {
    let controller = Controller::start(0);
    controller.add(
        "Speed",
        DataType::Atomic(code::DINT),
        4,
        dints(&[1234]),
        true,
    );
    let point = dint_point("speed", "speed_quality", "Speed", Access::Read);
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    rig.until("the first value", |rig| {
        rig.get("speed") == Value::DInt(1234) && rig.quality("speed_quality") == 1
    });
    rig.controller.set_bytes("Speed", dints(&[1300]));
    rig.until("the changed value", |rig| {
        rig.get("speed") == Value::DInt(1300)
    });
    let link = rig.bridge.link();
    assert_eq!(link.name, "enip:line1");
    assert_eq!(link.standing, Standing::Connected);
    assert_eq!(
        link.detail,
        format!(
            "127.0.0.1:{} slot 0, 1 points, cycle 20 ms",
            rig.controller.port()
        )
    );
    assert_eq!(link.last_error, "");
}

/// Catches a global that changes without a connection: a session the controller refuses never
/// opens, so the global keeps its last value, the quality is `Stale` (0), and the link is
/// `Failed` with the cause and the text. The failure is recorded once, with `attempts` 1, though
/// the attempts go on every `retry_ms` (§5 item 6, §8 item 2).
#[test]
fn without_a_connection_the_global_keeps_its_value_and_the_failure_is_recorded_once() {
    let controller = Controller::start(0);
    controller.add(
        "Speed",
        DataType::Atomic(code::DINT),
        4,
        dints(&[1234]),
        true,
    );
    controller.settings(|settings| settings.refuse_session = Some(0x0069));
    let point = dint_point("speed", "speed_quality", "Speed", Access::Read);
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    wait_until("the third attempt", || {
        rig.bridge.link().detail.contains("attempt 3")
    });
    let link = rig.bridge.link();
    rig.inputs();
    assert_eq!(rig.get("speed"), Value::DInt(-1));
    assert_eq!(rig.quality("speed_quality"), 0);
    assert_eq!(link.standing, Standing::Failed);
    assert_eq!(link.cause, Cause::SessionRefused);
    assert!(
        link.last_error.contains("refused the session"),
        "{}",
        link.last_error
    );
    let events = records(&rig);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].event, EnipEvent::Failed);
    assert_eq!(events[0].error.as_deref(), Some("SessionRefused"));
    assert_eq!(events[0].attempts, Some(1));
    assert_eq!(events[0].slot, Some(0));
}

/// Catches a write point that waits for a change, or writes every cycle: it is written once after
/// the connection, so that the controller has the program's value (5), then only when the global
/// changed (9), and not again while it stays (§5 item 4).
#[test]
fn a_write_point_is_written_after_the_connection_and_then_when_the_global_changes() {
    let controller = Controller::start(0);
    controller.add(
        "Setpoint",
        DataType::Atomic(code::DINT),
        4,
        dints(&[0]),
        true,
    );
    let mut point = dint_point("setpoint", "setpoint_quality", "Setpoint", Access::Write);
    point.initial = Value::DInt(5);
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    rig.until("the first write", |rig| {
        rig.controller.bytes("Setpoint").unwrap() == dints(&[5])
    });
    rig.set("setpoint", Value::DInt(9));
    rig.until("the changed write", |rig| {
        rig.controller.bytes("Setpoint").unwrap() == dints(&[9])
    });
    // A write point is Good while the connection is up and its latest write succeeded.
    rig.until("a good quality", |rig| rig.quality("setpoint_quality") == 1);
    std::thread::sleep(Duration::from_millis(200));
    rig.inputs();
    rig.outputs();
    assert_eq!(rig.controller.count("write_tag Setpoint"), 2);
    // The controller's value is not read back into the global of a write point.
    rig.controller.set_bytes("Setpoint", dints(&[77]));
    std::thread::sleep(Duration::from_millis(100));
    rig.inputs();
    assert_eq!(rig.get("setpoint"), Value::DInt(9));
}

/// A controller that restarts at 0 after taking 7 must get 7 again even if the program runs no
/// further scan (specification 50 §5 item 4).
#[test]
fn an_idle_write_point_sends_its_value_again_after_the_controller_closes() {
    let controller = Controller::start(0);
    controller.add("Mode", DataType::Atomic(code::DINT), 4, vec![0; 4], true);
    controller.settings(|settings| settings.close_after = Some(2));
    let mut point = dint_point("mode", "mode_quality", "Mode", Access::Write);
    point.initial = Value::DInt(7);
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    rig.outputs();
    wait_until("the write after reconnecting", || {
        rig.controller.count("write_tag Mode") >= 2
    });
    assert_eq!(rig.controller.count("register"), 2);
    assert_eq!(rig.controller.count("write_tag Mode"), 2);
    assert_eq!(rig.controller.bytes("Mode"), Some(vec![7, 0, 0, 0]));
    let events = records(&rig);
    let closed = events.iter().find(|event| event.event == EnipEvent::Closed);
    assert_eq!(
        closed.and_then(|event| event.error.as_deref()),
        Some("ConnectionLost")
    );
}

/// The controller connects again while the program is faulted (§5 item 4). Catches a worker that gives it the 7
/// of before the fault at once, and one that keeps the 7 back once the program runs again. After its session
/// opened, the worker reads both tags once and then `Speed` in every cycle: the fifth request comes in the
/// third cycle, and a write would have come before the first one's read.
#[test]
fn a_controller_that_connects_while_the_program_stands_still_waits_for_a_scan() {
    let controller = Controller::start(0);
    controller.add("Speed", DataType::Atomic(code::DINT), 4, dints(&[1]), true);
    controller.add("Mode", DataType::Atomic(code::DINT), 4, dints(&[0]), true);
    let speed = dint_point("speed", "speed_quality", "Speed", Access::Read);
    let mut mode = dint_point("mode", "mode_quality", "Mode", Access::Write);
    mode.initial = Value::DInt(7);
    let mut rig = Rig::new(controller, NORMAL, &[speed, mode]);
    rig.until("the first write", |rig| {
        rig.controller.bytes("Mode").unwrap() == dints(&[7])
    });

    rig.bridge.program_stopped();
    rig.controller.set_bytes("Mode", dints(&[0]));
    rig.controller.hang_up_next();
    wait_until("three cycles of the second session", || {
        let log = rig.controller.log();
        let session = log.iter().rposition(|entry| entry == "register").unwrap();
        rig.controller.count("register") == 2 && log.len() - session > 5
    });
    assert_eq!(rig.controller.bytes("Mode").unwrap(), dints(&[0]));
    assert_eq!(rig.controller.count("write_tag Mode"), 1);

    rig.outputs();
    wait_until("the value of the next scan", || {
        rig.controller.bytes("Mode").unwrap() == dints(&[7])
    });
}

/// Catches an answer that counts for nothing once the program has given a newer value: a program that changes
/// the global in every scan would see its point `Stale` for ever, though the controller takes value after
/// value (§5 items 4 and 5). The controller answers after 50 ms, and a scan runs every few milliseconds.
#[test]
fn a_write_point_that_changes_in_every_scan_is_good() {
    let controller = Controller::start(0);
    controller.add("Count", DataType::Atomic(code::DINT), 4, dints(&[0]), true);
    controller.settings(|settings| settings.delay = Duration::from_millis(50));
    let point = dint_point("count", "count_quality", "Count", Access::Write);
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    let mut count = 0;
    rig.until("a good quality", |rig| {
        count += 1;
        rig.set("count", Value::DInt(count));
        rig.quality("count_quality") == 1
    });
}

/// Catches a global that flickers back: the program changes a `read_write` point's global from 1,
/// which the controller holds, to 2. Until the write is done the reads do not overwrite the
/// global, so it never shows 1 again; then the controller holds 2 (§5 item 4). The cycle of
/// 500 ms leaves the write waiting when the global is looked at.
#[test]
fn a_read_write_point_is_not_overwritten_while_the_programs_write_waits() {
    let controller = Controller::start(0);
    controller.add("Mode", DataType::Atomic(code::DINT), 4, dints(&[1]), true);
    let point = dint_point("mode", "mode_quality", "Mode", Access::ReadWrite);
    let timing = Timing {
        cycle: 500,
        ..NORMAL
    };
    let mut rig = Rig::new(controller, timing, &[point]);
    rig.until("the controller's value", |rig| {
        rig.get("mode") == Value::DInt(1)
    });
    rig.set("mode", Value::DInt(2));
    rig.outputs();
    for _ in 0..50 {
        rig.inputs();
        assert_eq!(
            rig.get("mode"),
            Value::DInt(2),
            "the read overwrote the program's value"
        );
        std::thread::sleep(Duration::from_millis(30));
        if rig.controller.bytes("Mode").unwrap() == dints(&[2]) {
            break;
        }
    }
    assert_eq!(rig.controller.bytes("Mode").unwrap(), dints(&[2]));
    // After the write the reads give the controller's value, which is the program's.
    std::thread::sleep(Duration::from_millis(600));
    rig.inputs();
    assert_eq!(rig.get("mode"), Value::DInt(2));
    assert_eq!(rig.controller.count("write_tag Mode"), 1);
}

/// A `read_write` point at a controller whose tag holds 1. A session that the controller refuses at
/// first puts the first scan before the first reading.
fn unread_mode() -> Rig {
    let controller = Controller::start(0);
    controller.add("Mode", DataType::Atomic(code::DINT), 4, dints(&[1]), true);
    controller.settings(|settings| settings.refuse_session = Some(1));
    let point = dint_point("mode", "mode_quality", "Mode", Access::ReadWrite);
    Rig::new(controller, NORMAL, &[point])
}

/// The global starts at -1, which the controller never gets: its 1 comes, also after a restart, which
/// drops the 2 that waits (specification 11, "Points that are read and written" items 1 and 4). Catches
/// checklist G917's initial value at the controller, and a command of before the restart that goes out
/// after it.
#[test]
fn the_start_of_the_program_writes_nothing_into_a_read_write_point() {
    let mut rig = unread_mode();
    rig.inputs();
    rig.outputs();
    rig.set("mode", Value::DInt(2));
    rig.outputs();
    rig.set("mode", Value::DInt(-1));
    rig.bridge.program_started(&mut rig.globals);
    rig.inputs();
    rig.outputs();
    rig.controller
        .settings(|settings| settings.refuse_session = None);
    rig.until("the controller's value", |rig| {
        rig.get("mode") == Value::DInt(1)
    });
    std::thread::sleep(Duration::from_millis(100));
    rig.inputs();
    rig.outputs();
    assert_eq!(rig.get("mode"), Value::DInt(1));
    assert_eq!(rig.controller.count("write_tag Mode"), 0);
}

/// What the program sets in its first scan, 7, goes to the controller once it is connected, and the
/// controller's 1 does not come over it before that (items 1 and 2). Catches a first assignment that is
/// taken for the value of the start.
#[test]
fn what_the_program_sets_in_its_first_scan_goes_to_the_controller() {
    let mut rig = unread_mode();
    rig.inputs();
    rig.set("mode", Value::DInt(7));
    rig.outputs();
    rig.controller
        .settings(|settings| settings.refuse_session = None);
    rig.until("the program's value at the controller", |rig| {
        assert_eq!(rig.get("mode"), Value::DInt(7));
        rig.controller.bytes("Mode").unwrap() == dints(&[7])
    });
    assert_eq!(rig.controller.count("write_tag Mode"), 1);
}

/// A tool or the HMI writes 2 into the global between two scans. The inputs leave it, so the program
/// runs with it and the controller gets it (item 2). Catches checklist G929: the controller's 1 put over
/// it before the program ran.
#[test]
fn a_tools_change_of_a_read_write_point_goes_to_the_controller() {
    let mut rig = unread_mode();
    rig.controller
        .settings(|settings| settings.refuse_session = None);
    rig.until("the controller's value", |rig| {
        rig.get("mode") == Value::DInt(1)
    });
    rig.set("mode", Value::DInt(2));
    rig.until("the tool's value at the controller", |rig| {
        assert_eq!(rig.get("mode"), Value::DInt(2));
        rig.controller.bytes("Mode").unwrap() == dints(&[2])
    });
    assert_eq!(rig.controller.count("write_tag Mode"), 1);
}

/// Specification 11 counts a tool's edit before the first scan as a change from the starting 5.
/// Catches the controller's 40 replacing the tool's 7, or the worker never getting the 7.
#[test]
fn a_tools_write_before_the_first_scan_reaches_the_controller() {
    let controller = Controller::start(0);
    controller.add(
        "Mode",
        DataType::Atomic(code::DINT),
        4,
        vec![40, 0, 0, 0],
        true,
    );
    let mut harness = crate::harness::TestHarness::from_source(
        "VAR_GLOBAL mode : DINT := 5; END_VAR\nPROGRAM Main\nEND_PROGRAM\n",
    )
    .expect("a running program");
    let config = crate::enip::parse_enip_toml(&format!(
        "[[connections]]\nname = 'line'\nhost = '127.0.0.1'\nport = {}\ncycle_ms = 10\n\
         [[connections.points]]\nvar = 'mode'\ntag = 'Mode'\naccess = 'read_write'\n",
        controller.port()
    ))
    .expect("one shared point");
    let runtime = harness.runtime_mut();
    let tools = crate::debug::DebugControl::new();
    runtime.set_debug_control(tools.clone());
    assert_eq!(runtime.read_global("mode"), Ok(Value::DInt(5)));
    runtime
        .start_enip_connection(&config.connections[0])
        .expect("the point binds");
    wait_until("the first reading", || controller.count("multi 1") > 0);
    tools
        .try_enqueue_global_write("mode", Value::DInt(7))
        .expect("the tool's write");
    runtime.execute_cycle().expect("the first scan");
    assert_eq!(runtime.read_global("mode"), Ok(Value::DInt(7)));
    wait_until("the tool's write", || {
        controller.count("write_tag Mode") > 0
    });
    assert_eq!(controller.bytes("Mode"), Some(vec![7, 0, 0, 0]));
    assert_eq!(controller.count("write_tag Mode"), 1);
}

/// Specification 50 §5 only writes a local change. Catches the "A" that fits in STRING[2]
/// being written back over the controller's "Aé" (41 E9).
#[test]
fn a_string_cut_to_fit_the_global_is_not_written_back() {
    let controller = Controller::start(0);
    let mut bytes = vec![0; 88];
    bytes[..6].copy_from_slice(&[2, 0, 0, 0, 0x41, 0xE9]);
    controller.add(
        "Label",
        DataType::Structure(code::STRING_HANDLE),
        88,
        bytes,
        true,
    );
    let mut harness = crate::harness::TestHarness::from_source(
        "VAR_GLOBAL label : STRING[2]; END_VAR\nPROGRAM Main\nEND_PROGRAM\n",
    )
    .expect("a program with a short string");
    let config = crate::enip::parse_enip_toml(&format!(
        "[[connections]]\nname = 'line'\nhost = '127.0.0.1'\nport = {}\ncycle_ms = 10\n\
         [[connections.points]]\nvar = 'label'\ntag = 'Label'\naccess = 'read_write'\n",
        controller.port()
    ))
    .expect("one shared string");
    harness
        .runtime_mut()
        .start_enip_connection(&config.connections[0])
        .expect("the point binds");
    wait_until("the shortened text", || {
        harness.advance_time(crate::value::Duration::from_millis(10));
        assert_eq!(harness.cycle().errors, []);
        harness.runtime().read_global("label").expect("label") == Value::String("A".into())
    });
    // A write precedes the next read. Allow for one read already in flight at the scan boundary.
    let reads = controller.count("multi 1");
    wait_until("two more reads", || {
        controller.count("multi 1") >= reads + 2
    });
    assert_eq!(controller.count("write_tag Label"), 0);
    assert_eq!(
        &controller.bytes("Label").expect("the tag")[..6],
        &[2, 0, 0, 0, 0x41, 0xE9]
    );
}

/// Catches a `NaN` being written to the controller: a `REAL` that is not finite is not written, the
/// point's quality is `Error` (2) with `<var> is not a finite number`, and the link is `Degraded`;
/// a finite value is written again and the point is `Good`. The `REAL` 1.5 is `00 00 C0 3F` and 2.0
/// is `00 00 00 40` (§5 item 4).
#[test]
fn a_real_that_is_not_finite_is_not_written() {
    let controller = Controller::start(0);
    controller.add("Target", DataType::Atomic(code::REAL), 4, vec![0; 4], true);
    let point = Point {
        var: "target",
        quality: "target_quality",
        tag: "Target",
        access: Access::Write,
        shape: TypeShape::Elementary(type_kind::REAL),
        initial: Value::Real(1.5),
    };
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    rig.until("the first write", |rig| {
        rig.controller.bytes("Target").unwrap() == [0x00, 0x00, 0xC0, 0x3F]
    });
    rig.set("target", Value::Real(f32::NAN));
    rig.until("the error", |rig| rig.quality("target_quality") == 2);
    let link = rig.bridge.link();
    assert_eq!(link.standing, Standing::Degraded);
    assert_eq!(link.last_error, "target is not a finite number");
    assert_eq!(
        link.detail,
        format!(
            "127.0.0.1:{} slot 0, 1 points, 1 in error: target",
            rig.controller.port()
        )
    );
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(
        rig.controller.bytes("Target").unwrap(),
        [0x00, 0x00, 0xC0, 0x3F]
    );
    rig.set("target", Value::Real(2.0));
    rig.until("the finite write", |rig| {
        rig.controller.bytes("Target").unwrap() == [0x00, 0x00, 0x00, 0x40]
    });
    rig.until("good again", |rig| rig.quality("target_quality") == 1);
    let events = records(&rig);
    let kinds: Vec<EnipEvent> = events.iter().map(|record| record.event).collect();
    assert_eq!(
        kinds,
        [
            EnipEvent::Connected,
            EnipEvent::PointFailed,
            EnipEvent::PointRecovered
        ]
    );
    assert_eq!(events[1].point.as_deref(), Some("target"));
    assert_eq!(events[1].error.as_deref(), Some("BadInput"));
}

/// Catches a point that fails the connection, or a failure that is not worded: the tag `Missing`
/// is not in the controller, so its quality is `Error` (2) and the other point goes on being `Good`;
/// a tag whose type is `DINT` for a `UDINT` global fails with the words of §4 item 2. The events
/// are `connected` and a `point_failed` for each point with its cause: the points count apart,
/// so the second point's failure, within the minute of the first's, is recorded at once with its
/// own name (§5 item 5, §8 item 2).
#[test]
fn a_point_that_fails_does_not_fail_the_connection() {
    let controller = Controller::start(0);
    controller.add("Speed", DataType::Atomic(code::DINT), 4, dints(&[10]), true);
    controller.add("Count", DataType::Atomic(code::DINT), 4, dints(&[3]), true);
    let mut unsigned = dint_point("count", "count_quality", "Count", Access::Read);
    unsigned.shape = TypeShape::Elementary(type_kind::UDINT);
    unsigned.initial = Value::UDInt(0);
    let points = [
        dint_point("speed", "speed_quality", "Speed", Access::Read),
        dint_point("ghost", "ghost_quality", "Missing", Access::Read),
        unsigned,
    ];
    let mut rig = Rig::new(controller, NORMAL, &points);
    rig.until("the good point and the two errors", |rig| {
        rig.quality("speed_quality") == 1
            && rig.quality("ghost_quality") == 2
            && rig.quality("count_quality") == 2
    });
    assert_eq!(rig.get("speed"), Value::DInt(10));
    assert_eq!(rig.get("count"), Value::UDInt(0));
    let link = rig.bridge.link();
    assert_eq!(link.standing, Standing::Degraded);
    assert_eq!(
        link.detail,
        format!(
            "127.0.0.1:{} slot 0, 3 points, 2 in error: ghost, count",
            rig.controller.port()
        )
    );
    assert!(
        link.last_error
            .starts_with("tag Missing not found in the controller: "),
        "{}",
        link.last_error
    );
    let events = records(&rig);
    let failed: Vec<(&str, &str, &str)> = events
        .iter()
        .filter(|record| record.event == EnipEvent::PointFailed)
        .map(|record| {
            (
                record.point.as_deref().unwrap(),
                record.error.as_deref().unwrap(),
                record.text.as_deref().unwrap(),
            )
        })
        .collect();
    assert_eq!(failed.len(), 2, "{events:?}");
    assert_eq!(failed[0].0, "ghost");
    assert_eq!(failed[0].1, "TagNotFound");
    assert_eq!(failed[1].0, "count");
    assert_eq!(failed[1].1, "TypeMismatch");
    assert_eq!(
        failed[1].2,
        "tag Count is DINT in the controller, count is UDINT: declare count as DINT"
    );
}

/// Catches a connection that is not closed by a controller that hangs up, and a quality that stays
/// `Good` over it: the controller ends the connection at its next request, which is the link's
/// failure `ConnectionLost`, the quality is `Stale` (0) and the global keeps its value; after
/// `retry_ms` a new session opens and the exchange goes on. The events are `connected` and
/// `closed` with the cause and `open_ms`; the second `connected` comes within the minute that the
/// link counts the kind, so it is counted and not recorded (§5 item 6, §8 item 2).
#[test]
fn a_connection_that_ends_is_closed_and_opened_again_after_the_retry_time() {
    let controller = Controller::start(0);
    controller.add("Speed", DataType::Atomic(code::DINT), 4, dints(&[10]), true);
    let point = dint_point("speed", "speed_quality", "Speed", Access::Read);
    let timing = Timing {
        retry: 600,
        ..NORMAL
    };
    let mut rig = Rig::new(controller, timing, &[point]);
    rig.until("the first value", |rig| rig.quality("speed_quality") == 1);
    rig.controller.hang_up_next();
    wait_until("the failure", || {
        rig.bridge.link().standing == Standing::Failed
    });
    let link = rig.bridge.link();
    rig.inputs();
    assert_eq!(rig.quality("speed_quality"), 0);
    assert_eq!(rig.get("speed"), Value::DInt(10));
    assert_eq!(link.cause, Cause::ConnectionLost);
    assert!(link.detail.contains("next in"), "{}", link.detail);
    rig.controller.set_bytes("Speed", dints(&[11]));
    rig.until("the second session", |rig| {
        rig.get("speed") == Value::DInt(11) && rig.quality("speed_quality") == 1
    });
    assert_eq!(rig.controller.count("register"), 2);
    let events = records(&rig);
    let kinds: Vec<EnipEvent> = events.iter().map(|record| record.event).collect();
    assert_eq!(kinds, [EnipEvent::Connected, EnipEvent::Closed]);
    assert_eq!(events[1].error.as_deref(), Some("ConnectionLost"));
    assert!(events[1].open_ms.is_some());
    assert!(events[0].session.is_some());
}

/// Catches a controller that is switched off, so that each attempt lasts its whole timeout, and looks
/// lost and under way by turns: `Connecting` is before the first failure alone (§9).
#[cfg(target_os = "linux")]
#[test]
fn a_lost_connection_stays_failed_while_it_is_tried_again() {
    let switched_off = trust_test_support::unanswered_loopback_port();
    let connection = EnipConnection {
        name: String::from("line1"),
        host: String::from("127.0.0.1"),
        port: switched_off.port(),
        slot: 0,
        cycle: Duration::from_millis(20),
        timeout: Duration::from_millis(400),
        retry: Duration::from_millis(1),
        points: Vec::new(),
    };
    let (bridge, _worker) = start(connection, Vec::new()).expect("the worker starts");
    assert_eq!(bridge.link().standing, Standing::Connecting);
    wait_until("the first failure", || {
        bridge.link().standing == Standing::Failed
    });
    let next_attempt_is_over = Instant::now() + Duration::from_millis(600);
    while Instant::now() < next_attempt_is_over {
        let link = bridge.link();
        assert_eq!(link.standing, Standing::Failed, "{}", link.detail);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Specification 50 §5 item 4: a session that sent nothing for a second reads its first point's tag,
/// so that a controller that is gone shows also while the program's values do not change. Catches a
/// connection with only written tags that stays `Connected` after the controller was switched off.
#[test]
fn a_connection_that_only_writes_sees_that_the_controller_is_gone() {
    let controller = Controller::start(0);
    controller.add(
        "Setpoint",
        DataType::Atomic(code::DINT),
        4,
        dints(&[10]),
        true,
    );
    let point = dint_point("setpoint", "setpoint_quality", "Setpoint", Access::Write);
    let timing = Timing {
        retry: 60_000,
        ..NORMAL
    };
    let mut rig = Rig::new(controller, timing, &[point]);
    rig.until("the first write", |rig| {
        rig.controller.bytes("Setpoint") == Some(dints(&[-1]))
    });
    rig.controller.hang_up_next();
    wait_until("the failure", || {
        rig.bridge.link().standing == Standing::Failed
    });
    assert_eq!(rig.bridge.link().cause, Cause::ConnectionLost);
    assert_eq!(rig.controller.count("register"), 1);
}

/// Catches a reply that is waited for beyond `timeout_ms`, and a late reply that could be taken for
/// the next request's: a controller that stops answering closes the connection with `NoReply`
/// (§5 item 6).
#[test]
fn a_reply_that_does_not_come_closes_the_connection() {
    let controller = Controller::start(0);
    controller.add("Speed", DataType::Atomic(code::DINT), 4, dints(&[10]), true);
    let point = dint_point("speed", "speed_quality", "Speed", Access::Read);
    let timing = Timing {
        timeout: 300,
        retry: 5_000,
        ..NORMAL
    };
    let mut rig = Rig::new(controller, timing, &[point]);
    rig.until("the first value", |rig| rig.quality("speed_quality") == 1);
    rig.controller.settings(|settings| settings.silent = true);
    wait_until("the failure", || {
        rig.bridge.link().standing == Standing::Failed
    });
    assert_eq!(rig.bridge.link().cause, Cause::NoReply);
    rig.inputs();
    assert_eq!(rig.quality("speed_quality"), 0);
    let closed: Vec<EnipRecord> = records(&rig)
        .into_iter()
        .filter(|record| record.event == EnipEvent::Closed)
        .collect();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].error.as_deref(), Some("NoReply"));
}

/// Catches reads that are not packed, or packed beyond 480 bytes of request or of reply (§5 item
/// 4). Each `DINT` read takes 12 bytes of the reply (a service, a reserved byte, two status bytes,
/// the type and four data bytes, and the 2-byte offset), and the packet's own 6 leave room for 39
/// of them. The request binds first: a read takes its 2-byte offset, a service, a path size, the
/// path and a 2-byte count, 12 bytes for `Tag0` to `Tag9` (a 6-byte path) and 14 for `Tag10` to
/// `Tag44` (an 8-byte path with its pad), and the packet's own 8 bytes make 128 for the first ten
/// and 478 with 25 more, where a 26th would make 492. So 45 points are read in a packet of 35 and
/// one of 10. A tag of 800 bytes does not fit any packet and is read alone with `Read Tag
/// Fragmented`.
#[test]
fn reads_are_packed_within_480_bytes_and_a_large_tag_is_read_alone() {
    let controller = Controller::start(0);
    let mut points = Vec::new();
    for index in 0..45 {
        let tag: &'static str = Box::leak(format!("Tag{index}").into_boxed_str());
        let var: &'static str = Box::leak(format!("var{index}").into_boxed_str());
        let quality: &'static str = Box::leak(format!("var{index}_quality").into_boxed_str());
        controller.add(tag, DataType::Atomic(code::DINT), 4, dints(&[index]), true);
        points.push(dint_point(var, quality, tag, Access::Read));
    }
    let values: Vec<i32> = (0..200).collect();
    controller.add("Big", DataType::Atomic(code::DINT), 4, dints(&values), true);
    points.push(Point {
        var: "big",
        quality: "big_quality",
        tag: "Big",
        access: Access::Read,
        shape: TypeShape::Array {
            element: Box::new(TypeShape::Elementary(type_kind::DINT)),
            dimensions: vec![(0, 199)],
        },
        initial: Value::Array(Box::new(ArrayValue::from_canonical_parts(
            vec![Value::DInt(0); 200],
            vec![(0, 199)],
        ))),
    });
    let mut rig = Rig::new(controller, NORMAL, &points);
    rig.until("every point is good", |rig| {
        (0..45).all(|index| rig.get(&format!("var{index}")) == Value::DInt(index))
            && rig.quality("big_quality") == 1
    });
    let Value::Array(big) = rig.get("big") else {
        panic!("an array was due");
    };
    let expected: Vec<Value> = (0..200).map(Value::DInt).collect();
    assert_eq!(big.elements(), expected.as_slice());
    wait_until("a whole cycle", || rig.controller.count("multi 10") >= 1);
    let log = rig.controller.log();
    for entry in log.iter().filter(|entry| entry.starts_with("multi")) {
        assert!(entry == "multi 35" || entry == "multi 10", "{entry}");
    }
    assert!(log.iter().any(|entry| entry == "read_fragmented Big@0"));
    assert!(log.iter().any(|entry| entry == "read_fragmented Big@400"));
}

/// Catches a stop that leaves the session open: the worker ends its session (UnRegisterSession)
/// and the `closed` event has no cause, as the runtime ended it (§5 item 7, §8 item 2).
#[test]
fn stopping_ends_the_session_and_records_a_close_without_a_cause() {
    let controller = Controller::start(0);
    controller.add("Speed", DataType::Atomic(code::DINT), 4, dints(&[10]), true);
    let point = dint_point("speed", "speed_quality", "Speed", Access::Read);
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    rig.until("the first value", |rig| rig.quality("speed_quality") == 1);
    assert!(rig.worker.shutdown(), "the worker ended");
    wait_until("UnRegisterSession", || {
        rig.controller.count("unregister") == 1
    });
    let events = records(&rig);
    let closed = events.last().expect("an event");
    assert_eq!(closed.event, EnipEvent::Closed);
    assert_eq!(closed.error, None);
    assert!(closed.open_ms.is_some());
}

/// Catches a change list that names a global the scan wrote with the value it already held, one
/// that misses a change or names the quality before the value, and one that is not asked for
/// without a recording (§10 item 3): the globals start `-1` and `Stale`; the scans until the
/// value 10 is there name `speed` and then `speed_quality`, each once, whichever scan brought
/// each; three more scans with the same value name nothing; and the value 11 names `speed` alone.
#[test]
fn the_bridge_names_the_globals_it_changed_and_only_those() {
    let controller = Controller::start(0);
    controller.add("Speed", DataType::Atomic(code::DINT), 4, dints(&[10]), true);
    let point = dint_point("speed", "speed_quality", "Speed", Access::Read);
    let mut rig = Rig::new(controller, NORMAL, &[point]);
    let mut first = Vec::new();
    wait_until("the first value", || {
        rig.bridge
            .apply_inputs(&mut rig.globals, Some(&mut first))
            .expect("inputs");
        rig.get("speed") == Value::DInt(10) && rig.quality("speed_quality") == 1
    });
    let named: Vec<&str> = first.iter().map(SmolStr::as_str).collect();
    assert_eq!(named, ["speed", "speed_quality"]);

    let mut again = Vec::new();
    for _ in 0..3 {
        rig.bridge
            .apply_inputs(&mut rig.globals, Some(&mut again))
            .expect("inputs");
    }
    assert!(again.is_empty(), "{again:?}");

    rig.controller.set_bytes("Speed", dints(&[11]));
    let mut second = Vec::new();
    wait_until("the second value", || {
        rig.bridge
            .apply_inputs(&mut rig.globals, Some(&mut second))
            .expect("inputs");
        rig.get("speed") == Value::DInt(11)
    });
    let named: Vec<&str> = second.iter().map(SmolStr::as_str).collect();
    assert_eq!(named, ["speed"]);
}

/// The tags of [`slow_points`].
const SLOW_TAGS: [&str; 6] = ["P1", "P2", "P3", "P4", "P5", "P6"];

/// Six `DINT` points of `access` on the tags `P1` to `P6`, whose globals `p1` to `p6` hold 7, and
/// a controller that holds the tags at 0 and answers each request after 250 ms.
fn slow_points(access: Access) -> (Controller, Vec<Point>) {
    const NAMES: [(&str, &str); 6] = [
        ("p1", "p1_quality"),
        ("p2", "p2_quality"),
        ("p3", "p3_quality"),
        ("p4", "p4_quality"),
        ("p5", "p5_quality"),
        ("p6", "p6_quality"),
    ];
    let controller = Controller::start(0);
    controller.settings(|settings| settings.delay = Duration::from_millis(250));
    let points = NAMES
        .iter()
        .zip(SLOW_TAGS)
        .map(|(&(var, quality), tag)| {
            controller.add(tag, DataType::Atomic(code::DINT), 4, dints(&[0]), true);
            let mut point = dint_point(var, quality, tag, access);
            point.initial = Value::DInt(7);
            point
        })
        .collect();
    (controller, points)
}

/// Specification 50 §5 item 7: a stop ends the worker after the request it is in. The worker
/// learns the six points' types one request each from a controller that answers each after
/// 250 ms, and the stop comes once the first is answered. Catches a worker that learns the other
/// points first: it would ask all six, and take about a second more to end.
#[test]
fn a_stop_while_the_types_are_learned_ends_after_the_request_in_flight() {
    let (controller, points) = slow_points(Access::Read);
    let mut rig = Rig::new(controller, NORMAL, &points);
    wait_until("the first type", || {
        rig.controller.count("read_tag P1") == 1
    });
    let started = Instant::now();
    assert!(rig.worker.shutdown(), "the worker ended");
    let took = started.elapsed();
    let asked = SLOW_TAGS
        .iter()
        .filter(|tag| rig.controller.count(&format!("read_tag {tag}")) > 0)
        .count();
    assert!(asked <= 2, "{:?}", rig.controller.log());
    assert!(took < Duration::from_millis(900), "{took:?}");
}

/// Specification 50 §5 item 7: a stop sends no further write. After the connection the worker
/// writes the six points' values one request each, to a controller that answers each after
/// 250 ms, and the stop comes once the first write is answered. Catches a worker that writes the
/// rest of the values after the stop: the controller would hold all six.
#[test]
fn a_stop_while_values_are_written_sends_no_further_write() {
    let (controller, points) = slow_points(Access::Write);
    let mut rig = Rig::new(controller, NORMAL, &points);
    rig.until("the first write", |rig| {
        rig.controller.count("write_tag P1") == 1
    });
    let started = Instant::now();
    assert!(rig.worker.shutdown(), "the worker ended");
    let took = started.elapsed();
    let written: Vec<&str> = SLOW_TAGS
        .iter()
        .copied()
        .filter(|tag| rig.controller.bytes(tag) == Some(dints(&[7])))
        .collect();
    assert!(written.len() <= 2, "{written:?} {:?}", rig.controller.log());
    assert!(took < Duration::from_millis(900), "{took:?}");
}
