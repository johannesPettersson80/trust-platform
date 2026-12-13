//! Host-driven execution of the actual linked bytes (specification 44 §4.1.1 and §4.1.2).
//! These tests require the release toolchain including wasm32v1-none at TRUST_TOOLCHAIN.

use serde_json::Value;
use std::{fs, path::PathBuf};
use trust_runtime::bundle_builder::{build_wasm, WasmBuildReport};
use trust_runtime::native::wasm::{host::Controller, Adapter};
use trust_runtime::native::Toolchain;

struct Project(PathBuf);

fn structure_array_project() -> Project {
    Project::new(
        r"
TYPE Reading : STRUCT
    Code : INT;
    Value : DINT;
END_STRUCT
END_TYPE
PROGRAM ProcessReadings
VAR_INPUT Requests : ARRAY[1..2] OF Reading; Scale : DINT; END_VAR
VAR_OUTPUT Replies : ARRAY[1..2] OF Reading; END_VAR
VAR Scratch : ARRAY[1..2] OF Reading; END_VAR
Replies[1].Code := Requests[1].Code;
Replies[2].Value := Requests[2].Value;
Replies[2].Value := Replies[2].Value / (Scale + 1);
END_PROGRAM
CONFIGURATION Plant
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Line WITH Tick : ProcessReadings;
END_CONFIGURATION",
    )
}

/// Every elementary field needs its own direction and byte range. Padding
/// and unrelated local fields must not become writable with the array.
#[test]
fn unlocated_structure_arrays_publish_every_port() {
    let project = structure_array_project();
    for adapter in [Adapter::Portable, Adapter::Oip] {
        let (bytes, desc) = artifacts(&project.build(adapter));
        for i in [1, 2] {
            for field in ["Code", "Value"] {
                let input = tag(&desc, &format!("Line.Requests[{i}].{field}"));
                let output = tag(&desc, &format!("Line.Replies[{i}].{field}"));
                assert_eq!(input["dir"], "in");
                assert_eq!(output["dir"], "out");
                assert!(input.get("address").is_none());
                assert!(output.get("address").is_none());
            }
        }
        if adapter == Adapter::Portable {
            let mut line = Controller::load(&bytes, &desc).unwrap();
            let code = offset(&desc, "Line.Requests[1].Code");
            let value = offset(&desc, "Line.Requests[2].Value");
            assert_eq!(value - code, 12);
            assert!(line.write(code, &[0; 3]).is_err());
            assert!(line
                .write(offset(&desc, "Line.Scratch[1].Code"), &[1])
                .is_err());
            assert!(line
                .write(offset(&desc, "Line.Replies[2].Value"), &[1])
                .is_err());
            line.write(code, &17_i16.to_le_bytes()).unwrap();
            line.write(value, &70_000_i32.to_le_bytes()).unwrap();
            line.cycle(0, &[0]).unwrap();
            assert_eq!(line.memory()[offset(&desc, "Line.Replies[1].Code")], 17);
            let last = offset(&desc, "Line.Replies[2].Value");
            assert_eq!(line.memory()[last..last + 4], 70_000_i32.to_le_bytes());
        }
    }
}

/// Looking up only the start of the committed array exposes the last
/// member's pending write when the following division faults.
#[test]
fn unlocated_structure_array_keeps_the_last_commit() {
    let (bytes, desc) = artifacts(&structure_array_project().build(Adapter::Portable));
    let mut line = Controller::load(&bytes, &desc).unwrap();
    let input = offset(&desc, "Line.Requests[2].Value");
    let output = offset(&desc, "Line.Replies[2].Value");
    line.write(input, &700_i32.to_le_bytes()).unwrap();
    line.cycle(0, &[0]).unwrap();
    line.write(input, &900_i32.to_le_bytes()).unwrap();
    line.write(offset(&desc, "Line.Scale"), &(-1_i32).to_le_bytes())
        .unwrap();
    assert!(line.cycle(10_000_000, &[0]).is_err());
    assert_eq!(line.memory()[output..output + 4], 700_i32.to_le_bytes());
}

/// A TIME is eight bytes in the program but four on the wire. The INT after
/// it must use the wire address and a failed scan must leave both outputs alone.
#[test]
fn located_structures_use_wire_offsets_and_committed_values() {
    let project = Project::new(
        r"
TYPE Reading : STRUCT
    Delay : TIME;
    Value : INT;
END_STRUCT
END_TYPE
TYPE Packet : STRUCT
    Sensor : Reading;
    Valid : BOOL;
END_STRUCT
END_TYPE
PROGRAM Convert
VAR
    Request AT %IB0 : Packet;
    Reply AT %QB0 : Packet;
    Scale AT %IW8 : INT;
END_VAR
Reply.Sensor.Delay := Request.Sensor.Delay + T#5ms;
Reply.Valid := Request.Valid;
Reply.Sensor.Value := 99;
Reply.Sensor.Value := Request.Sensor.Value / (Scale + 1);
END_PROGRAM
CONFIGURATION Plant
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Line WITH Tick : Convert;
END_CONFIGURATION",
    );
    for adapter in [Adapter::Portable, Adapter::Oip] {
        let (bytes, desc) = artifacts(&project.build(adapter));
        for (root, area, direction) in [("Request", "I", "in"), ("Reply", "Q", "out")] {
            let delay = tag(&desc, &format!("Line.{root}.Sensor.Delay"));
            let value = tag(&desc, &format!("Line.{root}.Sensor.Value"));
            let valid = tag(&desc, &format!("Line.{root}.Valid"));
            assert_eq!(delay["dir"], direction);
            assert_eq!(delay["address"], format!("%{area}D0"));
            assert_eq!(delay["size"], if adapter == Adapter::Oip { 8 } else { 4 });
            assert_eq!(delay["unit"], "ms");
            assert_eq!(value["address"], format!("%{area}W4"));
            assert_eq!(valid["address"], format!("%{area}X6.0"));
            assert_eq!(valid["bit"], 0);
        }
        if adapter == Adapter::Portable {
            let mut line = Controller::load(&bytes, &desc).unwrap();
            let input = offset(&desc, "Line.Request.Sensor.Delay");
            let output = offset(&desc, "Line.Reply.Sensor.Delay");
            assert_eq!(
                input,
                usize::try_from(desc["areas"][0]["at"].as_u64().unwrap()).unwrap()
            );
            assert_eq!(
                output,
                usize::try_from(desc["areas"][1]["at"].as_u64().unwrap()).unwrap()
            );
            assert_eq!(offset(&desc, "Line.Request.Sensor.Value"), input + 4);
            assert_eq!(offset(&desc, "Line.Reply.Sensor.Value"), output + 4);
            let scale = offset(&desc, "Line.Scale");
            line.write(input, &[10, 0, 0, 0, 12, 0, 1]).unwrap();
            line.write(scale, &2_i16.to_le_bytes()).unwrap();
            line.cycle(0, &[0]).unwrap();
            let expected = [15, 0, 0, 0, 4, 0, 1];
            assert_eq!(line.memory()[output..output + 7], expected);
            line.write(input, &[20, 0, 0, 0, 9, 0, 0]).unwrap();
            line.write(scale, &(-1_i16).to_le_bytes()).unwrap();
            assert!(line.cycle(10_000_000, &[0]).is_err());
            assert_eq!(line.memory()[output..output + 7], expected);
        }
    }
}

/// Array positions must follow the actual bit/byte stride and declared bounds.
#[test]
fn located_arrays_use_wire_stride_and_packed_bits() {
    let project = Project::new(
        r"
TYPE Reading : STRUCT Value : INT; END_STRUCT END_TYPE
PROGRAM Convert
VAR
    Times AT %ID0 : ARRAY[-1..0] OF TIME;
    Gates AT %IX8.7 : ARRAY[1..2] OF BOOL;
    Results AT %QD0 : ARRAY[1..2] OF TIME;
    Codes AT %QB8 : ARRAY[2..3] OF Reading;
END_VAR
Results[1] := Times[-1] + T#1ms;
Results[2] := Times[0] + T#2ms;
IF Gates[1] THEN Codes[2].Value := 6; END_IF;
IF Gates[2] THEN Codes[3].Value := 9; END_IF;
END_PROGRAM
CONFIGURATION Plant
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Line WITH Tick : Convert;
END_CONFIGURATION",
    );
    for adapter in [Adapter::Portable, Adapter::Oip] {
        let (bytes, desc) = artifacts(&project.build(adapter));
        let times = tag(&desc, "Line.Times");
        let results = tag(&desc, "Line.Results");
        assert_eq!(times["dir"], "in");
        assert_eq!(results["dir"], "out");
        assert_eq!(times["dims"], serde_json::json!([{"lo":-1,"hi":0}]));
        assert_eq!(times["unit"], "ms");
        let expected = if adapter == Adapter::Oip { 8 } else { 4 };
        assert_eq!(times["size"], expected);
        assert_eq!(results["size"], expected);
        assert_eq!(tag(&desc, "Line.Gates[1]")["address"], "%IX8.7");
        assert_eq!(tag(&desc, "Line.Gates[2]")["address"], "%IX9.0");
        assert_eq!(tag(&desc, "Line.Codes[3].Value")["address"], "%QW10");
        if adapter == Adapter::Oip {
            assert!(times.get("address").is_none());
            assert!(results.get("address").is_none());
        } else {
            let mut line = Controller::load(&bytes, &desc).unwrap();
            let input = offset(&desc, "Line.Times");
            let output = offset(&desc, "Line.Results");
            assert_eq!(offset(&desc, "Line.Gates[1]"), input + 8);
            assert_eq!(offset(&desc, "Line.Gates[2]"), input + 9);
            assert_eq!(offset(&desc, "Line.Codes[2].Value"), output + 8);
            assert!(line.write(input + 9, &[1, 0]).is_err());
            line.write(input, &[10, 0, 0, 0, 20, 0, 0, 0, 128, 1])
                .unwrap();
            line.cycle(0, &[0]).unwrap();
            assert_eq!(
                line.memory()[output..output + 12],
                [11, 0, 0, 0, 22, 0, 0, 0, 6, 0, 9, 0]
            );
        }
    }
}

/// Flattening a structured port must not lose its direction or give it to a
/// private variable whose name starts with the same letters.
#[test]
fn structured_ports_keep_their_declared_direction() {
    let project = Project::new(
        r"
TYPE Reading : STRUCT
    Value : INT;
END_STRUCT
END_TYPE
TYPE Packet : STRUCT
    Sensor : Reading;
    Valid : BOOL;
END_STRUCT
END_TYPE
PROGRAM CopyPacket
VAR_INPUT Request : Packet; END_VAR
VAR_OUTPUT Reply : Packet; END_VAR
VAR RequestLocal : Packet; END_VAR
Reply.Sensor.Value := Request.Sensor.Value + 1;
Reply.Valid := Request.Valid;
END_PROGRAM
CONFIGURATION Cell
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Line WITH Tick : CopyPacket;
END_CONFIGURATION",
    );
    for adapter in [Adapter::Portable, Adapter::Oip] {
        let (bytes, desc) = artifacts(&project.build(adapter));
        for field in ["Sensor.Value", "Valid"] {
            assert_eq!(tag(&desc, &format!("Line.Request.{field}"))["dir"], "in");
            assert_eq!(tag(&desc, &format!("Line.Reply.{field}"))["dir"], "out");
            assert!(tag(&desc, &format!("Line.RequestLocal.{field}"))
                .get("dir")
                .is_none());
        }
        if adapter == Adapter::Portable {
            let mut line = Controller::load(&bytes, &desc).unwrap();
            let input = offset(&desc, "Line.Request.Sensor.Value");
            let output = offset(&desc, "Line.Reply.Sensor.Value");
            line.write(input, &300_i16.to_le_bytes()).unwrap();
            line.write(offset(&desc, "Line.Request.Valid"), &[1])
                .unwrap();
            assert!(line.write(output, &[0]).is_err());
            assert!(line
                .write(offset(&desc, "Line.RequestLocal.Valid"), &[0])
                .is_err());
            line.cycle(0, &[0]).unwrap();
            assert_eq!(line.memory()[output..output + 2], 301_i16.to_le_bytes());
            assert_eq!(line.memory()[offset(&desc, "Line.Reply.Valid")], 1);
        }
    }
}

/// Public outputs must survive a fault in a later task, even without an AT address.
#[test]
fn unlocated_outputs_commit_only_after_every_task_succeeds() {
    let project = Project::new(
        r"
PROGRAM Counter
VAR_OUTPUT Total : INT := 5; END_VAR
Total := Total + 1;
END_PROGRAM
PROGRAM Divide
VAR_INPUT Divisor : INT; END_VAR
VAR_OUTPUT Result : INT; END_VAR
Result := 99;
Result := 12 / Divisor;
END_PROGRAM
CONFIGURATION Cell
TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
TASK Slow(INTERVAL := T#20ms, PRIORITY := 2);
PROGRAM A WITH Fast : Counter;
PROGRAM B WITH Slow : Divide;
END_CONFIGURATION",
    );
    let (bytes, desc) = artifacts(&project.build(Adapter::Portable));
    let total = offset(&desc, "A.Total");
    let input = offset(&desc, "B.Divisor");
    let result = offset(&desc, "B.Result");
    let mut line = Controller::load(&bytes, &desc).unwrap();
    assert_eq!(line.memory()[total], 5);
    line.write(input, &3_i16.to_le_bytes()).unwrap();
    line.cycle(0, &[0, 1]).unwrap();
    assert_eq!((line.memory()[total], line.memory()[result]), (6, 4));
    line.write(input, &[0, 0]).unwrap();
    assert!(line.cycle(20_000_000, &[0, 1]).is_err());
    assert_eq!((line.memory()[total], line.memory()[result]), (6, 4));
}

/// An OIP write before the call must reach the program. A later fault must not
/// publish either the next increment or the assignment before the division.
#[test]
fn oip_samples_an_output_override_and_withholds_a_failed_scan() {
    let project = Project::new(
        r"
PROGRAM Accumulate
VAR_INPUT Divisor : INT; END_VAR
VAR_OUTPUT Total : INT := 5; Result : INT; END_VAR
Total := Total + 1;
Result := 99;
Result := 12 / Divisor;
END_PROGRAM
CONFIGURATION Cell
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM A WITH Tick : Accumulate;
END_CONFIGURATION",
    );
    let (desc, mut store, memory, task) = initialized_oip(&project);
    let total = offset(&desc, "A.Total");
    let input = offset(&desc, "A.Divisor");
    let result = offset(&desc, "A.Result");
    assert_eq!(memory.data(&store)[total], 5);
    memory
        .write(&mut store, total, &8_i16.to_le_bytes())
        .unwrap();
    memory
        .write(&mut store, input, &3_i16.to_le_bytes())
        .unwrap();
    task.call(&mut store, 0).unwrap();
    assert_eq!(
        (memory.data(&store)[total], memory.data(&store)[result]),
        (9, 4)
    );
    memory.write(&mut store, input, &[0, 0]).unwrap();
    assert!(task.call(&mut store, 0).is_err());
    assert_eq!(*store.data(), 1);
    assert_eq!(
        (memory.data(&store)[total], memory.data(&store)[result]),
        (9, 4)
    );
}

fn initialized_oip(
    project: &Project,
) -> (
    Value,
    wasmi::Store<u32>,
    wasmi::Memory,
    wasmi::TypedFunc<u32, ()>,
) {
    let (bytes, desc) = artifacts(&project.build(Adapter::Oip));
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, &bytes).unwrap();
    let mut store = wasmi::Store::new(&engine, 0_u32);
    let mut linker = wasmi::Linker::new(&engine);
    linker
        .func_wrap("oip", "now_ns", || 10_000_000_i64)
        .unwrap();
    linker
        .func_wrap(
            "oip",
            "fault",
            |mut caller: wasmi::Caller<'_, u32>, code: u32, _: u32, _: u32| {
                *caller.data_mut() = code;
            },
        )
        .unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let memory = instance.get_memory(&store, "memory").unwrap();
    let task = instance
        .get_typed_func::<u32, ()>(&store, "oip_run_task")
        .unwrap();
    instance
        .get_typed_func::<(), ()>(&store, "oip_init")
        .unwrap()
        .call(&mut store, ())
        .unwrap();
    (desc, store, memory, task)
}

/// A host override must reach the assignment, including a bit in a shared byte.
/// An untouched output must keep its precision across millisecond publications.
#[test]
fn oip_forced_located_outputs_participate_in_the_scan() {
    let project = Project::new(
        r"
PROGRAM Accumulate
VAR
    Total AT %QW0 : INT;
    Enabled AT %QX2.0 : BOOL;
    Other AT %QX2.1 : BOOL;
    Elapsed AT %QD4 : TIME;
    Seen AT %QX8.0 : BOOL;
END_VAR
Total := Total + 1;
Seen := Enabled AND Other;
Other := TRUE;
Elapsed := Elapsed + T#500us;
END_PROGRAM
CONFIGURATION Cell
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM A WITH Tick : Accumulate;
END_CONFIGURATION",
    );
    let (desc, mut store, memory, task) = initialized_oip(&project);
    let at = |name| offset(&desc, name);
    task.call(&mut store, 0).unwrap();
    assert_eq!(memory.data(&store)[at("A.Enabled")], 2);
    memory
        .write(&mut store, at("A.Total"), &5000_i16.to_le_bytes())
        .unwrap();
    memory.write(&mut store, at("A.Enabled"), &[3]).unwrap();
    task.call(&mut store, 0).unwrap();
    let total = at("A.Total");
    assert_eq!(
        memory.data(&store)[total..total + 2],
        5001_i16.to_le_bytes()
    );
    assert_eq!(memory.data(&store)[at("A.Seen")], 1);
    let time = at("A.Elapsed");
    assert_eq!(memory.data(&store)[time..time + 8], 1_i64.to_le_bytes());
    memory
        .write(&mut store, time, &2_160_000_000_i64.to_le_bytes())
        .unwrap();
    for _ in 0..2 {
        task.call(&mut store, 0).unwrap();
    }
    assert_eq!(
        memory.data(&store)[time..time + 8],
        2_160_000_001_i64.to_le_bytes()
    );
}

/// OIP size 4 is signed. A positive duration above i32::MAX must remain
/// positive on input, output and marker ports. Invalid writes cannot run a task.
#[test]
fn oip_wire_time_round_trips_unsigned_milliseconds() {
    let project = Project::new(
        r"
PROGRAM Durations
VAR
    Delays AT %ID0 : ARRAY[1..2] OF TIME;
    Results AT %QD0 : ARRAY[1..2] OF TIME;
    Marker AT %MD0 : TIME;
    Scans : INT;
END_VAR
Scans := Scans + 1;
Results[1] := Delays[1];
Results[2] := Delays[2];
Marker := Marker + T#1ms;
END_PROGRAM
CONFIGURATION Cell
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM A WITH Tick : Durations;
END_CONFIGURATION",
    );
    for invalid in [-1_i64, 4_294_967_296] {
        let (desc, mut store, memory, task) = initialized_oip(&project);
        for name in ["A.Delays", "A.Results", "A.Marker"] {
            assert_eq!(tag(&desc, name)["size"], 8);
            assert_eq!(tag(&desc, name)["unit"], "ms");
            assert_eq!(offset(&desc, name) % 8, 0);
        }
        let input = offset(&desc, "A.Delays");
        let output = offset(&desc, "A.Results");
        let marker = offset(&desc, "A.Marker");
        let wire = [
            2_160_000_000_i64.to_le_bytes(),
            4_294_967_295_i64.to_le_bytes(),
        ]
        .concat();
        memory.write(&mut store, input, &wire).unwrap();
        memory
            .write(&mut store, marker, &2_147_483_647_i64.to_le_bytes())
            .unwrap();
        task.call(&mut store, 0).unwrap();
        assert_eq!(memory.data(&store)[output..output + 16], wire);
        assert_eq!(
            memory.data(&store)[marker..marker + 8],
            2_147_483_648_i64.to_le_bytes()
        );
        memory
            .write(&mut store, input, &invalid.to_le_bytes())
            .unwrap();
        assert!(task.call(&mut store, 0).is_err());
        assert_eq!(*store.data(), 1003);
        assert_eq!(memory.data(&store)[offset(&desc, "A.Scans")], 1);
        assert_eq!(memory.data(&store)[output..output + 16], wire);
    }
}

/// A separate widened cell for each reader would let the last reader erase the first write.
#[test]
fn oip_aliased_time_inputs_share_one_public_cell() {
    let project = Project::new(
        r"
PROGRAM DelayReader
VAR
    Delay AT %ID0 : TIME;
    Seen : TIME;
END_VAR
Seen := Delay;
END_PROGRAM
CONFIGURATION Plant
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM A WITH Tick : DelayReader;
PROGRAM B WITH Tick : DelayReader;
END_CONFIGURATION",
    );
    let (desc, mut store, memory, task) = initialized_oip(&project);
    for (name, ms) in [("A.Delay", 5000_i64), ("B.Delay", 1000)] {
        assert_eq!(tag(&desc, name)["dir"], "in");
        memory
            .write(&mut store, offset(&desc, name), &ms.to_le_bytes())
            .unwrap();
        task.call(&mut store, 0).unwrap();
        for reader in ["A.Seen", "B.Seen"] {
            let at = offset(&desc, reader);
            assert_eq!(
                memory.data(&store)[at..at + 8],
                (ms * 1_000_000).to_le_bytes()
            );
        }
    }
    assert_eq!(offset(&desc, "A.Delay"), offset(&desc, "B.Delay"));
    let variables = desc["variables"].as_array().unwrap();
    assert_eq!(
        variables.iter().filter(|v| v["address"] == "%ID0").count(),
        1
    );
}

/// A write through a raw input name must reach the TIME reader and its widened OIP cell.
#[test]
fn oip_raw_input_write_survives_a_time_alias() {
    let project = Project::new(
        r"
PROGRAM ReadWire
VAR
    Delay AT %ID0 : TIME;
    Raw AT %ID0 : DWORD;
    Seen : TIME;
END_VAR
Seen := Delay;
END_PROGRAM
CONFIGURATION Plant
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM A WITH Tick : ReadWire;
END_CONFIGURATION",
    );
    let (desc, mut store, memory, task) = initialized_oip(&project);
    let raw = offset(&desc, "A.Raw");
    let delay = offset(&desc, "A.Delay");
    let seen = offset(&desc, "A.Seen");
    for ms in [5000_u32, 0, u32::MAX] {
        memory.write(&mut store, raw, &ms.to_le_bytes()).unwrap();
        task.call(&mut store, 0).unwrap();
        assert_eq!(
            memory.data(&store)[delay..delay + 8],
            i64::from(ms).to_le_bytes()
        );
        assert_eq!(
            memory.data(&store)[seen..seen + 8],
            (i64::from(ms) * 1_000_000).to_le_bytes()
        );
    }
}

/// A part must be able to drive a declared program input even when it has no direct address.
/// A normal local must not become an output just because it has a public name.
#[test]
fn program_directions_follow_the_declaration_for_every_instance() {
    let project = Project::new(
        r"
PROGRAM Drive
VAR_INPUT Start, Stop : BOOL; END_VAR
VAR_OUTPUT Run : BOOL; END_VAR
VAR previous : BOOL; Delay : TON; END_VAR
previous := Run;
Delay(IN := Start, PT := T#100ms);
Run := Start AND NOT Stop;
END_PROGRAM
CONFIGURATION Cell
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM Left WITH Tick : Drive;
PROGRAM Right WITH Tick : Drive;
END_CONFIGURATION",
    );
    let build = project.build(Adapter::Oip);
    let (_, manifest) = artifacts(&build);
    let map: Value = serde_json::from_slice(&fs::read(build.source_map.path).unwrap()).unwrap();
    assert_eq!(
        map["instances"],
        serde_json::json!([{"name":"Left","program":"Drive"},{"name":"Right","program":"Drive"}])
    );
    for instance in ["Left", "Right"] {
        assert_eq!(tag(&manifest, &format!("{instance}.Start"))["dir"], "in");
        assert_eq!(tag(&manifest, &format!("{instance}.Stop"))["dir"], "in");
        assert_eq!(tag(&manifest, &format!("{instance}.Run"))["dir"], "out");
        for name in ["previous", "Delay.IN", "Delay.Q"] {
            assert!(tag(&manifest, &format!("{instance}.{name}"))
                .get("dir")
                .is_none());
        }
    }
    let (module, mut portable) = artifacts(&project.build(Adapter::Portable));
    let mut line = Controller::load(&module, &portable).unwrap();
    let start = offset(&portable, "Left.Start");
    let run = offset(&portable, "Left.Run");
    for (address, value) in [
        (0, &[1][..]),
        (start, &[]),
        (start, &[1, 1]),
        (run, &[1]),
        (usize::MAX, &[1]),
        (offset(&portable, "Left.previous"), &[1]),
        (offset(&portable, "Left.Delay.IN"), &[1]),
    ] {
        assert!(line.write(address, value).is_err());
    }
    line.write(start, &[1]).unwrap();
    line.cycle(0, &[0]).unwrap();
    assert_eq!(line.memory()[run], 1);
    assert_eq!(line.memory()[offset(&portable, "Right.Run")], 0);
    portable["variables"][0]["at"] = 0.into();
    assert!(Controller::load(&module, &portable).is_err());
}

impl Project {
    fn new(source: &str) -> Self {
        let path = trust_test_support::unique_temp_path("wasm-controller");
        fs::create_dir_all(path.join("src")).unwrap();
        fs::write(path.join("src/Main.st"), source).unwrap();
        Self(path)
    }

    fn conveyor() -> Self {
        let project = Self::new(include_str!("../../../examples/conveyor/src/Main.st"));
        fs::write(
            project.0.join("src/Configuration.st"),
            include_str!("../../../examples/conveyor/src/Configuration.st"),
        )
        .unwrap();
        project
    }

    fn build(&self, adapter: Adapter) -> WasmBuildReport {
        build_wasm(&self.0, &[], &Toolchain::find().unwrap(), adapter, false).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn artifacts(build: &WasmBuildReport) -> (Vec<u8>, Value) {
    let bytes = fs::read(&build.module.path).unwrap();
    let manifest = serde_json::from_slice(&fs::read(&build.description.path).unwrap()).unwrap();
    (bytes, manifest)
}

fn tag<'a>(manifest: &'a Value, name: &str) -> &'a Value {
    manifest["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == name)
        .unwrap_or_else(|| panic!("missing {name} in {manifest}"))
}

fn offset(manifest: &Value, name: &str) -> usize {
    usize::try_from(tag(manifest, name)["at"].as_u64().unwrap()).unwrap()
}

/// A body call without I/O sampling or publication cannot stop the moving belt.
/// At scan 20 speed reaches 100. Scan 21 increments the count and resets speed.
#[test]
fn conveyor_round_trip_samples_the_stop_bit_and_commits_the_typed_outputs() {
    let project = Project::conveyor();
    fs::write(project.0.join("program.tpi"), b"native").unwrap();
    let build = project.build(Adapter::Portable);
    let (bytes, manifest) = artifacts(&build);
    assert_eq!(manifest["tasks"][0]["intervalNs"], 50_000_000);
    assert_eq!(tag(&manifest, "P1.e_stop")["address"], "%IX0.0");
    assert_eq!(tag(&manifest, "P1.running")["bit"], 0);
    let stop = offset(&manifest, "P1.e_stop");
    let running = offset(&manifest, "P1.running");
    let speed = offset(&manifest, "P1.conveyor_speed");
    let count = offset(&manifest, "P1.part_count");
    let mut belt = Controller::load(&bytes, &manifest).unwrap();
    let idle = Controller::load(&bytes, &manifest).unwrap();
    for index in 0..21 {
        belt.cycle(index * 50_000_000, &[0]).unwrap();
        let wanted = if index == 20 { 0 } else { (index + 1) * 5 };
        assert_eq!(belt.memory()[speed], u8::try_from(wanted).unwrap());
        assert_eq!(belt.memory()[running] & 1, 1);
        assert_eq!(belt.memory()[count], u8::from(index == 20));
    }
    assert_eq!(idle.memory()[count], 0);
    belt.cycle(1_050_000_000, &[0]).unwrap();
    assert_eq!(belt.memory()[speed], 5);
    belt.write(stop, &[1]).unwrap();
    belt.cycle(1_100_000_000, &[0]).unwrap();
    assert_eq!(belt.memory()[speed..speed + 2], [0, 0]);
    assert_eq!(belt.memory()[running] & 1, 0);
    assert_eq!(belt.memory()[count], 1);
    assert_eq!(fs::read(project.0.join("program.tpi")).unwrap(), b"native");
    assert!(!project.0.join("deployment-record.bin").exists());
    let rebuilt = Project::conveyor().build(Adapter::Portable);
    assert_eq!(build.generation, rebuilt.generation);
}

/// Two requests at zero must run twice. No task is due inside the controller.
/// An invalid index or backwards clock must not run even the first task in the request.
#[test]
fn selected_tasks_run_exactly_once_per_call_in_host_order() {
    let project = Project::new(
        r"
PROGRAM Count
VAR n : INT := 17; END_VAR
n := n + 1;
END_PROGRAM
CONFIGURATION Cell
TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
TASK Slow(INTERVAL := T#20ms, PRIORITY := 2);
PROGRAM A WITH Fast : Count;
PROGRAM B WITH Slow : Count;
END_CONFIGURATION",
    );
    let (bytes, mut description) = artifacts(&project.build(Adapter::Portable));
    let mut controller = Controller::load(&bytes, &description).unwrap();
    let a = offset(&description, "A.n");
    let b = offset(&description, "B.n");
    controller.cycle(0, &[1, 1]).unwrap();
    assert_eq!((controller.memory()[a], controller.memory()[b]), (17, 19));
    controller.cycle(100_000_000, &[0]).unwrap();
    assert!(controller.cycle(110_000_000, &[0, 2]).is_err());
    assert!(controller.cycle(99_000_000, &[1]).is_err());
    controller.cycle(100_000_000, &[1]).unwrap();
    assert_eq!((controller.memory()[a], controller.memory()[b]), (18, 20));
    description["module"] = Value::from("mismatched");
    assert!(Controller::load(&bytes, &description).is_err());
}

/// A later fault must not publish the earlier assignment or allow the next scan to run.
#[test]
fn a_fault_latches_and_preserves_the_last_successful_output() {
    let project = Project::new(
        r"
PROGRAM Divide
VAR
    divisor AT %IW0 : INT;
    result AT %QW0 : INT;
END_VAR
result := 9;
result := 12 / divisor;
END_PROGRAM
CONFIGURATION Cell
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM A WITH Tick : Divide;
END_CONFIGURATION",
    );
    let (bytes, desc) = artifacts(&project.build(Adapter::Portable));
    let mut controller = Controller::load(&bytes, &desc).unwrap();
    let input = offset(&desc, "A.divisor");
    let output = offset(&desc, "A.result");
    controller.write(input, &[2, 0]).unwrap();
    controller.cycle(0, &[0]).unwrap();
    assert_eq!(controller.memory()[output], 6);
    controller.write(input, &[0, 0]).unwrap();
    let error = controller.cycle(10_000_000, &[0]).unwrap_err().to_string();
    assert!(
        error.contains("truST fault 1, task 0, entry 0, statement 1"),
        "{error}"
    );
    assert_eq!(controller.memory()[output], 6);
    assert!(controller.cycle(20_000_000, &[0]).is_err());
    assert!(controller.write(input, &[2, 0]).is_err());
    let mut restarted = Controller::load(&bytes, &desc).unwrap();
    assert_eq!(restarted.memory()[output], 0);
    restarted.write(input, &[3, 0]).unwrap();
    restarted.cycle(0, &[0]).unwrap();
    assert_eq!(restarted.memory()[output], 4);
}

/// Repeated calls at one instant are separate scans. Modulo by zero is truST fault 2,
/// which must never be reported as OIP fault 2 (an array subscript).
#[test]
fn oip_calls_execute_once_and_translate_the_fault_before_publication() {
    let source = r"
PROGRAM Arithmetic
VAR
    operand AT %IW0 : INT;
    count AT %QW0 : INT;
    result AT %QW2 : INT;
    data : ARRAY[1..2] OF INT := [11, 12];
END_VAR
count := count + 1;
IF operand = 0 THEN
    result := 12 / operand;
ELSIF operand = -1 THEN
    result := 12 MOD (operand + 1);
ELSE
    result := data[operand];
END_IF;
END_PROGRAM
CONFIGURATION Cell
TASK Tick(INTERVAL := T#10ms, PRIORITY := 1);
PROGRAM A WITH Tick : Arithmetic;
END_CONFIGURATION";
    let (bytes, desc) = artifacts(&Project::new(source).build(Adapter::Oip));
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, &bytes).unwrap();
    let mut linker = wasmi::Linker::new(&engine);
    linker.func_wrap("oip", "now_ns", || 10_000_000i64).unwrap();
    linker
        .func_wrap(
            "oip",
            "fault",
            |mut caller: wasmi::Caller<'_, u32>, code: u32, _: u32, _: u32| {
                *caller.data_mut() = code;
            },
        )
        .unwrap();
    for (bad_input, expected) in [(0i16, 1), (-1, 1002), (3, 2)] {
        let mut store = wasmi::Store::new(&engine, 0);
        let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
        let memory = instance.get_memory(&store, "memory").unwrap();
        let init = instance
            .get_typed_func::<(), ()>(&store, "oip_init")
            .unwrap();
        let task = instance
            .get_typed_func::<u32, ()>(&store, "oip_run_task")
            .unwrap();
        init.call(&mut store, ()).unwrap();
        let input = offset(&desc, "A.operand");
        memory.write(&mut store, input, &[2, 0]).unwrap();
        let count = offset(&desc, "A.count");
        let result = offset(&desc, "A.result");
        for scan in 1..=2 {
            task.call(&mut store, 0).unwrap();
            assert_eq!(memory.data(&store)[count], scan);
            assert_eq!(memory.data(&store)[result], 12);
        }
        memory
            .write(&mut store, input, &bad_input.to_le_bytes())
            .unwrap();
        assert!(task.call(&mut store, 0).is_err());
        assert_eq!(*store.data(), expected);
        assert_eq!(memory.data(&store)[count], 2);
        assert_eq!(memory.data(&store)[result], 12);
    }
}

/// Catch an OIP pair that was linked for the portable host or names another generation's bytes.
#[test]
fn oip_pair_uses_its_own_exports_and_describes_the_linked_cells() {
    use sha2::{Digest, Sha256};
    let project = Project::conveyor();
    let portable = project.build(Adapter::Portable);
    let oip = project.build(Adapter::Oip);
    assert_ne!(portable.directory, oip.directory);
    assert!(portable.module.path.is_file());
    let (module, manifest) = artifacts(&oip);
    assert_eq!(manifest["oip"], 1);
    assert_eq!(manifest["module"], hex::encode(Sha256::digest(&module)));
    assert_eq!(manifest["tasks"][0]["programs"][0], "P1");
    assert_eq!(tag(&manifest, "P1.conveyor_speed")["type"], "INT");
    assert_eq!(tag(&manifest, "P1.e_stop")["dir"], "in");
    assert!(oip.warnings.iter().any(|w| w.contains("time zero")));
    let engine = wasmi::Engine::default();
    let compiled = wasmi::Module::new(&engine, &module).unwrap();
    let mut exports: Vec<_> = compiled
        .exports()
        .map(|item| item.name().to_owned())
        .collect();
    exports.sort();
    assert_eq!(
        exports,
        [
            "memory",
            "oip_init",
            "oip_interface",
            "oip_run_task",
            "trust_data"
        ]
    );
}
