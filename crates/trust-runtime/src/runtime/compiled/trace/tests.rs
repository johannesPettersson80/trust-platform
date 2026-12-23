//! The changes a cycle trace keeps from the runtime's own writers between scans (specification 48
//! RU-59).

use indexmap::IndexMap;
use smol_str::SmolStr;
use trust_runtime_core::trace::{encode, Change, ChangeKind, ChangeSource};
use trust_runtime_services::events::RuntimeEvent;

use super::{ended_trace, record_cycles};
use crate::debug::DebugControl;
use crate::harness::TestHarness;
use crate::io::IoAddress;
use crate::value::Value;

#[test]
fn refused_replacements_keep_both_forces_and_record_no_change() {
    // Specification 11 §6.9.2 and RU-59. Neither INT takes 40000. Dropping a force lets the
    // program's zero through immediately, and keeping a bad replacement repeats the refusal. The lists
    // of forces show what holds again.
    let source = "
PROGRAM Main
VAR
    speed AT %QW0 : INT;
    level AT %QW2 : INT;
END_VAR
speed := 0;
level := 0;
END_PROGRAM
";
    let mut harness = TestHarness::from_source(source).unwrap();
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    let address = IoAddress::parse("%QW2").unwrap();
    let force = |speed, level| {
        debug
            .try_force_global("Main.speed", Value::LInt(speed))
            .unwrap();
        debug
            .try_force_io(address.clone(), Value::LInt(level))
            .unwrap();
    };
    force(5, 9);
    let traces = record_cycles(harness.runtime_mut(), 3);
    harness.cycle();
    force(6_000, 6_000);
    force(40_000, 40_000);
    harness.cycle();
    let holds = debug.forced_snapshot();
    assert_eq!(holds.vars[0].value, Value::LInt(5));
    assert_eq!(holds.io[0].1, Value::LInt(9));
    harness.cycle();
    let rejected = debug
        .drain_runtime_events()
        .into_iter()
        .filter(|event| matches!(event, RuntimeEvent::WriteRejected { .. }))
        .count();
    assert_eq!(rejected, 2);
    let trace = ended_trace(&traces);
    assert_eq!(trace.cycles.len(), 3);
    for cycle in &trace.cycles {
        assert_eq!(cycle.outputs[..4], [5, 0, 9, 0]);
        assert!(cycle.changes.is_empty());
    }
}

#[test]
fn replay_keeps_overlapping_forces_in_effective_order_after_replacement_and_release() {
    // RU-59. Replacing the byte keeps it before the bit, giving 2 OR 1. Releasing it and
    // setting it again puts it after the bit, giving 4.
    let source = "PROGRAM Main VAR level AT %QB0 : BYTE; END_VAR level := BYTE#0; END_PROGRAM";
    let mut harness = TestHarness::from_source(source).unwrap();
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    let byte = IoAddress::parse("%QB0").unwrap();
    let bit = IoAddress::parse("%QX0.0").unwrap();
    let traces = record_cycles(harness.runtime_mut(), 3);
    harness.cycle();
    debug.try_force_io(byte.clone(), Value::Byte(0)).unwrap();
    debug.try_force_io(bit, Value::Bool(true)).unwrap();
    debug.try_force_io(byte.clone(), Value::Byte(2)).unwrap();
    harness.cycle();
    debug.release_io(&byte);
    debug.try_force_io(byte, Value::Byte(4)).unwrap();
    harness.cycle();
    let trace = ended_trace(&traces);
    assert_eq!(trace.cycles[1].outputs[0], 3);
    assert_eq!(trace.cycles[2].outputs[0], 4);
    assert!(matches!(
        trace.cycles[2].changes[0].kind,
        ChangeKind::AddressRelease { .. }
    ));
    let mut replay = TestHarness::from_source(source).unwrap();
    replay.runtime_mut().set_debug_control(DebugControl::new());
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert!(report.matched(), "{report:?}");
    assert!(report.notes.is_empty(), "{report:?}");
}

/// Specification 48 RU-59 and Appendix C, C.6: the mesh writes a subscribed value between two
/// scans, so its write is the next cycle's change from the mesh (source 5), as the bytes the
/// variable then holds. Worked by hand: `Main.Level := 5`, an INT, written between the two cycles
/// of a recording, is its second cycle's change, the bytes 05 00. Catches the mesh's write not
/// recorded, recorded as another source's, or in the cycle before.
#[test]
fn the_meshs_write_is_recorded_as_the_next_cycles_change() {
    let mut harness =
        TestHarness::from_source("PROGRAM Main VAR Level : INT; END_VAR END_PROGRAM").unwrap();
    harness.cycle();
    let traces = record_cycles(harness.runtime_mut(), 2);
    harness.cycle();
    harness.runtime_mut().apply_mesh_updates(&IndexMap::from([(
        SmolStr::new("Main.Level"),
        Value::Int(5),
    )]));
    harness.cycle();

    let trace = ended_trace(&traces);
    assert_eq!(trace.cycles[0].changes, vec![]);
    assert_eq!(
        trace.cycles[1].changes,
        vec![Change {
            source: ChangeSource::Mesh,
            kind: ChangeKind::VariableWrite {
                path: "Main.Level".into(),
                type_name: "INT".into(),
                value: vec![5, 0],
            },
        }]
    );
}

/// Specification 48 Appendix C, C.6: a trace names each variable as the debugger names it, whatever
/// case its writer spelt it in, since IEC 61131-3 names do not depend on case (§6.1.2). Worked by
/// hand: the mesh writes `main.level`, as a subscription may spell it, between the two cycles of a
/// recording; the second cycle's change names it `Main.Level`, as the program declares it, with the
/// bytes 05 00. Catches a trace that keeps the writer's spelling.
#[test]
fn a_write_is_named_as_the_debugger_names_its_variable() {
    let mut harness =
        TestHarness::from_source("PROGRAM Main VAR Level : INT; END_VAR END_PROGRAM").unwrap();
    harness.cycle();
    let traces = record_cycles(harness.runtime_mut(), 2);
    harness.cycle();
    harness.runtime_mut().apply_mesh_updates(&IndexMap::from([(
        SmolStr::new("main.level"),
        Value::Int(5),
    )]));
    harness.cycle();

    let trace = ended_trace(&traces);
    assert_eq!(
        trace.cycles[1].changes,
        vec![Change {
            source: ChangeSource::Mesh,
            kind: ChangeKind::VariableWrite {
                path: "Main.Level".into(),
                type_name: "INT".into(),
                value: vec![5, 0],
            },
        }]
    );
}
