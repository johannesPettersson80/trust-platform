//! An `ABSTRACT` method has no implementation: the classes and function blocks that derive from its
//! owner implement it (IEC 61131-3 Ed.3 §6.6.5.8.3). Under the IEC rules it therefore need not assign
//! its result (`E206`, specification 04, rule 2 of section 2), and its inputs do not warn as unused
//! (`W002`, specification 28 §1). Checklist item G464: `METHOD PUBLIC ABSTRACT Area : REAL` got
//! E206 under the IEC rules, so an abstract class or block with such a method did not build. Nor can
//! it have statements, or be called through `SUPER` (`E202`, specification 04, rule 10 of section
//! 3). Checklist item G467: both built under both profiles, and the call gave the result's default.

use crate::common::*;

/// The diagnostics of `source` under `dialect` with `severity`, each as its code, the first line of
/// the text at its place and that line's number (from 1), sorted by line and text.
fn diagnostics_in(
    dialect: Dialect,
    severity: DiagnosticSeverity,
    source: &str,
) -> Vec<(DiagnosticCode, String, usize)> {
    let mut db = Database::new();
    db.set_dialect(dialect);
    db.set_source_text(FileId(0), source.to_string());
    let mut found: Vec<(DiagnosticCode, String, usize)> = db
        .diagnostics(FileId(0))
        .iter()
        .filter(|diagnostic| diagnostic.severity == severity)
        .map(|diagnostic| {
            let start = usize::from(diagnostic.range.start());
            let end = usize::from(diagnostic.range.end());
            let text = source[start..end].lines().next().unwrap_or("").to_string();
            let line = source[..start].matches('\n').count() + 1;
            (diagnostic.code, text, line)
        })
        .collect();
    found.sort_by(|a, b| (a.2, &a.1).cmp(&(b.2, &b.1)));
    found
}

fn errors_in(dialect: Dialect, source: &str) -> Vec<(DiagnosticCode, String, usize)> {
    diagnostics_in(dialect, DiagnosticSeverity::Error, source)
}

/// Spec 04 rule 2: the result rule does not apply to an `ABSTRACT` method. An abstract class's and
/// an abstract block's method with a result, each implemented by a derived class or block, and the
/// abstract method that §6.6.5.8.3 asks of a class for an interface's method it does not implement
/// yet, build without an error under both profiles. Catches `E206` at the abstract method under the
/// IEC rules, as before G464.
#[test]
fn abstract_method_with_a_result_needs_no_assignment() {
    let class = "CLASS ABSTRACT Shape\nMETHOD PUBLIC ABSTRACT Area : REAL\nEND_METHOD\nEND_CLASS\n\
                 CLASS Square EXTENDS Shape\nMETHOD PUBLIC OVERRIDE Area : REAL\nArea := 4.0;\n\
                 END_METHOD\nEND_CLASS\n";
    let block = "FUNCTION_BLOCK ABSTRACT Meter\nMETHOD PUBLIC ABSTRACT Read : INT\nEND_METHOD\n\
                 END_FUNCTION_BLOCK\nFUNCTION_BLOCK FlowMeter EXTENDS Meter\n\
                 METHOD PUBLIC OVERRIDE Read : INT\nRead := 42;\nEND_METHOD\nEND_FUNCTION_BLOCK\n";
    let from_interface = "INTERFACE IShape\nMETHOD Area : REAL\nEND_METHOD\nEND_INTERFACE\n\
                          CLASS ABSTRACT Shape IMPLEMENTS IShape\n\
                          METHOD PUBLIC ABSTRACT Area : REAL\nEND_METHOD\nEND_CLASS\n";
    for source in [class, block, from_interface] {
        for dialect in [Dialect::Iec, Dialect::Codesys] {
            assert_eq!(errors_in(dialect, source), vec![], "{dialect:?}:\n{source}");
        }
    }
}

/// Spec 04 rule 2: the exception is the abstract method's own. `Twice`, a method of the same abstract
/// class that is not abstract, leaves its result unassigned: `E206` at `Twice` (line 4) under the IEC
/// rules, nothing under the CODESYS profile. Catches the exception taken from the abstract class
/// rather than the method, and `E206` dropped for every method.
#[test]
fn a_method_that_is_not_abstract_still_assigns_its_result() {
    let source = "CLASS ABSTRACT Shape\nMETHOD PUBLIC ABSTRACT Area : REAL\nEND_METHOD\n\
                  METHOD PUBLIC Twice : REAL\nEND_METHOD\nEND_CLASS\n";
    assert_eq!(
        errors_in(Dialect::Iec, source),
        vec![(
            DiagnosticCode::MissingReturn,
            "METHOD PUBLIC Twice : REAL".to_string(),
            4
        )]
    );
    assert_eq!(errors_in(Dialect::Codesys, source), vec![]);
}

/// Spec 04 rule 2 at a `RETURN` without a value: the rule does not apply to the abstract method
/// there either, and still applies to `Twice`, which reaches `RETURN;` (line 6) before assigning its
/// result and ends without assigning it (line 5), as it would in any class. The abstract method's
/// `RETURN;` is a statement, which it cannot have (`E202` at line 3, rule 10 of section 3), under
/// both profiles. Catches the check at `RETURN` left for an abstract method (a missing result at
/// line 3).
#[test]
fn a_return_in_an_abstract_method_reports_no_missing_result() {
    let source = "CLASS ABSTRACT Shape\nMETHOD PUBLIC ABSTRACT Area : REAL\nRETURN;\nEND_METHOD\n\
                  METHOD PUBLIC Twice : REAL\nRETURN;\nEND_METHOD\nEND_CLASS\n";
    let statement = (DiagnosticCode::InvalidOperation, "RETURN;".to_string(), 3);
    assert_eq!(
        errors_in(Dialect::Iec, source),
        vec![
            statement.clone(),
            (
                DiagnosticCode::MissingReturn,
                "METHOD PUBLIC Twice : REAL".to_string(),
                5
            ),
            (DiagnosticCode::MissingReturn, "RETURN;".to_string(), 6),
        ]
    );
    assert_eq!(errors_in(Dialect::Codesys, source), vec![statement]);
}

/// Spec 28 §1: an `ABSTRACT` method's inputs do not warn as unused, under both profiles. Worked by
/// hand: `factor` of the abstract `Scale` (line 4) does not warn; `factor` of `Square`'s `Scale`
/// (line 14), which overrides it and does not read it, does, as any other method's input; and the
/// abstract method's local `spare` (line 7) is an unused variable as anywhere. Catches `W002` at the
/// abstract method's input, the exception widened to the method that overrides it, and every unused
/// declaration of an abstract method left unreported.
#[test]
fn inputs_of_an_abstract_method_do_not_warn_as_unused() {
    let source = "CLASS ABSTRACT Shape\nMETHOD PUBLIC ABSTRACT Scale : REAL\nVAR_INPUT\n    \
                  factor : REAL;\nEND_VAR\nVAR\n    spare : REAL;\nEND_VAR\nEND_METHOD\nEND_CLASS\n\
                  CLASS Square EXTENDS Shape\nMETHOD PUBLIC OVERRIDE Scale : REAL\nVAR_INPUT\n    \
                  factor : REAL;\nEND_VAR\nScale := 2.0;\nEND_METHOD\nEND_CLASS\n";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(errors_in(dialect, source), vec![], "{dialect:?}");
        assert_eq!(
            diagnostics_in(dialect, DiagnosticSeverity::Warning, source),
            vec![
                (DiagnosticCode::UnusedVariable, "spare".to_string(), 7),
                (DiagnosticCode::UnusedParameter, "factor".to_string(), 14),
            ],
            "{dialect:?}"
        );
    }
}

/// Spec 04 rule 10: an `ABSTRACT` method has no implementation (Table 48, row 8), so statements in
/// its body are an error (`E202` at them) under both profiles, in a class and in a block. Worked by
/// hand: `Area := 1.0;` (line 3, without its indent) and both statements of `Start`, written on line
/// 15, without the comment after them, are the errors; `Reset`, whose body is a comment and an empty
/// statement, has none. Catches statements accepted in an abstract method, as before G467, an empty
/// statement counted as one, the error put at the first statement only, and the error reaching over
/// the indent or the comment.
#[test]
fn an_abstract_method_cannot_have_statements() {
    let source = "CLASS ABSTRACT Shape
METHOD PUBLIC ABSTRACT Area : REAL
    Area := 1.0;
END_METHOD
METHOD PUBLIC ABSTRACT Reset
// each shape resets itself
;
END_METHOD
END_CLASS
FUNCTION_BLOCK ABSTRACT Device
VAR
    count : INT;
END_VAR
METHOD PUBLIC ABSTRACT Start
count := 1; count := 2; // neither runs
END_METHOD
END_FUNCTION_BLOCK
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, source),
            vec![
                (
                    DiagnosticCode::InvalidOperation,
                    "Area := 1.0;".to_string(),
                    3
                ),
                (
                    DiagnosticCode::InvalidOperation,
                    "count := 1; count := 2;".to_string(),
                    15
                ),
            ],
            "{dialect:?}"
        );
    }
}

/// Spec 04 rule 10: a call through `SUPER` runs the base's own method, so one that reaches an
/// `ABSTRACT` method, which has none, is an error (`E202` at the method's name) under both profiles.
/// Worked by hand: `SUPER^.Area()` in `Square` (line 13) and `SUPER.Start()` in `Pump` (line 22) are
/// the errors; `SUPER.Scale()` reaches an implemented method and `THIS^.Area()` (line 8) the
/// instance's override, so neither is one. Catches the call accepted, as before G467, the error
/// given to `THIS`, and to every method that `SUPER` calls.
#[test]
fn super_cannot_call_an_abstract_method() {
    let source = "CLASS ABSTRACT Shape
METHOD PUBLIC ABSTRACT Area : REAL
END_METHOD
METHOD PUBLIC Scale : REAL
Scale := 2.0;
END_METHOD
METHOD PUBLIC Doubled : REAL
Doubled := THIS^.Area() * 2.0;
END_METHOD
END_CLASS
CLASS Square EXTENDS Shape
METHOD PUBLIC OVERRIDE Area : REAL
Area := SUPER^.Area() + SUPER.Scale();
END_METHOD
END_CLASS
FUNCTION_BLOCK ABSTRACT Device
METHOD PUBLIC ABSTRACT Start
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK ABSTRACT Pump EXTENDS Device
METHOD PUBLIC Run
SUPER.Start();
END_METHOD
END_FUNCTION_BLOCK
";
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, source),
            vec![
                (DiagnosticCode::InvalidOperation, "Area".to_string(), 13),
                (DiagnosticCode::InvalidOperation, "Start".to_string(), 22),
            ],
            "{dialect:?}"
        );
    }
}
