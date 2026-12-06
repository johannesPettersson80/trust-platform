//! The two spellings of a reference type, IEC's `REF_TO T` and CODESYS's `REFERENCE TO T`
//! (specification 02 §4.1): each is a type of its own, named as it is spelled, and a reference of
//! one spelling is assignable to a reference of the other with the same target type.

use super::common::*;

/// Every error of `source` under `dialect`, as its message and its line, in the order of their
/// places.
fn errors_in(dialect: Dialect, source: &str) -> Vec<(String, usize)> {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    let mut errors: Vec<(String, usize)> = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| {
            let start = usize::from(diagnostic.range.start());
            let line = source[..start].matches('\n').count() + 1;
            (diagnostic.message.to_string(), line)
        })
        .collect();
    errors.sort_by(|left, right| (left.1, &left.0).cmp(&(right.1, &right.0)));
    errors
}

/// Specification 02 §4.1: a diagnostic names a reference type as it is declared. Under the IEC
/// profile a reference in value position is no value of its target type (IEC 61131-3 Ed.3
/// §6.4.4.10.3), so each assignment is refused with both types named. Catches `REFERENCE TO INT`
/// named `REF_TO INT` (line 7) and `REF_TO INT` named `REFERENCE TO INT` (line 8).
#[test]
fn a_diagnostic_names_a_reference_type_as_it_is_spelled() {
    let source = "PROGRAM Main
VAR
    x : INT;
    byName : REFERENCE TO INT;
    byRef : REF_TO INT;
END_VAR
x := byName;
x := byRef;
END_PROGRAM
";
    assert_eq!(
        errors_in(Dialect::Iec, source),
        vec![
            ("cannot assign 'REFERENCE TO INT' to 'INT'".to_string(), 7),
            ("cannot assign 'REF_TO INT' to 'INT'".to_string(), 8),
        ]
    );
}

/// Specification 02 §4.1: a reference of one spelling is assignable to a reference of the other
/// with the same target type, under both profiles: with `REF=` (line 15), with `:=` either way
/// (lines 16 and 17), with `?=` (line 18), compared with it (line 19), given for an input of the
/// other spelling (line 20) and given with it to `SEL` or `MUX`, whose inputs have one type (lines
/// 21 and 22). Catches the two spellings taken for two incompatible types (an error on any of these
/// lines).
#[test]
fn the_two_spellings_of_one_target_type_assign_to_each_other() {
    let source = "FUNCTION_BLOCK Reader
VAR_INPUT
    source : REFERENCE TO INT;
END_VAR
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    x : INT;
    byName : REFERENCE TO INT;
    byRef : REF_TO INT;
    same : BOOL;
    reader : Reader;
END_VAR
byRef := REF(x);
byName REF= byRef;
byRef := byName;
byName := byRef;
byName ?= byRef;
same := byName = byRef;
reader(source := byRef);
byRef := SEL(same, byName, byRef);
byName := MUX(1, byRef, byName);
END_PROGRAM
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(errors_in(dialect, source), Vec::new(), "{dialect:?}");
    }
}

/// Specification 02 §4.1: the two spellings of one reference type are one type in a signature. A
/// method or property that implements an interface's (lines 13 to 29) or overrides a base's (lines
/// 37 to 43) may spell a parameter, a result or the property's type either way, under both
/// profiles. Catches a signature that requires one spelling (an error at the implementing or
/// overriding method or property).
#[test]
fn a_signature_matches_a_reference_of_either_spelling() {
    let source = "INTERFACE ISource
METHOD Read : INT
VAR_INPUT
    source : REF_TO INT;
END_VAR
END_METHOD
METHOD Find : REFERENCE TO INT
END_METHOD
PROPERTY Target : REFERENCE TO INT
GET END_GET
END_PROPERTY
END_INTERFACE
CLASS Source IMPLEMENTS ISource
VAR
    value : INT;
END_VAR
METHOD PUBLIC Read : INT
VAR_INPUT
    source : REFERENCE TO INT;
END_VAR
Read := 1;
END_METHOD
METHOD PUBLIC Find : REF_TO INT
Find := REF(value);
END_METHOD
PUBLIC PROPERTY Target : REF_TO INT
GET END_GET
END_PROPERTY
END_CLASS
FUNCTION_BLOCK Base
METHOD PUBLIC Bind
VAR_INPUT
    source : REFERENCE TO INT;
END_VAR
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
METHOD PUBLIC OVERRIDE Bind
VAR_INPUT
    source : REF_TO INT;
END_VAR
END_METHOD
END_FUNCTION_BLOCK
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(errors_in(dialect, source), Vec::new(), "{dialect:?}");
    }
}

/// Specification 02 §4.1: the type of a global variable declared `REFERENCE TO INT` in one file
/// keeps its spelling in the file that names the variable, which takes the declaration in
/// (specification 14 §10.2). Under the IEC profile a reference in value position is no value (IEC
/// 61131-3 Ed.3 §6.4.4.10.3), so the assignment is refused with the type named. Catches the
/// spelling lost when one file's declarations are taken into another's (`REF_TO INT`).
#[test]
fn an_imported_reference_type_keeps_its_spelling() {
    let mut db = Database::new();
    db.set_dialect(Dialect::Iec);
    let (library, main) = (FileId(0), FileId(1));
    db.set_source_text(
        library,
        "VAR_GLOBAL\n    shared : REFERENCE TO INT;\nEND_VAR\n".to_string(),
    );
    db.set_source_text(
        main,
        "PROGRAM Main\nVAR\n    x : INT;\nEND_VAR\nx := shared;\nEND_PROGRAM\n".to_string(),
    );
    let errors: Vec<String> = db
        .diagnostics(main)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| diagnostic.message.to_string())
        .collect();
    assert_eq!(
        errors,
        vec!["cannot assign 'REFERENCE TO INT' to 'INT'".to_string()]
    );
}
