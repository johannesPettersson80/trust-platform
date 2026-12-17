//! What reaches the program before a scan and what leaves it after, against specification 51 §5
//! items 3 to 5.

use std::collections::BTreeMap;

use trust_runtime_core::sockets::client::Ends;

use super::super::config::parse_s7_toml;
use super::super::failure::Failure;
use super::*;
use crate::runtime::NamedGlobals;

const QUALITY: &str = "Comm.S7Quality";

fn connection() -> S7Connection {
    let text = r#"
[[connections]]
name = "press1"
host = "10.0.1.7"
slot = 1

[[connections.points]]
var = "press1_speed"
address = "DB10.DBD4"
type = "REAL"

[[connections.points]]
var = "press1_setpoint"
address = "DB10.DBD8"
type = "REAL"
access = "write"
"#;
    parse_s7_toml(text).unwrap().connections.remove(0)
}

fn bridge(connection: &S7Connection, with_quality: bool) -> Bridge {
    let bindings = connection
        .points
        .iter()
        .enumerate()
        .map(|(point, config)| Binding {
            point,
            ty: config.ty,
            access: config.access,
            target: BoundGlobal(config.var.clone()),
            quality: with_quality.then(|| {
                (
                    BoundGlobal(format!("{}_quality", config.var).into()),
                    QUALITY.into(),
                )
            }),
        })
        .collect();
    Bridge::new(connection, bindings, Arc::new(Shared::new(connection)))
}

fn globals(speed: f32, setpoint: f32) -> NamedGlobals {
    NamedGlobals(BTreeMap::from([
        ("press1_speed", Value::Real(speed)),
        ("press1_setpoint", Value::Real(setpoint)),
        ("press1_speed_quality", Value::Null),
        ("press1_setpoint_quality", Value::Null),
    ]))
}

fn quality_of(globals: &NamedGlobals, name: &str) -> (String, i64, String) {
    let Value::Enum(value) = &globals.0[name] else {
        panic!("{name} holds no enumeration: {:?}", globals.0[name]);
    };
    (
        value.variant_name().to_string(),
        value.numeric_value(),
        value.type_name().to_string(),
    )
}

fn open(bridge: &Bridge) {
    let ends = Ends {
        local: None,
        peer: "10.0.1.7:102".parse().unwrap(),
    };
    bridge.shared().lock().opened(0, ends, 480);
}

/// §5 items 3 and 5: a read point that is `Good` writes its value to its global, here 100.0 from
/// `42 C8 00 00`, and its quality to `<var>_quality` as `Good`, 1, of the type the program
/// declares. Catches a value that does not reach the program, a quality of another value, and an
/// enumeration of another type.
#[test]
fn a_good_read_point_writes_its_value_and_its_quality() {
    let connection = connection();
    let bridge = bridge(&connection, true);
    open(&bridge);
    let now = bridge.shared().now_ms();
    bridge.shared().lock().read_answers(
        now,
        &connection.points,
        BTreeMap::from([(0, Ok(vec![0x42, 0xC8, 0, 0]))]),
    );
    let mut globals = globals(0.0, 5.0);
    bridge.apply_inputs(&mut globals, None);
    assert_eq!(globals.0["press1_speed"], Value::Real(100.0));
    assert_eq!(
        quality_of(&globals, "press1_speed_quality"),
        ("Good".into(), 1, QUALITY.into())
    );
    // The write point has no answer yet: stale, and its global is the program's own.
    assert_eq!(globals.0["press1_setpoint"], Value::Real(5.0));
    assert_eq!(
        quality_of(&globals, "press1_setpoint_quality"),
        ("Stale".into(), 0, QUALITY.into())
    );
}

/// A point that is not `Good` leaves its global as it is, so the program keeps the last good value
/// and reads the quality to know (§5 item 3): before the first answer the point is `Stale`, and
/// after a refusal `Error`, value 2.
#[test]
fn a_point_that_is_not_good_leaves_its_global_alone() {
    let connection = connection();
    let bridge = bridge(&connection, true);
    let mut globals = globals(7.5, 0.0);
    bridge.apply_inputs(&mut globals, None);
    assert_eq!(globals.0["press1_speed"], Value::Real(7.5));
    assert_eq!(quality_of(&globals, "press1_speed_quality").0, "Stale");
    open(&bridge);
    let now = bridge.shared().now_ms();
    bridge.shared().lock().read_answers(
        now,
        &connection.points,
        BTreeMap::from([(
            0,
            Err(Failure::item(0x05, "DB10.DBD4", Some("press1_speed"))),
        )]),
    );
    bridge.apply_inputs(&mut globals, None);
    assert_eq!(globals.0["press1_speed"], Value::Real(7.5));
    assert_eq!(
        quality_of(&globals, "press1_speed_quality"),
        ("Error".into(), 2, QUALITY.into())
    );
}

/// §12 item 3, worked by hand: the first scan changes three globals, in this order, a point's
/// quality before its value: `press1_speed_quality` (from nothing to `Good`), `press1_speed` (0.0
/// to 100.0, `42 C8 00 00`) and `press1_setpoint_quality` (to `Stale`; a write point's value is not
/// the CPU's to give). A second scan with the same answers changes nothing, so it names nothing: a
/// quality written again with its number is no change. A new answer of 50.0 (`42 48 00 00`) names
/// `press1_speed` alone. Catches a global named at every scan, which fills a trace with writes
/// that changed nothing, a quality named after its value, and a changed value that is not named.
#[test]
fn the_globals_a_scan_changed_are_named_in_the_order_written() {
    let connection = connection();
    let bridge = bridge(&connection, true);
    open(&bridge);
    let answer = |bytes: [u8; 4]| {
        let now = bridge.shared().now_ms();
        bridge.shared().lock().read_answers(
            now,
            &connection.points,
            BTreeMap::from([(0, Ok(bytes.to_vec()))]),
        );
    };
    let mut globals = globals(0.0, 5.0);
    let scan = |globals: &mut NamedGlobals| {
        let mut changed = Vec::new();
        bridge.apply_inputs(globals, Some(&mut changed));
        changed
    };

    answer([0x42, 0xC8, 0, 0]);
    assert_eq!(
        scan(&mut globals),
        [
            "press1_speed_quality",
            "press1_speed",
            "press1_setpoint_quality"
        ]
    );
    assert_eq!(scan(&mut globals), Vec::<SmolStr>::new());
    answer([0x42, 0x48, 0, 0]);
    assert_eq!(scan(&mut globals), ["press1_speed"]);
    assert_eq!(globals.0["press1_speed"], Value::Real(50.0));
}

/// A program that declares no `<var>_quality` gets the values alone.
#[test]
fn a_point_without_a_quality_global_still_reads() {
    let connection = connection();
    let bridge = bridge(&connection, false);
    open(&bridge);
    let now = bridge.shared().now_ms();
    bridge.shared().lock().read_answers(
        now,
        &connection.points,
        BTreeMap::from([(0, Ok(vec![0x3F, 0x80, 0, 0]))]),
    );
    let mut globals = globals(0.0, 0.0);
    bridge.apply_inputs(&mut globals, None);
    assert_eq!(globals.0["press1_speed"], Value::Real(1.0));
    assert_eq!(globals.0["press1_speed_quality"], Value::Null);
}

/// §5 item 4: a write point whose global differs from the value last handed over is handed to the
/// worker, as the CPU holds it (5.0 is `40 A0 00 00`), once; a scan that leaves the global as it
/// was hands nothing over, so that the worker does not write the same value each cycle; a new value
/// replaces the one not yet written, the latest winning.
#[test]
fn a_write_point_is_handed_over_when_its_global_changes() {
    let connection = connection();
    let mut bridge = bridge(&connection, false);
    let mut globals = globals(0.0, 5.0);
    bridge.capture_outputs(&globals);
    {
        let state = bridge.shared().lock();
        assert_eq!(
            state.points[1].latest.as_deref(),
            Some(&[0x40, 0xA0, 0, 0][..])
        );
        assert!(state.points[1].dirty);
        assert_eq!(state.points[1].version, 1);
        assert!(
            state.points[0].latest.is_none(),
            "a read point is never handed over"
        );
    }
    bridge.shared().lock().points[1].dirty = false;
    bridge.capture_outputs(&globals);
    assert!(!bridge.shared().lock().points[1].dirty);
    assert_eq!(bridge.shared().lock().points[1].version, 1);
    globals.0.insert("press1_setpoint", Value::Real(6.0));
    bridge.capture_outputs(&globals);
    globals.0.insert("press1_setpoint", Value::Real(7.0));
    bridge.capture_outputs(&globals);
    let state = bridge.shared().lock();
    assert_eq!(
        state.points[1].latest.as_deref(),
        Some(&[0x40, 0xE0, 0, 0][..])
    );
    assert!(state.points[1].dirty);
    assert_eq!(state.points[1].version, 3);
}

/// A global that holds a value of another kind than the point's type is never handed over as bytes
/// of the wrong width, and one the program does not declare is skipped.
#[test]
fn a_global_of_another_kind_is_not_handed_over() {
    let connection = connection();
    let mut bridge = bridge(&connection, false);
    let globals = NamedGlobals(BTreeMap::from([("press1_setpoint", Value::Int(3))]));
    bridge.capture_outputs(&globals);
    assert!(bridge.shared().lock().points[1].latest.is_none());
    let nothing = NamedGlobals(BTreeMap::new());
    bridge.capture_outputs(&nothing);
    assert!(bridge.shared().lock().points[1].latest.is_none());
}
