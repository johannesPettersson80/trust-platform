use serde_json::json;
use trust_runtime::debug::DebugControl;
use trust_runtime::harness::TestHarness;
use trust_runtime::io::IoAddress;
use trust_runtime::value::{Duration, Value};
use trust_runtime_services::live_values::io_snapshot::IoSnapshot;

#[test]
fn iec_6_5_5_2() {
    let source = r#"
PROGRAM Main
VAR
    inp AT %IX1.2.3 : BOOL;
    out AT %QX1.2.4 : BOOL;
END_VAR
out := inp;
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    harness
        .set_direct_input("%IX1.2.3", Value::Bool(true))
        .unwrap();
    harness.cycle();

    let out = harness.get_direct_output("%QX1.2.4").unwrap();
    assert_eq!(out, Value::Bool(true));
}

/// Specification 11, "Live Values": `io.list` and `io.read` show an output at a hierarchical address by that address,
/// with its own value and its own mark. The program sets `Deep` at `%QX1.2.4` and clears `Flat` at `%QX1.4`; a force
/// then clears `Deep`. Catches reads that take the first number of the address for a byte: they would show `Deep`
/// with the bit of `Flat`, and mark neither.
#[test]
fn the_reads_show_an_output_at_a_hierarchical_address() {
    let source = r#"
PROGRAM Main
VAR
    Flat AT %QX1.4 : BOOL;
    Deep AT %QX1.2.4 : BOOL;
END_VAR
Flat := FALSE;
Deep := TRUE;
END_PROGRAM
"#;
    let mut harness = TestHarness::from_source(source).unwrap();
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    let outputs = |harness: &mut TestHarness| {
        harness.cycle();
        let reads = debug.latest_io_snapshot().expect("a scan completed");
        let reads = IoSnapshot::from(&reads).to_json();
        let rows = reads["outputs"].as_array().cloned().unwrap_or_default();
        let shown = |row: &serde_json::Value| {
            ["address", "value", "forced"].map(|member| row[member].clone())
        };
        rows.iter().map(shown).collect::<Vec<_>>()
    };

    let flat = [json!("%QX1.4"), json!("Bool(false)"), json!(false)];
    let deep = [json!("%QX1.2.4"), json!("Bool(true)"), json!(false)];
    assert_eq!(outputs(&mut harness), [flat.clone(), deep]);

    let address = IoAddress::parse("%QX1.2.4").unwrap();
    let forced = debug.try_force_io(address, Value::Bool(false));
    assert!(forced.is_ok());
    let deep = [json!("%QX1.2.4"), json!("Bool(false)"), json!(true)];
    assert_eq!(outputs(&mut harness), [flat, deep]);
}

/// Specification 44 §5.6: the variables at one hierarchical address share its place in the image, so what a tool
/// writes there reaches each of them. Worked by hand: two programs read `%MW1.2.3`, a tool writes 9 there, and both
/// have 9 in the next scan and in the one after it. Catches a place of its own for each variable: the second one
/// stays 0.
#[test]
fn a_tools_write_at_a_hierarchical_address_reaches_every_variable_there() {
    let source = r#"
PROGRAM Reads
VAR
    Read AT %MW1.2.3 : INT;
    Seen : INT;
END_VAR
Seen := Read;
END_PROGRAM
CONFIGURATION C
RESOURCE R ON PLC
    TASK Main (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Main : Reads;
    PROGRAM P2 WITH Main : Reads;
END_RESOURCE
END_CONFIGURATION
"#;
    let mut harness = TestHarness::from_source(source).unwrap();
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    debug.enqueue_io_write(IoAddress::parse("%MW1.2.3").unwrap(), Value::Word(9));
    for _ in 0..2 {
        harness.advance_time(Duration::from_millis(10));
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
        let seen = ["P1.Seen", "P2.Seen"].map(|variable| harness.runtime().read_variable(variable));
        assert_eq!(seen, [Ok(Value::Int(9)), Ok(Value::Int(9))]);
    }
}
