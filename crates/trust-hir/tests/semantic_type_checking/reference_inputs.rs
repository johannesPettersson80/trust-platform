//! A `REFERENCE TO` input under the CODESYS profile (specification 06 §3.1, specification 02 §4.4,
//! docs/IEC_DEVIATIONS.md DEV-031): an argument that is a value binds the input to the variable it
//! names, as `REF=` binds its source, and a value assigned to a reference input in its POU writes
//! the variable the input names. The IEC rules are unchanged.

use super::common::*;

/// Every error of `source` under `dialect`, as its code, its message and its line, in the order of
/// their places.
fn errors_in(dialect: Dialect, source: &str) -> Vec<(DiagnosticCode, String, usize)> {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    let mut errors: Vec<(DiagnosticCode, String, usize)> = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| {
            let start = usize::from(diagnostic.range.start());
            let line = source[..start].matches('\n').count() + 1;
            (diagnostic.code, diagnostic.message.to_string(), line)
        })
        .collect();
    errors.sort_by(|left, right| (left.2, &left.1).cmp(&(right.2, &right.1)));
    errors
}

/// A block and a function, each with a `REFERENCE TO INT` input that its body increments (lines 5
/// and 11), called with variables (lines 27 to 29, 31 and 32) and with a reference (line 30).
const BINDING_CALLS: &str = "FUNCTION_BLOCK FB_DoIt
VAR_INPUT
    riInput : REFERENCE TO INT;
END_VAR
riInput := riInput + 2;
END_FUNCTION_BLOCK
FUNCTION AddTwo : BOOL
VAR_INPUT
    r : REFERENCE TO INT;
END_VAR
r := r + 2;
AddTwo := TRUE;
END_FUNCTION
TYPE Pair : STRUCT
    a : INT;
END_STRUCT;
END_TYPE
PROGRAM Main
VAR
    iValue : INT := 40;
    pair : Pair;
    values : ARRAY[1..2] OF INT;
    other : REFERENCE TO INT;
    fb : FB_DoIt;
    ok : BOOL;
END_VAR
fb(riInput := iValue);
fb(riInput := pair.a);
fb(riInput := values[2]);
fb(riInput := other);
ok := AddTwo(iValue);
ok := AddTwo(r := values[1]);
END_PROGRAM
";

/// Specification 06 §3.1 and 02 §4.4: under the CODESYS profile a `REFERENCE TO` input takes a
/// variable, a member, an element or a reference, by name or by position, and a value assigned to
/// it in its POU writes the variable it names. Catches the input's assignment refused as an
/// assignment to an input (lines 5 and 11, as before G471c) and a variable refused as the argument.
#[test]
fn a_reference_to_input_binds_the_variable_it_is_given() {
    assert_eq!(errors_in(Dialect::Codesys, BINDING_CALLS), vec![]);
}

/// Specification 06 §3.1 and 02 §4.4: the IEC rules do not bind a reference input, and an input
/// stays read-only in its POU: each assignment to the input is refused (lines 5 and 11), and so is
/// each argument that is a value (lines 27 to 29, 31 and 32), as before; the reference (line 30) is
/// taken. Catches the CODESYS rules applied under the IEC profile (no error at these lines).
#[test]
fn the_iec_rules_neither_bind_a_reference_input_nor_write_through_it() {
    let value_for = |name: &str, line| {
        (
            DiagnosticCode::InvalidArgumentType,
            format!("expected 'REFERENCE TO INT' for parameter '{name}'"),
            line,
        )
    };
    let assigned = |name: &str, line| {
        (
            DiagnosticCode::InvalidAssignmentTarget,
            format!("cannot assign to input parameter '{name}'"),
            line,
        )
    };
    assert_eq!(
        errors_in(Dialect::Iec, BINDING_CALLS),
        vec![
            assigned("riInput", 5),
            assigned("r", 11),
            value_for("riInput", 27),
            value_for("riInput", 28),
            value_for("riInput", 29),
            value_for("r", 31),
            value_for("r", 32),
        ]
    );
}

/// Specification 06 §3.1 and §2 rule 5, and 02 §4.4, under the CODESYS profile: the input itself
/// stays read-only, so `REF=` (line 14) and `NULL` (line 17) are refused, as each rebinds it,
/// while a reference (line 13), a value (line 15) and an instance given to a reference to a block
/// (line 16) are written through it, as `:=` into a `REFERENCE TO` copies them. The argument must
/// be a variable that `REF=` could bind: a literal (line 28) and an expression (line 29) name no
/// variable, a constant (line 30) cannot be written through it, and a `SINT` (line 31) is no
/// `INT`, though it converts to one. Catches each of these taken, and lines 13, 15 and 16 refused.
#[test]
fn a_reference_to_input_refuses_what_it_cannot_bind() {
    let source = "FUNCTION_BLOCK Helper
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_DoIt
VAR_INPUT
    riInput : REFERENCE TO INT;
    rHelper : REFERENCE TO Helper;
END_VAR
VAR
    spare : INT;
    other : REFERENCE TO INT;
    spareHelper : Helper;
END_VAR
riInput := other;
riInput REF= spare;
riInput := 5;
rHelper := spareHelper;
riInput := NULL;
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    iValue : INT := 40;
    small : SINT;
    fb : FB_DoIt;
END_VAR
VAR CONSTANT
    limit : INT := 7;
END_VAR
fb(riInput := 5);
fb(riInput := iValue + 1);
fb(riInput := limit);
fb(riInput := small);
END_PROGRAM
";
    let no_variable = |line| {
        (
            DiagnosticCode::InvalidArgumentType,
            "REFERENCE TO input 'riInput' binds a variable: give it a variable or a reference"
                .to_string(),
            line,
        )
    };
    let assigned = |name: &str, line| {
        (
            DiagnosticCode::InvalidAssignmentTarget,
            format!("cannot assign to input parameter '{name}'"),
            line,
        )
    };
    assert_eq!(
        errors_in(Dialect::Codesys, source),
        vec![
            assigned("riInput", 14),
            assigned("riInput", 17),
            no_variable(28),
            no_variable(29),
            (
                DiagnosticCode::ConstantModification,
                "cannot bind REFERENCE TO input 'riInput' to a constant".to_string(),
                30,
            ),
            (
                DiagnosticCode::TypeMismatch,
                "REFERENCE TO input 'riInput' binds a variable of its type: REFERENCE TO 'INT' vs \
                 'SINT'"
                    .to_string(),
                31,
            ),
        ]
    );
}

/// Specification 06 §3.1: the spelling decides. A `REF_TO` input binds nothing; under the CODESYS
/// profile it takes its argument as an assignment takes it, so a literal (line 13) is accepted, as
/// a value its block writes through it (line 5, specification 02 §4.4) is. Catches the binding
/// rules applied to `REF_TO` (an error at line 13).
#[test]
fn a_ref_to_input_takes_its_argument_as_an_assignment_does() {
    let source = "FUNCTION_BLOCK FB_Pointed
VAR_INPUT
    p : REF_TO INT;
END_VAR
p := p + 2;
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    z : INT;
    fb : FB_Pointed;
END_VAR
fb(p := REF(z));
fb(p := 5);
END_PROGRAM
";
    assert_eq!(errors_in(Dialect::Codesys, source), vec![]);
}
