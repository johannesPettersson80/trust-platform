//! Specification 39, §7 items 2 and 6, and §16.2 item 2, with specification 44 §5.8: a binding
//! may name a property that the program keeps as an alias of one of its block's variables, a
//! property its own or one it inherits through any number of blocks, and its variable one the
//! property's block declares or one that block inherits, and the running program answers for it as
//! its declarations do. A property is written only when the SET that a write of it reaches is its
//! GET's block's and only assigns the variable; a class's constant cannot be written. Each answer
//! is compared with the declarations' and worked out by hand from the program below.

use super::running_tests::{path, running};
use super::*;
use crate::harness::CompileSession;

/// `Valve`'s `Setpoint` reads and writes `Position`; `Max` only reads `Limit`, as it has no SET;
/// `IsOpen` reads and writes the output `Open`; `Twice` computes, so it is no alias; `Trim` reads
/// and writes `Gain`. `BigValve` inherits them and declares `Max` again with a GET that computes;
/// its own `Level` reads and writes the `Position` it inherits, `Opened` the inherited output
/// `Open`, and `Outside` returns the global `Ambient`, no variable of the block.
/// `HugeValve` inherits from both and declares `IsOpen` again over its own output `Shut`, and only
/// the SET of `Trim`, which stores 1.0 in `Gain` whatever is written. `Recipe`'s `Speed` only reads `_speed`, and
/// `Batches` is the class's constant; `Batch` extends `Recipe`, and its `Pace` only reads the
/// inherited `_speed` and its `Count` the inherited constant `Batches`.
const PROGRAM: &str = r#"
VAR_GLOBAL
    Ambient : REAL;
END_VAR

FUNCTION_BLOCK Valve
VAR_OUTPUT
    Open : BOOL;
END_VAR
VAR
    Position : REAL;
    Limit : REAL := 100.0;
    Gain : REAL := 0.5;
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
PUBLIC PROPERTY Trim : REAL
GET
    Trim := Gain;
END_GET
SET
    Gain := Trim;
END_SET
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
PUBLIC PROPERTY Level : REAL
GET
    Level := Position;
END_GET
SET
    Position := Level;
END_SET
END_PROPERTY
PUBLIC PROPERTY Opened : BOOL
GET
    Opened := Open;
END_GET
SET
    Open := Opened;
END_SET
END_PROPERTY
PUBLIC PROPERTY Outside : REAL
GET
    Outside := Ambient;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK HugeValve EXTENDS BigValve
VAR_OUTPUT
    Shut : BOOL;
END_VAR
PUBLIC PROPERTY IsOpen : BOOL
GET
    IsOpen := Shut;
END_GET
SET
    Shut := IsOpen;
END_SET
END_PROPERTY
PUBLIC PROPERTY Trim : REAL
SET
    Gain := 1.0;
END_SET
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

CLASS Batch EXTENDS Recipe
VAR
    Lot : INT;
END_VAR
PUBLIC PROPERTY Pace : REAL
GET
    Pace := _speed;
END_GET
END_PROPERTY
PUBLIC PROPERTY Count : INT
GET
    Count := Batches;
END_GET
END_PROPERTY
END_CLASS

PROGRAM Main
VAR
    V1 : Valve;
    V2 : BigValve;
    V3 : HugeValve;
    R : Recipe;
    B : Batch;
END_VAR
    V1();
    V2();
    V3();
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
    "Main.V1.Trim",
    "Main.V3.Setpoint",
    "Main.V3.Max",
    "Main.V3.IsOpen",
    "Main.V3.Shut",
    "Main.V3.Trim",
    "Main.B.Speed",
    "Main.B.Batches",
    "Main.B.Lot",
    "Main.V2.Level",
    "Main.V3.Level",
    "Main.V2.Opened",
    "Main.V3.Opened",
    "Main.V2.Outside",
    "Main.B.Pace",
    "Main.B.Count",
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
    // Inherited through two blocks; `Trim` is read through `Valve`'s GET, the one a call reaches,
    // though `HugeValve` declares its SET again; `HugeValve`'s own `IsOpen` reads its own output.
    value("Main.V3.Setpoint", ValueKind::Number);
    value("Main.V3.Trim", ValueKind::Number);
    value("Main.V3.IsOpen", ValueKind::Boolean);
    value("Main.B.Speed", ValueKind::Number);
    // A property over a variable that its block inherits names that variable, also where a block
    // derived from it inherits the property (G417): `Position`, the output `Open`, the class's
    // `_speed` and its constant `Batches`.
    value("Main.V2.Level", ValueKind::Number);
    value("Main.V3.Level", ValueKind::Number);
    value("Main.V2.Opened", ValueKind::Boolean);
    value("Main.V3.Opened", ValueKind::Boolean);
    value("Main.B.Pace", ValueKind::Number);
    value("Main.B.Count", ValueKind::Number);
    // A GET that computes is no alias, and `BigValve`'s `Max` hides `Valve`'s alias, also from
    // `HugeValve`: they name nothing, as reading them would run the program's code. A GET that
    // returns a global returns no variable of the block, so `Outside` names nothing either.
    for nothing in [
        "Main.V1.Twice",
        "Main.V2.Twice",
        "Main.V2.Max",
        "Main.V3.Max",
        "Main.V2.Outside",
    ] {
        assert_eq!(running.named(&path(nothing)), None, "{nothing}");
    }
    // A SET that only assigns the variable writes it. Without one, or where the SET that a write
    // reaches is another block's, here `HugeValve`'s `Trim` that stores 1.0, the HMI can only
    // read the property; of a class too. A property of an output writes an output, which names the
    // block that declares it; a class's constant is a constant, also inherited (§7 item 6).
    let only_read = Some("is a property the HMI can only read");
    let block = |text: &str| running.write_block(&path(text));
    assert_eq!(block("Main.V1.Setpoint"), None);
    assert_eq!(block("Main.V2.Setpoint"), None);
    assert_eq!(block("Main.V3.Setpoint"), None);
    assert_eq!(block("Main.V1.Trim"), None);
    assert_eq!(block("Main.V1.Max").as_deref(), only_read);
    assert_eq!(block("Main.R.Speed").as_deref(), only_read);
    assert_eq!(block("Main.B.Speed").as_deref(), only_read);
    assert_eq!(block("Main.V3.Trim").as_deref(), only_read);
    // `Level`'s SET, `BigValve`'s with its GET, only assigns the inherited `Position`, so a write
    // writes it, also through `HugeValve`; without a SET, `Pace` and `Count` are only read.
    assert_eq!(block("Main.V2.Level"), None);
    assert_eq!(block("Main.V3.Level"), None);
    assert_eq!(block("Main.B.Pace").as_deref(), only_read);
    assert_eq!(block("Main.B.Count").as_deref(), only_read);
    assert_eq!(
        block("Main.V1.IsOpen").as_deref(),
        Some("is an output of Valve")
    );
    assert_eq!(
        block("Main.V2.IsOpen").as_deref(),
        Some("is an output of Valve")
    );
    assert_eq!(
        block("Main.V3.IsOpen").as_deref(),
        Some("is an output of HugeValve")
    );
    assert_eq!(
        block("Main.V3.Shut").as_deref(),
        Some("is an output of HugeValve")
    );
    // `Opened` writes the output `Open` that `BigValve` inherits, which names `Valve`.
    assert_eq!(
        block("Main.V2.Opened").as_deref(),
        Some("is an output of Valve")
    );
    assert_eq!(
        block("Main.V3.Opened").as_deref(),
        Some("is an output of Valve")
    );
    assert_eq!(block("Main.R.Batches").as_deref(), Some("is a constant"));
    assert_eq!(block("Main.B.Batches").as_deref(), Some("is a constant"));
    assert_eq!(block("Main.R._speed"), None);
    assert_eq!(block("Main.B.Lot"), None);
    assert_eq!(block("Main.V2.Extra"), None);
}
