//! Constants: a write to a constant refuses the build, and constant parameters reach a call.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::TestHarness;
use trust_runtime::value::{ArrayValue, Value};

#[test]
fn iec_6_5_4() {
    let source = r#"
PROGRAM Main
VAR CONSTANT
    c : INT := 1;
END_VAR
c := 2;
END_PROGRAM
"#;

    let err = TestHarness::from_source(source)
        .err()
        .expect("expected constant modification error");
    let _ = err;
}

#[test]
fn parameter_constant_runtime_call_end_to_end() {
    let source = r#"
FUNCTION_BLOCK Worker
    VAR_INPUT CONSTANT
        A : INT;
    END_VAR
    VAR_IN_OUT CONSTANT
        B : ARRAY[0..2] OF INT;
    END_VAR
    VAR_OUTPUT
        C : INT;
    END_VAR
    VAR_TEMP CONSTANT
        T : INT := INT#7;
    END_VAR
    C := A + B[0] + T;
END_FUNCTION_BLOCK

PROGRAM Main
    VAR
        fb : Worker;
        arr : ARRAY[0..2] OF INT;
        out_c : INT;
    END_VAR
    arr[0] := INT#5;
    arr[1] := INT#6;
    arr[2] := INT#7;
    fb(A := INT#3, B := arr, C => out_c);
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).expect("compile runtime");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime execution failed: {:?}",
        cycle.errors
    );
    harness.assert_eq("out_c", 15i16);
    harness.assert_eq(
        "arr",
        Value::Array(Box::new(
            ArrayValue::from_untyped_parts(
                vec![5i16.into(), 6i16.into(), 7i16.into()],
                vec![(0, 2)],
            )
            .expect("valid expected array"),
        )),
    );
}

/// The structure `Range` of the tests below, whose members declare their initial values, a type
/// `Band` that names it, a union `Bits`, and the global constants that name `Range`: one with a
/// member left out, and one that names the first.
const RANGE_AND_GLOBALS: &str = r#"
TYPE
    Range : STRUCT
        Low : LREAL := 0.5;
        High : LREAL := 10.0;
    END_STRUCT;
    Band : Range;
    Bits : UNION
        w : WORD;
        b : BYTE;
    END_UNION;
END_TYPE

VAR_GLOBAL CONSTANT
    Default : Range := (High := 5.0);
    Fallback : Range := Default;
END_VAR
"#;

/// IEC 61131-3 §6.5.2.1 (Figure 7: `CONSTANT`, a variable that cannot be modified) and §6.5.4
/// put no type restriction on a constant, Table 14 feature 4 declares and initializes one, a
/// structure is initialized by its members' values (§6.4.4.6, Table 11), and a constant
/// expression yields one value "which may be multi-valued" (§6.6.1.2.4). Specification 03 §3:
/// a constant whose type holds members is read-only storage that starts at its declared initial
/// value, a member that the value leaves out at the member's own. Each kind of declaration that
/// holds constants is covered: a program's, a function block's, a function's and a class's
/// `VAR CONSTANT`, a global constant, an array of structures, a type that names the structure, a
/// union, and initial values that name a
/// structure constant: a global one, and the program's or block's own, which specification 44
/// §6.7 works out first in declaration order. Expected values from the declarations:
/// 9.0 - 1.0 = 8.0; `Default.Low` is left out, so 0.5, and `Default.High` 5.0; `Steps[2]` gives
/// only `High`, so 0.5 and 4.0; `Fallback` and `Copy` are `Default`, so 5.0; `Local` and `start`
/// are `Limits`, so 9.0 and 1.0; `Wide` gives only `Low`, so -2.0 and 10.0; `Mask.w` is 16#1234,
/// 4660; 3.5 - 1.0 = 2.5; 6.0 - 2.0 = 4.0, and `Twin` is `S`, so 2.0; and `G.High` is left out,
/// so 10.0. Catches a structure constant that the build refuses as no
/// compile-time constant (checklist G671), a member that the initial value leaves out started at
/// zero, a constant that does not start at the value it names, and an initial value that cannot
/// name its own program's or block's structure constant.
#[test]
fn a_constant_of_a_structure_type_starts_at_its_initial_value() {
    let program = r#"
FUNCTION Width : LREAL
VAR CONSTANT
    W : Range := (Low := 1.0, High := 3.5);
END_VAR
Width := W.High - W.Low;
END_FUNCTION

FUNCTION_BLOCK Scaler
VAR CONSTANT
    S : Range := (Low := 2.0, High := 6.0);
END_VAR
VAR CONSTANT
    Twin : Range := S;
END_VAR
VAR_OUTPUT
    span : LREAL;
    twin_low : LREAL;
END_VAR
span := S.High - S.Low;
twin_low := Twin.Low;
END_FUNCTION_BLOCK

CLASS Gauge
VAR CONSTANT
    G : Range := (Low := -1.0);
END_VAR
METHOD PUBLIC Top : LREAL
Top := G.High;
END_METHOD
END_CLASS

PROGRAM Main
VAR CONSTANT
    Limits : Range := (Low := 1.0, High := 9.0);
    Steps : ARRAY[1..2] OF Range := [(Low := 1.0, High := 2.0), (High := 4.0)];
    Copy : Range := Default;
    Local : Range := Limits;
    Wide : Band := (Low := -2.0);
    Mask : Bits := (w := 16#1234);
END_VAR
VAR
    start : Range := Limits;
    scaler : Scaler;
    gauge : Gauge;
    span : LREAL;
    default_low : LREAL;
    default_high : LREAL;
    step_low : LREAL;
    step_high : LREAL;
    fallback_high : LREAL;
    copy_high : LREAL;
    local_high : LREAL;
    start_low : LREAL;
    wide_low : LREAL;
    wide_high : LREAL;
    mask_word : WORD;
    function_span : LREAL;
    scaled : LREAL;
    twin_low : LREAL;
    top : LREAL;
END_VAR
span := Limits.High - Limits.Low;
default_low := Default.Low;
default_high := Default.High;
step_low := Steps[2].Low;
step_high := Steps[2].High;
fallback_high := Fallback.High;
copy_high := Copy.High;
local_high := Local.High;
start_low := start.Low;
wide_low := Wide.Low;
wide_high := Wide.High;
mask_word := Mask.w;
function_span := Width();
scaler();
scaled := scaler.span;
twin_low := scaler.twin_low;
top := gauge.Top();
END_PROGRAM
"#;

    let mut harness =
        TestHarness::from_sources(&[RANGE_AND_GLOBALS, program]).expect("compile runtime");
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "runtime execution failed: {:?}",
        cycle.errors
    );
    for (name, expected) in [
        ("span", 8.0),
        ("default_low", 0.5),
        ("default_high", 5.0),
        ("step_low", 0.5),
        ("step_high", 4.0),
        ("fallback_high", 5.0),
        ("copy_high", 5.0),
        ("local_high", 9.0),
        ("start_low", 1.0),
        ("wide_low", -2.0),
        ("wide_high", 10.0),
        ("function_span", 2.5),
        ("scaled", 4.0),
        ("twin_low", 2.0),
        ("top", 10.0),
    ] {
        harness.assert_eq(name, Value::LReal(expected));
    }
    harness.assert_eq("mask_word", Value::Word(0x1234));
}

/// Specification 03 §3: the build refuses an assignment to a constant (IEC §6.5.2.1, Figure 7),
/// a member of a structure constant included. Catches a structure constant that the build takes
/// as a variable once it no longer needs a value at compile time.
#[test]
fn a_write_to_a_member_of_a_structure_constant_refuses_the_build() {
    let program = r#"
PROGRAM Main
VAR CONSTANT
    Limits : Range := (Low := 1.0, High := 9.0);
END_VAR
Limits.High := 2.0;
END_PROGRAM
"#;

    let error = TestHarness::from_sources(&[RANGE_AND_GLOBALS, program])
        .err()
        .expect("a write to a constant's member refuses the build");
    assert!(
        error.to_string().to_lowercase().contains("constant"),
        "{error}"
    );
}
