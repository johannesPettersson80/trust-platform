//! Integers as operands of the bit operators and functions under the CODESYS profile
//! (specification 05 §4.3; specification 07 §4 and §5; docs/IEC_DEVIATIONS.md DEV-065), and stores
//! between an integer and a wider bit string (DEV-037). Every expected value is worked out by hand
//! from the two's-complement bits that its comment shows.

use super::*;

/// The operands. In their bits `minusTwo` is 16#FFFE, `least` 16#80, `minusOne` 16#FF… and `upper`
/// 16#FFFF_0000.
const OPERANDS: &str = "
    hi : BYTE := 16#12;
    lo : BYTE := 16#34;
    one : INT := 1;
    minusTwo : INT := -2;
    least : SINT := -128;
    small : USINT := 16#F0;
    odd : UINT := 16#8001;
    high : UDINT := 16#8000_0001;
    upper : DINT := -65536;
    minusOne : LINT := -1;
    b : BYTE := 16#81;
    w : WORD := 16#0FF0;
    zeroWord : WORD := 0;
    lowWord : DWORD := 16#0000_FFFF;
    ones : DWORD := 16#FFFF_FFFF;
    zeroUdint : UDINT := 0;
    near : __XINT := -8;
    range : INT (0..100) := 100;
";

/// `cases`, each a type, an expression and its value, computed by one program of the CODESYS profile
/// after one scan.
fn assert_values(cases: &[(&str, &str, Value)]) {
    let mut declarations = String::from(OPERANDS);
    let mut body = String::new();
    for (index, (ty, expression, _)) in cases.iter().enumerate() {
        declarations.push_str(&format!("    r{index} : {ty};\n"));
        body.push_str(&format!("r{index} := {expression};\n"));
    }
    let source = format!("PROGRAM Main\nVAR{declarations}END_VAR\n{body}END_PROGRAM\n");
    let harness = codesys_run(&source, 1);
    let found: Vec<_> = (0..cases.len())
        .map(|index| harness.get_output(&format!("r{index}")))
        .collect();
    for ((_, expression, expected), found) in cases.iter().zip(found) {
        assert_eq!(found.as_ref(), Some(expected), "{expression}");
    }
}

// Catches an operand widened with zeros instead of its sign (`one OR least` 129, `ones AND minusTwo`
// 16#FFFE), an unsigned one widened with a sign, the result cut to the first operand's width, and
// `SHL` in the target's or the machine's width instead of the operand's.
#[test]
fn the_bit_operators_work_on_an_integers_bits() {
    assert_values(&[
        // Two bytes put together: 16#1200 OR 16#0034.
        (
            "UINT",
            "SHL(BYTE_TO_UINT(hi), 8) OR BYTE_TO_UINT(lo)",
            Value::UInt(0x1234),
        ),
        ("INT", "minusTwo AND 7", Value::Int(6)),
        ("INT", "minusTwo & 7", Value::Int(6)),
        // 16#0001 OR 16#FF80 is 16#FF81.
        ("INT", "one OR least", Value::Int(-127)),
        // 16#0000_0001 OR 16#0000_8001; the UINT is extended with zeros.
        ("DINT", "INT_TO_DINT(one) OR odd", Value::DInt(0x8001)),
        // 16#00F0 XOR 16#8001.
        ("UINT", "small XOR odd", Value::UInt(0x80F1)),
        ("INT", "range AND 7", Value::Int(4)),
        // An integer with a bit string: of one width the bit string's type, else the wider one.
        ("WORD", "w XOR minusTwo", Value::Word(0xF00E)),
        ("WORD", "minusTwo XOR w", Value::Word(0xF00E)),
        ("UINT", "b OR odd", Value::UInt(0x8081)),
        ("DWORD", "ones AND minusTwo", Value::DWord(0xFFFF_FFFE)),
        ("LINT", "minusOne AND lowWord", Value::LInt(65535)),
        // 16#FFFF is no INT, so it is a WORD.
        ("WORD", "minusTwo AND 16#FFFF", Value::Word(0xFFFE)),
        // A negative literal beside an integer is of its type: 16#FFFF_0000 AND 16#FFFE_FFFF.
        ("DINT", "upper AND -65537", Value::DInt(-131_072)),
        ("INT", "NOT minusTwo", Value::Int(1)),
        ("USINT", "NOT small", Value::USInt(0x0F)),
        ("UDINT", "NOT high", Value::UDInt(0x7FFF_FFFE)),
        ("__XINT", "near AND 16#7F", Value::LInt(0x78)),
    ]);
}

// Catches a shift that keeps bits past the integer's width (`SHL(small, 4)` 16#F00), a rotation in
// another width, and `SHR` of a signed integer that shifts zeros in (32767 for `SHR(minusTwo, 1)`)
// or takes the count modulo the width (-65536 for `SHR(upper, 32)`).
#[test]
fn shifts_and_rotations_move_an_integers_bits_within_its_width() {
    assert_values(&[
        ("USINT", "SHL(small, 4)", Value::USInt(0)),
        ("UINT", "SHL(odd, 1)", Value::UInt(2)),
        ("INT", "SHL(one, 15)", Value::Int(-32768)),
        ("INT", "SHL(one, 16)", Value::Int(0)),
        ("UINT", "SHR(odd, 1)", Value::UInt(0x4000)),
        ("INT", "SHR(minusTwo, 1)", Value::Int(-1)),
        ("DINT", "SHR(upper, 8)", Value::DInt(-256)),
        ("DINT", "SHR(upper, 32)", Value::DInt(-1)),
        ("SINT", "SHR(least, 200)", Value::SInt(-1)),
        ("INT", "SHR(one, 16)", Value::Int(0)),
        ("UINT", "ROL(odd, 1)", Value::UInt(3)),
        ("UINT", "ROR(odd, 1)", Value::UInt(0xC000)),
        ("SINT", "ROL(least, 1)", Value::SInt(1)),
        // 16#FFFE by four places to the left is 16#FFEF.
        ("INT", "ROL(minusTwo, 4)", Value::Int(-17)),
        ("__XINT", "SHR(near, 1)", Value::LInt(-4)),
        ("__XINT", "SHL(near, 2)", Value::LInt(-32)),
        // The literal alone is a BYTE, as CODESYS takes a constant input's smallest type: the bit
        // leaves it.
        ("UINT", "SHL(1, 8)", Value::UInt(0)),
        ("UINT", "SHL(UINT#1, 8)", Value::UInt(256)),
    ]);
}

// Specification 07 §5: the function's inputs are taken from left to right as the operators are.
// `OR(least, zeroWord, zeroUdint)` extends the SINT to the WORD's 16 bits by its sign, 16#FF80, and
// that WORD to the UDINT by zeros. Catches the sign extended to all 32 bits (16#FFFF_FF80), a store
// of the negative number that stops the scan with an overflow, a result in the first input's type,
// and a literal that decides the width before the typed inputs do. The open shift of `OR(SHL(1, 8),
// ...)` meets a UINT first, no bit string, so it keeps its BYTE and gives 0: catches the DWORD, the
// third input, widening it (256). -128 is a SINT, whose bits 16#80 rotate to 1: catches it taken as
// an INT (16#FF01, -255).
#[test]
fn the_bit_functions_join_their_inputs_as_the_operators_do() {
    assert_values(&[
        ("INT", "AND(minusTwo, 16#00FF, 16#0F)", Value::Int(14)),
        ("UDINT", "OR(b, odd, high)", Value::UDInt(0x8000_8081)),
        ("DINT", "XOR(least, one, upper)", Value::DInt(0xFF81)),
        (
            "UDINT",
            "OR(least, zeroWord, zeroUdint)",
            Value::UDInt(0xFF80),
        ),
        (
            "UDINT",
            "least OR zeroWord OR zeroUdint",
            Value::UDInt(0xFF80),
        ),
        ("WORD", "XOR(minusTwo, 16#FFFF)", Value::Word(1)),
        ("INT", "NOT(minusTwo)", Value::Int(1)),
        // The open shift takes the WORD's width: 16#0100 AND 16#0FF0.
        ("WORD", "AND(SHL(16#01, 8), w)", Value::Word(0x0100)),
        ("WORD", "SHL(16#01, 8) AND w", Value::Word(0x0100)),
        ("DWORD", "OR(SHL(1, 8), UINT#0, DWORD#0)", Value::DWord(0)),
        ("DWORD", "SHL(1, 8) OR UINT#0 OR DWORD#0", Value::DWord(0)),
        // Two open inputs take the type of the WORD that they meet: 16#0F00 OR 16#0001.
        (
            "WORD",
            "OR(SHL(16#0F, 8), 1, zeroWord)",
            Value::Word(0x0F01),
        ),
        ("INT", "ROL(OR(least, -128), 1)", Value::Int(1)),
        ("INT", "ROL(least OR -128, 1)", Value::Int(1)),
    ]);
}

// Specification 05 §4.3: a negative literal of an integer type beside a wider bit string is its
// bits, the sign extended: 16#FFFF_FFFF and 16#FFFF_FFFE. Catches the literal written as a negative
// number of the unsigned type, which the build's compiler refused, and one cut to its 16 bits.
#[test]
fn a_negative_typed_literal_beside_a_wider_bit_string_is_its_bits() {
    assert_values(&[
        (
            "DWORD",
            "INT#-1 AND DWORD#16#FFFF0000",
            Value::DWord(0xFFFF_0000),
        ),
        ("DWORD", "DWORD#0 OR INT#-2", Value::DWord(0xFFFF_FFFE)),
        ("LWORD", "XOR(SINT#-1, LWORD#0)", Value::LWord(u64::MAX)),
    ]);
}

// Specification 05 Rule 6 and DEV-037: a store into a wider type extends a signed integer by its
// sign and any other value by zeros, and one of the same width keeps the bits: 16#FFFE is -2. Catches
// the store refused by the build, the sign of a BYTE's top bit, and a literal written as a number that
// its target does not hold, which the build's compiler refused.
#[test]
fn a_store_between_an_integer_and_a_wider_bit_string_extends_the_value() {
    const SOURCE: &str = "
FUNCTION Taken : UDINT
VAR_INPUT
    value : UDINT;
END_VAR
Taken := value;
END_FUNCTION

FUNCTION Returned : DWORD
VAR_INPUT
    value : SINT;
END_VAR
Returned := value;
END_FUNCTION

FUNCTION Same : INT
VAR_INPUT
    value : INT;
END_VAR
Same := value;
END_FUNCTION

PROGRAM Main
VAR
    b : BYTE := 16#81;
    s : SINT := -128;
    n : INT := -2;
    dw : DWORD := 16#FFFF_FFFF;
    fromByte : UINT;
    signedFromByte : INT;
    fromInt : DWORD;
    fromSint : WORD;
    fromDword : LINT;
    atInput : UDINT;
    atResult : DWORD;
    fromLiteral : INT;
    literalAtInput : INT;
END_VAR
fromByte := b;
signedFromByte := b;
fromInt := n;
fromSint := s;
fromDword := dw;
atInput := Taken(b);
atResult := Returned(s);
fromLiteral := WORD#16#FFFE;
literalAtInput := Same(WORD#16#FFFD);
END_PROGRAM
";
    let harness = codesys_run(SOURCE, 1);
    let expected = [
        ("fromByte", Value::UInt(129)),
        ("signedFromByte", Value::Int(129)),
        ("fromInt", Value::DWord(0xFFFF_FFFE)),
        ("fromSint", Value::Word(0xFF80)),
        ("fromDword", Value::LInt(4_294_967_295)),
        ("atInput", Value::UDInt(129)),
        ("atResult", Value::DWord(0xFFFF_FF80)),
        ("fromLiteral", Value::Int(-2)),
        ("literalAtInput", Value::Int(-3)),
    ];
    for (name, value) in expected {
        assert_eq!(harness.get_output(name), Some(value), "{name}");
    }
}

// DEV-037: a literal of another integer type goes where its number is one of the target's. Catches a
// number that no value of the target is, taken by its bits (`UINT#65534` as -2) or left to stop the
// PLC in its first scan: the build refuses it where it stands, on line 5, and names it.
#[test]
fn an_integer_literal_that_its_target_does_not_hold_is_refused_by_the_build() {
    for (target, literal, message) in [
        (
            "INT",
            "UINT#65534",
            "5: integer literal 65534 is outside the range of INT",
        ),
        (
            "UINT",
            "INT#-1",
            "5: integer literal -1 is outside the range of UINT",
        ),
        (
            "SINT",
            "INT#200",
            "5: integer literal 200 is outside the range of SINT",
        ),
    ] {
        let source =
            format!("PROGRAM Main\nVAR\nx : {target};\nEND_VAR\nx := {literal};\nEND_PROGRAM\n");
        let session =
            CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
        let Err(error) = TestHarness::from_session(session) else {
            panic!("{target} := {literal} builds");
        };
        let error = error.to_string();
        assert!(error.contains(message), "{error}");
    }
    let harness = codesys_run(
        "PROGRAM Main\nVAR x : SINT; END_VAR\nx := INT#100;\nEND_PROGRAM\n",
        1,
    );
    assert_eq!(harness.get_output("x"), Some(Value::SInt(100)));
}

// The initial values and constants of a declaration are computed by the evaluator, not by the
// compiled program: both follow specification 05 §4.3. Catches an evaluator that refuses the
// integers, or keeps the INT for `16#FFFF`, and a check that takes `MASK` for a variable because it
// does not know its value. `XOR` goes before `OR` (IEC 61131-3 Table 71): 5 OR (8 XOR 1) = 5 OR 9 =
// 13. The value of `NOT` depends on the type, 16#FFFE of a UINT and -2 of an INT: catches a check
// that refuses it, or reads `INT#-1` without its sign (1 AND 6 = 0). `NOT INT#-4` is 3, the last
// index of `counted`. `BELOW` and `NOTHING` are constants whose number the check does not know:
// catches a check that calls them mutable dependencies.
#[test]
fn an_initial_value_uses_the_same_rules() {
    const SOURCE: &str = "
VAR_GLOBAL CONSTANT
    MASK : UINT := UINT#256 OR 16#0F;
    BELOW : INT := NOT INT#1;
    NOTHING : INT;
END_VAR
TYPE Limits : STRUCT
    least : INT := NOT INT#1;
END_STRUCT;
END_TYPE
PROGRAM Main
VAR
    fromGlobal : UINT := MASK;
    fromBelow : INT := BELOW;
    fromNothing : INT := NOTHING;
    negativeOperand : INT := INT#-1 AND INT#6;
    complement : UINT := NOT UINT#1;
    member : Limits;
    fromDefault : INT;
    counted : ARRAY[0..(NOT INT#-4)] OF INT;
    fromLast : INT;
    cut : INT := INT#6 AND 3;
    joined : DINT := SINT#5 OR INT#8 XOR DINT#1;
    joinedWord : WORD := INT#-2 AND 16#FFFF;
    row : ARRAY[0..2] OF UINT := [UINT#6 AND UINT#3, UINT#1 OR 16#8000, NOT UINT#1];
    firstOfRow : UINT;
    secondOfRow : UINT;
    thirdOfRow : UINT;
END_VAR
firstOfRow := row[0];
secondOfRow := row[1];
thirdOfRow := row[2];
fromDefault := member.least;
counted[3] := 7;
fromLast := counted[3];
END_PROGRAM
";
    let harness = codesys_run(SOURCE, 1);
    let expected = [
        ("fromGlobal", Value::UInt(0x010F)),
        ("fromBelow", Value::Int(-2)),
        ("fromNothing", Value::Int(0)),
        ("negativeOperand", Value::Int(6)),
        ("complement", Value::UInt(0xFFFE)),
        ("fromDefault", Value::Int(-2)),
        ("fromLast", Value::Int(7)),
        ("cut", Value::Int(2)),
        ("joined", Value::DInt(13)),
        ("joinedWord", Value::Word(0xFFFE)),
        ("firstOfRow", Value::UInt(2)),
        ("secondOfRow", Value::UInt(0x8001)),
        ("thirdOfRow", Value::UInt(0xFFFE)),
    ];
    for (name, value) in expected {
        assert_eq!(harness.get_output(name), Some(value), "{name}");
    }
}

// A declaration's bit operators give what a statement's do (specification 05 §4.3 and §5.2.1), and an
// integer and a bit string take each other's bits there too (DEV-037). `NOT 1` holds untyped literals
// alone: a `BYTE`, 16#FE, for a target that is no bit string, and of the type of one that is, 16#FFFE.
// `UINT#1 OR 1` is a `UINT`, whose complement 65534 a `DWORD` takes as it is. `INT` holds no 16#FFFF
// and `SINT` no 16#FF: `INT#-1 OR 16#FFFF` is a `WORD`, 65535, `SINT#-1 OR 16#FF` a `BYTE`, 255, and
// `INT#1 AND 16#FFFF` a `WORD` whose complement 16#FFFE is -2 as an `INT`. Catches a literal of a
// declaration that takes the target's type (`UINT := NOT 1` was 65534, `DWORD := NOT (UINT#1 OR 1)`
// 16#FFFF_FFFE), a complement worked out in the target's width, and a sign that is lost or refused.
#[test]
fn an_initial_value_is_what_a_statement_gives() {
    let cases = [
        ("UINT", "NOT 1", Value::UInt(254)),
        ("INT", "NOT 1", Value::Int(254)),
        ("DINT", "NOT (1 OR 2)", Value::DInt(252)),
        ("WORD", "NOT 1", Value::Word(0xFFFE)),
        ("DWORD", "NOT (1 OR 2)", Value::DWord(0xFFFF_FFFC)),
        ("DWORD", "NOT BYTE#1", Value::DWord(254)),
        ("DWORD", "NOT (BYTE#1 OR 1)", Value::DWord(254)),
        ("DWORD", "NOT (UINT#1 OR 1)", Value::DWord(65534)),
        ("DINT", "NOT (INT#1 OR 1)", Value::DInt(-2)),
        ("INT", "NOT (INT#1 AND 16#FFFF)", Value::Int(-2)),
        ("DWORD", "INT#-1 OR 16#FFFF", Value::DWord(65535)),
        ("DINT", "INT#-1 OR 16#FFFF", Value::DInt(65535)),
        ("INT", "SINT#-1 OR 16#FF", Value::Int(255)),
        (
            "DWORD",
            "WORD#16#F000 OR 16#FFFF_0000",
            Value::DWord(0xFFFF_F000),
        ),
        ("WORD", "WORD#16#F00F AND BYTE#16#FF", Value::Word(0x000F)),
        ("INT", "WORD#16#FFFE", Value::Int(-2)),
        ("WORD", "INT#-2", Value::Word(0xFFFE)),
        ("DWORD", "INT#-2", Value::DWord(0xFFFF_FFFE)),
        ("DINT", "WORD#16#FFFE", Value::DInt(65534)),
        ("UINT", "BYTE#5", Value::UInt(5)),
    ];
    let mut constants = String::new();
    let mut declarations = String::new();
    let mut body = String::new();
    for (index, (ty, expression, _)) in cases.iter().enumerate() {
        constants.push_str(&format!("    K{index} : {ty} := {expression};\n"));
        declarations.push_str(&format!("    declared{index} : {ty} := {expression};\n"));
        declarations.push_str(&format!("    named{index} : {ty};\n"));
        declarations.push_str(&format!("    stated{index} : {ty};\n"));
        body.push_str(&format!("named{index} := K{index};\n"));
        body.push_str(&format!("stated{index} := {expression};\n"));
    }
    let source = format!(
        "VAR_GLOBAL CONSTANT\n{constants}END_VAR\nPROGRAM Main\nVAR\n{declarations}END_VAR\n{body}END_PROGRAM\n"
    );
    let harness = codesys_run(&source, 1);
    for (index, (ty, expression, expected)) in cases.iter().enumerate() {
        for place in ["declared", "named", "stated"] {
            assert_eq!(
                harness.get_output(&format!("{place}{index}")).as_ref(),
                Some(expected),
                "{place}: {ty} := {expression}"
            );
        }
    }
}

// Under the IEC rules `OR` takes bit strings only, in an array's bound too, which the build works
// out. Catches the CODESYS rule applied there (a bound of 3).
#[test]
fn the_iec_rules_refuse_integers_in_the_bit_operators_of_a_bound() {
    let source = |bound: &str| {
        format!(
            "PROGRAM Main\nVAR a : ARRAY[0..({bound})] OF INT; END_VAR\na[3] := 1;\nEND_PROGRAM\n"
        )
    };
    let builds = |bound: &str| {
        let session = CompileSession::from_source(source(bound));
        TestHarness::from_session(session).is_ok()
    };
    assert!(builds("BYTE#1 OR BYTE#2"));
    assert!(!builds("INT#1 OR INT#2"));
}

// A REFERENCE TO is the value it names (DEV-031). Catches the operator applied to the address.
#[test]
fn a_reference_to_an_integer_is_its_value() {
    const SOURCE: &str = "
PROGRAM Main
VAR
    held : UINT := 16#8001;
    named : REFERENCE TO UINT;
    shifted : UINT;
    masked : UINT;
    inverted : UINT;
    joined : UINT;
END_VAR
named REF= held;
shifted := SHL(named, 1);
masked := named AND 16#FF;
inverted := NOT named;
joined := OR(named, 16#10);
END_PROGRAM
";
    let harness = codesys_run(SOURCE, 1);
    let expected = [
        ("shifted", Value::UInt(2)),
        ("masked", Value::UInt(1)),
        ("inverted", Value::UInt(0x7FFE)),
        ("joined", Value::UInt(0x8011)),
    ];
    for (name, value) in expected {
        assert_eq!(harness.get_output(name), Some(value), "{name}");
    }
}

// A shift of an untyped literal takes the type of the value beside it (specification 05 §5.2.1),
// which a REFERENCE TO names: `SHL(1, 8)` beside the WORD 16#0180 is 16#0100, and equal to 16#0100.
// Catches the shift of a BYTE there, 0, though the WORD itself beside it gives 16#0100.
#[test]
fn an_open_shift_takes_the_type_that_a_reference_names() {
    const SOURCE: &str = "
PROGRAM Main
VAR
    held : WORD := 16#0180;
    named : REFERENCE TO WORD;
    masked : WORD;
    masked_after : WORD;
    joined : WORD;
    is_equal : BOOL;
    equals : BOOL;
END_VAR
named REF= held;
masked := SHL(1, 8) AND named;
masked_after := named AND SHL(1, 8);
joined := AND(SHL(1, 8), named);
held := 16#0100;
is_equal := SHL(1, 8) = named;
equals := named = SHL(1, 8);
END_PROGRAM
";
    let harness = codesys_run(SOURCE, 1);
    let expected = [
        ("masked", Value::Word(0x0100)),
        ("masked_after", Value::Word(0x0100)),
        ("joined", Value::Word(0x0100)),
        ("is_equal", Value::Bool(true)),
        ("equals", Value::Bool(true)),
    ];
    for (name, value) in expected {
        assert_eq!(harness.get_output(name), Some(value), "{name}");
    }
}
