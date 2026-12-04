use super::common::*;

// Which accessor serves a use of a property (specification 04, "truST PROPERTY access
// extension"): inside its own SET the property's name is the setter's input, and a block that
// declares a base's property again with one accessor keeps the other from the base.

/// The errors of `source` under the IEC profile, as (code, message).
fn errors(source: &str) -> Vec<(DiagnosticCode, String)> {
    let mut db = Database::new();
    let file = FileId(0);
    db.set_source_text(file, source.to_string());
    db.diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| (diagnostic.code, diagnostic.message.clone()))
        .collect()
}

/// A valve whose `Trim` has only a `SET`, which limits the value written to 0..100: the write-only
/// form CODESYS allows. Inside the `SET`, `Trim` is the value written.
const WRITE_ONLY: &str = r#"
FUNCTION_BLOCK Valve
VAR
    stored : REAL;
END_VAR
PUBLIC PROPERTY Trim : REAL
SET
    stored := LIMIT(0.0, Trim, 100.0);
END_SET
END_PROPERTY
END_FUNCTION_BLOCK
"#;

/// A controller whose `Kp` reads and writes `_kp`.
const BASE: &str = r#"
FUNCTION_BLOCK Controller
VAR
    _kp : REAL := 1.0;
END_VAR
PUBLIC PROPERTY Kp : REAL
GET
    Kp := _kp;
END_GET
SET
    _kp := Kp;
END_SET
END_PROPERTY
END_FUNCTION_BLOCK
"#;

/// The setter of a write-only property uses the value written, and the property can be written:
/// no error. Catches the read of `Trim` in its own `SET` refused as a read of the property
/// ("property 'Trim' has no getter"), which left a write-only property unable to use its input.
#[test]
fn a_write_only_property_uses_the_value_written_in_its_set() {
    let source = format!(
        "{WRITE_ONLY}
PROGRAM Main
VAR
    V : Valve;
END_VAR
V.Trim := 150.0;
END_PROGRAM
"
    );
    assert_eq!(errors(&source), vec![]);
}

/// A write-only property still has no value to read anywhere but its own `SET`: from an instance,
/// by its name in another member, and as `THIS.Trim` inside its `SET`, which reads the property
/// rather than naming the input. Catches an exemption wider than the setter's own name.
#[test]
fn a_write_only_property_is_read_nowhere_else() {
    let source = r#"
CLASS Valve
VAR
    stored : REAL;
    seen : REAL;
END_VAR
PUBLIC PROPERTY Trim : REAL
SET
    stored := Trim;
    seen := THIS.Trim;
END_SET
END_PROPERTY
METHOD PUBLIC Show : REAL
Show := Trim;
END_METHOD
END_CLASS
PROGRAM Main
VAR
    V : Valve;
    Shown : REAL;
END_VAR
Shown := V.Trim;
END_PROGRAM
"#;
    let no_getter = (
        DiagnosticCode::InvalidOperation,
        "property 'Trim' has no getter".to_string(),
    );
    assert_eq!(
        errors(source),
        vec![no_getter.clone(), no_getter.clone(), no_getter]
    );
}

/// A block that declares `Kp` again with only a `SET`, which limits the value written to 0..10,
/// keeps its base's `GET`: reading `C.Kp` and, in its own method, `Kp` is no error. Catches the
/// derived declaration hiding the inherited getter ("property 'Kp' has no getter") although the
/// call of the getter reaches the base's.
#[test]
fn a_block_that_declares_only_the_set_again_keeps_the_inherited_get() {
    let source = format!(
        "{BASE}
FUNCTION_BLOCK Limited EXTENDS Controller
PUBLIC PROPERTY Kp : REAL
SET
    _kp := LIMIT(0.0, Kp, 10.0);
END_SET
END_PROPERTY
METHOD PUBLIC Doubled : REAL
Doubled := 2.0 * Kp;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    C : Limited;
    Gain : REAL;
END_VAR
C.Kp := 25.0;
Gain := C.Kp;
END_PROGRAM
"
    );
    assert_eq!(errors(&source), vec![]);
}

/// A block that declares `Kp` again with only a `GET` keeps its base's `SET`: writing `C.Kp` is no
/// error. Catches the derived declaration hiding the inherited setter ("property 'Kp' has no
/// setter").
#[test]
fn a_block_that_declares_only_the_get_again_keeps_the_inherited_set() {
    let source = format!(
        "{BASE}
FUNCTION_BLOCK Scaled EXTENDS Controller
PUBLIC PROPERTY Kp : REAL
GET
    Kp := 100.0 * _kp;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    C : Scaled;
    Shown : REAL;
END_VAR
C.Kp := 0.5;
Shown := C.Kp;
END_PROGRAM
"
    );
    assert_eq!(errors(&source), vec![]);
}

/// The inherited getter keeps the access of the declaration that has it: the base's `Kp` is
/// `PROTECTED`, so `Main` may write the derived block's `PUBLIC` setter but not read through the
/// base's getter. Catches an inherited accessor reached under the derived declaration's access,
/// which would make a base's protected getter public.
#[test]
fn an_inherited_accessor_keeps_the_access_of_its_declaration() {
    let source = r#"
FUNCTION_BLOCK Controller
VAR
    _kp : REAL := 1.0;
END_VAR
PROTECTED PROPERTY Kp : REAL
GET
    Kp := _kp;
END_GET
SET
    _kp := Kp;
END_SET
END_PROPERTY
END_FUNCTION_BLOCK
FUNCTION_BLOCK Limited EXTENDS Controller
PUBLIC PROPERTY Kp : REAL
SET
    _kp := LIMIT(0.0, Kp, 10.0);
END_SET
END_PROPERTY
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    C : Limited;
    Gain : REAL;
END_VAR
C.Kp := 25.0;
Gain := C.Kp;
END_PROGRAM
"#;
    assert_eq!(
        errors(source),
        vec![(
            DiagnosticCode::InvalidOperation,
            "cannot access PROTECTED member 'Kp'".to_string()
        )]
    );
}

/// Only a base declaration of the same type lends its accessor: `Kp : INT` declared again over the
/// base's `Kp : REAL` has no getter of its type. Catches a search that ignores the type, which
/// would read an `INT` through the base's `REAL` getter.
#[test]
fn only_a_declaration_of_the_same_type_lends_its_accessor() {
    let source = format!(
        "{BASE}
FUNCTION_BLOCK Stepped EXTENDS Controller
PUBLIC PROPERTY Kp : INT
SET
    _kp := INT_TO_REAL(Kp);
END_SET
END_PROPERTY
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    C : Stepped;
    Step : INT;
END_VAR
Step := C.Kp;
END_PROGRAM
"
    );
    assert_eq!(
        errors(&source),
        vec![(
            DiagnosticCode::InvalidOperation,
            "property 'Kp' has no getter".to_string()
        )]
    );
}
