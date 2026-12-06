//! `:=` into a reference (specification 06 §2, rule 5; docs/IEC_DEVIATIONS.md DEV-031). Under the
//! CODESYS profile it copies a value into the variable a `REFERENCE TO` names, as CODESYS copies a
//! value whenever references are assigned with `:=`, another reference and an instance included;
//! a `REF_TO` keeps the IEC meaning, where a reference assigned to it rebinds it. The IEC rules
//! rebind both spellings.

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

/// Assignments of a reference, an instance and `NULL` to references of both spellings: inputs of
/// each spelling given a reference (lines 27 and 28); references to an abstract class given a
/// reference or an in-out of it (lines 29 to 32); and, in `Main`, a `REFERENCE TO INT` given a
/// `REFERENCE TO`, a `REF_TO`, `REF(b)`, a `REFERENCE TO SINT` and `NULL` (lines 45 to 48 and
/// 51), and a `REFERENCE TO Helper` given an instance and a reference to a derived block (lines 49
/// and 50).
const COPIES: &str = "CLASS ABSTRACT Shape
METHOD PUBLIC ABSTRACT Draw
END_METHOD
END_CLASS
FUNCTION_BLOCK Helper
VAR_INPUT
    n : INT;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK More EXTENDS Helper
END_FUNCTION_BLOCK
FUNCTION_BLOCK Painter
VAR_INPUT
    p : REF_TO INT;
    r : REFERENCE TO INT;
END_VAR
VAR_IN_OUT
    held : Shape;
END_VAR
VAR
    q : REF_TO INT;
    rOne : REFERENCE TO Shape;
    rTwo : REFERENCE TO Shape;
    pOne : REF_TO Shape;
    pTwo : REF_TO Shape;
END_VAR
p := q;
r := q;
rOne := rTwo;
rOne := held;
pOne := pTwo;
pOne := held;
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    b : INT;
    ra : REFERENCE TO INT;
    rb : REFERENCE TO INT;
    pb : REF_TO INT;
    rs : REFERENCE TO SINT;
    h : Helper;
    rh : REFERENCE TO Helper;
    rMore : REFERENCE TO More;
END_VAR
ra := rb;
ra := pb;
ra := REF(b);
ra := rs;
rh := h;
rh := rMore;
ra := NULL;
END_PROGRAM
";

/// The error of a copy into the abstract class `Shape` (specification 04, rule 8 of section 5).
const SHAPE: &str = "cannot copy a value into ABSTRACT class 'Shape': the instances may be of \
                     different derived types";

/// Specification 06 §2, rule 5, under the CODESYS profile. A `REFERENCE TO` is written through
/// for any value but `NULL`: the reference input `r` given a reference (line 28) and `ra` given a
/// reference of either spelling or `REF(b)` (lines 45 to 47) copy without an error, and so does
/// `rh` given an instance (line 49). The copies stay checked: base types that differ (line 48)
/// keep the reference assignment's error, a reference to a derived block is not copied into a
/// reference to its base (line 50), which names the two reference types as line 48 does,
/// and a copy into the abstract `Shape` (lines 29 and 30) is refused as rule 8 refuses it. A
/// `REF_TO` keeps rebinding: given a reference as an input (line 27) it would rebind the input,
/// and given another `REF_TO` or an instance (lines 31 and 32) it binds and copies nothing; `NULL`
/// clears a `REFERENCE TO` (line 51). Catches a reference given to a `REFERENCE TO` rebinding it
/// (no error at lines 29 and 50, an error at line 28), the base types left unchecked (no error at
/// line 48), the copy applied to a `REF_TO` (no error at line 27, an error at line 31) and an
/// instance given to a `REF_TO` taken for a copy (an error at line 32).
#[test]
fn a_reference_to_copies_what_it_is_assigned_where_a_ref_to_rebinds() {
    assert_eq!(
        errors_in(Dialect::Codesys, COPIES),
        vec![
            (
                DiagnosticCode::InvalidAssignmentTarget,
                "cannot assign to input parameter 'p'".to_string(),
                27,
            ),
            (DiagnosticCode::InvalidOperation, SHAPE.to_string(), 29),
            (DiagnosticCode::InvalidOperation, SHAPE.to_string(), 30),
            (
                DiagnosticCode::IncompatibleAssignment,
                "cannot assign 'REFERENCE TO SINT' to 'REFERENCE TO INT'".to_string(),
                48,
            ),
            (
                DiagnosticCode::IncompatibleAssignment,
                "cannot assign 'REFERENCE TO More' to 'REFERENCE TO Helper'".to_string(),
                50,
            ),
        ]
    );
}

/// References that copy only between values of one type, and references to an array of variable
/// length, which rebind: in `Second`, a `REFERENCE TO ARRAY[*]` output given a reference input
/// (line 26), and the input given the output (line 27); in `Main`, a `REFERENCE TO INT` given
/// references to an alias of `INT` and to a subrange of it (lines 43 and 45), a `REFERENCE TO
/// STRING[10]` given references to a `STRING` and a `WSTRING` (lines 44 and 46), a reference to a
/// structure given a reference to a structure derived from it (line 47) and a reference to an
/// interface given a reference to a block that implements it (line 48).
const ONE_TYPE: &str = "TYPE Base :
STRUCT
    a : INT;
END_STRUCT
END_TYPE
TYPE Derived EXTENDS Base :
STRUCT
    b : INT;
END_STRUCT
END_TYPE
TYPE Count : INT;
END_TYPE
TYPE Small : INT(0..10);
END_TYPE
INTERFACE IPump
END_INTERFACE
FUNCTION_BLOCK Pump IMPLEMENTS IPump
END_FUNCTION_BLOCK
FUNCTION Second : INT
VAR_INPUT
    src : REFERENCE TO ARRAY[*] OF INT;
END_VAR
VAR_OUTPUT
    dst : REFERENCE TO ARRAY[*] OF INT;
END_VAR
dst := src;
src := dst;
Second := 0;
END_FUNCTION
PROGRAM Main
VAR
    rInt : REFERENCE TO INT;
    rCount : REFERENCE TO Count;
    rSmall : REFERENCE TO Small;
    rShort : REFERENCE TO STRING[10];
    rLong : REFERENCE TO STRING;
    rWide : REFERENCE TO WSTRING;
    rBase : REFERENCE TO Base;
    rDerived : REFERENCE TO Derived;
    rItf : REFERENCE TO IPump;
    rPump : REFERENCE TO Pump;
END_VAR
rInt := rCount;
rShort := rLong;
rInt := rSmall;
rShort := rWide;
rBase := rDerived;
rItf := rPump;
END_PROGRAM
";

/// Specification 06 §2, rule 5, under the CODESYS profile: two references copy only when they
/// name values of one type, as CODESYS checks "whether their base types match". An alias names its
/// type (line 43) and two `STRING`s match whatever their lengths (line 44); a subrange (line 45), a
/// `WSTRING` for a `STRING` (line 46), a derived structure (line 47) and a block for an interface
/// it implements (line 48) do not, each an error that names the two reference types. A reference
/// to an array of variable length rebinds as a `REF_TO` does: the output takes a reference (line
/// 26), and the input, which a reference would rebind, takes none (line 27). Catches the base
/// types compared by the assignment's rules (no error at lines 47 and 48, which those accept, or an
/// error at line 47 that names the structures), a `WSTRING` taken for a `STRING` (no error at line
/// 46), a length that must match (an error at line 44) and a reference to an array of variable
/// length taken for a copy (no error at line 27).
#[test]
fn a_reference_to_copies_only_a_value_of_its_own_type() {
    let assign = |value: &str, target: &str, line: usize| {
        (
            DiagnosticCode::IncompatibleAssignment,
            format!("cannot assign 'REFERENCE TO {value}' to 'REFERENCE TO {target}'"),
            line,
        )
    };
    assert_eq!(
        errors_in(Dialect::Codesys, ONE_TYPE),
        vec![
            (
                DiagnosticCode::InvalidAssignmentTarget,
                "cannot assign to input parameter 'src'".to_string(),
                27,
            ),
            assign("Small", "INT", 45),
            assign("WSTRING", "STRING[10]", 46),
            assign("Derived", "Base", 47),
            assign("Pump", "IPump", 48),
        ]
    );
}

/// Specification 06 §2, rule 5: under the IEC rules `:=` rebinds a reference of either spelling,
/// and a value is never written through one. So a reference input is not assigned (lines 27 and
/// 28), a reference to a derived block rebinds a reference to its base (line 50) and two
/// references to the abstract `Shape` rebind (line 29) without an error, and an instance or an
/// in-out given to a reference (lines 30, 32 and 49) is no reference. Catches the copy of the
/// CODESYS profile applied under the IEC rules (errors at lines 29 and 50).
#[test]
fn the_iec_rules_rebind_a_reference_to_assigned_a_reference() {
    let input = |name: &str| {
        (
            DiagnosticCode::InvalidAssignmentTarget,
            format!("cannot assign to input parameter '{name}'"),
        )
    };
    let assign = |value: &str, target: &str| {
        (
            DiagnosticCode::IncompatibleAssignment,
            format!("cannot assign '{value}' to '{target}'"),
        )
    };
    let expected = [
        (input("p"), 27),
        (input("r"), 28),
        (assign("Shape", "REFERENCE TO Shape"), 30),
        (assign("Shape", "REF_TO Shape"), 32),
        (assign("REFERENCE TO SINT", "REFERENCE TO INT"), 48),
        (assign("Helper", "REFERENCE TO Helper"), 49),
    ]
    .into_iter()
    .map(|((code, message), line)| (code, message, line))
    .collect::<Vec<_>>();
    assert_eq!(errors_in(Dialect::Iec, COPIES), expected);
}
