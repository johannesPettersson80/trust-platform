//! Directly represented variables named in bodies (IEC 61131-3 §6.5.5.1: "permitted in the body of
//! functions, function blocks, programs, methods"; Table 16; specification 44 §5.6). Each is the
//! variable at its address: the scan samples an input at the input sample, a marker keeps its value
//! from scan to scan, and an output is published at the output sample. Every expected value is
//! worked out by hand; the 10 ms task first runs at 10 ms (specification 10 §4.3).
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::TestHarness;
use trust_runtime::io::IoAddress;
use trust_runtime::value::{Duration, Value};

const PROGRAM: &str = r#"
FUNCTION Ready : BOOL
Ready := %IX0.5;
END_FUNCTION

FUNCTION_BLOCK Lamp
VAR_INPUT
    Lit : BOOL;
END_VAR
%QX0.3 := Lit;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Light : Lamp;
END_VAR
%QX0.2 := %IX0.1;
%QW4 := INT_TO_WORD(WORD_TO_INT(%IW2) + 1);
%MW6 := INT_TO_WORD(WORD_TO_INT(%MW6) + 1);
%QX0.4 := %IX1.2.3;
%QX0.5 := Ready();
Light(Lit := NOT %IX0.1);
END_PROGRAM

CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"#;

/// Runs one activation of the 10 ms task.
fn activate(harness: &mut TestHarness) {
    harness.advance_time(Duration::from_millis(10));
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
}

/// The value at the address `address`.
fn at(harness: &TestHarness, address: &str) -> Value {
    harness
        .get_direct_output(address)
        .unwrap_or_else(|error| panic!("{address}: {error}"))
}

/// A program, a function block and a function read and write addresses in their bodies. With
/// `%IX0.1` TRUE, `%IW2` 41, `%IX1.2.3` and `%IX0.5` TRUE, the first activation gives `%QX0.2` TRUE,
/// `%QW4` 42, `%MW6` 1, `%QX0.4` TRUE (a hierarchical input), `%QX0.5` TRUE (through the function)
/// and `%QX0.3` FALSE (the block's `NOT %IX0.1`); the second, with `%IX0.1` FALSE, `%MW6` 2 (the
/// marker kept from the scan before), `%QX0.2` FALSE and `%QX0.3` TRUE. Catches a direct variable
/// refused at build (as it was), an input not sampled, an output not published, a marker that
/// starts each scan at 0, and a bit written over its neighbours in the same byte.
#[test]
fn bodies_read_inputs_keep_markers_and_write_outputs_at_their_addresses() {
    let mut harness =
        TestHarness::from_source(PROGRAM).unwrap_or_else(|error| panic!("must compile: {error}"));
    for (address, value) in [
        ("%IX0.1", Value::Bool(true)),
        ("%IW2", Value::Word(41)),
        ("%IX1.2.3", Value::Bool(true)),
        ("%IX0.5", Value::Bool(true)),
    ] {
        harness
            .set_direct_input(address, value)
            .unwrap_or_else(|error| panic!("{address}: {error}"));
    }
    activate(&mut harness);
    assert_eq!(at(&harness, "%QX0.2"), Value::Bool(true));
    assert_eq!(at(&harness, "%QW4"), Value::Word(42));
    assert_eq!(at(&harness, "%MW6"), Value::Word(1));
    assert_eq!(at(&harness, "%QX0.4"), Value::Bool(true));
    assert_eq!(at(&harness, "%QX0.5"), Value::Bool(true));
    assert_eq!(at(&harness, "%QX0.3"), Value::Bool(false));

    harness
        .set_direct_input("%IX0.1", Value::Bool(false))
        .expect("an input address");
    activate(&mut harness);
    assert_eq!(at(&harness, "%MW6"), Value::Word(2));
    assert_eq!(at(&harness, "%QX0.2"), Value::Bool(false));
    assert_eq!(at(&harness, "%QX0.3"), Value::Bool(true));
    assert_eq!(at(&harness, "%QX0.4"), Value::Bool(true));
}

/// A write at the address of a marker or of an output is its variable's value at once and stays it until the
/// program writes the variable: the name and the address name one location (IEC 61131-3 §6.5.5.3;
/// specification 44 §13.3). Worked by hand: the program only reads the four variables, so 7 written at `%MW2`
/// and TRUE at `%QX0.1`, `%MX1.2.3` and `%QX1.2.4` are read by their names before the next scan and after it,
/// and at their addresses after it. Catches a marker whose variable keeps its old value until the scan samples
/// it, so that a link takes the old one for the current one, and a hierarchical output whose write the next
/// publication replaces.
#[test]
fn a_write_at_a_marker_or_an_output_is_its_variables_value_at_once() {
    let mut harness = TestHarness::from_source(
        "PROGRAM Main
VAR
    Level AT %MW2 : INT;
    Lamp AT %QX0.1 : BOOL;
    Mark AT %MX1.2.3 : BOOL;
    Horn AT %QX1.2.4 : BOOL;
    Seen : INT;
END_VAR
IF Lamp AND Mark AND Horn THEN
    Seen := Level;
END_IF;
END_PROGRAM
",
    )
    .unwrap_or_else(|error| panic!("must compile: {error}"));
    activate(&mut harness);
    let written = [
        ("%MW2", "Level", Value::Word(7), Value::Int(7)),
        ("%QX0.1", "Lamp", Value::Bool(true), Value::Bool(true)),
        ("%MX1.2.3", "Mark", Value::Bool(true), Value::Bool(true)),
        ("%QX1.2.4", "Horn", Value::Bool(true), Value::Bool(true)),
    ];
    for (address, name, value, read) in &written {
        let at = IoAddress::parse(address).unwrap_or_else(|error| panic!("{address}: {error}"));
        harness
            .runtime_mut()
            .write_io(&at, value.clone())
            .unwrap_or_else(|error| panic!("{address}: {error}"));
        harness.assert_eq(name, read.clone());
    }
    for _ in 0..2 {
        activate(&mut harness);
        harness.assert_eq("Seen", Value::Int(7));
        for (address, name, value, read) in &written {
            assert_eq!(at(&harness, address), *value, "{address}");
            harness.assert_eq(name, read.clone());
        }
    }
}
