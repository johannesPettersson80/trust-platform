//! The pointers to another type that a pointer binds under the CODESYS profile (specification 02
//! §4.4; docs/IEC_DEVIATIONS.md DEV-039, round 5): a `POINTER TO BYTE` the address of a structure or
//! of any other value held in the bytes that `SIZEOF` counts, a pointer to a whole number one of its
//! size, and a `POINTER TO T` the pointer behind a `POINTER TO POINTER TO T`. What an array binds is
//! in `codesys_forms.rs`; what the pointers then reach in `trust-runtime`'s
//! `native_pointer_bindings.rs`.

mod common;

use common::*;

/// `{body}` in a program of values of every kind and pointers to bytes and numbers.
fn program(body: &str) -> String {
    format!(
        r#"
TYPE Colour : (Red, Green); END_TYPE
TYPE Percent : INT(0..100); END_TYPE

TYPE Telegram :
STRUCT
    kind : BYTE;
    number : DINT;
    ready : BOOL;
    values : ARRAY[0..2] OF REAL;
END_STRUCT
END_TYPE

TYPE Four :
STRUCT OVERLAP
    number AT %B0 : UDINT;
    raw AT %B0 : ARRAY[0..3] OF BYTE;
END_STRUCT
END_TYPE

TYPE Named :
STRUCT
    id : INT;
    name : STRING[8];
END_STRUCT
END_TYPE

TYPE Linked :
STRUCT
    id : INT;
    next : POINTER TO INT;
END_STRUCT
END_TYPE

{{attribute 'pack_mode' := '1'}}
TYPE Packed :
STRUCT
    kind : BYTE;
    value : DINT;
END_STRUCT
END_TYPE

TYPE Either :
UNION
    number : DINT;
    raw : ARRAY[0..3] OF BYTE;
END_UNION
END_TYPE

TYPE Boxed :
STRUCT OVERLAP
    either AT %B0 : Either;
END_STRUCT
END_TYPE

FUNCTION_BLOCK Counter
VAR_OUTPUT
    y : INT;
END_VAR
y := y + 1;
END_FUNCTION_BLOCK

FUNCTION Send : UDINT
VAR_INPUT
    data : POINTER TO BYTE;
    size : UDINT;
END_VAR
Send := size;
END_FUNCTION

FUNCTION Read : UDINT
VAR_INPUT
    number : POINTER TO UDINT;
END_VAR
Read := number^;
END_FUNCTION

PROGRAM Main
VAR
    telegram : Telegram;
    telegrams : ARRAY[0..1] OF Telegram;
    four : Four;
    colour : Colour;
    percent : Percent;
    ready : BOOL;
    i : INT;
    di : DINT;
    ui : UINT;
    ud : UDINT;
    li : LINT;
    w : WORD;
    dw : DWORD;
    lw : LWORD;
    r : REAL;
    lr : LREAL;
    t : TIME;
    named : Named;
    linked : Linked;
    packed : Packed;
    either : Either;
    boxed : Boxed;
    boxes : ARRAY[0..1] OF Boxed;
    wide : WSTRING[8];
    refWide : REFERENCE TO WSTRING[8];
    counter : Counter;
    pt : POINTER TO Telegram;
    p : POINTER TO BYTE;
    pi : POINTER TO INT;
    pdi : POINTER TO DINT;
    pud : POINTER TO UDINT;
    pdw : POINTER TO DWORD;
    plw : POINTER TO LWORD;
    pr : POINTER TO REAL;
    ppud : POINTER TO POINTER TO UDINT;
    result : UDINT;
    number : UDINT;
END_VAR
{body}
END_PROGRAM
"#
    )
}

const ASSIGNMENT: DiagnosticCode = DiagnosticCode::IncompatibleAssignment;
const ARGUMENT: DiagnosticCode = DiagnosticCode::InvalidArgumentType;

/// How many warnings of `code` the program with `body` has under the CODESYS profile, which must
/// take it without an error.
fn accepted_with(body: &str, code: DiagnosticCode) -> usize {
    let source = program(body);
    assert_eq!(check_errors_in(Dialect::Codesys, &source), vec![], "{body}");
    check_warnings_in(Dialect::Codesys, &source)
        .iter()
        .filter(|warning| **warning == code)
        .count()
}

/// The address of a structure, of an element of an array of them and of a value of any elementary
/// type, an enumeration, a subrange and an overlap binds a `POINTER TO BYTE`, silently; a pointer to
/// a structure does with one warning. The IEC profile refuses each. Catches the usual way to give a
/// telegram to a send, `ADR(telegram)`, refused.
#[test]
fn a_pointer_to_byte_binds_the_address_of_a_value_held_as_sizeof_counts() {
    for value in [
        "telegram",
        "telegrams[1]",
        "telegram.values",
        "telegram.number",
        "four",
        "four.number",
        "colour",
        "percent",
        "ready",
        "i",
        "ud",
        "lw",
        "lr",
        "t",
    ] {
        let body = format!("p := ADR({value});");
        assert_eq!(accepted_with(&body, ASSIGNMENT), 0, "{body}");
        assert_eq!(
            check_errors_in(Dialect::Iec, &program(&body)),
            vec![ASSIGNMENT],
            "{body}"
        );
    }
    let body = "result := Send(data := ADR(telegram), size := SIZEOF(telegram));";
    assert_eq!(accepted_with(body, ARGUMENT), 0);
    assert_eq!(
        accepted_with("pt := ADR(telegram);\np := pt;", ASSIGNMENT),
        1
    );
    let body = "pt := ADR(telegram);\nresult := Send(data := pt, size := 4);";
    assert_eq!(accepted_with(body, ARGUMENT), 1);
}

/// The address of a value that holds a pointer, an instance or a text, of a union, also in an
/// overlap, of a packed structure and of a character of a `WSTRING` binds no `POINTER TO BYTE`.
/// Catches a structure or an overlap whose members are not looked into, so that a program forges a
/// pointer, sends the padding that its pack mode leaves out or a union's variants one behind the
/// other, and a pointer to half of a character, which stopped the program at its first use.
#[test]
fn a_pointer_to_byte_binds_no_value_held_otherwise() {
    for value in [
        "named",
        "linked",
        "packed",
        "either",
        "boxed",
        "boxes",
        "wide",
        "wide[0]",
        "refWide[0]",
        "counter",
        "pud",
    ] {
        let body = format!("p := ADR({value});");
        assert_eq!(
            check_errors_in(Dialect::Codesys, &program(&body)),
            vec![ASSIGNMENT],
            "{body}"
        );
        let body = format!("result := Send(ADR({value}), 1);");
        assert_eq!(
            check_errors_in(Dialect::Codesys, &program(&body)),
            vec![ARGUMENT],
            "{body}"
        );
    }
}

/// A pointer to an integer or a bit string binds one of the same size: silently from an `ADR`, with
/// one warning from another pointer. It binds none of another size, and none to a value whose bits
/// are no whole number or that holds only some of them: a real, a time, an enumeration. The IEC
/// profile refuses each. Catches a pointer that reads bytes beside the value.
#[test]
fn a_pointer_to_a_whole_number_binds_one_of_its_size_only() {
    for body in [
        "pud := ADR(dw);",
        "pdw := ADR(ud);",
        "pdi := ADR(ud);",
        "pi := ADR(w);",
        "plw := ADR(li);",
    ] {
        assert_eq!(accepted_with(body, ASSIGNMENT), 0, "{body}");
        assert_eq!(
            check_errors_in(Dialect::Iec, &program(body)),
            vec![ASSIGNMENT],
            "{body}"
        );
    }
    assert_eq!(accepted_with("pdw := pud;", ASSIGNMENT), 1);
    assert_eq!(accepted_with("number := Read(number := pdw);", ARGUMENT), 1);
    for body in [
        "pud := ADR(ui);",
        "pud := ADR(lw);",
        "pud := ADR(r);",
        "pr := ADR(ud);",
        "pud := ADR(t);",
        "pi := ADR(colour);",
        "pdw := pi;",
        "pud := ADR(telegram);",
    ] {
        assert_eq!(
            check_errors_in(Dialect::Codesys, &program(body)),
            vec![ASSIGNMENT],
            "{body}"
        );
    }
}

/// The warnings' texts of the program with `body` under the CODESYS profile.
fn warning_texts(body: &str) -> Vec<String> {
    let mut db = Database::new();
    db.set_dialect(Dialect::Codesys);
    let file = FileId(0);
    db.set_source_text(file, program(body));
    db.diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Warning)
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

/// A `POINTER TO POINTER TO UDINT` given where a `POINTER TO UDINT` is wanted, or a `POINTER TO DWORD`,
/// which binds one, gives the pointer behind it, with one warning that names the missing `^`. The
/// address of a pointer, a pointer behind which lies another type, and every such form under the IEC
/// profile stay errors. Catches the form refused, taken without a word, and taken where the program
/// asks for the address of a pointer.
#[test]
fn a_pointer_to_a_pointer_gives_the_one_behind_it_with_a_warning() {
    for body in ["pud := ppud;", "pdw := ppud;", "pud := (ppud);"] {
        assert_eq!(accepted_with(body, ASSIGNMENT), 1, "{body}");
        assert_eq!(
            check_errors_in(Dialect::Iec, &program(body)),
            vec![ASSIGNMENT],
            "{body}"
        );
    }
    assert_eq!(accepted_with("number := Read(ppud);", ARGUMENT), 1);
    assert_eq!(
        accepted_with("number := Read(number := ppud);", ARGUMENT),
        1
    );
    let texts = warning_texts("pud := ppud;");
    assert!(
        texts.contains(
            &"'ppud' points at a pointer: 'ppud^', the pointer behind it, is taken as \
              'POINTER TO UDINT'"
                .to_string()
        ),
        "{texts:?}"
    );
    for body in ["pud := ADR(pud);", "pi := ppud;", "p := ADR(ppud);"] {
        assert_eq!(
            check_errors_in(Dialect::Codesys, &program(body)),
            vec![ASSIGNMENT],
            "{body}"
        );
    }
    // `^` and `[0]` give the pointer itself: nothing to warn of.
    assert_eq!(
        accepted_with("pud := ppud^;\npud := ppud[0];", ASSIGNMENT),
        0
    );
}
