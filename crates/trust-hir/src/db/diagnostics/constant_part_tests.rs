//! Specification 03 §3 and docs/IEC_DECISIONS.md 2026-12-13: a constant whose type holds members
//! has no value at compile time, and every place that needs a value before the program runs
//! refuses a member of it in one error, E202, that names the path and the constant, in one file
//! and across a project's files.
use super::super::*;
use super::tests::error_codes_and_messages;
use crate::diagnostics::DiagnosticCode;

/// The types and the constants of [`refused_where`]'s programs: a structure, a union, a
/// structure constant and an array of structures, a union constant, a structure constant without
/// an initial value, and one of a namespace.
const CONSTANTS_WITH_MEMBERS: &str = "\
TYPE
    Range : STRUCT
        Low : LREAL := 0.5;
        High : LREAL := 10.0;
        Count : INT := 4;
    END_STRUCT;
    Bits : UNION
        w : WORD;
        n : INT;
    END_UNION;
END_TYPE

NAMESPACE Cell
VAR_GLOBAL CONSTANT
    CLimits : Range := (Count := 2);
END_VAR
END_NAMESPACE

PROGRAM Main
VAR CONSTANT
    Limits : Range := (Count := 4);
    Steps : ARRAY[1..2] OF Range := [(Count := 2), (Count := 3)];
    Mask : Bits := (n := 3);
    Defaults : Range;
    N : INT := 4;
";

/// The words with which every place that needs a value at compile time refuses `path`, a part of
/// the constant `constant`, whose type holds members (specification 03 §3).
fn constant_part(path: &str, constant: &str) -> (DiagnosticCode, String) {
    (
        DiagnosticCode::InvalidOperation,
        format!(
            "'{path}' is part of the constant '{constant}', which has no value at compile time: use an elementary constant here"
        ),
    )
}

/// The errors of [`CONSTANTS_WITH_MEMBERS`] completed by `constants` in `Main`'s constants,
/// `variables` in its variables and `body` as its body, which must parse: the semantic errors
/// leave out a file that does not.
fn refused_where(constants: &str, variables: &str, body: &str) -> Vec<(DiagnosticCode, String)> {
    let source = format!(
        "{CONSTANTS_WITH_MEMBERS}{constants}\nEND_VAR\nVAR\n    i : INT;\n{variables}\nEND_VAR\n{body}\nEND_PROGRAM\n"
    );
    let parse = trust_syntax::parser::parse(&source);
    assert!(parse.ok(), "{:?}\n{source}", parse.errors());
    error_codes_and_messages(&source)
}

/// Specification 03 §3 and docs/IEC_DECISIONS.md 2026-12-13: a constant whose type holds members
/// has no value at compile time, and each place that needs one refuses a member of it with one
/// error, E202, that names the path and the constant: an array's bound, a subrange's limit, a
/// string's length, a `CASE` label alone or as a range's limit, an elementary constant's initial
/// value, also where it reads the member after a real literal, and an elementary variable's, of a
/// real type or of an integer type. Catches the words before (E101 "undefined constant 'Count'",
/// "case label must be a literal, enum value, or constant", "undefined identifier 'High'"), the
/// second error that a constant's own initial value had, and a constant's initial value left
/// without its error where the integer evaluation stops at a real literal first.
#[test]
fn a_member_of_a_constant_with_members_is_refused_in_one_error_where_a_value_is_needed() {
    let count = vec![constant_part("Limits.Count", "Limits")];
    let high = vec![constant_part("Limits.High", "Limits")];
    for (place, constants, variables, body, expected) in [
        (
            "an array's bound",
            "",
            "    a : ARRAY[1..Limits.Count] OF INT;",
            "",
            &count,
        ),
        (
            "a subrange's limit",
            "",
            "    s : INT(0..Limits.Count);",
            "",
            &count,
        ),
        (
            "a string's length",
            "",
            "    t : STRING[Limits.Count];",
            "",
            &count,
        ),
        (
            "a CASE label",
            "",
            "",
            "CASE i OF\n    Limits.Count: i := 0;\nEND_CASE;",
            &count,
        ),
        (
            "a CASE range's limit",
            "",
            "",
            "CASE i OF\n    Limits.Count..10: i := 0;\nEND_CASE;",
            &count,
        ),
        (
            "a constant's initial value",
            "    Span : LREAL := Limits.High - Limits.Low;",
            "",
            "",
            &high,
        ),
        (
            "a constant's initial value that reads the member after a real literal",
            "    Spread : LREAL := 1.5 + Limits.High;",
            "",
            "",
            &high,
        ),
        (
            "a real variable's initial value",
            "",
            "    x : LREAL := Limits.High;",
            "",
            &high,
        ),
        (
            "an integer variable's initial value",
            "",
            "    y : INT := Limits.Count;",
            "",
            &count,
        ),
    ] {
        assert_eq!(
            &refused_where(constants, variables, body),
            expected,
            "{place}"
        );
    }
}

/// Specification 03 §3: the refusal names the path as written and the constant that it reads a
/// part of, also through an element of an array of structures, a union's member, a constant
/// without an initial value, and a constant named with its namespace. Catches a refusal that
/// names the member alone, the element's index as the constant, or the namespace as the constant.
#[test]
fn the_refusal_names_the_path_and_the_constant_that_it_reads() {
    for (variables, path, constant) in [
        (
            "    a : ARRAY[1..Steps[1].Count] OF INT;",
            "Steps[1].Count",
            "Steps",
        ),
        ("    a : ARRAY[1..Mask.n] OF INT;", "Mask.n", "Mask"),
        (
            "    a : ARRAY[1..Defaults.Count] OF INT;",
            "Defaults.Count",
            "Defaults",
        ),
        (
            "    a : ARRAY[1..Cell.CLimits.Count] OF INT;",
            "Cell.CLimits.Count",
            "Cell.CLimits",
        ),
    ] {
        assert_eq!(
            refused_where("", variables, ""),
            vec![constant_part(path, constant)],
            "{variables}"
        );
    }
}

/// Specification 03 §3: a body reads a constant with members and its members as any variable's,
/// and an elementary constant keeps its value at compile time. Only a part of a constant whose type
/// holds members takes the new words: a name below an elementary constant, which names nothing,
/// stays E101 "undefined constant". Catches the refusal of a body's read and of an elementary
/// constant, and the new words for a name that is no part of a constant.
#[test]
fn a_body_read_and_an_elementary_constant_keep_their_judgement() {
    assert_eq!(
        refused_where(
            "",
            "    a : ARRAY[1..N] OF INT;\n    b : ARRAY[1..10] OF INT;\n    y : INT := N;",
            "i := Limits.Count + Steps[2].Count + Mask.n;\nb[Limits.Count] := 1;",
        ),
        vec![]
    );
    assert_eq!(
        refused_where("", "    a : ARRAY[1..N.Count] OF INT;", ""),
        vec![(
            DiagnosticCode::UndefinedVariable,
            "undefined constant 'Count'".to_string()
        )]
    );
}

/// Specification 03 §3: `SIZEOF` reads its operand's type and no value, so a member of a constant
/// with members in it is no part read at compile time, also in a constant's initial value whose
/// integer evaluation stops first at a real literal. Catches the refusal of `Limits.High` in
/// `SIZEOF(Limits.High)`.
#[test]
fn a_member_in_sizeof_is_no_part_read_at_compile_time() {
    let errors = refused_where("    Width : LREAL := 2.5 * SIZEOF(Limits.High);", "", "");
    assert!(
        !errors.contains(&constant_part("Limits.High", "Limits")),
        "{errors:?}"
    );
}

/// Specification 03 §3 refuses a part of a constant with members, and a partial access of a
/// literal, `(WORD#1).0` (specification 02, Table 17), reads no constant: neither a constant's nor
/// a variable's initial value that holds one is refused, beside a part of `Limits` that is. Catches
/// the analysis panicking on the path without names that the parser gives for the bit of a literal
/// (Codex on #1219).
#[test]
fn a_bit_of_a_literal_reads_no_constant() {
    let errors = refused_where(
        "    Bit : BOOL := (WORD#1).0;\n    Wide : LREAL := 1.5 + Limits.High;",
        "    y : BOOL := (WORD#2).1;",
        "",
    );
    let refusals: Vec<_> = errors
        .iter()
        .filter(|(_, message)| message.contains("is part of the constant"))
        .collect();
    assert_eq!(
        refusals,
        vec![&constant_part("Limits.High", "Limits")],
        "{errors:?}"
    );
}

/// Specification 26 §7 and §3: the walk that asks whether a constant's type holds members ends at
/// a type that it has seen. A constant of an array type whose element type is itself, directly
/// (`Loop`) or through another array type (`Ring` and `Link`), read where a value is needed at
/// compile time, in a real variable's initial value, an array's bound and a `CASE` label, leaves
/// the analysis to report each type that contains itself, and refuses no part of a constant with
/// members. Catches a walk that follows the elements without end: the language server's stack
/// overflowed on `x : LREAL := C.Count` (Codex on #1219).
#[test]
fn a_constant_of_a_type_that_contains_itself_ends_the_walk_through_its_elements() {
    let source = "\
TYPE
    Loop : ARRAY[1..1] OF Loop;
    Ring : ARRAY[1..1] OF Link;
    Link : ARRAY[1..1] OF Ring;
END_TYPE

PROGRAM Main
VAR CONSTANT
    C : Loop;
    R : Ring;
END_VAR
VAR
    i : INT;
    x : LREAL := C.Count;
    y : LREAL := R.Count;
    a : ARRAY[1..C.Count] OF INT;
END_VAR
CASE i OF
    R.Count: i := 1;
END_CASE
END_PROGRAM
";
    let parse = trust_syntax::parser::parse(source);
    assert!(parse.ok(), "{:?}", parse.errors());
    let errors = error_codes_and_messages(source);
    for name in ["Loop", "Ring", "Link"] {
        let cycle = (
            DiagnosticCode::CyclicDependency,
            format!("type '{name}' recursively contains itself by value"),
        );
        assert!(errors.contains(&cycle), "{name}: {errors:?}");
    }
    for (path, constant) in [("C.Count", "C"), ("R.Count", "R")] {
        assert!(
            !errors.contains(&constant_part(path, constant)),
            "{path}: {errors:?}"
        );
    }
}

/// The errors of each of `sources`, a project's files in that order, as (code, message) pairs.
fn errors_by_file(sources: &[&str]) -> Vec<Vec<(DiagnosticCode, String)>> {
    let mut db = Database::new();
    for (index, source) in sources.iter().enumerate() {
        let parse = trust_syntax::parser::parse(source);
        assert!(parse.ok(), "file {index}: {:?}", parse.errors());
        db.set_source_text(
            FileId(u32::try_from(index).expect("a few files")),
            (*source).to_string(),
        );
    }
    (0..sources.len())
        .map(|index| {
            db.diagnostics(FileId(u32::try_from(index).expect("a few files")))
                .iter()
                .filter(|diagnostic| diagnostic.is_error())
                .map(|diagnostic| (diagnostic.code, diagnostic.message.clone()))
                .collect()
        })
        .collect()
}

/// Specification 03 §3 across a project's files: a global constant with members that another file
/// declares, also in a namespace, is refused where a value is needed in the same words; a local
/// variable of the global constant's name is the variable, no part of the constant. Catches E101
/// "undefined constant 'Count'" for another file's constant, and the constant's words for a
/// variable that hides it.
#[test]
fn a_constant_of_another_file_is_refused_in_the_same_words() {
    let declarations = "\
TYPE
    Range : STRUCT
        Count : INT := 4;
    END_STRUCT;
END_TYPE

VAR_GLOBAL CONSTANT
    GLimits : Range := (Count := 5);
END_VAR

NAMESPACE Cell
VAR_GLOBAL CONSTANT
    CLimits : Range := (Count := 2);
END_VAR
END_NAMESPACE
";
    let reads = "\
PROGRAM Main
VAR
    a : ARRAY[1..GLimits.Count] OF INT;
    b : ARRAY[1..Cell.CLimits.Count] OF INT;
END_VAR
END_PROGRAM

PROGRAM Hides
VAR
    GLimits : Range;
    c : ARRAY[1..GLimits.Count] OF INT;
END_VAR
END_PROGRAM
";
    let errors = errors_by_file(&[declarations, reads]);
    assert_eq!(errors[0], vec![]);
    assert_eq!(
        errors[1][..2],
        [
            constant_part("GLimits.Count", "GLimits"),
            constant_part("Cell.CLimits.Count", "Cell.CLimits"),
        ]
    );
    assert!(
        errors[1].len() == 3 && !errors[1][2].1.contains("is part of the constant"),
        "{errors:?}"
    );
}

/// Specification 03 §3 across a project's files for constants without an initial value, which the
/// evaluation before the project's merge knows only by the other file's declarations: a global
/// constant with members that another file declares, read by its name, through its namespace, or
/// through a `USING` of the namespace, is refused once in the same words in a constant's `LREAL`
/// initial value, which a real literal begins, in an `INT` one and in an array's bound. Catches the
/// `LREAL` initial value without an error (Codex on #1219), E101 "undefined constant 'Count'" in
/// the others, and a refusal reported twice.
#[test]
fn a_constant_of_another_file_without_an_initial_value_is_refused_in_the_same_words() {
    let declarations = "\
TYPE
    Range : STRUCT
        High : LREAL := 2.0;
        Count : INT := 4;
    END_STRUCT;
END_TYPE

VAR_GLOBAL CONSTANT
    GLimits : Range;
END_VAR

NAMESPACE Cell
VAR_GLOBAL CONSTANT
    CLimits : Range;
END_VAR
END_NAMESPACE
";
    let reads = "\
USING Cell;

PROGRAM Main
VAR CONSTANT
    Span : LREAL := 1.5 + GLimits.High;
    Steps : INT := GLimits.Count;
    Width : LREAL := 1.5 + CLimits.High;
END_VAR
VAR
    a : ARRAY[1..GLimits.Count] OF INT;
    b : ARRAY[1..Cell.CLimits.Count] OF INT;
    c : ARRAY[1..CLimits.Count] OF INT;
END_VAR
END_PROGRAM
";
    let by_message = |mut errors: Vec<(DiagnosticCode, String)>| {
        errors.sort_by(|left, right| left.1.cmp(&right.1));
        errors
    };
    let errors = errors_by_file(&[declarations, reads]);
    assert_eq!(errors[0], vec![]);
    assert_eq!(
        by_message(errors[1].clone()),
        by_message(vec![
            constant_part("GLimits.High", "GLimits"),
            constant_part("GLimits.Count", "GLimits"),
            constant_part("CLimits.High", "CLimits"),
            constant_part("GLimits.Count", "GLimits"),
            constant_part("Cell.CLimits.Count", "Cell.CLimits"),
            constant_part("CLimits.Count", "CLimits"),
        ])
    );
}

/// Specification 03 §3 across a project's files for a constant that copies another constant: the
/// global constant `Fallback : Range := Default;`, read in another file, is a constant of type
/// `Range` whose members are refused once in its words, in a constant's `LREAL` initial value
/// that a real literal begins, in an `INT` one and in an array's bound. Catches a copy taken for a
/// constant without members from its initial value, which is a name and lists none, so that the
/// `LREAL` initial value had no error and the others E101 "undefined constant 'Count'" (Codex on
/// #1219).
#[test]
fn a_constant_of_another_file_that_copies_a_constant_is_refused_in_its_words() {
    let declarations = "\
TYPE
    Range : STRUCT
        High : LREAL := 2.0;
        Count : INT := 4;
    END_STRUCT;
END_TYPE

VAR_GLOBAL CONSTANT
    Default : Range := (High := 3.0, Count := 5);
    Fallback : Range := Default;
END_VAR
";
    let reads = "\
PROGRAM Main
VAR CONSTANT
    Span : LREAL := 1.5 + Fallback.High;
    Steps : INT := Fallback.Count;
END_VAR
VAR
    a : ARRAY[1..Fallback.Count] OF INT;
END_VAR
END_PROGRAM
";
    let by_message = |mut errors: Vec<(DiagnosticCode, String)>| {
        errors.sort_by(|left, right| left.1.cmp(&right.1));
        errors
    };
    let errors = errors_by_file(&[declarations, reads]);
    assert_eq!(errors[0], vec![]);
    assert_eq!(
        by_message(errors[1].clone()),
        by_message(vec![
            constant_part("Fallback.High", "Fallback"),
            constant_part("Fallback.Count", "Fallback"),
            constant_part("Fallback.Count", "Fallback"),
        ])
    );
}

/// Specification 03 §3 in the constant blocks whose initial values the constant evaluation does not
/// work out: a constant input's, output's, temporary's or static's initial value that reads a
/// member of a constant with members is refused once in the constant's words, of a real type, also
/// after a real literal, and of an integer type, as a variable's is. Catches the refusal left to
/// the evaluation, which never works these blocks out, so that none was said (Codex on #1219).
#[test]
fn a_constant_input_output_temporary_or_static_refuses_a_part_of_a_constant_once() {
    let source = "\
TYPE
    Range : STRUCT
        High : LREAL := 10.0;
        Count : INT := 4;
    END_STRUCT;
END_TYPE

VAR_GLOBAL CONSTANT
    Limits : Range := (Count := 4);
END_VAR

FUNCTION_BLOCK Fb
VAR_INPUT CONSTANT
    Span : LREAL := Limits.High;
    Steps : INT := Limits.Count;
END_VAR
VAR_OUTPUT CONSTANT
    Width : LREAL := 1.5 + Limits.High;
END_VAR
VAR_TEMP CONSTANT
    Depth : INT := Limits.Count;
END_VAR
VAR_STAT CONSTANT
    Height : LREAL := Limits.High;
END_VAR
END_FUNCTION_BLOCK
";
    let parse = trust_syntax::parser::parse(source);
    assert!(parse.ok(), "{:?}", parse.errors());
    let by_message = |mut errors: Vec<(DiagnosticCode, String)>| {
        errors.sort_by(|left, right| left.1.cmp(&right.1));
        errors
    };
    assert_eq!(
        by_message(error_codes_and_messages(source)),
        by_message(vec![
            constant_part("Limits.High", "Limits"),
            constant_part("Limits.Count", "Limits"),
            constant_part("Limits.High", "Limits"),
            constant_part("Limits.Count", "Limits"),
            constant_part("Limits.High", "Limits"),
        ])
    );
}

/// Specification 03 §3 in a namespace's global constants: a constant without an initial value,
/// `Limits : Range;`, is read from its namespace and from a namespace inside it, and each read of
/// a member is refused once in its words: after a real literal in a constant's `LREAL` initial
/// value, in an `INT` one and in an array's bound. Catches the reads looked up from the global
/// scope, which the collection has returned to when it works the constants out, so that the
/// `LREAL` initial values had no error and the `INT` one E101 "undefined constant 'Count'" (Codex
/// on #1219).
#[test]
fn a_constant_of_a_namespace_is_read_from_its_namespace_and_refused_in_its_words() {
    let source = "\
TYPE
    Range : STRUCT
        High : LREAL := 2.0;
        Count : INT := 4;
    END_STRUCT;
END_TYPE

NAMESPACE Cell
VAR_GLOBAL CONSTANT
    Limits : Range;
    Span : LREAL := 1.5 + Limits.High;
    Steps : INT := Limits.Count;
END_VAR
VAR_GLOBAL
    Buffer : ARRAY[1..Limits.Count] OF INT;
END_VAR
NAMESPACE Line
VAR_GLOBAL CONSTANT
    Width : LREAL := 1.5 + Limits.High;
END_VAR
END_NAMESPACE
END_NAMESPACE
";
    let parse = trust_syntax::parser::parse(source);
    assert!(parse.ok(), "{:?}", parse.errors());
    let by_message = |mut errors: Vec<(DiagnosticCode, String)>| {
        errors.sort_by(|left, right| left.1.cmp(&right.1));
        errors
    };
    assert_eq!(
        by_message(error_codes_and_messages(source)),
        by_message(vec![
            constant_part("Limits.High", "Limits"),
            constant_part("Limits.Count", "Limits"),
            constant_part("Limits.Count", "Limits"),
            constant_part("Limits.High", "Limits"),
        ])
    );
}

/// Specification 03 §3 and specification 04 §9 across a project's files: in the namespace `Cell`,
/// which uses `Library`, the name `Limits` names another file's `Library.Limits`, a constant of
/// the structure `Range` without an initial value, before this file's global elementary `Limits`.
/// Its members are refused once in its words, after a real literal in a constant's `LREAL` initial
/// value and in an `INT` one, while outside `Cell` the global `Limits` stays the elementary
/// constant that `Twice` doubles. Catches the global `Limits` taken before the project's merge, so
/// that the `LREAL` initial value had no error and the `INT` one E101 "undefined constant 'Count'"
/// (Codex on #1219).
#[test]
fn a_used_namespace_of_another_file_comes_before_the_global_names() {
    let library = "\
TYPE
    Range : STRUCT
        High : LREAL := 2.0;
        Count : INT := 4;
    END_STRUCT;
END_TYPE

NAMESPACE Library
VAR_GLOBAL CONSTANT
    Limits : Range;
END_VAR
END_NAMESPACE
";
    let reads = "\
VAR_GLOBAL CONSTANT
    Limits : INT := 5;
    Twice : INT := 2 * Limits;
END_VAR

NAMESPACE Cell
USING Library;
VAR_GLOBAL CONSTANT
    Span : LREAL := 1.5 + Limits.High;
    Steps : INT := Limits.Count;
END_VAR
END_NAMESPACE
";
    let by_message = |mut errors: Vec<(DiagnosticCode, String)>| {
        errors.sort_by(|left, right| left.1.cmp(&right.1));
        errors
    };
    let errors = errors_by_file(&[library, reads]);
    assert_eq!(errors[0], vec![]);
    assert_eq!(
        by_message(errors[1].clone()),
        by_message(vec![
            constant_part("Limits.High", "Limits"),
            constant_part("Limits.Count", "Limits"),
        ])
    );
}
