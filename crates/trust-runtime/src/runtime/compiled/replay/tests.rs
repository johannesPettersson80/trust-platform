//! A replay's writes of part of a variable (specification 49 §11; specification 48 RU-60, "Each
//! cycle", and Appendix C, C.6 kind 8), and its forces over what a link wrote.

use trust_runtime_core::trace::{encode, Change, ChangeKind, ChangeSource, Trace};
use trust_runtime_services::simulator_replay::ReplayReport;

use super::super::trace::{ended_trace, record_cycles};
use crate::debug::DebugControl;
use crate::harness::TestHarness;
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

/// The recording of `cycles` scans of [`PROGRAM`], 10 ms apart, `between` called before each
/// recorded scan with its index.
fn recorded(cycles: u64, mut between: impl FnMut(&mut TestHarness, u64)) -> Trace {
    let mut recorder = TestHarness::from_source(PROGRAM).unwrap();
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
    let mut trace = recorded(3, |recorder, cycle| match cycle {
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
    let mut trace = recorded(2, |_, _| {});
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
