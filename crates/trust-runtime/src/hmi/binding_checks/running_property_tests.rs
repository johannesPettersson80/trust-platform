//! Specification 39, §7 items 2 and 6, and §16.2 item 2, with specification 44 §5.8: a binding
//! may name a property that the program keeps as an alias of one of its block's variables, its
//! own or one it inherits, and the running program answers for it as its declarations do; a
//! property without a SET that only assigns its variable, and a class's constant, cannot be
//! written. Each answer is compared with the declarations' and worked out by hand from the
//! program below.

use super::running_tests::{path, running};
use super::*;
use crate::harness::CompileSession;

/// `Valve`'s `Setpoint` reads and writes `Position`; `Max` only reads `Limit`, as it has no SET;
/// `IsOpen` reads and writes the output `Open`; `Twice` computes, so it is no alias. `BigValve`
/// inherits them and declares `Max` again with a GET that computes. `Recipe`'s `Speed` only reads
/// `_speed`, and `Batches` is the class's constant.
const PROGRAM: &str = r#"
FUNCTION_BLOCK Valve
VAR_OUTPUT
    Open : BOOL;
END_VAR
VAR
    Position : REAL;
    Limit : REAL := 100.0;
END_VAR
PUBLIC PROPERTY Setpoint : REAL
GET
    Setpoint := Position;
END_GET
SET
    Position := Setpoint;
END_SET
END_PROPERTY
PUBLIC PROPERTY Max : REAL
GET
    Max := Limit;
END_GET
END_PROPERTY
PUBLIC PROPERTY IsOpen : BOOL
GET
    IsOpen := Open;
END_GET
SET
    Open := IsOpen;
END_SET
END_PROPERTY
PUBLIC PROPERTY Twice : REAL
GET
    Twice := Position * 2.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK BigValve EXTENDS Valve
VAR
    Extra : INT;
END_VAR
PUBLIC PROPERTY Max : REAL
GET
    Max := Limit * 2.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

CLASS Recipe
VAR
    _speed : REAL;
END_VAR
VAR CONSTANT
    Batches : INT := 3;
END_VAR
PUBLIC PROPERTY Speed : REAL
GET
    Speed := _speed;
END_GET
END_PROPERTY
END_CLASS

PROGRAM Main
VAR
    V1 : Valve;
    V2 : BigValve;
    R : Recipe;
END_VAR
    V1();
    V2();
END_PROGRAM
"#;

const PATHS: &[&str] = &[
    "Main.V1.Setpoint",
    "Main.V1.Max",
    "Main.V1.IsOpen",
    "Main.V1.Twice",
    "Main.V2.Setpoint",
    "Main.V2.IsOpen",
    "Main.V2.Max",
    "Main.V2.Twice",
    "Main.V2.Extra",
    "Main.R.Speed",
    "Main.R.Batches",
    "Main.R._speed",
    "main.v2.SETPOINT",
];

#[test]
fn a_property_binding_answers_as_its_declarations_do() {
    let declarations = CompileSession::from_source(PROGRAM)
        .declarations()
        .expect("the program compiles");
    let compiled = Program {
        metadata: declarations.metadata(),
        storage: declarations.storage(),
    };
    let (_harness, image) = running(PROGRAM);
    let running = RunningProgram::new(image.image());
    let mut differences = Vec::new();
    for text in PATHS {
        let at = path(text);
        let (expected, actual) = (compiled.named(&at), running.named(&at));
        if expected != actual {
            differences.push(format!("named {text}: {expected:?} / {actual:?}"));
        }
        let (expected, actual) = (compiled.write_block(&at), running.write_block(&at));
        if expected != actual {
            differences.push(format!("write block {text}: {expected:?} / {actual:?}"));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");

    // By hand. A property whose GET only returns a variable names that variable's value, also one
    // a block inherits and in any case of letters (§7 item 2; IEC 61131-3 §6.1.2).
    let value = |text: &str, kind: ValueKind| match running.named(&path(text)) {
        Some(Named::Value(held)) => assert!(held.is(kind), "{text}: {held:?}"),
        other => panic!("{text} names {other:?}"),
    };
    value("Main.V1.Setpoint", ValueKind::Number);
    value("Main.V1.Max", ValueKind::Number);
    value("Main.V1.IsOpen", ValueKind::Boolean);
    value("Main.V2.Setpoint", ValueKind::Number);
    value("Main.V2.IsOpen", ValueKind::Boolean);
    value("main.v2.SETPOINT", ValueKind::Number);
    value("Main.R.Speed", ValueKind::Number);
    // A GET that computes is no alias, and `BigValve`'s `Max` hides `Valve`'s alias: they name
    // nothing, as reading them would run the program's code.
    for nothing in ["Main.V1.Twice", "Main.V2.Twice", "Main.V2.Max"] {
        assert_eq!(running.named(&path(nothing)), None, "{nothing}");
    }
    // A SET that only assigns the variable writes it; without one the property is read-only, of a
    // class too; a property of an output writes an output; a class's constant is a constant
    // (§7 item 6).
    let block = |text: &str| running.write_block(&path(text));
    assert_eq!(block("Main.V1.Setpoint"), None);
    assert_eq!(block("Main.V2.Setpoint"), None);
    assert_eq!(
        block("Main.V1.Max").as_deref(),
        Some("is a read-only property")
    );
    assert_eq!(
        block("Main.R.Speed").as_deref(),
        Some("is a read-only property")
    );
    assert_eq!(
        block("Main.V1.IsOpen").as_deref(),
        Some("is an output of Valve")
    );
    assert_eq!(
        block("Main.V2.IsOpen").as_deref(),
        Some("is an output of Valve")
    );
    assert_eq!(block("Main.R.Batches").as_deref(), Some("is a constant"));
    assert_eq!(block("Main.R._speed"), None);
    assert_eq!(block("Main.V2.Extra"), None);
}
