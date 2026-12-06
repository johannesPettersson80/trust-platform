//! Where an `ABSTRACT` class or function block would be instantiated (specification 04, rule 7 of
//! section 5; IEC 61131-3 Ed.3 §6.6.5.8.2: an abstract class "cannot be instantiated" and "may be
//! used as a type of an input or in-out parameter"). Checklist G466: only a declaration of the type
//! itself was refused, so an array of it, a structure member of it and a function's result of it
//! built, though each holds instances of a type that has none.

use super::common::*;

/// Every error of `source` under `dialect`: its message, the text at its place and that text's
/// line, in the order of their places.
fn errors_in(dialect: Dialect, source: &str) -> Vec<(String, String, usize)> {
    let mut db = Database::new();
    db.set_dialect(dialect);
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    let mut errors: Vec<(String, String, usize)> = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| {
            let start = usize::from(diagnostic.range.start());
            let end = usize::from(diagnostic.range.end());
            let line = source[..start].matches('\n').count() + 1;
            (
                diagnostic.message.to_string(),
                source[start..end].to_string(),
                line,
            )
        })
        .collect();
    errors.sort_by(|left, right| (left.2, &left.0).cmp(&(right.2, &right.0)));
    errors
}

fn expected(errors: &[(&str, &str, usize)]) -> Vec<(String, String, usize)> {
    errors
        .iter()
        .map(|(message, text, line)| ((*message).to_string(), (*text).to_string(), *line))
        .collect()
}

const DEVICE: &str = "cannot instantiate ABSTRACT function block 'Device' here";
const SHAPE: &str = "cannot instantiate ABSTRACT class 'Shape' here";

/// An abstract block `Device`, on lines 1 to 4.
const ABSTRACT_DEVICE: &str = "FUNCTION_BLOCK ABSTRACT Device
METHOD PUBLIC ABSTRACT Start
END_METHOD
END_FUNCTION_BLOCK
";

/// An abstract class `Shape`, on four lines.
const ABSTRACT_SHAPE: &str = "CLASS ABSTRACT Shape
METHOD PUBLIC ABSTRACT Draw
END_METHOD
END_CLASS
";

/// Rule 7: an array's elements are instances, so an array of an abstract type is an error at the
/// variable, in any number of dimensions, nested, through a named array type and behind a
/// reference. A `TYPE` that names the array instantiates nothing until a variable has it. A
/// reference or pointer to the abstract type itself, an array of such references and an array of a
/// concrete block are allowed. Catches the element type left unread (lines 16 to 20 accepted), a
/// reference followed to the abstract type itself (lines 22 to 24 refused) and a concrete block
/// refused (line 21).
#[test]
fn an_array_of_an_abstract_type_is_not_instantiated() {
    let source = format!(
        "{ABSTRACT_DEVICE}FUNCTION_BLOCK Pump
END_FUNCTION_BLOCK
{ABSTRACT_SHAPE}TYPE
    Devices : ARRAY[1..2] OF Device;
END_TYPE
PROGRAM Main
VAR
    row : ARRAY[1..3] OF Device;
    grid : ARRAY[1..2, 1..2] OF Shape;
    nested : ARRAY[1..2] OF ARRAY[1..2] OF Device;
    named : Devices;
    behind : REF_TO ARRAY[1..2] OF Device;
    pumps : ARRAY[1..2] OF Pump;
    one : REF_TO Device;
    refs : ARRAY[1..2] OF REF_TO Device;
    pointed : POINTER TO Device;
END_VAR
END_PROGRAM
"
    );
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &source),
            expected(&[
                (DEVICE, "row", 16),
                (SHAPE, "grid", 17),
                (DEVICE, "nested", 18),
                (DEVICE, "named", 19),
                (DEVICE, "behind", 20),
            ]),
            "{dialect:?}"
        );
    }
}

/// Rule 7 with §6.6.5.8.2: an input or in-out parameter may have the abstract type itself, an
/// in-out naming an instance of a derived block (an input takes no argument, rule 8), but no array
/// of it, as no array of a derived block has that type. An output is an instance. Catches the
/// parameters' exception widened to arrays (lines 8, 9 and 13 accepted) or taken away (lines 7 and
/// 12 refused).
#[test]
fn an_input_or_in_out_takes_the_abstract_type_but_no_array_of_it() {
    let source = format!(
        "{ABSTRACT_DEVICE}FUNCTION_BLOCK Starter
VAR_INPUT
    given : Device;
    givens : ARRAY[1..2] OF Device;
    linked : REF_TO ARRAY[1..2] OF Device;
END_VAR
VAR_IN_OUT
    shared : Device;
    shareds : ARRAY[1..2] OF Device;
END_VAR
VAR_OUTPUT
    made : Device;
END_VAR
END_FUNCTION_BLOCK
"
    );
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &source),
            expected(&[
                (DEVICE, "givens", 8),
                (DEVICE, "linked", 9),
                (DEVICE, "shareds", 13),
                (DEVICE, "made", 16),
            ]),
            "{dialect:?}"
        );
    }
}

/// Rule 7, with CODESYS's own example of its error C0434: an input that is a `REFERENCE TO` an
/// array of an abstract block is refused, and a `REFERENCE TO` the block itself is not. Catches a
/// reference to an array left unread (line 7 accepted).
#[test]
fn codesys_refuses_a_reference_to_an_array_of_an_abstract_block_as_its_c0434_does() {
    let source = "FUNCTION_BLOCK ABSTRACT AbstractFunctionBlock
METHOD PUBLIC ABSTRACT Run
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK User
VAR_INPUT
    RefToFBs : REFERENCE TO ARRAY [0..49] OF AbstractFunctionBlock;
    RefToFB : REFERENCE TO AbstractFunctionBlock;
END_VAR
END_FUNCTION_BLOCK
";
    assert_eq!(
        errors_in(Dialect::Codesys, source),
        expected(&[(
            "cannot instantiate ABSTRACT function block 'AbstractFunctionBlock' here",
            "RefToFBs",
            7
        )])
    );
}

/// Rule 7: a structure's or union's member of an abstract type, or of an array of it, is an error
/// at the member in the `TYPE` declaration, whether a variable has the type (`Station`) or not
/// (`Either`); a variable of the structure is not reported again. A member that refers to the
/// abstract type is allowed. Catches the members left unchecked (lines 9, 10 and 14 accepted) and a
/// structure's variables reported as well (lines 20 and 21).
#[test]
fn a_structure_or_union_member_of_an_abstract_type_is_an_error_where_it_is_declared() {
    let source = format!(
        "{ABSTRACT_DEVICE}TYPE
    Count : INT;
    Station : STRUCT
        id : INT;
        unit : Device;
        spares : ARRAY[1..2] OF Device;
        link : REF_TO Device;
    END_STRUCT;
    Either : UNION
        unit : Device;
        code : INT;
    END_UNION;
END_TYPE
PROGRAM Main
VAR
    station : Station;
    stations : ARRAY[1..2] OF Station;
END_VAR
END_PROGRAM
"
    );
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &source),
            expected(&[
                (DEVICE, "unit", 9),
                (DEVICE, "spares", 10),
                (DEVICE, "unit", 14),
            ]),
            "{dialect:?}"
        );
    }
}

/// Rule 7: a function's or method's result and a property's value are variables of the type that
/// the header names, an interface's method's included, as each implementation has one; a result of
/// an abstract type, or of an array of it, is an error at that type. A result that refers to the
/// abstract type is allowed. The IEC rules' "missing return value" (rule 2 of section 2) is left
/// out: these headers have no body that could assign an abstract result. Catches the results left
/// unchecked (lines 9, 11, 17, 19 and 25 accepted) and a reference result refused (line 13).
#[test]
fn a_result_of_an_abstract_type_is_an_error_at_that_type() {
    let source = format!(
        "{ABSTRACT_DEVICE}{ABSTRACT_SHAPE}FUNCTION Make : Device
END_FUNCTION
FUNCTION MakeMany : ARRAY[1..2] OF Device
END_FUNCTION
FUNCTION Find : REF_TO Device
Find := NULL;
END_FUNCTION
CLASS Maker
METHOD PUBLIC Build : Shape
END_METHOD
PUBLIC PROPERTY Current : Shape
GET
END_GET
END_PROPERTY
END_CLASS
INTERFACE IMaker
METHOD Build : Shape
END_METHOD
END_INTERFACE
"
    );
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        let errors: Vec<_> = errors_in(dialect, &source)
            .into_iter()
            .filter(|(message, _, _)| message != "missing return value")
            .collect();
        assert_eq!(
            errors,
            expected(&[
                (DEVICE, "Device", 9),
                (DEVICE, "ARRAY[1..2] OF Device", 11),
                (SHAPE, "Shape", 17),
                (SHAPE, "Shape", 19),
                (SHAPE, "Shape", 25),
            ]),
            "{dialect:?}"
        );
    }
}

/// Rule 7: a `VAR_EXTERNAL` names a global and instantiates nothing, so the error stands once, at
/// the global's declaration. Catches the external reported as well (lines 11 and 12).
#[test]
fn a_var_external_of_an_abstract_type_is_reported_at_its_global_only() {
    let source = format!(
        "{ABSTRACT_DEVICE}VAR_GLOBAL
    one : Device;
    many : ARRAY[1..2] OF Device;
END_VAR
PROGRAM Main
VAR_EXTERNAL
    one : Device;
    many : ARRAY[1..2] OF Device;
END_VAR
END_PROGRAM
"
    );
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &source),
            expected(&[(DEVICE, "one", 6), (DEVICE, "many", 7)]),
            "{dialect:?}"
        );
    }
}
