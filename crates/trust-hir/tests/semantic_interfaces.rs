mod common;
use common::*;

// Interface Implementation Tests
#[test]
fn test_interface_missing_method_error() {
    check_has_error(
        r#"
INTERFACE IDevice
    METHOD Start
    END_METHOD
    METHOD Stop
    END_METHOD
END_INTERFACE

CLASS Motor IMPLEMENTS IDevice
    METHOD PUBLIC Start
    END_METHOD
END_CLASS
"#,
        DiagnosticCode::InterfaceConformance,
    );
}

#[test]
fn test_interface_missing_method_allowed_on_abstract_class() {
    check_no_errors(
        r#"
INTERFACE IDevice
    METHOD Start
    END_METHOD
    METHOD Stop
    END_METHOD
END_INTERFACE

CLASS ABSTRACT Motor IMPLEMENTS IDevice
    METHOD PUBLIC Start
    END_METHOD
    METHOD PUBLIC ABSTRACT Stop
    END_METHOD
END_CLASS
"#,
    );
}

#[test]
fn namespaced_function_block_implements_sibling_interface_not_global_bare_name() {
    check_no_errors(
        r#"
INTERFACE IProbe
    METHOD Wrong : INT
    END_METHOD
END_INTERFACE

NAMESPACE CellA
INTERFACE IProbe
    METHOD Read : INT
    END_METHOD
END_INTERFACE

FUNCTION_BLOCK Probe IMPLEMENTS IProbe
    METHOD PUBLIC Read : INT
        Read := INT#7;
    END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE
"#,
    );
}

#[test]
fn namespaced_interface_extends_sibling_interface_not_global_bare_name() {
    check_no_errors(
        r#"
INTERFACE IBase
    METHOD Wrong : INT
    END_METHOD
END_INTERFACE

NAMESPACE CellA
INTERFACE IBase
    METHOD Read : INT
    END_METHOD
END_INTERFACE

INTERFACE IChild EXTENDS IBase
END_INTERFACE

FUNCTION_BLOCK Probe IMPLEMENTS IChild
    METHOD PUBLIC Read : INT
        Read := INT#7;
    END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE
"#,
    );
}

#[test]
fn test_interface_conformance_cross_file() {
    let mut db = Database::new();
    db.set_source_text(
        FileId(0),
        r#"
CLASS Motor IMPLEMENTS IDevice
    METHOD PUBLIC Start
    END_METHOD
END_CLASS
"#
        .to_string(),
    );
    db.set_source_text(
        FileId(1),
        r#"
INTERFACE IDevice
    METHOD Start
    END_METHOD
END_INTERFACE
"#
        .to_string(),
    );

    let errors: Vec<_> = db
        .diagnostics(FileId(0))
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.code)
        .collect();
    assert!(errors.is_empty(), "Expected no errors, got: {:?}", errors);
}

#[test]
fn test_cross_file_concrete_implements_interface_assignment() {
    check_no_errors_multi(&[
        r#"
TEST_PROGRAM Probe
VAR
    concrete : Motor;
    contract : IDevice;
END_VAR
contract := concrete;
contract.Start();
END_TEST_PROGRAM
"#,
        r#"
INTERFACE IDevice
    METHOD Start
    END_METHOD
END_INTERFACE

FUNCTION_BLOCK Motor IMPLEMENTS IDevice
    METHOD PUBLIC Start
    END_METHOD
END_FUNCTION_BLOCK
"#,
    ]);
}

#[test]
fn test_interface_extends_non_interface_error() {
    check_has_error(
        r#"
CLASS Base
END_CLASS

INTERFACE IChild EXTENDS Base
END_INTERFACE
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_interface_extends_cycle_error() {
    check_has_error(
        r#"
INTERFACE IA EXTENDS IB
END_INTERFACE

INTERFACE IB EXTENDS IA
END_INTERFACE
"#,
        DiagnosticCode::CyclicDependency,
    );
}

#[test]
fn test_function_block_extends_invalid_type_error() {
    check_has_error(
        r#"
INTERFACE IDevice
    METHOD Start
    END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB EXTENDS IDevice
END_FUNCTION_BLOCK
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_function_block_extends_cycle_error() {
    check_has_error(
        r#"
FUNCTION_BLOCK A EXTENDS B
END_FUNCTION_BLOCK

FUNCTION_BLOCK B EXTENDS A
END_FUNCTION_BLOCK
"#,
        DiagnosticCode::CyclicDependency,
    );
}

#[test]
fn test_function_block_extends_final_class_error() {
    check_has_error(
        r#"
CLASS FINAL Base
END_CLASS

FUNCTION_BLOCK FB EXTENDS Base
END_FUNCTION_BLOCK
"#,
        DiagnosticCode::InvalidOperation,
    );
}

#[test]
fn test_interface_signature_mismatch_error() {
    check_has_error(
        r#"
INTERFACE ICalc
    METHOD Compute : INT
        VAR_INPUT
            Value : INT;
        END_VAR
    END_METHOD
END_INTERFACE

CLASS Calc IMPLEMENTS ICalc
    METHOD PUBLIC Compute : INT
        VAR_INPUT
            Value : REAL;
        END_VAR
    END_METHOD
END_CLASS
"#,
        DiagnosticCode::InterfaceConformance,
    );
}

#[test]
fn test_interface_visibility_error() {
    check_has_error(
        r#"
INTERFACE IDevice
    METHOD Start
    END_METHOD
END_INTERFACE

CLASS Motor IMPLEMENTS IDevice
    METHOD PRIVATE Start
    END_METHOD
END_CLASS
"#,
        DiagnosticCode::InterfaceConformance,
    );
}

#[test]
fn test_interface_property_accessor_error() {
    check_has_error(
        r#"
INTERFACE IProp
    PROPERTY Value : INT
    GET END_GET
    SET END_SET
    END_PROPERTY
END_INTERFACE

CLASS Impl IMPLEMENTS IProp
    PROPERTY Value : INT
    GET
        RETURN 1;
    END_GET
    END_PROPERTY
END_CLASS
"#,
        DiagnosticCode::InterfaceConformance,
    );
}

/// Specification 04: `__SYSTEM.IQueryInterface` after an interface's EXTENDS and in an IMPLEMENTS
/// list adds nothing, so a block that implements the interface conforms with the interface's own
/// method, and an interface variable takes the block. Catches the system name taken for a base the
/// analysis cannot find (E102), and the block's own interface lost beside it.
#[test]
fn test_system_query_interface_extends_and_implements_add_nothing() {
    check_no_errors(
        r#"
INTERFACE ILamp EXTENDS __SYSTEM.IQueryInterface
    METHOD Toggle : BOOL
    END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Lamp IMPLEMENTS __SYSTEM.IQueryInterface, ILamp
VAR
    isOn : BOOL;
END_VAR
    METHOD PUBLIC Toggle : BOOL
        isOn := NOT isOn;
        Toggle := isOn;
    END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    lamp : FB_Lamp;
    itf : ILamp;
    lit : BOOL;
END_VAR
    itf := lamp;
    lit := itf.Toggle();
END_PROGRAM
"#,
    );
}

/// Specification 04: a block still implements every method of its ordinary interfaces beside the
/// system interface. Catches the system name hiding the conformance check of the names after it.
#[test]
fn test_system_query_interface_keeps_the_other_interfaces_checked() {
    check_has_error(
        r#"
INTERFACE ILamp
    METHOD Toggle : BOOL
    END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Lamp IMPLEMENTS __SYSTEM.IQueryInterface, ILamp
END_FUNCTION_BLOCK
"#,
        DiagnosticCode::InterfaceConformance,
    );
}

/// Specification 04: truST knows only `__SYSTEM.IQueryInterface`, and only an interface extends
/// it. Catches any `__SYSTEM` name accepted, and a function block's EXTENDS of it accepted.
#[test]
fn test_unknown_system_names_are_refused() {
    check_has_error(
        r#"
INTERFACE ILamp EXTENDS __SYSTEM.IUnknown
END_INTERFACE
"#,
        DiagnosticCode::UndefinedType,
    );
    check_has_error(
        r#"
FUNCTION_BLOCK FB_Lamp EXTENDS __SYSTEM.IQueryInterface
END_FUNCTION_BLOCK
"#,
        DiagnosticCode::InvalidOperation,
    );
}

/// The errors of one source file, with their messages and their places.
fn errors_with_places(source: &str) -> Vec<(DiagnosticCode, String, usize, usize)> {
    errors_with_places_in(&[source], 0)
}

/// The errors of the file `file` of a project whose files are `sources`, in order, with their
/// places, sorted by message.
fn errors_with_places_in(
    sources: &[&str],
    file: usize,
) -> Vec<(DiagnosticCode, String, usize, usize)> {
    let mut db = Database::new();
    for (index, source) in sources.iter().enumerate() {
        let id = FileId(u32::try_from(index).expect("a few files"));
        db.set_source_text(id, (*source).to_string());
    }
    let file = FileId(u32::try_from(file).expect("a few files"));
    let mut errors: Vec<_> = db
        .diagnostics(file)
        .iter()
        .filter(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
        .map(|diagnostic| {
            (
                diagnostic.code,
                diagnostic.message.clone(),
                usize::from(diagnostic.range.start()),
                usize::from(diagnostic.range.end()),
            )
        })
        .collect();
    errors.sort_by(|left, right| left.1.cmp(&right.1));
    errors
}

const START_AND_STOP: &str = r#"
INTERFACE IStart
    METHOD Start : BOOL
    END_METHOD
END_INTERFACE

INTERFACE IStop
    METHOD Stop : BOOL
    END_METHOD
END_INTERFACE
"#;

/// Specification 04, "Interface Inheritance": an interface extends several interfaces and inherits
/// every prototype of each, so a block implementing it implements them all, and a value of it, or a
/// block implementing it, converts to each base and calls each base's method (IEC 61131-3 Ed.3
/// §6.6.6.6, §6.6.6.5.1). Catches the second base lost: its method missing from the interface, a
/// value refused for a variable of the second base, and the call through the value unresolved.
#[test]
fn an_interface_that_extends_several_interfaces_inherits_each_base() {
    check_no_errors(&format!(
        r#"{START_AND_STOP}
INTERFACE IMotor EXTENDS IStart, IStop
    METHOD Speed : INT
    END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Motor IMPLEMENTS IMotor
    METHOD PUBLIC Start : BOOL
        Start := TRUE;
    END_METHOD
    METHOD PUBLIC Stop : BOOL
        Stop := TRUE;
    END_METHOD
    METHOD PUBLIC Speed : INT
        Speed := 3;
    END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    motor : FB_Motor;
    itf : IMotor;
    starter : IStart;
    stopper : IStop;
    done : BOOL;
    speed : INT;
END_VAR
    itf := motor;
    starter := itf;
    stopper := itf;
    stopper := motor;
    done := itf.Start() AND itf.Stop();
    speed := itf.Speed();
END_PROGRAM
"#
    ));
}

/// Specification 04: a block that implements an interface owes the prototypes of every base.
/// Catches the conformance check reading only the first base.
#[test]
fn a_block_owes_the_methods_of_every_base_of_its_interface() {
    let errors = errors_with_places(&format!(
        r#"{START_AND_STOP}
INTERFACE IMotor EXTENDS IStart, IStop
END_INTERFACE

FUNCTION_BLOCK FB_Motor IMPLEMENTS IMotor
    METHOD PUBLIC Start : BOOL
        Start := TRUE;
    END_METHOD
END_FUNCTION_BLOCK
"#
    ));
    let messages: Vec<&str> = errors.iter().map(|error| error.1.as_str()).collect();
    assert_eq!(
        messages,
        vec!["type 'FB_Motor' must implement method 'Stop' from interface 'IMotor'"]
    );
}

/// Specification 04 rule 8: each name after an interface's EXTENDS is an interface. Catches only
/// the first base checked.
#[test]
fn each_base_of_an_interface_must_be_an_interface() {
    check_has_error(
        r#"
INTERFACE IStart
END_INTERFACE

CLASS Motor
END_CLASS

INTERFACE IMotor EXTENDS IStart, Motor
END_INTERFACE
"#,
        DiagnosticCode::InvalidOperation,
    );
}

/// Specification 04 rule 8 (IEC 61131-3 Ed.3 §6.6.6.6.2): an interface is not its own base through
/// any of its bases. Catches the cycle check following only the first base.
#[test]
fn an_interface_is_not_its_own_base_through_a_second_base() {
    check_has_error(
        r#"
INTERFACE IStart
END_INTERFACE

INTERFACE IMotor EXTENDS IStart, IDrive
END_INTERFACE

INTERFACE IDrive EXTENDS IMotor
END_INTERFACE
"#,
        DiagnosticCode::CyclicDependency,
    );
}

/// Specification 04 and `docs/IEC_DECISIONS.md`: two bases that give a method and a property of one
/// name with different signatures make the interface an error (E208), at the later base. Worked by
/// hand: `Run` returns BOOL in IStart and INT in ICount, `Level` is an INT in IStart and a REAL in
/// ICount, and ICount is named second. Catches the second prototype dropped silently, which a call
/// through a value of ICount would then reach with a result the method does not give.
#[test]
fn two_bases_with_different_prototypes_of_one_name_are_an_error() {
    let source = r#"
INTERFACE IStart
    METHOD Run : BOOL
    END_METHOD
    PROPERTY Level : INT
    GET END_GET
    END_PROPERTY
END_INTERFACE

INTERFACE ICount
    METHOD Run : INT
    END_METHOD
    PROPERTY Level : REAL
    GET END_GET
    END_PROPERTY
END_INTERFACE

INTERFACE IMotor EXTENDS IStart, ICount
END_INTERFACE
"#;
    let second_base = source.rfind("ICount").expect("the second base");
    let at = (second_base, second_base + "ICount".len());
    assert_eq!(
        errors_with_places(source),
        vec![
            (
                DiagnosticCode::InterfaceConformance,
                "interface 'IMotor' inherits method 'Run' from 'IStart' and from 'ICount' with different signatures".to_string(),
                at.0,
                at.1,
            ),
            (
                DiagnosticCode::InterfaceConformance,
                "interface 'IMotor' inherits property 'Level' from 'IStart' and from 'ICount' with different signatures".to_string(),
                at.0,
                at.1,
            ),
        ]
    );
}

/// Specification 04 and `docs/IEC_DECISIONS.md`: prototypes of one signature are one, from a common
/// base (IEC 61131-3 Ed.3 Figure 19) or from two bases, and one method implements them. Catches the
/// common base's method, or two identical prototypes, reported as a conflict.
#[test]
fn bases_with_prototypes_of_the_same_signature_give_one_prototype() {
    check_no_errors(
        r#"
INTERFACE IBase
    METHOD Reset : BOOL
    END_METHOD
END_INTERFACE

INTERFACE IStart EXTENDS IBase
    METHOD Ready : BOOL
    END_METHOD
END_INTERFACE

INTERFACE IStop EXTENDS IBase
    METHOD Ready : BOOL
    END_METHOD
END_INTERFACE

INTERFACE IMotor EXTENDS IStart, IStop
END_INTERFACE

FUNCTION_BLOCK FB_Motor IMPLEMENTS IMotor
    METHOD PUBLIC Reset : BOOL
        Reset := TRUE;
    END_METHOD
    METHOD PUBLIC Ready : BOOL
        Ready := TRUE;
    END_METHOD
END_FUNCTION_BLOCK
"#,
    );
}

/// IEC 61131-3 Ed.3 §6.6.6.6.2 error 1 (specification 04, "Interface Inheritance"): an interface
/// that declares a method prototype of the name of one it inherits is an error (E208), with the
/// same signature (`Start`) and with another one (`Stop`), reported at the interface's own
/// prototype and naming the base. Catches the redeclaration taken silently, the derived prototype
/// replacing the base's, as truST took it, and the error placed at the base's prototype.
#[test]
fn an_interface_that_declares_an_inherited_method_again_is_an_error() {
    let source = format!(
        r#"{START_AND_STOP}
INTERFACE IMotor EXTENDS IStart, IStop
    METHOD Start : BOOL
    END_METHOD
    METHOD Stop : INT
    END_METHOD
END_INTERFACE
"#
    );
    let errors = errors_with_places(&source);
    let messages: Vec<&str> = errors.iter().map(|error| error.1.as_str()).collect();
    assert_eq!(
        messages,
        vec![
            "interface 'IMotor' declares method 'Start' again, which it inherits from 'IStart'",
            "interface 'IMotor' declares method 'Stop' again, which it inherits from 'IStop'",
        ]
    );
    let motor = source.find("INTERFACE IMotor").expect("IMotor is declared");
    for (error, name) in errors.iter().zip(["Start", "Stop"]) {
        assert_eq!(error.0, DiagnosticCode::InterfaceConformance);
        assert!(error.2 > motor, "{name} is reported inside IMotor");
        assert_eq!(&source[error.2..error.3], name);
    }
}

/// A property prototype of the name of one the interface inherits is an error too (E208), as a
/// method's is. Catches the check reading methods only.
#[test]
fn an_interface_that_declares_an_inherited_property_again_is_an_error() {
    let errors = errors_with_places(
        r#"
INTERFACE ILevel
    PROPERTY Level : INT
    GET END_GET
    END_PROPERTY
END_INTERFACE

INTERFACE ITank EXTENDS ILevel
    PROPERTY Level : INT
    GET END_GET
    END_PROPERTY
END_INTERFACE
"#,
    );
    let messages: Vec<&str> = errors.iter().map(|error| error.1.as_str()).collect();
    assert_eq!(
        messages,
        vec!["interface 'ITank' declares property 'Level' again, which it inherits from 'ILevel'"]
    );
}

/// Under the CODESYS profile, whose help does not say what such a declaration gives, the
/// redeclaration is accepted and the interface's own prototype is the one a block owes
/// (specification 04; docs/IEC_DEVIATIONS.md DEV-047). Catches the IEC error reaching a CODESYS
/// project.
#[test]
fn the_codesys_profile_accepts_an_inherited_method_declared_again() {
    check_no_errors_in(
        Dialect::Codesys,
        &format!(
            r#"{START_AND_STOP}
INTERFACE IMotor EXTENDS IStart, IStop
    METHOD Start : BOOL
    END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Motor IMPLEMENTS IMotor
    METHOD PUBLIC Start : BOOL
        Start := TRUE;
    END_METHOD
    METHOD PUBLIC Stop : BOOL
        Stop := TRUE;
    END_METHOD
END_FUNCTION_BLOCK
"#
        ),
    );
}

/// An interface that requires both accessors of `Kp`.
const GAIN_INTERFACE: &str =
    "INTERFACE IGain\n    PROPERTY Kp : REAL\n    GET END_GET\n    SET END_SET\n    \
                              END_PROPERTY\nEND_INTERFACE\n";

/// A controller whose `Kp`, declared with `access`, reads and writes `_kp`.
fn controller(access: &str) -> String {
    format!(
        "FUNCTION_BLOCK Controller\nVAR\n    _kp : REAL := 1.0;\nEND_VAR\n{access} PROPERTY Kp : REAL\nGET\n    \
         Kp := _kp;\nEND_GET\nSET\n    _kp := Kp;\nEND_SET\nEND_PROPERTY\nEND_FUNCTION_BLOCK\n"
    )
}

/// `Limited` implements `IGain` and declares `Controller`'s `Kp` again with only a `SET`, which
/// limits the value written to 0..10.
const LIMITED: &str = "FUNCTION_BLOCK Limited EXTENDS Controller IMPLEMENTS IGain\nPUBLIC PROPERTY Kp : REAL\nSET\n    \
                       _kp := LIMIT(0.0, Kp, 10.0);\nEND_SET\nEND_PROPERTY\nEND_FUNCTION_BLOCK\n";

/// The place of the first `Kp` in `block`, the name of its property, within `source`.
fn property_name_in(source: &str, block: &str) -> (usize, usize) {
    let start = source.find(block).expect("the block") + block.find("Kp").expect("its property");
    (start, start + "Kp".len())
}

/// Specification 04, "truST PROPERTY access extension": a block that implements an interface may
/// declare a base's property again with one accessor, and the accessor it keeps from the base
/// provides the interface's other one; a program writes and reads `Kp` through the interface.
/// Catches the conformance check counting only the nearest declaration's accessors (G432):
/// "property 'Kp' does not match interface 'IGain' signature" for `Limited`, which has no `GET` of
/// its own, and for `Scaled`, which has no `SET`.
#[test]
fn an_interface_property_takes_the_accessor_that_a_block_keeps_from_its_base() {
    let source = format!(
        "{GAIN_INTERFACE}{}{LIMITED}
FUNCTION_BLOCK Scaled EXTENDS Controller IMPLEMENTS IGain
PUBLIC PROPERTY Kp : REAL
GET
    Kp := 100.0 * _kp;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    L : Limited;
    S : Scaled;
    gain : IGain;
    shown : REAL;
END_VAR
gain := L;
gain.Kp := 25.0;
shown := gain.Kp;
gain := S;
gain.Kp := 0.5;
shown := gain.Kp;
END_PROGRAM
",
        controller("PUBLIC")
    );
    assert_eq!(errors_with_places(&source), vec![]);
}

/// Specification 04: a call through the interface reaches the accessor that the implementing
/// property keeps from its base, so that accessor must be `PUBLIC` or `INTERNAL` in the base's
/// declaration. With `Controller`'s `Kp` `PROTECTED`, `Limited`'s `Kp` is refused at its name for
/// the `GET` that it takes from `Controller`. Catches a protected getter made public through the
/// interface.
#[test]
fn an_accessor_kept_for_an_interface_must_be_public_or_internal_in_the_base() {
    let source = format!("{GAIN_INTERFACE}{}{LIMITED}", controller("PROTECTED"));
    let (start, end) = property_name_in(&source, LIMITED);
    assert_eq!(
        errors_with_places(&source),
        vec![(
            DiagnosticCode::InterfaceConformance,
            "property 'Kp' implementing interface 'IGain' takes its GET from 'Controller', where it \
             must be PUBLIC or INTERNAL"
                .to_string(),
            start,
            end,
        )]
    );
}

/// Specification 04 lets an `INTERNAL` property implement an interface's, so an `INTERNAL`
/// declaration lends its accessor too: in one namespace, `Limited` takes `Controller`'s `INTERNAL`
/// `GET`. Catches a check that takes only `PUBLIC`.
#[test]
fn an_internal_accessor_kept_from_the_base_implements_an_interface() {
    let source = format!(
        "NAMESPACE Plant\n{GAIN_INTERFACE}{}{LIMITED}END_NAMESPACE\n",
        controller("INTERNAL")
    );
    assert_eq!(errors_with_places(&source), vec![]);
}

/// Only the accessors that the interface requires are reached through it: this `IGain` requires
/// only `Kp`'s `SET`, which `Limited` declares itself, so `Controller`'s `PROTECTED` `GET` is no
/// error. Catches every kept accessor checked, required or not.
#[test]
fn an_accessor_that_the_interface_does_not_require_keeps_its_own_access() {
    let source = format!(
        "INTERFACE IGain\n    PROPERTY Kp : REAL\n    SET END_SET\n    END_PROPERTY\nEND_INTERFACE\n{}{LIMITED}",
        controller("PROTECTED")
    );
    assert_eq!(errors_with_places(&source), vec![]);
}

/// Only a base declaration of the same type lends its accessor (specification 04): `Stepped`
/// declares `Kp : INT` with only a `SET` over `Controller`'s `Kp : REAL`, so it has no `GET` for
/// `IStep`'s `Kp : INT` and does not match the interface, reported at its name. Catches a search
/// that ignores the type, which would serve an `INT` read through the interface from a `REAL`
/// getter.
#[test]
fn only_a_base_declaration_of_the_same_type_lends_an_accessor_to_an_interface() {
    let stepped = "FUNCTION_BLOCK Stepped EXTENDS Controller IMPLEMENTS IStep\nPUBLIC PROPERTY Kp : INT\nSET\n    \
                   _kp := INT_TO_REAL(Kp);\nEND_SET\nEND_PROPERTY\nEND_FUNCTION_BLOCK\n";
    let source = format!(
        "INTERFACE IStep\n    PROPERTY Kp : INT\n    GET END_GET\n    SET END_SET\n    END_PROPERTY\n\
         END_INTERFACE\n{}{stepped}",
        controller("PUBLIC")
    );
    let (start, end) = property_name_in(&source, stepped);
    assert_eq!(
        errors_with_places(&source),
        vec![(
            DiagnosticCode::InterfaceConformance,
            "property 'Kp' does not match interface 'IStep' signature".to_string(),
            start,
            end,
        )]
    );
}

/// A controller whose `Run` and `Kp` are `PROTECTED`, which no interface can take.
const PROTECTED_CONTROLLER: &str = "FUNCTION_BLOCK Controller\nVAR\n    _kp : REAL := 1.0;\nEND_VAR\n\
METHOD PROTECTED Run : BOOL\n    Run := TRUE;\nEND_METHOD\nPROTECTED PROPERTY Kp : REAL\nGET\n    Kp := _kp;\n\
END_GET\nSET\n    _kp := Kp;\nEND_SET\nEND_PROPERTY\nEND_FUNCTION_BLOCK\n";

/// An interface that requires `Run` and both accessors of `Kp`.
const RUN_AND_GAIN: &str =
    "INTERFACE IGain\n    METHOD Run : BOOL\n    END_METHOD\n    PROPERTY Kp : REAL\n    \
GET END_GET\n    SET END_SET\n    END_PROPERTY\nEND_INTERFACE\n";

/// A block that implements `interface` with what it takes from `base` alone.
fn taking(base: &str, interface: &str) -> String {
    format!("FUNCTION_BLOCK Limited EXTENDS {base} IMPLEMENTS {interface}\nEND_FUNCTION_BLOCK\n")
}

/// The place of the interface's name in the `IMPLEMENTS` clause of `block`, within `source`.
fn interface_name_in(source: &str, block: &str, interface: &str) -> (usize, usize) {
    let clause = format!("IMPLEMENTS {interface}");
    let start = source.find(block).expect("the block")
        + block.find(&clause).expect("its clause")
        + "IMPLEMENTS ".len();
    (start, start + interface.len())
}

/// Specification 09 §5.3: an error about a member that the block takes from a base in another file
/// is reported at the interface's name in its `IMPLEMENTS` clause, naming the base, since the
/// member's own place belongs to the other file. `Limited` takes `Controller`'s `PROTECTED` `Run`
/// and `Kp` for `IGain`, in a file of its own. Catches the errors placed where the members stand in
/// `Controller`'s file, which in `Limited`'s file is other text (G457: part of `END_INTERFACE`),
/// and errors that do not say which block's members they are about.
#[test]
fn an_error_about_a_member_of_a_base_in_another_file_lands_at_the_interface_name() {
    let limited = taking("Controller", "IGain");
    let own = format!("{RUN_AND_GAIN}{limited}");
    let (start, end) = interface_name_in(&own, &limited, "IGain");
    let error = |message: &str| {
        (
            DiagnosticCode::InterfaceConformance,
            message.to_string(),
            start,
            end,
        )
    };
    assert_eq!(
        errors_with_places_in(&[PROTECTED_CONTROLLER, &own], 1),
        vec![
            error(
                "method 'Run' of 'Controller' implementing interface 'IGain' must be PUBLIC or \
                 INTERNAL"
            ),
            error(
                "property 'Kp' of 'Controller' implementing interface 'IGain' must be PUBLIC or \
                 INTERNAL"
            ),
        ]
    );
    assert_eq!(
        errors_with_places_in(&[PROTECTED_CONTROLLER, &own], 0),
        vec![],
        "Controller implements no interface"
    );
}

/// Specification 09 §5.3: a signature error about a base's method from another file is reported
/// at the interface's name, naming the base: `Controller`'s `Run` gives `INT` where `IRun`
/// requires `BOOL`. Catches the signature error placed in `Controller`'s file's terms.
#[test]
fn a_signature_error_about_a_method_of_a_base_in_another_file_names_the_base() {
    let controller =
        "FUNCTION_BLOCK Controller\nMETHOD PUBLIC Run : INT\n    Run := 1;\nEND_METHOD\nEND_FUNCTION_BLOCK\n";
    let limited = taking("Controller", "IRun");
    let own =
        format!("INTERFACE IRun\n    METHOD Run : BOOL\n    END_METHOD\nEND_INTERFACE\n{limited}");
    let (start, end) = interface_name_in(&own, &limited, "IRun");
    assert_eq!(
        errors_with_places_in(&[controller, &own], 1),
        vec![(
            DiagnosticCode::InterfaceConformance,
            "method 'Run' of 'Controller' does not match interface 'IRun' signature".to_string(),
            start,
            end,
        )]
    );
}

/// Specification 09 §5.3: a base's member declared in the same file keeps its errors at its own
/// name, without the base's name. Catches every inherited member's error moved to the interface's
/// name.
#[test]
fn an_error_about_a_member_of_a_base_in_the_same_file_stays_at_the_member() {
    let source = format!(
        "{PROTECTED_CONTROLLER}{RUN_AND_GAIN}{}",
        taking("Controller", "IGain")
    );
    let run = source.find("METHOD PROTECTED Run").expect("Run") + "METHOD PROTECTED ".len();
    let kp = source.find("PROPERTY Kp").expect("Kp") + "PROPERTY ".len();
    assert_eq!(
        errors_with_places(&source),
        vec![
            (
                DiagnosticCode::InterfaceConformance,
                "method 'Run' implementing interface 'IGain' must be PUBLIC or INTERNAL"
                    .to_string(),
                run,
                run + "Run".len(),
            ),
            (
                DiagnosticCode::InterfaceConformance,
                "property 'Kp' implementing interface 'IGain' must be PUBLIC or INTERNAL"
                    .to_string(),
                kp,
                kp + "Kp".len(),
            ),
        ]
    );
}

/// Specifications 04 and 09 §5.3: the accessor that an implementing property from another file
/// keeps from its own base is reported at the interface's name too, naming both blocks: `Scaled`'s
/// `Kp`, which `Limited` takes, declares only a `SET` and keeps `Controller`'s `PROTECTED` `GET`.
/// Catches the kept accessor's error left at the place `Scaled`'s `Kp` has in its own file.
#[test]
fn an_accessor_kept_by_a_property_from_another_file_is_reported_at_the_interface_name() {
    let bases = format!(
        "{}FUNCTION_BLOCK Scaled EXTENDS Controller\nPUBLIC PROPERTY Kp : REAL\nSET\n    _kp := Kp;\n\
         END_SET\nEND_PROPERTY\nEND_FUNCTION_BLOCK\n",
        controller("PROTECTED")
    );
    let limited = taking("Scaled", "IGain");
    let own = format!("{GAIN_INTERFACE}{limited}");
    let (start, end) = interface_name_in(&own, &limited, "IGain");
    assert_eq!(
        errors_with_places_in(&[&bases, &own], 1),
        vec![(
            DiagnosticCode::InterfaceConformance,
            "property 'Kp' of 'Scaled' implementing interface 'IGain' takes its GET from \
             'Controller', where it must be PUBLIC or INTERNAL"
                .to_string(),
            start,
            end,
        )]
    );
}
