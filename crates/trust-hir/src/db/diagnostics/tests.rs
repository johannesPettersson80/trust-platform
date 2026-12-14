use super::super::*;
use crate::diagnostics::DiagnosticCode;
use crate::dialect::Dialect;
use crate::DiagnosticSeverity;

#[test]
fn test_database_basic() {
    let mut db = Database::new();
    let file = FileId(0);

    db.set_source_text(file, "PROGRAM Test END_PROGRAM".to_string());

    let source = db.source_text(file);
    assert!(source.contains("PROGRAM"));
}

#[test]
fn test_expr_id_type_of() {
    let mut db = Database::new();
    let file = FileId(0);
    let source = "PROGRAM Test VAR x : DINT; END_VAR x := 1 + 2; END_PROGRAM";
    db.set_source_text(file, source.to_string());

    let plus_offset = source.find('+').unwrap() as u32;
    let expr_id = db.expr_id_at_offset(file, plus_offset).unwrap();
    let expr_type = db.type_of(file, expr_id);
    assert_eq!(expr_type, TypeId::SINT);
}

#[test]
fn test_expr_id_type_of_based_literal() {
    let mut db = Database::new();
    let file = FileId(0);
    let source = "PROGRAM Test VAR x : UINT; END_VAR x := 16#FF; END_PROGRAM";
    db.set_source_text(file, source.to_string());

    let hash_offset = source.find('#').unwrap() as u32;
    let expr_id = db.expr_id_at_offset(file, hash_offset).unwrap();
    let expr_type = db.type_of(file, expr_id);
    assert_eq!(expr_type, TypeId::USINT);
}

#[test]
fn test_type_of_cache_invalidates_on_change() {
    let mut db = Database::new();
    let file = FileId(0);
    let source = "PROGRAM Test VAR x : DINT; END_VAR x := 1 + 2; END_PROGRAM";
    db.set_source_text(file, source.to_string());

    let plus_offset = source.find('+').unwrap() as u32;
    let expr_id = db.expr_id_at_offset(file, plus_offset).unwrap();
    let expr_type = db.type_of(file, expr_id);
    assert_eq!(expr_type, TypeId::SINT);

    let updated = "PROGRAM Test VAR x : DINT; END_VAR x := REAL#1.0 + REAL#2.0; END_PROGRAM";
    db.set_source_text(file, updated.to_string());
    let plus_offset = updated.find('+').unwrap() as u32;
    let expr_id = db.expr_id_at_offset(file, plus_offset).unwrap();
    let expr_type = db.type_of(file, expr_id);
    assert_eq!(expr_type, TypeId::REAL);
}

// A literal beyond i64 is not evaluable in a type or member default, so it reports this message.
const NOT_CONSTANT_MEMBER_DEFAULT: &str =
    "type/member default initializer must be a constant expression";

/// Error messages reported for `source`, in report order.
fn error_messages(source: &str) -> Vec<String> {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    db.diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.is_error())
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

/// Error messages for `source` analyzed under `dialect`.
fn error_messages_in(dialect: Dialect, source: &str) -> Vec<String> {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    db.diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.is_error())
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

#[test]
fn ulint_maximum_literal_assigns_and_initializes_without_errors() {
    let assigned = "PROGRAM Main\nVAR u : ULINT; END_VAR\nu := 18446744073709551615;\nEND_PROGRAM";
    assert_eq!(error_messages(assigned), Vec::<String>::new());
    let initialized = "PROGRAM Main\nVAR u : ULINT := 18446744073709551615; END_VAR\nEND_PROGRAM";
    assert_eq!(error_messages(initialized), Vec::<String>::new());
}

#[test]
fn lint_minimum_literal_initializes_typed_and_untyped_without_errors() {
    for initial in ["LINT#-9223372036854775808", "-9223372036854775808"] {
        let source = format!("PROGRAM Main\nVAR x : LINT := {initial}; END_VAR\nEND_PROGRAM");
        assert_eq!(error_messages(&source), Vec::<String>::new(), "{initial}");
    }
}

#[test]
fn literal_one_past_an_integer_bound_is_reported_once() {
    // IEC_DEVIATIONS 2026-10-28: DINT into ULINT is a narrowing binding (warning); the
    // out-of-range literal is reported exactly once as OutOfRange, because
    // the warning no longer suppresses the range check.
    let source = "PROGRAM Main\nVAR u : ULINT; END_VAR\nu := 18446744073709551616;\nEND_PROGRAM";
    assert_only_error_in(
        Dialect::Codesys,
        source,
        DiagnosticCode::OutOfRange,
        "integer literal 18446744073709551616 is outside the range of ULINT",
    );
    assert_one_narrowing_warning_in(
        Dialect::Codesys,
        source,
        DiagnosticCode::IncompatibleAssignment,
    );
    for (initial, message) in [
        (
            "ULINT := 18446744073709551616",
            "integer literal 18446744073709551616 is outside the range of ULINT",
        ),
        (
            "LINT := 9223372036854775808",
            "integer literal 9223372036854775808 is outside the range of LINT",
        ),
        (
            "LINT := -9223372036854775809",
            "integer literal -9223372036854775809 is outside the range of LINT",
        ),
    ] {
        let source = format!("PROGRAM Main\nVAR x : {initial}; END_VAR\nEND_PROGRAM");
        assert_only_error(&source, DiagnosticCode::OutOfRange, message);
    }
}

#[test]
fn integer_subrange_takes_its_base_type_then_checks_its_bounds() {
    assert_no_errors(
        "PROGRAM Main\nVAR x : LINT(0..10000000000) := 5000000000; END_VAR\nEND_PROGRAM",
    );
    assert_only_error(
        "PROGRAM Main\nVAR x : LINT(0..10000000000) := 20000000000; END_VAR\nEND_PROGRAM",
        DiagnosticCode::OutOfRange,
        "integer default 20000000000 is outside target type range 0..10000000000",
    );
    assert_no_errors(
        "PROGRAM Main\nVAR x : LINT(0..10000000000); END_VAR\nx := 5000000000;\nEND_PROGRAM",
    );
    assert_only_error(
        "PROGRAM Main\nVAR x : LINT(0..10000000000); END_VAR\nx := 20000000000;\nEND_PROGRAM",
        DiagnosticCode::OutOfRange,
        "value 20000000000 outside subrange 0..10000000000",
    );
}

#[test]
fn comparison_literal_takes_the_other_operand_type_in_analysis() {
    // A representable literal contextualizes to UDINT and compares clean.
    let accepted = error_messages(
        "PROGRAM Main\nVAR d : UDINT; r : BOOL; END_VAR\nr := d > 3000000000;\nEND_PROGRAM",
    );
    assert_eq!(accepted, Vec::<String>::new());
    // IEC_DEVIATIONS 2026-10-28: a literal beyond the UDINT range keeps its own integer type
    // and the cross-width comparison admits silently under the CODESYS
    // profile (the mathematical result is exact; the literal's own range is
    // its own business). Other profiles keep the strict comparison.
    let rejected = error_messages_in(
        Dialect::Codesys,
        "PROGRAM Main\nVAR d : UDINT; r : BOOL; END_VAR\nr := d > 5000000000;\nEND_PROGRAM",
    );
    assert_eq!(rejected, Vec::<String>::new());
}

#[test]
fn array_element_and_struct_field_defaults_take_their_declared_types() {
    let array = error_messages(
        "PROGRAM Main\nVAR x : ARRAY[0..1] OF LINT := [3000000000, -3000000000]; \
         END_VAR\nEND_PROGRAM",
    );
    assert_eq!(array, Vec::<String>::new());
    let field = error_messages(
        "TYPE S : STRUCT f : ULINT := 18446744073709551615; END_STRUCT END_TYPE\n\
         PROGRAM Main\nVAR s : S; END_VAR\nEND_PROGRAM",
    );
    assert_eq!(field, Vec::<String>::new());
    let one_past = error_messages(
        "TYPE S : STRUCT f : ULINT := 18446744073709551616; END_STRUCT END_TYPE\n\
         PROGRAM Main\nVAR s : S; END_VAR\nEND_PROGRAM",
    );
    assert!(
        one_past
            .iter()
            .any(|message| message == NOT_CONSTANT_MEMBER_DEFAULT),
        "{one_past:?}"
    );
}

/// Error diagnostics for `source` as (code, message) pairs.
fn error_codes_and_messages(source: &str) -> Vec<(DiagnosticCode, String)> {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    db.diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.is_error())
        .map(|diagnostic| (diagnostic.code, diagnostic.message.clone()))
        .collect()
}

/// Asserts that `source` has no error diagnostics.
fn assert_no_errors(source: &str) {
    let errors = error_codes_and_messages(source);
    assert!(errors.is_empty(), "{errors:?}");
}

/// Asserts that `source` has exactly one error diagnostic, with this code and message.
fn assert_only_error(source: &str, code: DiagnosticCode, message: &str) {
    let errors = error_codes_and_messages(source);
    assert!(
        errors.len() == 1 && errors[0].0 == code && errors[0].1 == message,
        "expected exactly one {code:?}: {message}; got {errors:?}"
    );
}

/// Dialect-aware variant of [`assert_only_error`].
fn assert_only_error_in(dialect: Dialect, source: &str, code: DiagnosticCode, message: &str) {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    let errors: Vec<(DiagnosticCode, String)> = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.is_error())
        .map(|diagnostic| (diagnostic.code, diagnostic.message.clone()))
        .collect();
    assert!(
        errors.len() == 1 && errors[0].0 == code && errors[0].1 == message,
        "expected exactly one {code:?}: {message}; got {errors:?}"
    );
}

/// Asserts that `source` has exactly one error diagnostic, with this code.
fn assert_only_error_code(source: &str, code: DiagnosticCode) {
    let errors = error_codes_and_messages(source);
    assert!(
        errors.len() == 1 && errors[0].0 == code,
        "expected exactly one {code:?}; got {errors:?}"
    );
}

/// Narrowing-warning variant analyzed under `dialect`.
fn assert_one_narrowing_warning_in(dialect: Dialect, source: &str, code: DiagnosticCode) {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    let narrowing = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| {
            diagnostic.code == code && diagnostic.severity == DiagnosticSeverity::Warning
        })
        .count();
    assert_eq!(
        narrowing, 1,
        "expected exactly one narrowing warning for {code:?} in {source}"
    );
}

#[test]
fn literal_above_lint_maximum_is_rejected_by_assignment_analysis() {
    assert_only_error(
        "PROGRAM Main\nVAR x : LINT; END_VAR\nx := 9223372036854775808;\nEND_PROGRAM",
        DiagnosticCode::OutOfRange,
        "integer literal 9223372036854775808 is outside the range of LINT",
    );
    assert_no_errors(
        "PROGRAM Main\nVAR x : LINT; END_VAR\nx := -9223372036854775808;\nEND_PROGRAM",
    );
}

#[test]
fn narrow_literal_assignment_reports_range_once_and_narrowing_warning() {
    // IEC_DEVIATIONS 2026-10-28: under the CODESYS profile the
    // assignment-level rejection of 128 into SINT is a narrowing warning,
    // so the range check still runs and reports the out-of-range literal
    // exactly once. Other profiles keep both diagnostics as errors.
    let source = "PROGRAM Main\nVAR small : SINT; END_VAR\nsmall := 128;\nEND_PROGRAM";
    assert_only_error_in(
        Dialect::Codesys,
        source,
        DiagnosticCode::OutOfRange,
        "integer literal 128 is outside the range of SINT",
    );
    assert_one_narrowing_warning_in(
        Dialect::Codesys,
        source,
        DiagnosticCode::IncompatibleAssignment,
    );
}

#[test]
fn udint_call_argument_outside_its_range_is_reported_once() {
    let function = "FUNCTION F : INT\nVAR_INPUT x : UDINT; END_VAR\nF := 1;\nEND_FUNCTION\n";
    let outside = format!(
        "{function}PROGRAM Main\nVAR r : INT; END_VAR\nr := F(x := 4294967296);\nEND_PROGRAM"
    );
    // IEC_DEVIATIONS 2026-10-28: under the CODESYS profile the narrowed
    // argument is a warning; the out-of-range literal is the only error,
    // reported once. Other profiles keep both diagnostics as errors.
    assert_only_error_in(
        Dialect::Codesys,
        &outside,
        DiagnosticCode::OutOfRange,
        "integer literal 4294967296 is outside the range of UDINT",
    );
    assert_one_narrowing_warning_in(
        Dialect::Codesys,
        &outside,
        DiagnosticCode::InvalidArgumentType,
    );
    let inside = format!(
        "{function}PROGRAM Main\nVAR r : INT; END_VAR\nr := F(x := 4294967295);\nEND_PROGRAM"
    );
    assert_no_errors(&inside);
}

#[test]
fn usint_return_value_outside_its_range_is_reported_once() {
    // The return check already rejects the value, so only that diagnostic is reported.
    assert_only_error_code(
        "FUNCTION G : USINT\nRETURN 256;\nEND_FUNCTION",
        DiagnosticCode::InvalidReturnType,
    );
    assert_no_errors("FUNCTION G : USINT\nRETURN 255;\nEND_FUNCTION");
}

#[test]
fn call_argument_is_checked_against_its_subrange_bounds() {
    let function = "FUNCTION F : INT\nVAR_INPUT x : INT(0..100); END_VAR\nF := x;\nEND_FUNCTION\n";
    let outside =
        format!("{function}PROGRAM Main\nVAR r : INT; END_VAR\nr := F(x := 500);\nEND_PROGRAM");
    assert_only_error(
        &outside,
        DiagnosticCode::OutOfRange,
        "value 500 outside subrange 0..100",
    );
    let inside =
        format!("{function}PROGRAM Main\nVAR r : INT; END_VAR\nr := F(x := 50);\nEND_PROGRAM");
    assert_no_errors(&inside);
}

#[test]
fn return_value_is_checked_against_its_subrange_bounds() {
    let declarations = "TYPE Small : INT(0..100); END_TYPE\nFUNCTION G : Small\n";
    assert_only_error(
        &format!("{declarations}RETURN 500;\nEND_FUNCTION"),
        DiagnosticCode::OutOfRange,
        "value 500 outside subrange 0..100",
    );
    assert_no_errors(&format!("{declarations}RETURN 50;\nEND_FUNCTION"));
}

#[test]
fn for_bound_is_checked_against_its_control_variable_subrange() {
    // A subrange is not a valid FOR iterator, so such a loop also reports the iterator itself.
    let declarations = "TYPE Small : INT(0..100); END_TYPE\nPROGRAM Main\nVAR i : Small; END_VAR\n";
    let outside = error_codes_and_messages(&format!(
        "{declarations}FOR i := 0 TO 500 DO\nEND_FOR;\nEND_PROGRAM"
    ));
    let range_errors = outside
        .iter()
        .filter(|(code, _)| *code == DiagnosticCode::OutOfRange)
        .count();
    assert_eq!(range_errors, 1, "{outside:?}");
    assert!(
        outside.iter().any(|(code, message)| {
            *code == DiagnosticCode::OutOfRange && message == "value 500 outside subrange 0..100"
        }),
        "{outside:?}"
    );
    let inside = error_codes_and_messages(&format!(
        "{declarations}FOR i := 0 TO 50 DO\nEND_FOR;\nEND_PROGRAM"
    ));
    assert!(
        inside
            .iter()
            .all(|(code, _)| *code != DiagnosticCode::OutOfRange),
        "{inside:?}"
    );
}

#[test]
fn comparison_with_subrange_operand_keeps_literals_in_the_base_type() {
    assert_no_errors(
        "PROGRAM Main\nVAR x : UDINT(0..100); r : BOOL; END_VAR\n\
         r := x > 3000000000;\nEND_PROGRAM",
    );
}

#[test]
fn lint_initializer_above_i64_maximum_is_a_range_error() {
    assert_only_error(
        "PROGRAM Main\nVAR x : LINT := 9223372036854775808; END_VAR\nEND_PROGRAM",
        DiagnosticCode::OutOfRange,
        "integer literal 9223372036854775808 is outside the range of LINT",
    );
}

#[test]
fn usint_initializer_above_its_range_is_a_range_error_in_constant_blocks_too() {
    assert_only_error(
        "PROGRAM Main\nVAR x : USINT := 256; END_VAR\nEND_PROGRAM",
        DiagnosticCode::OutOfRange,
        "integer literal 256 is outside the range of USINT",
    );
    assert_only_error(
        "PROGRAM Main\nVAR CONSTANT c : USINT := 256; END_VAR\nEND_PROGRAM",
        DiagnosticCode::OutOfRange,
        "integer literal 256 is outside the range of USINT",
    );
    assert_no_errors("PROGRAM Main\nVAR x : USINT := 255; END_VAR\nEND_PROGRAM");
}

/// A structure, a type that names it, a union, global constants of the structure (one naming the
/// other), and a constant of it, or of an array of it, in a function, a function block, a class
/// and a program, the block's and the program's named by their other initial values.
const STRUCTURE_CONSTANTS: &str = "\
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
END_VAR
span := S.High - S.Low + Twin.Low;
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
    mask_word : WORD;
    span : LREAL;
    step : LREAL;
    copied : LREAL;
END_VAR
span := Limits.High - Limits.Low;
step := Steps[2].High;
copied := Copy.High + Fallback.Low + Local.High + start.Low + Wide.Low;
mask_word := Mask.w;
END_PROGRAM
";

/// Specification 03 §3 (the constant qualifier) and IEC 61131-3 §6.5.2.1 (Figure 7), §6.5.4,
/// Table 14 feature 4 and §6.4.4.6 (Table 11): a constant of a structure type, or of an array of
/// structures, is declared and initialized by its members' values in each kind of declaration
/// that holds constants, and an initial value may name a structure constant, a global one or its
/// program's or block's own (specification 44 §6.7). The editor reports nothing for them, as the
/// build takes them (checklist G671); a write to a member of a structure constant is E302, as the
/// build refuses it. Catches an editor that underlines a structure constant that the build takes,
/// and one that lets a member of a constant be written.
#[test]
fn a_structure_constant_is_declared_by_its_members_whose_writes_are_refused() {
    assert_no_errors(STRUCTURE_CONSTANTS);
    assert_only_error(
        "TYPE\n    Range : STRUCT\n        Low : LREAL := 0.5;\n        High : LREAL := 10.0;\n    END_STRUCT;\nEND_TYPE\n\nPROGRAM Main\nVAR CONSTANT\n    Limits : Range := (Low := 1.0, High := 9.0);\nEND_VAR\nLimits.High := 2.0;\nEND_PROGRAM\n",
        DiagnosticCode::ConstantModification,
        "cannot assign to constant",
    );
}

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
