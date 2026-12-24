//! Writes while a connection is down (specification 50 §5). With no worker running, a write
//! stays in the queue until the next scan or the program change.

use std::collections::BTreeMap;

use trust_runtime_core::native::image::type_kind;

use super::*;
use crate::enip::{parse_enip_toml, EnipConnection};
use crate::harness::TestHarness;
use crate::runtime::NamedGlobals;
use crate::value::ArrayValue;

fn offline(connection: EnipConnection, bindings: Vec<Binding>) -> Bridge {
    let layouts = bindings
        .iter()
        .map(|binding| binding.layout.clone())
        .collect();
    Bridge::new(Arc::new(Shared::new(connection, layouts)), bindings)
}

/// Specification 50 §5 item 4 gives the latest value priority even when it cannot be written.
/// A later 7 must wait even though it repeats the first one. Queuing it cannot clear `BadInput`.
#[test]
fn a_non_finite_value_cancels_the_waiting_write_and_the_same_number_can_follow() {
    for access in [Access::Write, Access::ReadWrite] {
        let mut connection = parse_enip_toml(
            "[[connections]]\nname = 'line'\nhost = '127.0.0.1'\n\
             [[connections.points]]\nvar = 'command'\ntag = 'Command'\n",
        )
        .expect("one point")
        .connections
        .remove(0);
        connection.points[0].access = access;
        let binding = Binding::of("command", None, &TypeShape::Elementary(type_kind::REAL));
        let mut bridge = offline(connection, vec![binding]);
        let mut globals = NamedGlobals(BTreeMap::from([("command", Value::Real(5.0))]));
        bridge.program_started(&mut globals);
        globals.0.insert("command", Value::Real(7.0));
        bridge.capture_outputs(&mut globals).expect("first 7");
        assert_eq!(
            bridge.shared.lock().points[0].pending,
            Some(Value::Real(7.0))
        );

        globals.0.insert("command", Value::Real(f32::NAN));
        bridge.capture_outputs(&mut globals).expect("NaN");
        {
            let state = bridge.shared.lock();
            let point = &state.points[0];
            assert_eq!(
                point.value_error.as_ref().map(Failure::cause),
                Some(Cause::BadInput)
            );
            assert_eq!(point.pending, None);
        }
        globals.0.insert("command", Value::Real(7.0));
        bridge.capture_outputs(&mut globals).expect("second 7");
        let state = bridge.shared.lock();
        assert_eq!(
            state.points[0].value_error.as_ref().map(Failure::cause),
            Some(Cause::BadInput)
        );
        assert_eq!(state.points[0].pending, Some(Value::Real(7.0)));
    }
}

/// Specification 11, "Points that are read and written" item 4 starts only changed types anew.
/// Catches an old command kept across a change of bounds or type name, or a neighbour's lost write.
#[test]
fn a_change_of_type_drops_only_that_points_write_and_notes_its_new_start() {
    let connection = parse_enip_toml(
        "[[connections]]\nname = 'line'\nhost = '127.0.0.1'\n\
         [[connections.points]]\nvar = 'limit'\ntag = 'Limit'\naccess = 'read_write'\n\
         [[connections.points]]\nvar = 'choice'\ntag = 'Choice'\naccess = 'read_write'\n\
         [[connections.points]]\nvar = 'other'\ntag = 'Other'\naccess = 'read_write'\n",
    )
    .expect("three shared points")
    .connections
    .remove(0);
    let program = |upper: i32, choice: &str| {
        TestHarness::from_source(&format!(
            "TYPE Mode : DINT (Low := 1, High := 7); END_TYPE\n\
             VAR_GLOBAL limit : DINT (0..{upper}); choice : {choice}; other : DINT; END_VAR\n\
             PROGRAM Main\nEND_PROGRAM\n"
        ))
        .expect("the program builds")
    };
    let before = program(10, "Mode");
    let bindings = resolve(&before.runtime().names(), &connection.points).expect("the points bind");
    let mut bridge = offline(connection, bindings);
    let mut globals = NamedGlobals(BTreeMap::from([
        ("limit", Value::DInt(0)),
        ("choice", Value::DInt(1)),
        ("other", Value::DInt(0)),
    ]));
    bridge.program_started(&mut globals);
    for value in globals.0.values_mut() {
        *value = Value::DInt(7);
    }
    bridge.capture_outputs(&mut globals).expect("three writes");
    for point in &bridge.shared.lock().points {
        assert_eq!(point.pending, Some(Value::DInt(7)));
    }

    let after = program(5, "DINT");
    let bindings = bridge
        .bindings_in(&after.runtime().names())
        .expect("same layout");
    globals.0.insert("limit", Value::DInt(0));
    bridge.rebind(bindings);
    bridge.program_changed(&mut globals);
    {
        let state = bridge.shared.lock();
        assert_eq!(state.points[0].pending, None);
        assert_eq!(state.points[1].pending, None);
        assert_eq!(state.points[2].pending, Some(Value::DInt(7)));
    }
    // The new subrange starts at 0. A tool changes choice before the first scan of the new program.
    globals.0.insert("choice", Value::DInt(4));
    bridge.apply_inputs(&mut globals, None).expect("inputs");
    bridge.capture_outputs(&mut globals).expect("outputs");
    let state = bridge.shared.lock();
    assert_eq!(state.points[0].pending, None);
    assert_eq!(state.points[1].pending, Some(Value::DInt(4)));
    assert_eq!(state.points[2].pending, Some(Value::DInt(7)));
}

/// The array and its elements keep their names and layout. Comparing those alone would send
/// the waiting 7 or replay the last 6 after the maximum fell to 5 (specification 50 §5 item 4).
#[test]
fn a_change_of_element_bounds_drops_the_array_waiting_to_be_written() {
    let connection = parse_enip_toml(
        "[[connections]]\nname = 'line'\nhost = '127.0.0.1'\n\
         [[connections.points]]\nvar = 'levels'\ntag = 'Levels'\naccess = 'write'\n",
    )
    .expect("one write point")
    .connections
    .remove(0);
    let program = |upper| {
        TestHarness::from_source(&format!(
            "TYPE Level : DINT (0..{upper}); END_TYPE\n\
             VAR_GLOBAL levels : ARRAY[1..2] OF Level; END_VAR\nPROGRAM Main\nEND_PROGRAM\n"
        ))
        .expect("an array of subranges")
    };
    let before = program(10);
    let bindings = resolve(&before.runtime().names(), &connection.points).expect("the array binds");
    let mut bridge = offline(connection, bindings);
    let command = |first| {
        Value::Array(Box::new(ArrayValue::from_canonical_parts(
            vec![Value::DInt(first), Value::DInt(0)],
            vec![(1, 2)],
        )))
    };
    let mut globals = NamedGlobals(BTreeMap::from([("levels", command(7))]));
    bridge.shared.lock().points[0].value = Some(command(6));
    bridge.capture_outputs(&mut globals).expect("the old value");
    let same = bridge.bindings_in(&before.runtime().names()).unwrap();
    bridge.rebind(same);
    assert_eq!(bridge.shared.lock().points[0].pending, Some(command(7)));
    assert_eq!(bridge.shared.lock().points[0].value, Some(command(6)));

    let after = program(5);
    let changed = bridge.bindings_in(&after.runtime().names()).unwrap();
    bridge.rebind(changed);
    assert_eq!(bridge.shared.lock().points[0].pending, None);
    assert_eq!(bridge.shared.lock().points[0].value, None);

    // Even a value that fits must not be sent again after a restart.
    bridge.shared.lock().points[0].value = Some(command(4));
    globals.0.insert("levels", command(5));
    bridge.capture_outputs(&mut globals).expect("the new value");
    assert_eq!(bridge.shared.lock().points[0].pending, Some(command(5)));
    bridge.program_started(&mut globals);
    let state = bridge.shared.lock();
    assert_eq!(state.points[0].pending, None);
    assert_eq!(state.points[0].value, None);
}

/// A disconnected point must leave the global alone. A narrower subrange must also lose the
/// old reading, or it can fault the first scan with 7 outside 0..5 (specification 50 §5 item 5).
#[test]
fn only_a_good_reading_of_the_current_type_reaches_the_global() {
    let connection = parse_enip_toml(
        "[[connections]]\nname = 'line'\nhost = '127.0.0.1'\n\
         [[connections.points]]\nvar = 'speed'\ntag = 'Speed'\n",
    )
    .expect("one read point")
    .connections
    .remove(0);
    let program = |upper| {
        TestHarness::from_source(&format!(
            "VAR_GLOBAL speed : DINT (0..{upper}); END_VAR\nPROGRAM Main\nEND_PROGRAM\n"
        ))
        .expect("a subrange")
    };
    let before = program(10);
    let bindings = resolve(&before.runtime().names(), &connection.points).expect("the point binds");
    let mut bridge = offline(connection, bindings);
    let mut globals = NamedGlobals(BTreeMap::from([("speed", Value::DInt(0))]));
    {
        let mut state = bridge.shared.lock();
        state.phase = Phase::Failed;
        state.points[0].value = Some(Value::DInt(7));
        state.points[0].updated = Some(Instant::now());
    }
    bridge.apply_inputs(&mut globals, None).expect("stale");
    assert_eq!(globals.0["speed"], Value::DInt(0));
    let after = program(5);
    let changed = bridge.bindings_in(&after.runtime().names()).unwrap();
    bridge.rebind(changed);
    {
        let mut state = bridge.shared.lock();
        assert_eq!(state.points[0].value, None);
        assert_eq!(state.points[0].updated, None);
        state.phase = Phase::Connected;
        state.points[0].value = Some(Value::DInt(4));
        state.points[0].updated = Some(Instant::now());
        state.set_point_error(0, Some(Failure::new(Cause::BadReply, "bad reading")));
    }
    bridge.apply_inputs(&mut globals, None).expect("error");
    assert_eq!(globals.0["speed"], Value::DInt(0));
    bridge.shared.lock().set_point_error(0, None);
    bridge.apply_inputs(&mut globals, None).expect("good");
    assert_eq!(globals.0["speed"], Value::DInt(4));
}
