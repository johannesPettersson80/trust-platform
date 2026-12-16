//! CODESYS's language forms that the owner admitted on 11 December 2026, so that existing CODESYS
//! code compiles unchanged: the standard blocks named through the library namespace `Standard`
//! (specification 08 §1), a pointer compared with or assigned `0` and a pointer indexed
//! (specification 02 §4.2), an array's address as a `POINTER TO BYTE` (specification 02 §4.4,
//! DEV-039) and the integers as wide as an address (specification 02 §1).

mod common;

use common::*;

/// `Standard.TON` is the standard `TON`: its inputs `IN` and `PT` and its outputs `Q` and `ET` are
/// there with their types. Catches a qualified name whose namespace the project does not declare
/// being refused as an undefined type, or resolved to something without the timer's members.
#[test]
fn standard_namespace_names_the_standard_blocks() {
    check_no_errors(
        r#"
PROGRAM Main
VAR
    fbDelay : Standard.TON;
    fbEdge : standard.r_trig;
    fbCount : STANDARD.CTU;
    fbLatch : Standard.RS;
    timers : ARRAY[0..1] OF Standard.TOF;
    start : BOOL;
    done : BOOL;
    elapsed : TIME;
    count : INT;
END_VAR
fbDelay(IN := start, PT := T#5S);
done := fbDelay.Q;
elapsed := fbDelay.ET;
fbEdge(CLK := start);
fbCount(CU := fbEdge.Q, R := FALSE, PV := 10);
count := fbCount.CV;
fbLatch(S := start, R1 := done);
timers[1](IN := fbLatch.Q1, PT := T#1S);
END_PROGRAM
"#,
    );
}

/// A namespace `Standard` that the project declares comes first: its `TON`, a block with an input
/// `GO`, is the one `Standard.TON` names. Catches the library's block shadowing the project's.
#[test]
fn standard_namespace_of_the_project_comes_first() {
    check_no_errors(
        r#"
NAMESPACE Standard
FUNCTION_BLOCK TON
VAR_INPUT
    GO : BOOL;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE

PROGRAM Main
VAR
    own : Standard.TON;
END_VAR
own(GO := TRUE);
END_PROGRAM
"#,
    );
    let errors = check_errors(
        r#"
NAMESPACE Standard
FUNCTION_BLOCK TON
VAR_INPUT
    GO : BOOL;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE

PROGRAM Main
VAR
    own : Standard.TON;
END_VAR
own(IN := TRUE, PT := T#1S);
END_PROGRAM
"#,
    );
    assert!(
        !errors.is_empty(),
        "the project's Standard.TON has no IN or PT, so the call is refused"
    );
}

/// `Standard.SERVICE_FRESH` (truST's block), `Standard.DIFU` (Mitsubishi's alias) and
/// `Standard.RTC` (CODESYS's clock block, which truST does not have) name nothing. Catches the
/// namespace reaching every builtin name rather than the library's IEC blocks.
#[test]
fn standard_namespace_names_only_the_iec_blocks() {
    for name in ["SERVICE_FRESH", "DIFU", "RTC", "TONX"] {
        let source =
            format!("PROGRAM Main\nVAR\n    fb : Standard.{name};\nEND_VAR\nEND_PROGRAM\n");
        check_has_error(&source, DiagnosticCode::UndefinedType);
    }
}
