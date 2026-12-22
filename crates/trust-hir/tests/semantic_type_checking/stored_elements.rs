//! No implicit conversion reaches an array's elements or what a pointer or a reference points at
//! (specification 02 §5; specification 09 §2.2 and §4.4), under either profile.

use super::common::*;

const HEAD: &str = "
FUNCTION TakeArray : BOOL
VAR_INPUT
    values : ARRAY[0..1] OF DINT;
END_VAR
TakeArray := TRUE;
END_FUNCTION
FUNCTION TakePointer : BOOL
VAR_INPUT
    place : POINTER TO DINT;
END_VAR
TakePointer := TRUE;
END_FUNCTION
PROGRAM Main
VAR
    done : BOOL;
    small : INT;
    large : DINT;
    unsigned : UINT;
    smalls : ARRAY[0..1] OF INT;
    larges : ARRAY[0..1] OF DINT;
    others : ARRAY[0..1] OF DINT;
    pSmall : POINTER TO INT;
    pLarge : POINTER TO DINT;
    pOther : POINTER TO DINT;
    rLarge : REF_TO DINT;
    rUnsigned : REF_TO UINT;
    pReference : POINTER TO REF_TO UINT;
END_VAR
";

// Every value of an INT is one of a DINT, but its two bytes are not a DINT's four. Catches the
// matrix of the implicit conversions asked for the elements or the target: such a program built and
// stopped the PLC at the first access through the pointer. Catches also a reference read as the UINT
// that it names, so that the pointer to it gave its handle's bytes as a DINT.
#[test]
fn an_element_and_a_pointers_target_keep_their_own_type() {
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        for (statement, code) in [
            ("larges := smalls;", DiagnosticCode::IncompatibleAssignment),
            (
                "done := TakeArray(smalls);",
                DiagnosticCode::InvalidArgumentType,
            ),
            (
                "pLarge := ADR(small);",
                DiagnosticCode::IncompatibleAssignment,
            ),
            (
                "pLarge := ADR(unsigned);",
                DiagnosticCode::IncompatibleAssignment,
            ),
            ("pLarge := pSmall;", DiagnosticCode::IncompatibleAssignment),
            (
                "pLarge := pReference;",
                DiagnosticCode::IncompatibleAssignment,
            ),
            (
                "done := TakePointer(pSmall);",
                DiagnosticCode::InvalidArgumentType,
            ),
            (
                "done := TakePointer(ADR(small));",
                DiagnosticCode::InvalidArgumentType,
            ),
            (
                "rLarge := REF(small);",
                DiagnosticCode::IncompatibleAssignment,
            ),
        ] {
            let source = format!("{HEAD}{statement}\nEND_PROGRAM\n");
            assert_eq!(
                check_errors_in(dialect, &source),
                [code],
                "{dialect:?}: {statement}"
            );
        }
        let source = format!(
            "{HEAD}larges := others;\npLarge := pOther;\npLarge := ADR(large);\n\
             done := TakeArray(larges);\ndone := TakePointer(ADR(large));\n\
             rLarge := REF(large);\npReference := ADR(rUnsigned);\n\
             large := smalls[0];\nEND_PROGRAM\n"
        );
        check_no_errors_in(dialect, &source);
    }
}
