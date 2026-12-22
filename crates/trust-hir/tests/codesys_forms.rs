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

/// A pointer compared with `0` and given `0` is compared with and given `NULL`, as CODESYS code
/// tests and clears a pointer (specification 02 §4.2): `p = 0`, `0 <> p`, `p := 0`, `0` as a
/// declaration's initial value and as a call's argument, with parentheses around it too. The rule
/// holds under every profile, since `POINTER TO` is no IEC type. Catches the zero refused as an
/// integer where a pointer is wanted.
#[test]
fn a_pointer_takes_zero_as_null() {
    let source = r#"
FUNCTION IsSet : BOOL
VAR_INPUT
    p : POINTER TO INT;
END_VAR
IsSet := p <> 0;
END_FUNCTION

FUNCTION_BLOCK Holder
VAR_INPUT
    link : POINTER TO INT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    value : INT;
    p : POINTER TO INT := 0;
    q : POINTER TO INT;
    flag : BOOL;
    keeper : Holder;
END_VAR
p := ADR(value);
flag := p = 0;
flag := 0 = p;
flag := (0) <> p;
flag := IsSet(p := 0);
keeper(link := 0);
q := 0;
q := (0);
END_PROGRAM
"#;
    check_no_errors_in(Dialect::Iec, source);
    check_no_errors_in(Dialect::Codesys, source);
}

/// Only the unsigned, unprefixed integer literal `0` is a pointer's `NULL`: another number, a
/// signed or prefixed zero, a real, an integer variable and a `REF_TO` given `0` stay type errors
/// (specification 02 §4.2; IEC 61131-3 Ed.3 §6.4.4.10.2 gives a reference the one null `NULL`).
/// Catches the zero rule widened to any integer, to a computed zero, or to a `REF_TO`.
#[test]
fn only_the_literal_zero_is_a_pointers_null() {
    for statement in [
        "p := 1;",
        "p := -0;",
        "p := USINT#0;",
        "p := 0.0;",
        "p := zero;",
        "p := 1 - 1;",
        "r := 0;",
    ] {
        let source = format!(
            "PROGRAM Main\nVAR\n    p : POINTER TO INT;\n    r : REF_TO INT;\n    zero : INT;\nEND_VAR\n{statement}\nEND_PROGRAM\n"
        );
        check_has_error(&source, DiagnosticCode::IncompatibleAssignment);
    }
    for comparison in ["flag := p = 1;", "flag := r = 0;", "flag := p = zero;"] {
        let source = format!(
            "PROGRAM Main\nVAR\n    p : POINTER TO INT;\n    r : REF_TO INT;\n    zero : INT;\n    flag : BOOL;\nEND_VAR\n{comparison}\nEND_PROGRAM\n"
        );
        assert!(
            !check_errors(&source).is_empty(),
            "{comparison} must stay a type error"
        );
    }
}

/// `0` is no `NULL` where a pointer is only ordered, and a pointer argument takes `0` but no other
/// number: `p < 0` stays refused as every ordering of a pointer is, and `Take(p := 5)` is an
/// invalid argument. Catches the zero rule opening an ordering of pointers or an argument of any
/// number.
#[test]
fn a_pointer_is_not_ordered_and_takes_no_other_number() {
    let ordered = "PROGRAM Main\nVAR\n    p : POINTER TO INT;\n    flag : BOOL;\nEND_VAR\nflag := p < 0;\nEND_PROGRAM\n";
    check_has_error(ordered, DiagnosticCode::TypeMismatch);
    let argument = r#"
FUNCTION Take : BOOL
VAR_INPUT
    p : POINTER TO INT;
END_VAR
Take := p = 0;
END_FUNCTION

PROGRAM Main
VAR
    flag : BOOL;
END_VAR
flag := Take(p := 5);
END_PROGRAM
"#;
    check_has_error(argument, DiagnosticCode::InvalidArgumentType);
}

/// `p[i]` indexes a `POINTER TO T` as CODESYS does (specification 02 §4.2): it is the `T` that
/// lies `i` places on from the one `p` points at, read and written as `p^` is. A `VAR_INPUT`
/// pointer's elements are written (the input is the pointer, not what it points at), `p[i].x`
/// selects a member, `p[i][j]` indexes a pointer to an array, and `ADR(p[i])` is a pointer again.
/// The rule holds under every profile. Catches a pointer refused as no array, an element write
/// refused because the pointer is an input or a constant, and an element of the wrong type.
#[test]
fn a_pointer_is_indexed_as_the_values_it_points_at() {
    let source = r#"
TYPE Point :
STRUCT
    x : INT;
    y : INT;
END_STRUCT
END_TYPE

TYPE Row : ARRAY[0..3] OF INT;
END_TYPE

FUNCTION Fill : BOOL
VAR_INPUT
    p : POINTER TO INT;
    count : DINT;
END_VAR
VAR
    i : DINT;
END_VAR
FOR i := 0 TO count - 1 DO
    p[i] := 0;
END_FOR;
Fill := TRUE;
END_FUNCTION

PROGRAM Main
VAR CONSTANT
    pFixed : POINTER TO INT := 0;
END_VAR
VAR
    numbers : ARRAY[0..9] OF INT;
    points : ARRAY[0..3] OF Point;
    grid : ARRAY[0..2] OF Row;
    pNumber : POINTER TO INT;
    pPoint : POINTER TO Point;
    pGrid : POINTER TO Row;
    pLater : POINTER TO INT;
    byOffset : LINT;
    total : INT;
    done : BOOL;
END_VAR
pNumber := ADR(numbers[2]);
total := pNumber[0] + pNumber[7];
pNumber[1] := total;
pNumber[byOffset] := 1;
pPoint := ADR(points[1]);
pPoint[2].x := pPoint[0].y;
pGrid := ADR(grid[0]);
total := pGrid[1][3];
pGrid[2][0] := total;
pLater := ADR(pNumber[3]);
pFixed[0] := 5;
done := Fill(p := pNumber, count := 4);
END_PROGRAM
"#;
    check_no_errors_in(Dialect::Iec, source);
    check_no_errors_in(Dialect::Codesys, source);
}

/// A pointer takes one index of an integer type, only a `POINTER TO` is indexed (a `REF_TO` is
/// dereferenced with `^`), and the pointer itself stays a constant when it is declared so. Catches
/// `p[i, j]` or a real index accepted, a `REF_TO` indexed, an integer indexed, and a constant
/// pointer rebound through the index rule.
#[test]
fn a_pointer_takes_one_integer_index_and_only_a_pointer_is_indexed() {
    for (index, expected) in [
        ("p[1, 2]", DiagnosticCode::InvalidArrayIndex),
        ("p[1.5]", DiagnosticCode::InvalidArrayIndex),
        ("r[0]", DiagnosticCode::TypeMismatch),
        ("plain[0]", DiagnosticCode::TypeMismatch),
    ] {
        let source = format!(
            "PROGRAM Main\nVAR\n    p : POINTER TO INT;\n    r : REF_TO INT;\n    plain : INT;\n    value : INT;\nEND_VAR\nvalue := {index};\nEND_PROGRAM\n"
        );
        check_has_error(&source, expected);
    }
    let source = "PROGRAM Main\nVAR CONSTANT\n    pFixed : POINTER TO INT := 0;\nEND_VAR\npFixed := 0;\nEND_PROGRAM\n";
    check_has_error(source, DiagnosticCode::ConstantModification);
}

/// The program of the array-address tests: `{body}` runs in `Main` with a function `Send` that takes
/// a `POINTER TO BYTE`, arrays whose bytes `SIZEOF` counts and arrays of other data, and the
/// pointers.
fn buffer_program(body: &str) -> String {
    format!(
        r#"
TYPE Header :
STRUCT
    kind : BYTE;
    length : UINT;
END_STRUCT
END_TYPE

TYPE Holder :
STRUCT
    target : REF_TO INT;
END_STRUCT
END_TYPE

TYPE Colour : (Red, Green); END_TYPE

TYPE Four :
STRUCT OVERLAP
    number AT %B0 : UDINT;
    raw AT %B0 : ARRAY[0..3] OF BYTE;
END_STRUCT
END_TYPE

TYPE Placed :
STRUCT
    id : UDINT;
    value : Four;
END_STRUCT
END_TYPE

TYPE Shifted :
STRUCT
    id : BYTE;
    value : Four;
END_STRUCT
END_TYPE

{{attribute 'pack_mode' := '1'}}
TYPE Tight :
STRUCT
    low : INT;
    high : INT;
END_STRUCT
END_TYPE

{{attribute 'pack_mode' := '1'}}
TYPE Packed :
STRUCT
    kind : BYTE;
    value : DINT;
END_STRUCT
END_TYPE

TYPE Located :
STRUCT
    kind AT %B0 : BYTE;
    value AT %B1 : BYTE;
    late AT %B4 : BYTE;
END_STRUCT
END_TYPE

TYPE Either :
UNION
    number : DINT;
    raw : ARRAY[0..3] OF BYTE;
END_UNION
END_TYPE

FUNCTION_BLOCK Counter
VAR
    n : INT;
END_VAR
END_FUNCTION_BLOCK

FUNCTION Send : DINT
VAR_INPUT
    data : POINTER TO BYTE;
    size : UDINT;
END_VAR
Send := 0;
END_FUNCTION

PROGRAM Main
VAR
    words : ARRAY[0..9] OF INT;
    headers : ARRAY[0..1] OF Header;
    matrix : ARRAY[0..1, 0..2] OF REAL;
    colours : ARRAY[0..1] OF Colour;
    overlaps : ARRAY[0..1] OF Four;
    placed : ARRAY[0..1] OF Placed;
    tight : ARRAY[0..1] OF Tight;
    names : ARRAY[0..1] OF STRING[8];
    wide_names : ARRAY[0..1] OF WSTRING[8];
    unions : ARRAY[0..1] OF Either;
    shifted : ARRAY[0..1] OF Shifted;
    packed : ARRAY[0..1] OF Packed;
    located : ARRAY[0..1] OF Located;
    pointers : ARRAY[0..1] OF POINTER TO INT;
    holders : ARRAY[0..1] OF Holder;
    counters : ARRAY[0..1] OF Counter;
    one : BYTE;
    p : POINTER TO BYTE;
    q : POINTER TO ARRAY[0..9] OF INT;
    wrong : POINTER TO ARRAY[0..9] OF INT;
    result : DINT;
END_VAR
{body}
END_PROGRAM
"#
    )
}

/// Under the CODESYS profile `ADR(array)` binds a `POINTER TO BYTE`, in an assignment and as a
/// call's argument, as CODESYS code passes a buffer (specification 02 §4.4,
/// docs/IEC_DEVIATIONS.md DEV-039): silently from `ADR`, for an array of integers, of structures of
/// them, of reals in two dimensions, of an enumeration, of overlaps, of structures that hold an
/// overlap at a multiple of its alignment, and of structures whose pack mode moves no field.
/// Catches `ADR` of an array refused as a type mismatch, and a warning where the owner asked for
/// none.
#[test]
fn an_arrays_address_binds_a_pointer_to_byte_silently_under_the_codesys_profile() {
    let source = buffer_program(
        "p := ADR(words);\np := ADR(headers);\np := ADR(matrix);\np := ADR(colours);\n\
         p := ADR(overlaps);\np := ADR(placed);\np := ADR(tight);\n\
         result := Send(data := ADR(words), size := SIZEOF(words));",
    );
    assert_eq!(check_errors_in(Dialect::Codesys, &source), vec![]);
    let warnings = check_warnings_in(Dialect::Codesys, &source);
    for code in [
        DiagnosticCode::IncompatibleAssignment,
        DiagnosticCode::InvalidArgumentType,
    ] {
        assert!(!warnings.contains(&code), "{code:?} in {warnings:?}");
    }
}

/// A pointer to the array that is no `ADR` binds the `POINTER TO BYTE` with a warning, in an
/// assignment and as an argument, as the other bindings of DEV-039 do: the reinterpretation stays
/// visible where the pointer was made elsewhere. Catches a pointer variable that inherits the
/// silence of the `ADR` it came from, and one that is refused.
#[test]
fn a_pointer_to_an_array_binds_a_pointer_to_byte_with_a_warning() {
    for (body, code) in [
        (
            "q := ADR(words);\np := q;",
            DiagnosticCode::IncompatibleAssignment,
        ),
        (
            "q := ADR(words);\nresult := Send(data := q, size := 20);",
            DiagnosticCode::InvalidArgumentType,
        ),
    ] {
        let source = buffer_program(body);
        assert_eq!(check_errors_in(Dialect::Codesys, &source), vec![], "{body}");
        let warnings = check_warnings_in(Dialect::Codesys, &source);
        assert_eq!(
            warnings.iter().filter(|warning| **warning == code).count(),
            1,
            "{body}: {warnings:?}"
        );
    }
}

/// An array is no buffer when its elements hold a pointer, a reference or an instance, whose bytes
/// are no data a program may write, or when the running program holds other bytes than `SIZEOF`
/// counts: a text's length lies beside it, a union's variants lie one after the other, an overlap
/// after a `BYTE` starts at byte 4 where `SIZEOF` counts it at byte 1, and a pack mode and relative
/// addresses put a field elsewhere. So `ADR` of it stays a type mismatch under the CODESYS profile,
/// as does `ADR(array)` for a pointer to bytes under the IEC profile, where the form is not IEC's,
/// and a pointer to an array from the address of a byte. Catches an element type that is not looked
/// into (the structure holding a reference), a buffer that is sent with a length or padding among
/// its bytes, the profile gate and the reverse binding.
#[test]
fn an_arrays_address_binds_only_the_bytes_that_sizeof_counts() {
    for body in [
        "p := ADR(pointers);",
        "p := ADR(holders);",
        "p := ADR(counters);",
        "p := ADR(names);",
        "p := ADR(wide_names);",
        "p := ADR(unions);",
        "p := ADR(shifted);",
        "p := ADR(packed);",
        "p := ADR(located);",
        "wrong := ADR(one);",
    ] {
        let source = buffer_program(body);
        assert_eq!(
            check_errors_in(Dialect::Codesys, &source),
            vec![DiagnosticCode::IncompatibleAssignment],
            "{body}"
        );
    }
    let source = buffer_program("p := ADR(words);");
    assert_eq!(
        check_errors_in(Dialect::Iec, &source),
        vec![DiagnosticCode::IncompatibleAssignment]
    );
}
