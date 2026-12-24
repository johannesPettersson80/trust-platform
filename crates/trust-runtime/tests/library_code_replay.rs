//! A cycle trace of a program that runs a library's Rust code (specification 48 RU-59 and RU-60;
//! specification 44 NX-26 and NX-32; specification 52 RC-50): the trace holds what the code wrote into
//! the program, so a simulator replays the cycles without running it, with its fault too.
//!
//! The library is `library_code_support::pulse`, whose counter counts each exchange in which it is active,
//! and whose writer writes `pulse` into the variable that the program connected.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`, with cargo and the SDK's
//! sources.

mod library_code_support;
mod simulator_support;

use std::path::PathBuf;
use std::time::Duration;

use library_code_support::{builds_crates, pulse};
use serde_json::json;
use simulator_support::{build, decoded, Simulator, IO_TOML};

/// A built project whose output `level` is `factor` times the counter's count, and the code of the last
/// letter of the writer's text.
fn project(factor: u32) -> PathBuf {
    let program = format!(
        "VAR_GLOBAL
    level AT %QW0 : UINT;
    Fails : BOOL;
END_VAR

PROGRAM Main
VAR
    First : Pulse.Counter;
    Text : Pulse.Writer;
    Bytes : ARRAY[0..7] OF BYTE;
END_VAR
level := UDINT_TO_UINT(First.Count) * {factor} + BYTE_TO_UINT(Bytes[4]);
First(Active := TRUE, Fail := Fails);
Text(Send := TRUE, Text := Bytes);
END_PROGRAM

CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"
    );
    let project = pulse::project("library-replay", 1, &program);
    std::fs::write(project.join("io.toml"), IO_TOML).expect("write io.toml");
    build(&project);
    project
}

/// RU-60 and RC-50: worked by hand, the exchange of the first cycle sees no block active and no buffer
/// connected, which gives `level` 0. From the second on the count goes up by one, and the text's last
/// letter `e` is 101: with the factor 10, `level` is 111, 121 and 131. The recorder waits between its
/// cycles, while the library's operation runs every millisecond, and longer each time on a computer that
/// is too busy for it; the replay does not wait, so that only the trace can give it the recorded number
/// of these calls. A program with the factor 20 differs first in
/// the second cycle, with 121, and in the two after it. Catches a replay in which the blocks stay empty,
/// one that runs the library's code beside the trace, and a change of a buffer that nobody recorded.
#[test]
fn a_trace_replays_what_a_librarys_code_wrote_without_running_it() {
    if !builds_crates() {
        return;
    }
    let same_build = project(10);
    let recorded = |pause: u64| {
        let mut recorder = Simulator::start(&same_build);
        let started = recorder.request(1, "trace.record", json!({"cycles": 4}));
        for cycle in 0..4 {
            std::thread::sleep(Duration::from_millis(pause));
            recorder.advance(2 + cycle, 1);
        }
        assert_eq!(recorder.read(6, "level"), json!(131));
        let calls = recorder.read(7, "P1.First.Timed");
        (calls.as_u64() >= Some(5)).then_some((recorder, started, calls))
    };
    let mut pauses = [30, 100, 300, 1_000, 3_000].into_iter();
    let (mut recorder, started, calls) = pauses
        .find_map(recorded)
        .expect("the operation runs between the cycles");
    let (_, file) = recorder.trace(10, started["trace"].as_u64().expect("a recording's id"));

    let mut same = Simulator::start(&same_build);
    let transfer = same.upload_trace(10, &file);
    let replayed = same.request(50, "simulator.replay", json!({"transfer": transfer}));
    assert_eq!(
        replayed,
        json!({"matched": true, "cycles": 4, "kind": "same_program",
            "first_difference": null, "later_differing_cycles": 0, "notes": []})
    );
    assert_eq!(same.read(51, "level"), json!(131));
    assert_eq!(same.read(52, "P1.First.Timed"), calls);

    let mut other = Simulator::start(&project(20));
    let transfer = other.upload_trace(10, &file);
    let replayed = other.request(50, "simulator.replay", json!({"transfer": transfer}));
    assert_eq!(replayed["matched"], json!(false), "{replayed}");
    assert_eq!(replayed["later_differing_cycles"], json!(2));
    assert_eq!(
        replayed["first_difference"],
        json!({"cycle": 1, "time_ns": decoded(&file).cycles[1].time_ns, "outputs": [
            {"path": "level", "address": "%QW0", "trace": 111, "build": 121}]})
    );
}

/// NX-32, RU-60 and specification 11's fault entry: the fault of a library's exchange names the library,
/// the family, the part and the block, and the recording of it replays with the fault in the same cycle.
/// Worked by hand: the write before the third cycle reaches the block there, so the exchange of the
/// fourth faults, with the count 2 that the third left. Catches a fault that shows the user only a
/// number, and a replay that runs on past it.
#[test]
fn a_librarys_fault_names_its_block_and_replays() {
    if !builds_crates() {
        return;
    }
    let project = project(10);
    let mut recorder = Simulator::start(&project);
    let started = recorder.request(1, "trace.record", json!({"cycles": 10}));
    recorder.advance(2, 2);
    recorder.set(3, "Fails", "TRUE");
    let advanced =
        recorder.call(&json!({"id": 4, "type": "simulator.advance", "params": {"cycles": 5}}));
    assert_eq!(advanced["result"]["state"], json!("faulted"), "{advanced}");
    let faults = recorder.request(5, "faults", json!({}));
    let fault = &faults["faults"][0];
    for (field, expected) in [
        ("error", "Rust fault 7 (2, 0)"),
        ("library", "Pulse"),
        ("family", "pulses"),
        ("part", "exchange"),
        ("block", "Pulse.Counter"),
        ("instance", "P1.First"),
    ] {
        assert_eq!(fault[field], json!(expected), "{field}: {faults}");
    }
    let (_, file) = recorder.trace(10, started["trace"].as_u64().expect("a recording's id"));
    assert_eq!(decoded(&file).cycles.len(), 4);

    let mut replayer = Simulator::start(&project);
    let transfer = replayer.upload_trace(10, &file);
    let replayed = replayer.request(50, "simulator.replay", json!({"transfer": transfer}));
    assert_eq!(replayed["matched"], json!(true), "{replayed}");
    assert_eq!(replayed["cycles"], json!(4));
}
