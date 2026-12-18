// Specification 44 §13.3 and specification 11 §6.9.2 (the CODESYS toolkit's B17): the scan's sample
// copies a variable bound to an input or a marker address in from that address before the tasks
// run, so a write or a force of the variable is also written where the sample reads it, and the
// program reads the value the write or the force gave it.

const LOCATED_SOURCE: &str = r#"
PROGRAM Main
VAR
    Level AT %IW0 : INT;
    LevelSeen : INT;
    Ready AT %IX2.1 : BOOL;
    ReadySeen : BOOL;
    Delay AT %ID8 : TIME;
    Count AT %MW4 : INT;
    CountSeen : INT;
END_VAR
LevelSeen := Level;
ReadySeen := Ready;
CountSeen := Count;
END_PROGRAM
"#;

fn located_fixture() -> (ControlState, crate::CompiledRuntime) {
    let state = control_test_state(LOCATED_SOURCE);
    let mut runtime = TestHarness::from_source(LOCATED_SOURCE)
        .expect("the located fixture compiles")
        .into_runtime();
    runtime.set_debug_control(state.debug.clone());
    (state, runtime)
}

const OUTPUT_SOURCE: &str = r#"
PROGRAM Main
VAR
    Demand : INT;
    Running AT %QX0.1 : BOOL;
    Speed AT %QW2 : INT;
END_VAR
Running := Demand > 0;
Speed := Demand * 2;
END_PROGRAM
"#;

fn output_fixture() -> (ControlState, crate::CompiledRuntime) {
    let state = control_test_state(OUTPUT_SOURCE);
    let mut runtime = TestHarness::from_source(OUTPUT_SOURCE)
        .expect("the output fixture compiles")
        .into_runtime();
    runtime.set_debug_control(state.debug.clone());
    (state, runtime)
}

fn located_request(state: &ControlState, request: serde_json::Value) {
    let response = handle_request_value(request.clone(), state, None);
    assert!(response.ok, "{request} is accepted: {:?}", response.error);
}

fn located_value(runtime: &crate::CompiledRuntime, name: &str) -> crate::value::Value {
    runtime.read_variable(name).expect("the variable reads")
}

fn located_image(runtime: &crate::CompiledRuntime, address: &str) -> crate::value::Value {
    let address = crate::io::IoAddress::parse(address).expect("the address parses");
    runtime.read_io(&address).expect("the process image reads")
}

/// The write_rejected events raised since the previous call.
fn located_rejections(state: &ControlState) -> usize {
    state
        .debug
        .drain_runtime_events()
        .iter()
        .filter(|event| matches!(event, crate::debug::RuntimeEvent::WriteRejected { .. }))
        .count()
}

/// Worked by hand: the input written 5 reads 5 in the program; forced to 9, the program reads 9,
/// and still 9 after the input is written 6; released, it reads the next input, 7. Catches the force
/// that the sample replaced with the input before the program ran (the toolkit's forced input: its
/// program read the input while `var.force` answered `forced`), and a force kept after its release.
#[test]
fn a_forced_variable_bound_to_an_input_is_what_the_program_reads_until_released() {
    use crate::value::Value;
    let (state, mut runtime) = located_fixture();
    let io_write = |id: u64, value: &str| {
        json!({"id": id, "type": "io.write", "params": {"address": "%IW0", "value": value}})
    };
    located_request(&state, io_write(1, "5"));
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(located_value(&runtime, "Main.LevelSeen"), Value::Int(5));

    located_request(
        &state,
        json!({"id": 2, "type": "var.force", "params": {"target": "global:Main.Level", "value": "9"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_value(&runtime, "Main.LevelSeen"),
        Value::Int(9),
        "the program reads the forced value"
    );
    assert_eq!(located_value(&runtime, "Main.Level"), Value::Int(9));

    located_request(&state, io_write(3, "6"));
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_value(&runtime, "Main.LevelSeen"),
        Value::Int(9),
        "the force holds over a new input"
    );

    located_request(
        &state,
        json!({"id": 4, "type": "var.unforce", "params": {"target": "global:Main.Level"}}),
    );
    located_request(&state, io_write(5, "7"));
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_value(&runtime, "Main.LevelSeen"),
        Value::Int(7),
        "released, the program reads the input"
    );
    assert_eq!(located_rejections(&state), 0);
    assert!(!runtime.faulted());
}

/// Worked by hand: `Ready AT %IX2.1` forced TRUE is read TRUE by the program, and the input byte
/// `%IB2` holds bit 1 alone, 2. Catches a bit written as a whole byte or at another bit, and the
/// forced value that the sample replaced (main: FALSE).
#[test]
fn a_forced_bit_input_is_written_at_its_bit() {
    use crate::value::Value;
    let (state, mut runtime) = located_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Ready", "value": "TRUE"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(located_value(&runtime, "Main.ReadySeen"), Value::Bool(true));
    assert_eq!(located_image(&runtime, "%IB2"), Value::Byte(2));
    assert!(!runtime.faulted());
}

/// Specification 11 (an accepted `set`) and 44 §13.3: a write of a variable bound to a marker
/// address is written at the address too, so the marker keeps it from scan to scan; an input keeps
/// it until a driver's next input read, and this runtime has no driver. Worked by hand: `Count`
/// written 4 and `Level` written 3 read 4 and 3 in the program in this scan and the next, and
/// `%MW4` holds 4. Catches the write that the sample replaced with the address's old value before
/// the program ran (main: 0 for both).
#[test]
fn a_written_variable_bound_to_a_marker_or_an_undriven_input_keeps_its_value() {
    use crate::value::Value;
    let (state, mut runtime) = located_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "set", "params": {"target": "global:Main.Count", "value": "4"}}),
    );
    located_request(
        &state,
        json!({"id": 2, "type": "set", "params": {"target": "global:Main.Level", "value": "3"}}),
    );
    for scan in 1..=2 {
        runtime.execute_cycle().expect("the scan runs");
        assert_eq!(
            located_value(&runtime, "Main.CountSeen"),
            Value::Int(4),
            "scan {scan}: the program reads the written marker"
        );
        assert_eq!(
            located_value(&runtime, "Main.LevelSeen"),
            Value::Int(3),
            "scan {scan}: the program reads the written input"
        );
    }
    assert_eq!(located_image(&runtime, "%MW4"), Value::Word(4));
    assert_eq!(located_rejections(&state), 0);
}

/// Specification 44 §13.3: a `TIME` bound in whole milliseconds (`AT %ID8`) that its address
/// cannot hold, a negative duration, is refused at the boundary with one write_rejected event, and
/// the variable takes back its address's value, 0 ms; a duration it holds, 1,500 ms, reaches the
/// variable and its address. Catches a refused write that still changed the variable, and the write
/// that the sample silently replaced (main: no event, and 0 ms after the second write).
#[test]
fn a_time_that_its_millisecond_input_cannot_hold_is_refused_and_one_it_holds_is_kept() {
    use crate::value::{Duration, Value};
    let (state, mut runtime) = located_fixture();
    let set = |id: u64, value: &str| {
        json!({"id": id, "type": "set", "params": {"target": "global:Main.Delay", "value": value}})
    };
    located_request(&state, set(1, "T#-5ms"));
    runtime.execute_cycle().expect("a refused write does not fault the scan");
    assert_eq!(located_rejections(&state), 1, "one write_rejected event");
    assert_eq!(
        located_value(&runtime, "Main.Delay"),
        Value::Time(Duration::ZERO)
    );

    located_request(&state, set(2, "T#1500ms"));
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(located_rejections(&state), 0);
    assert_eq!(
        located_value(&runtime, "Main.Delay"),
        Value::Time(Duration::from_millis(1500))
    );
    assert_eq!(located_image(&runtime, "%ID8"), Value::DWord(1500));
    assert!(!runtime.faulted());
}

/// Specification 11 §6.9.2: "a forced variable that lies at an output address reaches the output,
/// whatever the program wrote to it during the scan". `Running`, at `%QX0.1`, takes `Demand > 0`
/// (`FALSE`) and `Speed`, at `%QW2`, takes `Demand * 2` (0) in every scan. Worked by hand: forced
/// `TRUE` and 9, both read so after a scan, and the output image holds bit 1 alone in `%QB0`, 2, and
/// 9 in `%QW2`; released, the next scan leaves the program's `FALSE` and 0 at both. Catches an output
/// image published before the last force, which the drivers would get with the program's values
/// while the variables read the forced ones.
#[test]
fn a_forced_variable_at_an_output_reaches_the_output_whatever_the_program_wrote() {
    use crate::value::Value;
    let (state, mut runtime) = output_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Running", "value": "TRUE"}}),
    );
    located_request(
        &state,
        json!({"id": 2, "type": "var.force", "params": {"target": "global:Main.Speed", "value": "9"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(located_value(&runtime, "Main.Running"), Value::Bool(true));
    assert_eq!(located_value(&runtime, "Main.Speed"), Value::Int(9));
    assert_eq!(
        located_image(&runtime, "%QB0"),
        Value::Byte(2),
        "the forced bit reaches its output"
    );
    assert_eq!(
        located_image(&runtime, "%QW2"),
        Value::Word(9),
        "the forced word reaches its output"
    );

    located_request(
        &state,
        json!({"id": 3, "type": "var.unforce", "params": {"target": "global:Main.Running"}}),
    );
    located_request(
        &state,
        json!({"id": 4, "type": "var.unforce", "params": {"target": "global:Main.Speed"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(located_image(&runtime, "%QB0"), Value::Byte(0));
    assert_eq!(located_image(&runtime, "%QW2"), Value::Word(0));
    assert_eq!(located_rejections(&state), 0);
    assert!(!runtime.faulted());
}

/// Specification 44 §13.3: after the scan the variable forces write a forced variable bound to an
/// output out to that output, and the forces of the output addresses come after them and hold over
/// it. Worked by hand: `Speed AT %QW2` forced 9 (bits 0 and 3) and `%QX2.0` forced FALSE while the
/// program writes 0: the forced 9 reaches `%QW2` and the address force then clears its bit 0, so
/// the output image holds 8; the address released, the next scan gives it the variable's 9.
/// Catches the address forces applied before the variable's (9, the variable's alone), and a
/// variable force that never reaches the output (main: the program's 0 with bit 0 cleared, 0).
#[test]
fn a_force_of_an_output_address_holds_over_the_forced_variable_bound_there() {
    use crate::value::Value;
    let (state, mut runtime) = output_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Speed", "value": "9"}}),
    );
    located_request(
        &state,
        json!({"id": 2, "type": "io.force", "params": {"address": "%QX2.0", "value": "FALSE"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_image(&runtime, "%QW2"),
        Value::Word(8),
        "the forced variable reaches its output, and the address force holds over its bit"
    );

    located_request(
        &state,
        json!({"id": 3, "type": "io.unforce", "params": {"address": "%QX2.0"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_image(&runtime, "%QW2"),
        Value::Word(9),
        "released, the forced variable reaches its whole output"
    );
    assert_eq!(located_rejections(&state), 0);
    assert!(!runtime.faulted());
}

const OVERLAP_SOURCE: &str = r#"
TYPE Halves : STRUCT OVERLAP
    whole AT %B0 : WORD;
    bytes AT %B0 : ARRAY[0..1] OF BYTE;
END_STRUCT
END_TYPE

TYPE Flags : STRUCT OVERLAP
    raw AT %B0 : BYTE;
    flag AT %X0.0 : BOOL;
END_STRUCT
END_TYPE

PROGRAM Main
VAR
    Demand : WORD;
    Fed AT %IB4 : Halves;
    FedSeen : WORD;
    Packed AT %QB4 : Halves;
    Lamp AT %QB6 : Flags;
    Keep AT %QX6.1 : BOOL;
END_VAR
FedSeen := Fed.whole;
Packed.whole := Demand;
Lamp.raw := 0;
Keep := TRUE;
END_PROGRAM
"#;

fn overlap_fixture() -> (ControlState, crate::CompiledRuntime) {
    let state = control_test_state(OVERLAP_SOURCE);
    let mut runtime = TestHarness::from_source(OVERLAP_SOURCE)
        .expect("the overlap fixture compiles")
        .into_runtime();
    runtime.set_debug_control(state.debug.clone());
    (state, runtime)
}

/// Specification 44 §13.3 and specification 11 §6.9.2: a forced member of a structure located at
/// an output reaches every byte of it. `Packed AT %QB4` is a `STRUCT OVERLAP` whose `whole` and
/// two-byte array share its backing, bound one byte at a time; the program writes `whole` 0. Worked
/// by hand: `whole` forced 4660 (16#1234) puts 16#34 at `%QB4` and 16#12 at `%QB5`, so `%QW4` reads
/// 4660. Catches a force written out to the member's first byte alone (52, 16#0034) and a force
/// that never reaches the output (main: 0).
#[test]
fn a_forced_member_of_an_overlap_at_an_output_reaches_each_of_its_bytes() {
    use crate::value::Value;
    let (state, mut runtime) = overlap_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Packed.whole", "value": "4660"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_image(&runtime, "%QW4"),
        Value::Word(4660),
        "both bytes of the forced member reach the output"
    );
    assert_eq!(located_rejections(&state), 0);
    assert!(!runtime.faulted());
}

/// Specification 44 §13.3: a forced member of a structure located at an input holds over every
/// byte of it. `Fed AT %IB4` is a `STRUCT OVERLAP` like `Packed`, bound one byte at a time, and its
/// input bytes stay 0. Worked by hand: `whole` forced 4660 (16#1234), the program reads 4660
/// through `FedSeen`. Catches a force held at the member's first byte alone, whose second byte the
/// sample replaces with the input's 0 (main: 52, 16#0034).
#[test]
fn a_forced_member_of_an_overlap_at_an_input_holds_over_each_of_its_bytes() {
    use crate::value::Value;
    let (state, mut runtime) = overlap_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Fed.whole", "value": "4660"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_value(&runtime, "Main.FedSeen"),
        Value::Word(4660),
        "the program reads both bytes of the forced member"
    );
    assert_eq!(located_rejections(&state), 0);
    assert!(!runtime.faulted());
}

/// Specification 44 §13.3: after the scan a forced variable is written out to its outputs, while
/// the input image keeps what the inputs and their forces gave the scan. `Fed.whole` forced 4660
/// (16#1234) and `%IB5` forced 86 (16#56): after the inputs the variable force writes 16#34 and
/// 16#12, then the address force 16#56 at `%IB5`, so the program reads 16#5634 (22068); after the
/// scan `%IB5` still holds 86. Catches the variable force after the scan written out to its input
/// again, which put 16#12 (18) at `%IB5` while its force held 86.
#[test]
fn a_forced_input_address_keeps_its_value_after_the_scan_over_a_forced_variable_there() {
    use crate::value::Value;
    let (state, mut runtime) = overlap_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Fed.whole", "value": "4660"}}),
    );
    located_request(
        &state,
        json!({"id": 2, "type": "io.force", "params": {"address": "%IB5", "value": "86"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_value(&runtime, "Main.FedSeen"),
        Value::Word(22068),
        "the address force holds over the forced variable's byte"
    );
    assert_eq!(
        located_image(&runtime, "%IB5"),
        Value::Byte(86),
        "the forced input keeps its value after the scan"
    );
    assert_eq!(located_rejections(&state), 0);
    assert!(!runtime.faulted());
}

const TIME_OUTPUT_SOURCE: &str = r#"
PROGRAM Main
VAR
    Delay AT %QD8 : TIME;
    Delays AT %QD12 : ARRAY[0..1] OF TIME;
END_VAR
Delay := T#10ms;
Delays[0] := T#10ms;
Delays[1] := T#20ms;
END_PROGRAM
"#;

fn time_output_fixture() -> (ControlState, crate::CompiledRuntime) {
    let state = control_test_state(TIME_OUTPUT_SOURCE);
    let mut runtime = TestHarness::from_source(TIME_OUTPUT_SOURCE)
        .expect("the time output fixture compiles")
        .into_runtime();
    runtime.set_debug_control(state.debug.clone());
    (state, runtime)
}

/// Specification 44 §13.3: after the scan a forced `TIME` that its millisecond output cannot hold
/// is not written out to it, and the output keeps what the scan published; the force stays, and
/// the resource does not fault. `Delay AT %QD8`, which the program sets to 10 ms in every scan,
/// forced to 50 days, 4,320,000,000 ms, past `u32::MAX` (4,294,967,295): after each of two scans
/// `%QD8` holds 10 and `Delay` the forced 50 days, no force is refused and the resource does not
/// fault. Catches the force refused at its output (one rejection) and one written out that faults
/// the scan.
#[test]
fn a_forced_time_its_millisecond_output_cannot_hold_leaves_the_output_as_published() {
    use crate::value::{Duration, Value};
    let (state, mut runtime) = time_output_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Delay", "value": "T#50d"}}),
    );
    for scan in 0..2 {
        runtime.execute_cycle().expect("the scan runs");
        assert_eq!(located_image(&runtime, "%QD8"), Value::DWord(10), "scan {scan}");
        assert_eq!(
            located_value(&runtime, "Main.Delay"),
            Value::Time(Duration::from_millis(50 * 86_400_000)),
            "scan {scan}: the force stays"
        );
        assert_eq!(located_rejections(&state), 0, "scan {scan}: no force is refused");
        assert!(!runtime.faulted(), "scan {scan}");
    }
}

/// Specification 44 §13.3: after the scan each leaf of a forced variable that its output can hold
/// reaches the output, and a `TIME` that its millisecond output cannot hold leaves its output as the
/// scan published it. `Delays AT %QD12`, which the program sets to 10 ms and 20 ms, forced through
/// the Rust API to 100 ms and 50 days: `%QD12` holds 100 and `%QD16` keeps 20, no force is refused
/// and the resource does not fault. Catches the whole force refused (10 at `%QD12`, one rejection)
/// and a force that never reaches the outputs (main: 10 at `%QD12`).
#[test]
fn a_forced_array_of_times_reaches_each_output_that_can_hold_its_element() {
    use crate::value::{ArrayValue, Duration, Value};
    let (state, mut runtime) = time_output_fixture();
    let delays = ArrayValue::from_untyped_parts(
        vec![
            Value::Time(Duration::from_millis(100)),
            Value::Time(Duration::from_millis(50 * 86_400_000)),
        ],
        vec![(0, 1)],
    )
    .expect("an array of two times");
    state
        .debug
        .try_force_global("Main.Delays", Value::Array(Box::new(delays)))
        .expect("the force is queued");
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(located_image(&runtime, "%QD12"), Value::DWord(100));
    assert_eq!(located_image(&runtime, "%QD16"), Value::DWord(20));
    assert_eq!(located_rejections(&state), 0, "no force is refused");
    assert!(!runtime.faulted());
}

/// Specification 44 §13.3 and §5.8: a forced `BOOL` member of a structure located at an output, which
/// takes one bit of its byte, reaches that bit alone. `Lamp AT %QB6` is a `STRUCT OVERLAP` whose
/// `flag` takes bit 0 of the byte `raw` fills, and `Keep AT %QX6.1`, declared after it, binds bit 1
/// of the same byte; the program writes `raw` 0 and `Keep` TRUE, so its publication gives `%QB6` 2.
/// Worked by hand: `flag` forced TRUE sets bit 0 and `Keep`'s bit stays, so `%QB6` holds 3. Catches
/// the member's whole byte written out, which clears `Keep`'s bit (1), and a force that never
/// reaches the output (main: 2).
#[test]
fn a_forced_bit_member_of_an_overlap_at_an_output_leaves_the_other_bits_of_its_byte() {
    use crate::value::Value;
    let (state, mut runtime) = overlap_fixture();
    located_request(
        &state,
        json!({"id": 1, "type": "var.force", "params": {"target": "global:Main.Lamp.flag", "value": "TRUE"}}),
    );
    runtime.execute_cycle().expect("the scan runs");
    assert_eq!(
        located_image(&runtime, "%QB6"),
        Value::Byte(3),
        "the forced bit reaches the output and the other bit of the byte stays"
    );
    assert_eq!(located_rejections(&state), 0);
    assert!(!runtime.faulted());
}
