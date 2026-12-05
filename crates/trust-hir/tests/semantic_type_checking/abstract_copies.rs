//! A value copied into an `ABSTRACT` class or function block (specification 04, rule 8 of section
//! 5). An in-out of the abstract type, or a reference to it dereferenced, names an instance of a
//! derived type, and two such instances may be of different types; CODESYS refuses the copy with
//! C0511, "The concrete function blocks may have different types and therefore cannot be copied".
//! Checklist G468: `first^ := second^`, an in-out assigned in its block and an argument for an
//! input of the abstract type built, each copying by the abstract type.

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

const DEVICE: &str =
    "cannot copy a value into ABSTRACT function block 'Device': the instances may be of different \
     derived types";
const SHAPE: &str = "cannot copy a value into ABSTRACT class 'Shape': the instances may be of \
                     different derived types";

/// The abstract block `Device` and the block `Pump` derived from it, on lines 1 to 8.
const DEVICES: &str = "FUNCTION_BLOCK ABSTRACT Device
METHOD PUBLIC ABSTRACT Start
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Pump EXTENDS Device
METHOD PUBLIC OVERRIDE Start
END_METHOD
END_FUNCTION_BLOCK
";

/// Rule 8: an assignment into an in-out of the abstract type (line 16) or into a dereferenced
/// reference to it (lines 17 and 30) is an error at its target, under both profiles; a source that
/// names nothing has its own error only (line 18, whose place takes the space before the name). Rebinding a reference (lines 28, 29, 32 and 33)
/// and passing an instance to an in-out (line 34) copy nothing, and a copy between two instances of
/// a concrete block (line 31) is allowed. Catches the copies accepted (lines 16, 17 and 30), a
/// second error for the unknown source (line 18), a rebinding or binding taken for a copy (lines
/// 28, 29 and 32 to 34 refused) and a concrete copy refused (line 31).
#[test]
fn a_value_is_not_copied_into_an_abstract_block_but_a_reference_rebinds() {
    let source = format!(
        "{DEVICES}FUNCTION_BLOCK Station
VAR_IN_OUT
    held : Device;
END_VAR
VAR
    spare : REF_TO Device;
END_VAR
held := spare^;
spare^ := held;
held := missing;
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    pump1 : Pump;
    pump2 : Pump;
    first : REF_TO Device;
    second : REF_TO Device;
    station : Station;
END_VAR
first := REF(pump1);
second := REF(pump2);
first^ := second^;
pump1 := pump2;
first := second;
first REF= pump2;
station(held := pump1);
END_PROGRAM
"
    );
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &source),
            expected(&[
                (DEVICE, "held", 16),
                (DEVICE, "spare^", 17),
                ("undefined identifier 'missing'", " missing", 18),
                (DEVICE, "first^", 30),
            ]),
            "{dialect:?}"
        );
    }
}

/// Rule 8: an input of the abstract type holds a copy of its argument (specification 44 §6.2), so
/// an argument for it is an error at the argument, given by name (line 32) or by position to a
/// method (line 35), and so is the input assigned outside the call (line 34). An in-out of the
/// abstract type takes an instance (line 32) or a dereferenced reference (line 33), and the other
/// input its value. Catches an input's argument accepted (lines 32 and 35), the input assigned
/// outside the call accepted (line 34) and an in-out's argument refused (lines 32 and 33).
#[test]
fn an_input_of_an_abstract_block_takes_no_argument() {
    let input = |name: &str| {
        format!(
            "cannot copy a value into input '{name}' of ABSTRACT function block 'Device': the \
             instances may be of different derived types; declare it VAR_IN_OUT or a reference \
             instead"
        )
    };
    let source = format!(
        "{DEVICES}FUNCTION_BLOCK Starter
VAR_INPUT
    given : Device;
    count : INT;
END_VAR
VAR_IN_OUT
    shared : Device;
END_VAR
METHOD PUBLIC Rate : INT
VAR_INPUT
    device : Device;
END_VAR
Rate := 1;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    pump : Pump;
    linked : REF_TO Device;
    starter : Starter;
    rating : INT;
END_VAR
linked := REF(pump);
starter(given := linked^, count := 1, shared := pump);
starter(count := 2, shared := linked^);
starter.given := linked^;
rating := starter.Rate(linked^);
END_PROGRAM
"
    );
    let given = input("given");
    let device = input("device");
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        assert_eq!(
            errors_in(dialect, &source),
            expected(&[
                (given.as_str(), "given := linked^", 32),
                (DEVICE, "starter.given", 34),
                (device.as_str(), "linked^", 35),
            ]),
            "{dialect:?}"
        );
    }
}

/// Rule 8 under the CODESYS profile, where a reference in value position names the variable it
/// references (DEV-031) and a block assigns its own input (DEV-029): assigning one input of an
/// abstract class to another (line 26), an in-out to a reference (line 27), a reference to an
/// in-out (line 28) and passing a reference for an input (line 39) copy, each an error. `REF=`
/// (lines 29 and 38) binds, and so does an in-out passed for an input that is a reference (line
/// 30), which holds no copy. Catches the copies through a reference accepted (lines 27, 28 and 39),
/// the input assignment accepted (line 26) and a reference input's argument taken for a copy (line
/// 30 refused).
#[test]
fn the_codesys_profile_copies_into_an_abstract_class_through_a_reference() {
    let source = "CLASS ABSTRACT Shape
METHOD PUBLIC ABSTRACT Draw
END_METHOD
END_CLASS
CLASS Circle EXTENDS Shape
METHOD PUBLIC OVERRIDE Draw
END_METHOD
END_CLASS
FUNCTION_BLOCK Gauge
VAR_INPUT
    bound : REFERENCE TO Shape;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Meter
VAR_INPUT
    one : Shape;
    two : Shape;
END_VAR
VAR_IN_OUT
    held : Shape;
END_VAR
VAR
    spare : REFERENCE TO Shape;
    gauge : Gauge;
END_VAR
one := two;
spare := held;
held := spare;
spare REF= held;
gauge(bound := held);
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    meter : Meter;
    circle : Circle;
    shape : REFERENCE TO Shape;
END_VAR
shape REF= circle;
meter(one := shape, held := circle);
END_PROGRAM
";
    let one =
        "cannot copy a value into input 'one' of ABSTRACT class 'Shape': the instances may be \
               of different derived types; declare it VAR_IN_OUT or a reference instead";
    assert_eq!(
        errors_in(Dialect::Codesys, source),
        expected(&[
            (SHAPE, "one", 26),
            (SHAPE, "spare", 27),
            (SHAPE, "held", 28),
            (one, "one := shape", 39),
        ])
    );
}
