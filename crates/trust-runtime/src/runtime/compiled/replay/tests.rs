//! A replay's writes of part of a variable (specification 49 §11; specification 48 RU-60, "Each
//! cycle", and Appendix C, C.6 kind 8), its forces over what a link wrote, and a recorded fault of
//! library code (RU-60, "A cycle that a library fault ended"; specification 44 NX-32).

use trust_runtime_core::fault::LibraryPart;
use trust_runtime_core::native::image::{
    FamilyRecord, Image, InstanceRecord, KindRecord, Record, TypeRecord, TABLE_PREFIX_BYTES,
};
use trust_runtime_core::trace::replay::recorded_image;
use trust_runtime_core::trace::{
    encode, Change, ChangeKind, ChangeSource, Cycle, CycleFault, CycleFaultSite, IoArea,
    LibraryTables, Trace, TraceEnd,
};
use trust_runtime_services::simulator_replay::ReplayReport;

use super::super::trace::{ended_trace, record_cycles};
use crate::debug::DebugControl;
use crate::error::RuntimeError;
use crate::harness::TestHarness;
use crate::io::{IoAddress, IoDriver};
use crate::value::{Duration, Value};

/// A program whose 4 bytes `rx` give its first 4 located outputs, in a task of 10 ms that a
/// replay activates as the trace did. It counts its scans in `%QB4`, so a replay that ran no scan
/// differs from the trace.
const PROGRAM: &str = "
PROGRAM Main
VAR
    rx : ARRAY[0..3] OF BYTE := [1, 2, 3, 4];
    q0 AT %QB0 : BYTE;
    q1 AT %QB1 : BYTE;
    q2 AT %QB2 : BYTE;
    q3 AT %QB3 : BYTE;
    scans AT %QB4 : USINT;
END_VAR
q0 := rx[0];
q1 := rx[1];
q2 := rx[2];
q3 := rx[3];
scans := scans + 1;
END_PROGRAM
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// A program with a block whose library code a recording runtime ran, `P1.client`. It shows what the
/// block received and counts its scans.
const BLOCK_PROGRAM: &str = "
FUNCTION_BLOCK TcpClient
VAR_OUTPUT
    Received : USINT;
END_VAR
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    client : TcpClient;
    q0 AT %QB0 : USINT;
    scans AT %QB1 : USINT;
END_VAR
q0 := client.Received;
scans := scans + 1;
END_PROGRAM
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The type of `rx`, as the image names an anonymous array (IEC 61131-3 Table 11).
const RX_TYPE: &str = "ARRAY[0..3] OF BYTE";

/// A link's write of `bytes` from `offset` within the variable `path` of the type `type_name`.
fn part_write(path: &str, type_name: &str, offset: u32, bytes: &[u8]) -> Change {
    Change {
        source: ChangeSource::Link,
        kind: ChangeKind::PartWrite {
            path: path.into(),
            type_name: type_name.into(),
            offset,
            bytes: bytes.to_vec(),
        },
    }
}

/// The recording of `cycles` scans of the program `source`, 10 ms apart, `between` called before
/// each recorded scan with its index.
fn recorded(source: &str, cycles: u64, mut between: impl FnMut(&mut TestHarness, u64)) -> Trace {
    let mut recorder = TestHarness::from_source(source).unwrap();
    recorder.cycle();
    let traces = record_cycles(recorder.runtime_mut(), cycles);
    for cycle in 0..cycles {
        between(&mut recorder, cycle);
        recorder.advance_time(Duration::from_millis(10));
        recorder.cycle();
    }
    let trace = ended_trace(&traces);
    // The test's own writes are no change of the trace's: each part write is added by hand.
    assert!(trace.cycles.iter().all(|cycle| cycle.changes.is_empty()));
    trace
}

/// The located outputs `%QB0` to `%QB3`, the bytes of `rx`, of each recorded cycle.
fn outputs(trace: &Trace) -> Vec<[u8; 4]> {
    trace
        .cycles
        .iter()
        .map(|cycle| cycle.outputs[..4].try_into().unwrap())
        .collect()
}

/// The report of a replay of `trace` in a build of [`PROGRAM`].
fn replayed(trace: &Trace) -> ReplayReport {
    let mut replayer = TestHarness::from_source(PROGRAM).unwrap();
    replayer
        .runtime_mut()
        .replay_trace(&encode(trace))
        .expect("a replay")
}

#[test]
fn the_first_replay_sample_reads_the_converted_flat_marker() {
    // RU-60 and specification 44 §12.2. The two bytes FF FF alone would give DINT 65535.
    let source = "
PROGRAM Main
VAR
    count AT %MW0 : INT := -1;
    negative AT %QX0.0 : BOOL;
END_VAR
negative := count < 0;
END_PROGRAM
";
    let trace = recorded(source, 1, |_, _| {});
    assert_eq!(trace.cycles[0].outputs[0], 1);
    let changed = source.replace("%MW0 : INT := -1", "%MD0 : DINT := 0");
    let mut replay = TestHarness::from_source(&changed).unwrap();
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(replay.get_output("Main.count"), Some(Value::DInt(-1)));
}

#[test]
fn a_part_write_is_replayed_at_its_offset_and_leaves_the_rest() {
    // Specification 49 §11 and specification 48 RU-60, "Each cycle": a replay writes a part
    // write's bytes at their offset within the variable and leaves the rest of it as it is. The
    // recording runtime's `P1.rx` gets 20 and 30 at bytes 1 and 2 before its second cycle, and 50
    // and 60 at bytes 2 and 3 before its third, as a socket block's buffer gets bytes, so the trace
    // expects the outputs 1 2 3 4, 1 20 30 4 and 1 20 50 60; this test adds those writes to it as
    // a link's part writes, the second naming the type in lower case, as a build whose source
    // spells a type's name otherwise names it (IEC 61131-3 §6.1.2: names do not depend on case).
    // Worked by hand: a replay that writes each part write's bytes at its offset gives the trace's
    // outputs in every cycle. Catches a part write not replayed (the second cycle gives 1 2 3 4),
    // written at the variable's start (20 30 3 4), written with the rest of the variable cleared
    // (0 20 30 0), refused when it ends at the variable's last byte, or refused for a type's name
    // in other case (the third cycle gives 1 20 30 4).
    let mut trace = recorded(PROGRAM, 3, |recorder, cycle| match cycle {
        1 => {
            recorder.set_input("P1.rx[1]", Value::Byte(20));
            recorder.set_input("P1.rx[2]", Value::Byte(30));
        }
        2 => {
            recorder.set_input("P1.rx[2]", Value::Byte(50));
            recorder.set_input("P1.rx[3]", Value::Byte(60));
        }
        _ => {}
    });
    assert_eq!(
        outputs(&trace),
        [[1, 2, 3, 4], [1, 20, 30, 4], [1, 20, 50, 60]]
    );
    trace.cycles[1]
        .changes
        .push(part_write("P1.rx", RX_TYPE, 1, &[20, 30]));
    trace.cycles[2]
        .changes
        .push(part_write("P1.rx", "array[0..3] of byte", 2, &[50, 60]));

    let report = replayed(&trace);
    assert_eq!(report.cycles, 3);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

#[test]
fn a_part_write_the_build_does_not_take_is_noted_once_and_skipped() {
    // Specification 48 RU-60, "Each cycle": a part write of a variable the build lacks, of a
    // variable the build declares with another type than the trace names, or of bytes past the
    // variable's end, is reported once and skipped. The recording runtime's `P1.rx` keeps 1 2 3 4,
    // so the trace expects the outputs 1 2 3 4 in both cycles; this test adds to each cycle a
    // write of `P1.gone`, a write of 7 at byte 0 of `P1.rx` named `ARRAY[0..7] OF BYTE`, and a
    // write of 9 and 9 at bytes 3 and 4 of the 4 bytes of `P1.rx`. Worked by hand: the outputs
    // stay 1 2 3 4, and the report has the three notes in the order of their first writes, once
    // each. The scans the program counts show that the replay ran them, so outputs that stay as
    // they were come from writes the replay skipped. Catches a write of another type made (byte 0
    // gives 7), a write past the end made in part (byte 3 gives 9), a refusal without its note or
    // noted for each write, and a note that names another cause.
    let mut trace = recorded(PROGRAM, 2, |_, _| {});
    assert_eq!(outputs(&trace), [[1, 2, 3, 4], [1, 2, 3, 4]]);
    for cycle in &mut trace.cycles {
        cycle.changes = vec![
            part_write("P1.gone", RX_TYPE, 0, &[7]),
            part_write("P1.rx", "ARRAY[0..7] OF BYTE", 0, &[7]),
            part_write("P1.rx", RX_TYPE, 3, &[9, 9]),
        ];
    }

    let report = replayed(&trace);
    assert_eq!(report.cycles, 2);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(
        report.notes,
        [
            "the build has no variable P1.gone: its changes are skipped",
            "the build declares P1.rx as ARRAY[0..3] OF BYTE, the trace as ARRAY[0..7] OF BYTE: \
             the writes of part of it are skipped",
            "a write of part of P1.rx reaches past its end: it is skipped",
        ]
    );
}

/// A program that gives at `%QX0.0` whether `level` is a number, at `%QX0.1` whether `mode` is `Manual`, at
/// `%QX0.2` whether the second of `each` is, at `%QX0.3` whether `pair` is `Manual` with 5, in `%QB1` the length
/// of `name` and in `%QB2` `step`, and counts its scans in `%QB3`. `modes` are the values of the enumeration
/// `Mode` and `last` is the upper bound of `step`.
fn linked(modes: &str, last: i16) -> String {
    format!(
        "
TYPE Mode : ({modes}); END_TYPE
TYPE Pair : STRUCT
    count : INT;
    mode : Mode := Mode#Auto;
END_STRUCT; END_TYPE
PROGRAM Main
VAR
    level : REAL := 1.0;
    name : STRING[4] := 'abc';
    mode : Mode := Mode#Auto;
    each : ARRAY[1..2] OF Mode := [Mode#Auto, Mode#Auto];
    pair : Pair;
    step : INT (0..{last}) := 1;
    valid AT %QX0.0 : BOOL;
    manual AT %QX0.1 : BOOL;
    second AT %QX0.2 : BOOL;
    both AT %QX0.3 : BOOL;
    length AT %QB1 : USINT;
    steps AT %QB2 : USINT;
    scans AT %QB3 : USINT;
END_VAR
valid := IS_VALID(level);
manual := mode = Mode#Manual;
second := each[2] = Mode#Manual;
both := pair.mode = Mode#Manual AND pair.count = 5;
length := INT_TO_USINT(LEN(name));
steps := INT_TO_USINT(step);
scans := scans + 1;
END_PROGRAM
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"
    )
}

/// A link's write of the whole variable `path` of the type `type_name`.
fn whole_write(path: &str, type_name: &str, value: &[u8]) -> Change {
    Change {
        source: ChangeSource::Link,
        kind: ChangeKind::VariableWrite {
            path: path.into(),
            type_name: type_name.into(),
            value: value.to_vec(),
        },
    }
}

#[test]
fn a_links_value_is_replayed_byte_for_byte_and_a_changed_types_by_what_it_means() {
    // Specification 48 RU-60, "Each cycle": what a link or library code wrote comes back as its bytes when the build
    // declares the variable with a type of the same shape. Before the second cycle the link gave `level` a NaN,
    // which no checked write takes, and `name` the 2 bytes FF FE, which are no UTF-8; the program then gives FALSE
    // for `IS_VALID` and the length 2 in place of TRUE and 3. A type that changed takes the value through the checked
    // write: `mode`, the second of `each` and `pair.mode` got the number 1, `Manual` in the recorded program and
    // `Auto` in the build, which must take them by their name, and `step` 50, past the build's bound of 10, so that it
    // stays 1 and the report says so. The outputs of that cycle are written into the trace by hand. Catches a value
    // that a replay skips though the device had it, as an array of enumerations was until 23 December 2026, and a
    // number that means something else in the build, as a structure's member did.
    let mut trace = recorded(&linked("Auto, Manual", 100), 2, |_, _| {});
    assert_eq!(outputs(&trace), [[1, 3, 1, 2], [1, 3, 1, 3]]);
    trace.cycles[1].changes = vec![
        whole_write("P1.level", "REAL", &f32::NAN.to_le_bytes()),
        whole_write("P1.name", "STRING[4]", &[2, 0, 0xFF, 0xFE, 0, 0]),
        whole_write("P1.mode", "Mode", &[1, 0]),
        whole_write("P1.each", "ARRAY[1..2] OF Mode", &[0, 0, 1, 0]),
        whole_write("P1.pair", "Pair", &[5, 0, 1, 0]),
        whole_write("P1.step", "INT (0..100)", &[50, 0]),
    ];
    trace.cycles[1].outputs[..4].copy_from_slice(&[0b1110, 2, 1, 3]);

    // The destination also renamed the enumeration. Looking up the old type loses all three writes.
    let changed = linked("Manual, Auto", 10).replace("Mode", "NewMode");
    let mut replayer = TestHarness::from_source(&changed).unwrap();
    let report = replayer.runtime_mut().replay_trace(&encode(&trace));
    let report = report.expect("a replay");
    assert_eq!(report.cycles, 2);
    assert_eq!(report.first_difference, None, "{report:?}");
    let changed = |path| format!("{path}: declaration changed: the trace's value converted to it");
    let refused = "the build refuses a write of P1.step".to_owned();
    let paths = ["P1.each", "P1.mode", "P1.pair.mode", "P1.step"];
    assert_eq!(report.notes[..4], paths.map(changed));
    assert_eq!(report.notes[4..], [refused]);
}

#[test]
fn a_replay_refuses_a_write_or_force_that_would_cut_text_once() {
    // RU-60. Neither two-byte STRING nor two-unit WSTRING can hold ABCD. Both keep OK.
    let source =
        linked("Auto, Manual", 100).replace("'abc';", "'OK'; wide : WSTRING[4] := \"OK\";");
    let mut trace = recorded(&source, 2, |_, _| {});
    for cycle in &mut trace.cycles {
        cycle.changes = vec![
            whole_write("P1.name", "STRING[4]", &[4, 0, 65, 66, 67, 68]),
            Change {
                source: ChangeSource::ControlLink,
                kind: ChangeKind::VariableForce {
                    path: "P1.wide".into(),
                    type_name: "WSTRING[4]".into(),
                    value: vec![4, 0, 65, 0, 66, 0, 67, 0, 68, 0],
                },
            },
        ];
    }
    let mut replay = TestHarness::from_source(&source.replace("STRING[4]", "STRING[2]")).unwrap();
    replay.runtime_mut().set_debug_control(DebugControl::new());
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert_eq!(
        replay.get_output("P1.name"),
        Some(Value::String("OK".into()))
    );
    assert_eq!(
        replay.get_output("P1.wide"),
        Some(Value::WString("OK".into()))
    );
    for refusal in [
        "the build refuses a write of P1.name",
        "the build refuses a force of P1.wide",
    ] {
        assert_eq!(
            report.notes.iter().filter(|note| *note == refusal).count(),
            1,
            "{report:?}"
        );
    }
}

#[test]
fn a_replayed_text_of_one_character_reaches_a_character() {
    // RU-60 with specification 44 §12.2: an online change keeps a text of one character in a CHAR or WCHAR, and so
    // does a replay. `A` and `é` reach the build's characters before the first cycle; `AB` fits none before the second.
    let texts = "VAR\n    mark : STRING[4];\n    wide : WSTRING[4];\n";
    let source = COUNTS.replacen("VAR\n", texts, 1);
    let mut trace = recorded(&source, 2, |_, _| {});
    trace.cycles[0].changes = vec![
        whole_write("P1.mark", "STRING[4]", &[1, 0, 65, 0, 0, 0]),
        whole_write("P1.wide", "WSTRING[4]", &[1, 0, 0xE9, 0, 0, 0, 0, 0, 0, 0]),
    ];
    trace.cycles[1].changes = vec![whole_write("P1.mark", "STRING[4]", &[2, 0, 65, 66, 0, 0])];
    let changed = source
        .replace("WSTRING[4]", "WCHAR")
        .replace("STRING[4]", "CHAR");
    let mut replay = TestHarness::from_source(&changed).unwrap();
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert_eq!(replay.get_output("P1.mark"), Some(Value::Char(65)));
    assert_eq!(replay.get_output("P1.wide"), Some(Value::WChar(0xE9)));
    let refused = |note: &&String| note.contains("refuses");
    let refused: Vec<&String> = report.notes.iter().filter(refused).collect();
    assert_eq!(
        refused,
        ["the build refuses a write of P1.mark"],
        "{report:?}"
    );
}

#[test]
fn a_replayed_integer_write_reaches_a_real_only_when_exact() {
    // RU-60. The REAL holds 42 but would round 2^24 + 1 to 2^24, so the latter must leave 42.
    let source = COUNTS.replacen("VAR\n", "VAR\n    amount : DINT;\n", 1);
    let mut trace = recorded(&source, 3, |_, _| {});
    for (cycle, value) in trace.cycles.iter_mut().zip([42i32, 16_777_217, 16_777_217]) {
        cycle.changes.push(Change {
            source: ChangeSource::ControlLink,
            kind: ChangeKind::VariableWrite {
                path: "P1.amount".into(),
                type_name: "DINT".into(),
                value: value.to_le_bytes().to_vec(),
            },
        });
    }
    let mut replay = TestHarness::from_source(&source.replace("DINT", "REAL")).unwrap();
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert_eq!(replay.get_output("P1.amount"), Some(Value::Real(42.0)));
    let refusal = "the build refuses a write of P1.amount";
    assert_eq!(
        report.notes.iter().filter(|note| *note == refusal).count(),
        1,
        "{report:?}"
    );
}

/// A program that shows in `%QB0` what the variables at its hierarchical addresses hold: `guard` at bit 0,
/// `valve` and `again`, two names of one address, at bits 1 and 2. `%QX1.4` has the first component and the
/// bit of theirs.
const HIERARCHICAL: &str = "
PROGRAM Main
VAR
    guard AT %IX1.2.3 : BOOL;
    valve AT %QX1.2.4 : BOOL;
    again AT %QX1.2.4 : BOOL;
    flat AT %QX1.4 : BOOL;
    safe AT %QX0.0 : BOOL;
    open AT %QX0.1 : BOOL;
    both AT %QX0.2 : BOOL;
END_VAR
safe := guard;
open := valve;
both := again;
END_PROGRAM
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

#[test]
fn a_change_at_a_hierarchical_address_is_replayed_there() {
    // Specification 48 Appendix C, C.4 and C.6, and specification 44 §5.6: a trace names a hierarchical address with
    // all its components. A tool gave `%IX1.2.3` TRUE before the recording began, which then holds only the
    // variable; it writes TRUE at `%QX1.2.4` before the second recorded cycle and forces it FALSE before the third. An
    // output's force counts once the program of its cycle has run (§13.3), so the fourth cycle reads it. Worked by
    // hand, `%QB0` is 1, 7, 7 and 1, and `%QB1`, whose bit 4 is the flat address, stays 0. The table of the located
    // variables names those of the images alone. Catches a write replayed at `%QX1.4`, an input that a replay begins
    // without, and a write that reaches one name of its address and not the other (0.48.0 had all three).
    let mut recorder = TestHarness::from_source(HIERARCHICAL).unwrap();
    let debug = DebugControl::new();
    recorder.runtime_mut().set_debug_control(debug.clone());
    recorder
        .set_direct_input("%IX1.2.3", Value::Bool(true))
        .unwrap();
    recorder.cycle();
    let valve = IoAddress::parse("%QX1.2.4").unwrap();
    let traces = record_cycles(recorder.runtime_mut(), 4);
    for cycle in 0..4 {
        if cycle == 1 {
            debug
                .try_enqueue_io_write(valve.clone(), Value::Bool(true))
                .expect("the write is queued");
        }
        if cycle == 2 {
            debug
                .try_force_io(valve.clone(), Value::Bool(false))
                .expect("the force is accepted");
        }
        recorder.advance_time(Duration::from_millis(10));
        recorder.cycle();
    }
    let trace = ended_trace(&traces);
    let images: Vec<&[u8]> = trace
        .cycles
        .iter()
        .map(|cycle| &cycle.outputs[..])
        .collect();
    assert_eq!(images, [[0b001, 0], [0b111, 0], [0b111, 0], [0b001, 0]]);
    let located: Vec<&str> = trace.located.iter().map(|at| at.path.as_str()).collect();
    assert_eq!(located, ["P1.flat", "P1.safe", "P1.open", "P1.both"]);

    let mut replayer = TestHarness::from_source(HIERARCHICAL).unwrap();
    replayer
        .runtime_mut()
        .set_debug_control(DebugControl::new());
    let report = replayer.runtime_mut().replay_trace(&encode(&trace));
    let report = report.expect("a replay");
    assert_eq!(report.cycles, 4);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert!(report.notes.is_empty(), "{report:?}");
}

#[test]
fn a_missing_address_is_reported_once_before_any_change_is_queued() {
    // RU-60. The input moved and the flat output image ends before byte 2. A release must
    // report the missing address too, and no rejected force should reach the scan.
    let mut trace = recorded(HIERARCHICAL, 2, |_, _| {});
    for (area, offset, further, bit) in [
        (IoArea::Input, 1, vec![2], Some(3)),
        (IoArea::Output, 2, vec![], None),
    ] {
        let control = |kind| Change {
            source: ChangeSource::ControlLink,
            kind,
        };
        trace.cycles[0]
            .changes
            .push(control(ChangeKind::AddressRelease {
                area,
                offset,
                further: further.clone(),
                bit,
                size: 1,
            }));
        trace.cycles[1]
            .changes
            .push(control(ChangeKind::AddressForce {
                area,
                offset,
                further: further.clone(),
                bit,
                bytes: vec![1],
            }));
        trace.cycles[1]
            .changes
            .push(control(ChangeKind::AddressWrite {
                area,
                offset,
                further,
                bit,
                bytes: vec![1],
            }));
    }
    let changed = HIERARCHICAL.replace("%IX1.2.3", "%IX1.2.4");
    let mut replay = TestHarness::from_source(&changed).unwrap();
    let debug = DebugControl::new();
    replay.runtime_mut().set_debug_control(debug.clone());
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(
        report.notes,
        [
            "the build has no address %IX1.2.3: its changes are skipped",
            "the build has no address %QB2: its changes are skipped",
        ]
    );
    assert!(debug.drain_runtime_events().iter().all(|event| !matches!(
        event,
        trust_runtime_services::events::RuntimeEvent::WriteRejected { .. }
    )));
}

const ALARM: &str = include_str!("../../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../../libraries/comm/src/comm.st");

/// A program that gives at `%QX0.0` whether it reads its link as known, and counts its scans in
/// `%QB1`.
const READS_LINK: &str = "
USING Comm;

PROGRAM Main
VAR
    line : Link;
    known AT %QX0.0 : BOOL;
    scans AT %QB1 : USINT;
END_VAR
line(Name := 'mqtt:1');
known := line.Known;
scans := scans + 1;
END_PROGRAM

CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// A harness of [`READS_LINK`] with Live Values, whose runtime has the link `mqtt:1`.
fn reads_link() -> (TestHarness, DebugControl) {
    let mut harness = TestHarness::from_sources(&[ALARM, COMM, READS_LINK]).expect("compiles");
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    harness.runtime_mut().add_disabled_link("mqtt:1");
    (harness, debug)
}

#[test]
fn a_force_holds_over_a_links_write_in_a_replay_as_in_the_recording() {
    // Specification 11 §6.9.2 and specification 48 RU-60, "Each cycle": the recorded program reads
    // the forced value of its link's output, and the replay, which applies the link's writes before
    // the cycle and the force at its start, gives the same outputs. The runtime has the link
    // `mqtt:1`, so it writes `Known` TRUE before each scan; the force of FALSE set before the second
    // recorded cycle holds over that write. Worked by hand, (`%QX0.0`, `%QB1`) is (1, 2) in the first
    // recorded cycle, the second scan, and (0, 3) and (0, 4) in the next two. Catches a runtime that
    // writes the links after the forces: its program then reads TRUE, and a replay of its trace
    // reports a difference that no change of the program caused.
    let (mut recorder, debug) = reads_link();
    recorder.cycle();
    let traces = record_cycles(recorder.runtime_mut(), 3);
    for cycle in 0..3 {
        if cycle == 1 {
            debug
                .try_force_global("P1.line.Known", Value::Bool(false))
                .expect("the force is accepted");
        }
        recorder.advance_time(Duration::from_millis(10));
        recorder.cycle();
    }
    let trace = ended_trace(&traces);
    let outputs: Vec<(u8, u8)> = trace
        .cycles
        .iter()
        .map(|cycle| (cycle.outputs[0], cycle.outputs[1]))
        .collect();
    assert_eq!(outputs, [(1, 2), (0, 3), (0, 4)]);

    let (mut replayer, _debug) = reads_link();
    let report = replayer
        .runtime_mut()
        .replay_trace(&encode(&trace))
        .expect("a replay");
    assert_eq!(report.cycles, 3);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

/// A program that gives its scan's number at `%QB0` and counts its scans in `%QB1`.
const COUNTS: &str = "
PROGRAM Main
VAR
    level AT %QB0 : USINT;
    scans AT %QB1 : USINT;
END_VAR
scans := scans + 1;
level := scans;
END_PROGRAM

CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// A driver without channels in whose read a tool changes the force of `P1.level`, between a cycle's
/// start and its tasks: in the third scan it forces 90, in the fifth 91, and in the sixth it releases.
struct ForcesInACycle {
    debug: DebugControl,
    scan: u8,
}

impl IoDriver for ForcesInACycle {
    fn read_inputs(&mut self, _inputs: &mut [u8]) -> Result<(), RuntimeError> {
        self.scan += 1;
        let force = |value| {
            let forced = self.debug.try_force_global("P1.level", Value::USInt(value));
            forced.expect("the force is accepted");
        };
        match self.scan {
            3 => force(90),
            5 => force(91),
            6 => self.debug.release_global("P1.level"),
            _ => {}
        }
        Ok(())
    }

    fn write_outputs(&mut self, _outputs: &[u8]) -> Result<(), RuntimeError> {
        Ok(())
    }
}

#[test]
fn a_force_that_comes_while_a_cycle_runs_counts_from_the_next_one_in_the_trace_and_the_program() {
    // Specification 10 §4.7 (checklist G889): one set of forces holds in the whole cycle, and a trace
    // names a force at the start of the cycle in which it counts. Worked by hand, (`%QB0`, `%QB1`) of the
    // six recorded scans 2 to 7: the force of the third counts in the fourth, the other value of the
    // fifth in the sixth, and the release of the sixth in the seventh. Catches a force that already holds
    // over the outputs of the cycle in which it came, (90, 3), which the replay then does not give.
    let mut recorder = TestHarness::from_source(COUNTS).expect("compiles");
    let debug = DebugControl::new();
    recorder.runtime_mut().set_debug_control(debug.clone());
    let driver = ForcesInACycle { debug, scan: 0 };
    recorder
        .runtime_mut()
        .add_io_driver("tool", Box::new(driver));
    recorder.cycle();
    let traces = record_cycles(recorder.runtime_mut(), 6);
    for _ in 0..6 {
        recorder.advance_time(Duration::from_millis(10));
        recorder.cycle();
    }
    let trace = ended_trace(&traces);
    let outputs: Vec<(u8, u8)> = trace
        .cycles
        .iter()
        .map(|cycle| (cycle.outputs[0], cycle.outputs[1]))
        .collect();
    assert_eq!(outputs, [(2, 2), (3, 3), (90, 4), (90, 5), (91, 6), (7, 7)]);

    let mut replayer = TestHarness::from_source(COUNTS).expect("compiles");
    replayer
        .runtime_mut()
        .set_debug_control(DebugControl::new());
    let report = replayer
        .runtime_mut()
        .replay_trace(&encode(&trace))
        .expect("a replay");
    assert_eq!(report.cycles, 6);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

/// A table of the one record `record`, as an image holds it (specification 44 §5.2).
fn table<R: Record>(record: &R) -> Vec<u8> {
    let mut bytes = vec![0; TABLE_PREFIX_BYTES + R::BYTES];
    bytes[0] = 1;
    record.write(&mut bytes[TABLE_PREFIX_BYTES..]);
    bytes
}

/// Gives the recorded program of `trace` the library code of `P1.client`: a block of the kind
/// `TcpClient`, of the family `sockets` of `Comm`.
fn with_library_code(trace: &mut Trace) {
    let [library, name, path] = ["Comm", "sockets", "P1.client"].map(|text| {
        let offset = trace.image.strings.len();
        trace.image.strings.extend(text.bytes().chain([0]));
        u32::try_from(offset).unwrap()
    });
    let image = recorded_image(trace).unwrap();
    let image = Image::parse(&image).unwrap();
    let type_index = (0..)
        .zip(image.table::<TypeRecord>().unwrap().iter())
        .find(|(_, ty)| image.string(ty.name) == Some("TcpClient"))
        .map(|(index, _)| index)
        .expect("the block's type");
    let family = FamilyRecord {
        library,
        name,
        version: 1,
        converts_from: u32::MAX,
        shared_bytes: 0,
        instance_bytes: 0,
        alignment: 8,
        queue_bytes: 24,
        largest_record: 16,
        diagnosis: 0,
        exchange_stack: 0,
        operation_stack: 0,
        first_kind: 0,
        kinds: 1,
        first_instance: 0,
        instances: 1,
    };
    let kind = KindRecord {
        family: 0,
        type_index,
        reserved: 0,
    };
    let client = InstanceRecord {
        family: 0,
        kind: 0,
        path,
        type_index,
        area: 6,
        offset: 0,
        variable: 0,
        reserved: 0,
    };
    trace.image.library = Some(LibraryTables {
        families: table(&family),
        kinds: table(&kind),
        instances: table(&client),
    });
}

#[test]
fn a_recorded_fault_of_library_code_is_raised_again_before_the_tasks_and_noted() {
    // Specification 48 RU-60, "A cycle that a library fault ended", with C.6: the replay applies
    // the cycle's changes, raises the recorded fault at the exchange point, so that no task runs,
    // compares no image and notes the fault by the names in the trace's tables, since the build
    // that replays holds no library code. Worked by hand: the scan before the recording counts 1.
    // This test gives the trace a library's writes of 5 and 7 to `P1.client.Received` before its two
    // cycles; the first shows 5 and counts 2; the second ends with the fault, so the replaying
    // program keeps the 7 written and its count of 2. A misuse and a watchdog's fault concern the
    // family and so name no instance. The simulator then is faulted with the recorded fault, a misuse
    // among them. Catches a replay that runs the faulted cycle's task (3), loses its writes (5), or
    // takes the recorded fault for a difference, a fault named from the build's tables, by its number
    // alone or as a statement's, and a simulator that faults with an invalid state in place of a misuse.
    let cases = [
        (
            (1, LibraryPart::Exchange, 0),
            "division by zero in the exchange of Comm/sockets, TcpClient P1.client",
            "runtime_division_by_zero",
        ),
        (
            (16, LibraryPart::Exchange, u32::MAX),
            "library code misused a function of the kernel in the exchange of Comm/sockets",
            "runtime_library_misuse",
        ),
        (
            (0, LibraryPart::Operation, u32::MAX),
            "watchdog timeout in the operation of Comm/sockets",
            "runtime_watchdog_timeout",
        ),
    ];
    let received = |value| {
        vec![Change {
            source: ChangeSource::Link,
            kind: ChangeKind::VariableWrite {
                path: "P1.client.Received".into(),
                type_name: "USINT".into(),
                value: vec![value],
            },
        }]
    };
    let mut trace = recorded(BLOCK_PROGRAM, 2, |_, _| {});
    with_library_code(&mut trace);
    trace.meta.end = TraceEnd::Faulted;
    trace.cycles[0].changes = received(5);
    assert_eq!(trace.cycles[0].outputs[..2], [0, 2]);
    trace.cycles[0].outputs[0] = 5;
    for ((code, part, instance), named, stable_code) in cases {
        let site = CycleFaultSite::Library {
            part,
            family: 0,
            instance,
        };
        trace.cycles[1] = Cycle {
            time_ns: trace.cycles[1].time_ns,
            changes: received(7),
            fault: Some(CycleFault { code, site }),
            ..Cycle::default()
        };
        let mut replayer = TestHarness::from_source(BLOCK_PROGRAM).unwrap();

        let report = replayer
            .runtime_mut()
            .replay_trace(&encode(&trace))
            .expect("a replay");

        assert_eq!((report.cycles, report.later_differing_cycles), (2, 0));
        assert_eq!(report.first_difference, None, "{report:?}");
        let note = "cycle 1 ended with a fault of library code, raised as recorded: ";
        assert_eq!(report.notes, [format!("{note}{named}")]);
        let kept = ["P1.client.Received", "P1.scans"].map(|name| replayer.get_output(name));
        assert_eq!(kept, [Some(Value::USInt(7)), Some(Value::USInt(2))]);
        let latched = replayer.runtime().last_fault().expect("the fault");
        assert_eq!(latched.stable_code().as_str(), stable_code);
    }
}
