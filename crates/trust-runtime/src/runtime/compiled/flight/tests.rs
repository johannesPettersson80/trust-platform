//! The flight recorder of a compiled program (specification 48 RU-59, "The flight recorder";
//! specification 11 §6.8.1, "Cycle traces"): the fault's trace that the control link reads.

use std::sync::Arc;

use indexmap::IndexMap;
use smol_str::SmolStr;
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::native::reflect::resolve_path;
use trust_runtime_core::trace::{
    decode, encode, Change, ChangeKind, ChangeSource, Trace, TraceEnd, TraceOrigin,
};
use trust_runtime_services::trace::requests::{TraceName, TraceState};

use super::super::trace::{ended_trace, lock, new_traces, record_cycles, SharedTraces};
use super::FlightSettings;
use crate::debug::DebugControl;
use crate::harness::TestHarness;
use crate::io::IoAddress;
use crate::value::Value;

/// A program that counts its cycles into `count`, writes ten times the count to `level` at
/// `%QW0`, and divides by zero in its fifth cycle; `extra` is a global that only the tests write.
const SOURCE: &str = "
VAR_GLOBAL
    level AT %QW0 : INT;
    extra : INT;
END_VAR
PROGRAM Main
VAR
    count : INT;
    quotient : INT;
END_VAR
count := count + 1;
level := count * 10;
IF count = 5 THEN
    quotient := 100 / (count - 5);
END_IF;
END_PROGRAM
";

/// A harness of [`SOURCE`] whose runtime keeps a flight recorder of `cycles`, and its slot.
fn flown(cycles: u64) -> (TestHarness, SharedTraces) {
    flown_into(cycles, None)
}

/// [`flown`], the fault's trace written into the folder `files` too.
fn flown_into(cycles: u64, files: Option<std::path::PathBuf>) -> (TestHarness, SharedTraces) {
    flown_of(SOURCE, cycles, files)
}

/// [`flown_into`] of the program `source`.
fn flown_of(
    source: &str,
    cycles: u64,
    files: Option<std::path::PathBuf>,
) -> (TestHarness, SharedTraces) {
    let mut harness = TestHarness::from_source(source).expect("the program builds");
    let traces = new_traces();
    harness
        .runtime_mut()
        .set_flight_recorder(Some(FlightSettings {
            cycles,
            traces: Arc::clone(&traces),
            runtime_id: SmolStr::new("test"),
            files,
        }));
    (harness, traces)
}

/// The fault's trace in the slot, read back as a reader reads its file.
fn fault_trace(traces: &SharedTraces) -> Trace {
    let slot = lock(traces);
    let TraceState::Ended { bytes, .. } = slot.state(TraceName::Fault) else {
        panic!("a fault's trace");
    };
    let mut file = vec![0; bytes];
    assert_eq!(slot.part(TraceName::Fault, 0, &mut file), Some(bytes));
    decode(&file).expect("a trace").trace
}

fn levels(trace: &Trace) -> Vec<i16> {
    trace
        .cycles
        .iter()
        .filter(|cycle| cycle.fault.is_none())
        .map(|cycle| i16::from_le_bytes([cycle.outputs[0], cycle.outputs[1]]))
        .collect()
}

#[test]
fn a_hold_before_a_host_fault_ends_the_trace_paused_and_rearms_flight() {
    // RU-59. The fifth scan divides by zero after the hold. Neither the scan nor the
    // supervisor's handling of its fault may publish a fault trace.
    let (mut harness, flight) = flown(2);
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    let debugger = debug.compiled().unwrap();
    let demand = record_cycles(harness.runtime_mut(), 6);
    for _ in 0..4 {
        harness.cycle();
    }
    debugger.pause();
    let release = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !debugger.hold_view().0 {
            if std::time::Instant::now() >= deadline {
                debugger.release_for_stop();
                return false;
            }
            std::thread::yield_now();
        }
        debugger.resume();
        true
    });
    let result = harness.cycle();
    assert!(release.join().unwrap(), "the fifth scan was held");
    assert_eq!(result.errors, [crate::error::RuntimeError::DivisionByZero]);
    harness.runtime_mut().fault_flight();
    let trace = ended_trace(&demand);
    assert_eq!(trace.meta.end, TraceEnd::Paused);
    assert_eq!(trace.cycles.len(), 4);
    assert_eq!(levels(&trace), [10, 20, 30, 40]);
    assert_eq!(lock(&flight).state(TraceName::Fault), TraceState::None);
    assert!(harness.runtime().flight.is_some());
}

#[test]
fn a_flight_recording_keeps_the_value_under_an_address_force() {
    // RU-59. Cycle 2 leaves zero in level, but the variable force underneath is still 7.
    // The address is released before cycle 3, the first cycle left in the fault's trace.
    let (mut harness, traces) = flown(2);
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    let address = IoAddress::parse("%QW0").unwrap();
    debug.try_force_global("level", Value::LInt(7)).unwrap();
    debug.try_force_io(address.clone(), Value::Word(0)).unwrap();
    harness.cycle();
    harness.cycle();
    assert_eq!(harness.get_output("level"), Some(Value::Int(0)));
    debug.release_io(&address);
    for _ in 0..3 {
        harness.cycle();
    }
    let trace = fault_trace(&traces);
    assert_eq!(levels(&trace), [7, 7]);
    assert!(matches!(
        &trace.start.forces[0].kind,
        ChangeKind::VariableForce { value, .. } if value == &[7, 0]
    ));
    let mut replay = TestHarness::from_source(SOURCE).unwrap();
    replay.runtime_mut().set_debug_control(DebugControl::new());
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert!(report.matched(), "{report:?}");
}

#[test]
fn the_kept_cycles_start_with_the_hierarchical_input_that_they_sample() {
    // RU-59, "The flight recorder", with Appendix C, C.5. `%IX1.2.3` stays TRUE while the program clears `guard`
    // after each read, so that `seen` is TRUE in every cycle. The fault's trace starts after the second cycle, and
    // a replay takes the address's value from the start state. Catches one that holds the FALSE which the program
    // left in `guard`: `seen` is then FALSE in the replay.
    let source = SOURCE
        .replace(
            "extra : INT;",
            "extra : INT;\n    guard AT %IX1.2.3 : BOOL;\n    seen AT %QX2.0 : BOOL;",
        )
        .replace(
            "count := count + 1;",
            "seen := guard;\nguard := FALSE;\ncount := count + 1;",
        );
    let (mut harness, traces) = flown_of(&source, 2, None);
    harness
        .set_direct_input("%IX1.2.3", Value::Bool(true))
        .unwrap();
    for _ in 0..5 {
        harness.cycle();
    }
    let trace = fault_trace(&traces);
    assert_eq!(levels(&trace), [30, 40]);
    assert_eq!(trace.cycles[1].outputs, [40, 0, 1]);
    let mut replay = TestHarness::from_source(&source).unwrap();
    replay.runtime_mut().set_debug_control(DebugControl::new());
    let report = replay.runtime_mut().replay_trace(&encode(&trace)).unwrap();
    assert!(report.matched(), "{report:?}");
}

#[test]
fn a_fault_keeps_the_last_cycles_from_the_memory_the_cycle_before_them_left() {
    // RU-59, "The flight recorder"; specification 11 §6.8.1: the runtime keeps the last n to 2n
    // cycles, and at a fault those up to the faulted one, which `trace.read {"trace": "fault"}`
    // reads; before a fault it answers none. Worked by hand for n = 2 and five cycles, the fifth
    // dividing by zero: the first recording keeps cycles 1 and 2 and hands over, the second keeps
    // 3 and 4 and hands over, and the fifth faults in the first again. The fault's trace joins 3,
    // 4 and 5: 3 cycles, `level` 30 and 40 in the two that ended, the fifth with its fault. It
    // starts from the memory as cycle 2 left it, `count` 2, comes from the flight recorder and
    // ended faulted. Catches a trace that starts at the first cycle or at the faulted one, a
    // hand-over whose start state is taken after the next cycle, and a fault's trace before a
    // fault.
    let (mut harness, traces) = flown(2);
    for _ in 0..4 {
        harness.cycle();
    }
    assert_eq!(lock(&traces).state(TraceName::Fault), TraceState::None);
    harness.cycle();

    let trace = fault_trace(&traces);
    assert_eq!(trace.meta.origin, TraceOrigin::FlightRecorder);
    assert_eq!(trace.meta.end, TraceEnd::Faulted);
    assert_eq!(trace.cycles.len(), 3);
    assert_eq!(levels(&trace), [30, 40]);
    assert!(trace.cycles[2].fault.is_some());
    let image = harness.runtime().image.image();
    let Place::Area { area, offset } = resolve_path(&image, "Main.count")
        .expect("Main.count")
        .place
    else {
        panic!("Main.count lies in an area");
    };
    let (_, start) = trace
        .start
        .areas
        .iter()
        .find(|(id, _)| *id == u32::from(area))
        .expect("the area of Main.count in the start state");
    let at = usize::try_from(offset).unwrap();
    assert_eq!(start[at..at + 2], [2, 0]);
}

#[test]
fn a_fault_outside_a_scan_keeps_the_cycles_before_it() {
    // RU-59: a resource that faults outside a scan, as a tool's method call can make it, keeps the
    // cycles before as the fault's trace. Worked by hand for n = 2: three cycles, the first two
    // handed over, then the fault: the trace holds cycles 1 to 3, `level` 10, 20 and 30, and ended
    // faulted. Catches a fault outside a scan that keeps no trace.
    let (mut harness, traces) = flown(2);
    for _ in 0..3 {
        harness.cycle();
    }
    harness.runtime_mut().fault_flight();
    let trace = fault_trace(&traces);
    assert_eq!(trace.meta.end, TraceEnd::Faulted);
    assert_eq!(levels(&trace), [10, 20, 30]);
}

#[test]
fn a_restart_arms_the_flight_recorder_again() {
    // RU-59; specification 11 §6.8.1: the flight recorder ends with the fault's trace, and the
    // runtime arms it again at a restart, so that the next fault has a trace too; the fault's trace
    // stays readable meanwhile. Worked by hand for n = 2: five cycles fault; the flight recorder is
    // gone and the trace is kept; after a cold restart the flight recorder is armed again and the
    // trace is still there. Catches a restart that leaves the resource without its flight recorder,
    // and one that drops the fault's trace.
    let (mut harness, traces) = flown(2);
    for _ in 0..5 {
        harness.cycle();
    }
    assert!(harness.runtime().flight.is_none());
    harness
        .runtime_mut()
        .restart(crate::RestartMode::Cold)
        .expect("the restart");
    assert!(harness.runtime().flight.is_some());
    assert!(matches!(
        lock(&traces).state(TraceName::Fault),
        TraceState::Ended { cycles: 3, .. }
    ));
}

#[test]
fn a_change_between_two_scans_is_the_next_cycles_in_the_faults_trace() {
    // RU-59: a change made between two cycles is the next cycle's, in the flight recorder's
    // recordings as in a recording on demand's. Worked by hand for n = 2: the mesh writes `extra`
    // 7 between cycles 3 and 4; the fault's trace holds cycles 3, 4 and 5, and the write is cycle
    // 4's only change, from the mesh, as the bytes 07 00. Catches a flight recorder that the
    // runtime's writers between scans do not reach.
    let (mut harness, traces) = flown(2);
    for _ in 0..3 {
        harness.cycle();
    }
    harness.runtime_mut().apply_mesh_updates(&IndexMap::from([(
        SmolStr::new("extra"),
        crate::value::Value::Int(7),
    )]));
    for _ in 0..2 {
        harness.cycle();
    }
    let trace = fault_trace(&traces);
    let changes: Vec<Vec<Change>> = trace
        .cycles
        .iter()
        .map(|cycle| cycle.changes.clone())
        .collect();
    assert_eq!(
        changes,
        [
            vec![],
            vec![Change {
                source: ChangeSource::Mesh,
                kind: ChangeKind::VariableWrite {
                    path: "extra".into(),
                    type_name: "INT".into(),
                    value: vec![7, 0],
                },
            }],
            vec![],
        ]
    );
}

#[test]
fn a_runtime_with_a_folder_of_its_files_writes_the_faults_trace_there_too() {
    // Specification 11 §6.8.1: "a runtime with a folder of its files (6.8.0a) also writes it there
    // as `traces/fault-<UTC date and time>.trusttrace`". Worked by hand: the five cycles of the
    // program fault; the folder then holds one file in `traces`, named `fault-`, the UTC date and
    // time in 16 characters (`20261124T013000Z`) and `.trusttrace`, 33 in all, whose bytes are the
    // trace the slot holds. Catches a copy
    // not written, written elsewhere or under another name, and one that differs from the trace
    // the control link reads.
    let folder = trust_test_support::unique_temp_path("flight-files");
    let (mut harness, traces) = flown_into(2, Some(folder.clone()));
    for _ in 0..5 {
        harness.cycle();
    }
    let written: Vec<std::path::PathBuf> = std::fs::read_dir(folder.join("traces"))
        .expect("the traces folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    assert_eq!(written.len(), 1, "{written:?}");
    let name = written[0]
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    assert!(
        name.starts_with("fault-") && name.ends_with("Z.trusttrace") && name.len() == 33,
        "{name}"
    );
    let slot = lock(&traces);
    let TraceState::Ended { bytes, .. } = slot.state(TraceName::Fault) else {
        panic!("a fault's trace");
    };
    let mut file = vec![0; bytes];
    assert_eq!(slot.part(TraceName::Fault, 0, &mut file), Some(bytes));
    assert_eq!(std::fs::read(&written[0]).expect("the copy"), file);
    drop(slot);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_faults_trace_is_written_whole_a_part_at_a_time() {
    // Specification 11 §6.8.1: the copy in the folder of the runtime's files is the fault's trace,
    // which a computer writes from the trace the slot serves, a part at a time. Worked by hand: the
    // fault's trace of the five cycles above, written 7 bytes at a time, is byte for byte the trace
    // the slot holds, which takes many parts of 7 bytes. Catches a write that stops after its first
    // part, or skips or repeats one.
    let (mut harness, traces) = flown(2);
    for _ in 0..5 {
        harness.cycle();
    }
    let slot = lock(&traces);
    let TraceState::Ended { bytes, .. } = slot.state(TraceName::Fault) else {
        panic!("a fault's trace");
    };
    let mut file = vec![0; bytes];
    assert_eq!(slot.part(TraceName::Fault, 0, &mut file), Some(bytes));
    assert!(bytes > 7 * 2, "{bytes} bytes");
    let path = trust_test_support::unique_temp_path("flight-parts");
    super::write_parts(
        &path,
        &mut |offset, out| slot.part(TraceName::Fault, offset, out).unwrap_or(0),
        7,
    )
    .expect("the copy is written");
    assert_eq!(std::fs::read(&path).expect("the copy"), file);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_faults_trace_that_cannot_be_written_stays_in_the_slot_and_is_reported() {
    // Specification 11 §6.8.1: "A runtime that cannot write that file keeps the trace for
    // `trace.read` all the same, and a `runtime_trace_file_unavailable` event names the file and the
    // reason". Worked by hand: the folder of the runtime's files is a file, so `traces` cannot be
    // made in it. After the five cycles the slot holds the fault's trace all the same, `level` 30
    // and 40 in the two cycles before the fault, and one event names the file
    // `<files>/traces/fault-<UTC date and time>.trusttrace`. Catches a failed write that loses the
    // trace, and one that is not reported or names another file.
    let blocked = trust_test_support::unique_temp_path("flight-blocked");
    std::fs::write(&blocked, b"a file where the folder would be").expect("the file");
    let (mut harness, traces) = flown_into(2, Some(blocked.clone()));
    let debug = crate::debug::DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    for _ in 0..5 {
        harness.cycle();
    }
    assert_eq!(levels(&fault_trace(&traces)), [30, 40]);
    let unwritten: Vec<String> = debug
        .drain_runtime_events()
        .into_iter()
        .filter_map(|event| match event {
            crate::debug::RuntimeEvent::TraceFileUnavailable { path, error, .. } => {
                assert!(!error.is_empty());
                Some(path)
            }
            _ => None,
        })
        .collect();
    assert_eq!(unwritten.len(), 1, "{unwritten:?}");
    let prefix = blocked.join("traces").join("fault-").display().to_string();
    assert!(
        unwritten[0].starts_with(&prefix) && unwritten[0].ends_with("Z.trusttrace"),
        "{unwritten:?}"
    );
    let _ = std::fs::remove_file(&blocked);
}
