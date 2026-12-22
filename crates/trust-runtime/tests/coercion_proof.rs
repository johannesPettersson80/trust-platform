//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.

use trust_runtime::harness::{CompileSession, TestHarness};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::Value;

#[test]
fn function_input_parameter_widening_executes_as_runtime_target_type() {
    let source = r#"
FUNCTION UseDint : DINT
VAR_INPUT
    x : DINT;
END_VAR
UseDint := x * x;
END_FUNCTION

PROGRAM Main
VAR
    arg : INT := INT#200;
    result : DINT;
END_VAR
result := UseDint(x := arg);
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).expect("compile runtime");
    harness.cycle();
    assert_eq!(harness.get_output("result"), Some(Value::DInt(40_000)));
}

#[test]
fn function_output_parameter_widening_executes_as_runtime_target_type() {
    let source = r#"
FUNCTION_BLOCK Producer
VAR_OUTPUT
    out_value : DINT;
END_VAR
out_value := 1;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    fb : Producer;
    result : LINT;
END_VAR
fb(out_value => result);
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).expect("compile runtime");
    harness.cycle();
    assert_eq!(harness.get_output("result"), Some(Value::LInt(1)));
}

#[test]
fn assignment_widening_materializes_target_runtime_type() {
    let source = r#"
PROGRAM Main
VAR
    whole : LINT;
    real_value : LREAL;
END_VAR
whole := DINT#1;
real_value := REAL#1.5;
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).expect("compile runtime");
    harness.cycle();
    assert_eq!(harness.get_output("whole"), Some(Value::LInt(1)));
    assert_eq!(harness.get_output("real_value"), Some(Value::LReal(1.5)));
}

#[test]
fn initializer_widening_materializes_target_runtime_type() {
    let source = r#"
PROGRAM Main
VAR
    whole : LINT := DINT#1;
    real_value : LREAL := REAL#1.5;
END_VAR
END_PROGRAM
"#;

    let harness = TestHarness::from_source(source).expect("compile runtime");
    assert_eq!(harness.get_output("whole"), Some(Value::LInt(1)));
    assert_eq!(harness.get_output("real_value"), Some(Value::LReal(1.5)));
}

#[test]
fn return_value_widening_executes_as_runtime_target_type() {
    let source = r#"
FUNCTION GiveLreal : LREAL
GiveLreal := REAL#1.5;
END_FUNCTION

PROGRAM Main
VAR
    result : LREAL;
END_VAR
result := GiveLreal();
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).expect("compile runtime");
    harness.cycle();
    assert_eq!(harness.get_output("result"), Some(Value::LReal(1.5)));
}

#[test]
fn inout_narrowing_is_rejected_instead_of_silent_writeback_loss() {
    let source = r#"
FUNCTION_BLOCK Mutate
VAR_IN_OUT
    value : DINT;
END_VAR
value := value + DINT#1;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    fb : Mutate;
    small : INT := 1;
END_VAR
fb(value := small);
END_PROGRAM
"#;

    let err = CompileSession::from_source(source)
        .declarations()
        .expect_err("INT VAR_IN_OUT passed to DINT must not compile silently");
    assert!(
        err.to_string().contains("error[E205]:"),
        "expected the specified VAR_IN_OUT type rejection, got {err}"
    );
}

#[test]
fn narrowing_assignment_is_rejected_instead_of_silent_truncation() {
    let source = r#"
PROGRAM Main
VAR
    small : INT;
END_VAR
small := DINT#70000;
END_PROGRAM
"#;

    let err = CompileSession::from_source(source)
        .declarations()
        .expect_err("narrowing assignment must not compile silently");
    assert!(
        err.to_string().contains("error[E203]:"),
        "expected the specified narrowing-assignment rejection, got {err}"
    );
}

/// Runs `source` for one scan under the rules of `profile` and checks the variables of `Main`.
fn assert_after_one_scan(source: &str, profile: ConversionProfile, expected: &[(&str, Value)]) {
    let session = CompileSession::from_source(source).with_conversion_profile(profile);
    let mut harness = TestHarness::from_session(session)
        .unwrap_or_else(|error| panic!("{profile:?} builds it: {error}"));
    harness.cycle();
    for (name, value) in expected {
        assert_eq!(
            harness.get_output(name).as_ref(),
            Some(value),
            "{profile:?}: {name}"
        );
    }
}

// Specification 02 §5 (IEC 61131-3 Ed.3 Figures 11 and 12): an unsigned integer widens to a wider
// signed one and to a real that holds its values. Each value lies above the signed type of its own
// width, so that a conversion through that type (USINT 200 read as -56) is caught, and each
// comparison would turn round when it was made in the unsigned type (-1 as 4294967295).
#[test]
fn unsigned_integers_widen_to_signed_integers_and_reals() {
    let source = r#"
FUNCTION Take : DINT
VAR_INPUT
    value : DINT;
END_VAR
Take := value;
END_FUNCTION

FUNCTION Give : LINT
VAR_INPUT
    value : UDINT;
END_VAR
Give := value;
END_FUNCTION

FUNCTION_BLOCK Giver
VAR_OUTPUT
    given : UINT := 60000;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    us : USINT := 200;
    u : UINT := 60000;
    ud : UDINT := 4000000000;
    small : INT := -300;
    minusOne : DINT := -1;
    giver : Giver;
    row : ARRAY[0..1] OF DINT := [UINT#60000, USINT#200];
    initial : DINT := UINT#60000;
    toInt : INT;
    toDint : DINT;
    toLint : LINT;
    toReal : REAL;
    toLreal : LREAL;
    atInput : DINT;
    atOutput : DINT;
    atResult : LINT;
    sum : INT;
    difference : DINT;
    ratio : LREAL;
    largest : DINT;
    uintIsGreater : BOOL;
    udintIsGreater : BOOL;
    chosen : INT;
    fromRow : DINT;
END_VAR
toInt := us;
toDint := u;
toLint := ud;
toReal := u;
toLreal := ud;
atInput := Take(u);
giver(given => atOutput);
atResult := Give(ud);
sum := us + small;
difference := minusOne - u;
ratio := ud / LREAL#2.0;
largest := MAX(minusOne, u);
uintIsGreater := u > minusOne;
udintIsGreater := ud > INT_TO_LINT(small);
CASE toDint OF
    UINT#60000: chosen := 1;
ELSE
    chosen := 2;
END_CASE;
fromRow := row[0] + row[1];
END_PROGRAM
"#;
    let expected = [
        ("initial", Value::DInt(60_000)),
        ("toInt", Value::Int(200)),
        ("toDint", Value::DInt(60_000)),
        ("toLint", Value::LInt(4_000_000_000)),
        ("toReal", Value::Real(60_000.0)),
        ("toLreal", Value::LReal(4_000_000_000.0)),
        ("atInput", Value::DInt(60_000)),
        ("atOutput", Value::DInt(60_000)),
        ("atResult", Value::LInt(4_000_000_000)),
        ("sum", Value::Int(-100)),
        ("difference", Value::DInt(-60_001)),
        ("ratio", Value::LReal(2_000_000_000.0)),
        ("largest", Value::DInt(60_000)),
        ("uintIsGreater", Value::Bool(true)),
        ("udintIsGreater", Value::Bool(true)),
        ("chosen", Value::Int(1)),
        ("fromRow", Value::DInt(60_200)),
    ];
    for profile in [ConversionProfile::Iec, ConversionProfile::Codesys] {
        assert_after_one_scan(source, profile, &expected);
    }
}

// Specification 07 §2.3 (IEC 61131-3 Ed.3 Table 25, "rest = 0") and §2.10: a negative integer goes
// into the rightmost bytes of a wider bit string and the others are 0; the CODESYS rules extend its
// sign. A literal is a value of the type that the function names, so the 16 bits of `INT_TO_DWORD(-1)`
// go into the DWORD. Catches the sign extended under the IEC rules, by the typed name and by the
// overloaded one, and the literal taken in the 8 bits that hold it (16#00FF).
#[test]
fn a_negative_integer_fills_a_wider_bit_string_with_zeros() {
    let source = r#"
PROGRAM Main
VAR
    s : SINT := -128;
    i : INT := -1;
    d : DINT := -2;
    fromSint : WORD;
    fromInt : DWORD;
    fromDint : LWORD;
    overloaded : DWORD;
    unsigned : DWORD;
    literalWord : WORD;
    literalDword : DWORD;
END_VAR
fromSint := SINT_TO_WORD(s);
fromInt := INT_TO_DWORD(i);
fromDint := DINT_TO_LWORD(d);
overloaded := TO_DWORD(i);
unsigned := UINT_TO_DWORD(UINT#65535);
literalWord := INT_TO_WORD(-1);
literalDword := INT_TO_DWORD(-1);
END_PROGRAM
"#;
    assert_after_one_scan(
        source,
        ConversionProfile::Iec,
        &[
            ("fromSint", Value::Word(0x0080)),
            ("fromInt", Value::DWord(0x0000_FFFF)),
            ("fromDint", Value::LWord(0xFFFF_FFFE)),
            ("overloaded", Value::DWord(0x0000_FFFF)),
            ("unsigned", Value::DWord(0x0000_FFFF)),
            ("literalWord", Value::Word(0xFFFF)),
            ("literalDword", Value::DWord(0x0000_FFFF)),
        ],
    );
    assert_after_one_scan(
        source,
        ConversionProfile::Codesys,
        &[
            ("fromSint", Value::Word(0xFF80)),
            ("fromInt", Value::DWord(0xFFFF_FFFF)),
            ("fromDint", Value::LWord(0xFFFF_FFFF_FFFF_FFFE)),
            ("overloaded", Value::DWord(0xFFFF_FFFF)),
            ("unsigned", Value::DWord(0x0000_FFFF)),
            ("literalWord", Value::Word(0xFFFF)),
            ("literalDword", Value::DWord(0xFFFF_FFFF)),
        ],
    );
}

// Specification 02 §1 and §5: on this 64-bit computer an `__XINT` takes a UDINT as a LINT does.
#[test]
fn a_udint_widens_to_an_address_width_integer() {
    let source = r#"
PROGRAM Main
VAR
    size : UDINT := 4000000000;
    length : __XINT;
    rest : __XINT;
END_VAR
length := size;
rest := length - size + UDINT#5;
END_PROGRAM
"#;
    assert_after_one_scan(
        source,
        ConversionProfile::Codesys,
        &[
            ("length", Value::LInt(4_000_000_000)),
            ("rest", Value::LInt(5)),
        ],
    );
}
