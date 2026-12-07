//! Multi-file and namespaced programs: names resolve across files and namespaces, namespaced POUs
//! are registered under their qualified names, and a duplicate program name is refused.
//!
//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.

use trust_runtime::harness::{CompileSession, TestHarness};

#[path = "e2e_multifile/dotted_namespaces.rs"]
mod dotted_namespaces;

#[test]
fn namespace_resolution() {
    let library = r#"
        NAMESPACE Utilities
        FUNCTION Helper : DINT
        VAR_INPUT
            x: DINT;
        END_VAR
        Helper := x + 1;
        END_FUNCTION
        END_NAMESPACE
    "#;

    let program = r#"
        USING Utilities;
        PROGRAM Multi
        VAR
            count: DINT := 0;
        END_VAR
        count := Helper(count);
        END_PROGRAM
    "#;

    let mut harness = TestHarness::from_sources(&[library, program]).unwrap();
    harness.cycle();
    harness.assert_eq("count", 1i32);
}

// Catches a compiled program reading the namespace where a local named like it hides it: local names
// shadow global names, so `GVals.UsedCrossFile` is the local's member (specification 09 §1.3;
// issue #203: the program read the namespace's 5).
#[test]
fn a_local_named_like_a_namespace_reads_its_own_member() {
    let globals = r#"
        NAMESPACE GVals
        VAR_GLOBAL CONSTANT
            UsedCrossFile : DINT := 5;
        END_VAR
        END_NAMESPACE
    "#;
    let program = r#"
        TYPE Shadow :
        STRUCT
            UsedCrossFile : DINT;
        END_STRUCT
        END_TYPE

        FUNCTION ReadList : DINT
        ReadList := GVals.UsedCrossFile;
        END_FUNCTION

        PROGRAM Main
        VAR
            GVals : Shadow := (UsedCrossFile := 7);
            fromLocal : DINT;
            fromList : DINT;
        END_VAR
        fromLocal := GVals.UsedCrossFile;
        fromList := ReadList();
        END_PROGRAM
    "#;

    let mut harness = TestHarness::from_sources(&[globals, program]).unwrap();
    harness.cycle();
    harness.assert_eq("fromLocal", 7i32);
    harness.assert_eq("fromList", 5i32);
}

#[test]
fn namespaced_programs_are_runtime_entry_points() {
    let source = r#"
        NAMESPACE CellA
        PROGRAM Main
        VAR
            count: DINT := 0;
        END_VAR
        count := count + 1;
        END_PROGRAM
        END_NAMESPACE
    "#;

    let declarations = CompileSession::from_source(source).declarations().unwrap();
    assert!(
        declarations
            .metadata()
            .programs()
            .values()
            .any(|program| program.name == "CellA.Main"),
        "expected namespaced PROGRAM to be registered"
    );
    let mut harness = TestHarness::from_source(source).unwrap();
    harness.cycle();
    harness.assert_eq("count", 1i32);
}

#[test]
fn namespaced_pous_resolve_sibling_interfaces() {
    let source = r#"
        NAMESPACE CellA
        INTERFACE IProbe
            METHOD Read : INT
            END_METHOD
        END_INTERFACE

        FUNCTION AddOne : INT
        VAR_INPUT
            x : INT;
        END_VAR
        AddOne := x + INT#1;
        END_FUNCTION

        FUNCTION_BLOCK Probe IMPLEMENTS IProbe
        METHOD PUBLIC Read : INT
        Read := INT#7;
        END_METHOD
        END_FUNCTION_BLOCK

        CLASS Helper
        METHOD PUBLIC Twice : INT
        VAR_INPUT
            x : INT;
        END_VAR
        Twice := x * INT#2;
        END_METHOD
        END_CLASS

        PROGRAM Main
        VAR
            P : IProbe;
            Impl : Probe;
            H : Helper;
            Value : INT;
        END_VAR
        P := Impl;
        Value := AddOne(Impl.Read());
        END_PROGRAM
        END_NAMESPACE
    "#;

    let declarations = CompileSession::from_source(source).declarations().unwrap();
    let runtime = declarations.metadata();
    assert!(
        runtime
            .functions()
            .values()
            .any(|function| function.name == "CellA.AddOne"),
        "expected namespaced FUNCTION to be registered"
    );
    assert!(
        runtime
            .function_blocks()
            .values()
            .any(|function_block| function_block.name == "CellA.Probe"),
        "expected namespaced FUNCTION_BLOCK to be registered"
    );
    assert!(
        runtime
            .classes()
            .values()
            .any(|class| class.name == "CellA.Helper"),
        "expected namespaced CLASS to be registered"
    );
    assert!(
        runtime
            .interfaces()
            .values()
            .any(|interface| interface.name == "CellA.IProbe"),
        "expected namespaced INTERFACE to be registered"
    );
    let mut harness = TestHarness::from_source(source).unwrap();
    let cycle = harness.cycle();
    assert!(
        cycle.errors.is_empty(),
        "namespaced POU cycle failed: {:?}",
        cycle.errors
    );
    harness.assert_eq("Value", 8i16);
}

#[test]
fn duplicate_program_name_errors() {
    let first = r#"
        PROGRAM Demo
        VAR
            count: DINT := 0;
        END_VAR
        END_PROGRAM
    "#;
    let second = r#"
        PROGRAM demo
        VAR
            count: DINT := 1;
        END_VAR
        END_PROGRAM
    "#;

    let err = TestHarness::from_sources(&[first, second])
        .err()
        .expect("expected duplicate program error");
    let message = err.to_string();
    assert!(
        message.to_ascii_lowercase().contains("duplicate") && message.contains("Demo"),
        "expected duplicate diagnostic for Demo, got: {message}"
    );
}

// Project-wide analysis: global constants of another file give array bounds and string
// lengths, a configuration's VAR_CONFIG entries initialize program instance variables, and
// globals are imported from other files. The runtime compiler gets the same values and
// diagnostics from it as before the project analysis cached these project-wide results.
const PROJECT_CONSTANTS: &str = r#"
VAR_GLOBAL CONSTANT
    Size : INT := 3;
    Extra : INT := Size + 1;
END_VAR

VAR_GLOBAL
    Shared : DINT := 5;
END_VAR
"#;

const PROJECT_PROGRAM: &str = r#"
PROGRAM Main
VAR
    buffer : ARRAY[1..Size] OF INT;
    name : STRING(Extra);
    i : INT;
    total : INT;
    level : INT;
    copied : DINT;
END_VAR
FOR i := 1 TO Size DO
    buffer[i] := i * 10;
END_FOR;
total := buffer[1] + buffer[Size];
name := 'abcd';
copied := Shared;
END_PROGRAM
"#;

const PROJECT_CONFIGURATION: &str = r#"
CONFIGURATION Plant
RESOURCE Cpu ON PLC
    TASK Cyclic (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Cyclic : Main;
END_RESOURCE
VAR_CONFIG
    P1.level : INT := 42;
END_VAR
END_CONFIGURATION
"#;

#[test]
fn cross_file_constants_and_var_config_entries_compile_and_run() {
    let mut harness =
        TestHarness::from_sources(&[PROJECT_CONSTANTS, PROJECT_PROGRAM, PROJECT_CONFIGURATION])
            .expect("compile the project");
    harness.advance_time(trust_runtime::value::Duration::from_millis(10));
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "cycle errors: {:?}", cycle.errors);
    harness.assert_eq("total", 40i16);
    harness.assert_eq("level", 42i16);
    harness.assert_eq("copied", 5i32);
    harness.assert_eq("name", trust_runtime::value::Value::String("abcd".into()));
}

#[test]
fn cross_file_project_errors_are_listed_per_file_in_a_stable_order() {
    // The string capacity in the third error comes from the other file's `Extra`, the
    // narrowing in the fifth from the imported DINT `Shared`.
    let program = PROJECT_PROGRAM
        .replace(
            "    copied : DINT;\n",
            "    copied : DINT;\n    pin AT %I* : BOOL;\n    spare AT %Q* : BOOL;\n",
        )
        .replace("name := 'abcd';", "name := 'abcdefgh';")
        .replace("copied := Shared;", "copied := Missing;\ni := Shared;");
    let configuration =
        PROJECT_CONFIGURATION.replace("P1.level : INT := 42;", "P1.level : DINT := 42;");
    let error = TestHarness::from_sources(&[PROJECT_CONSTANTS, &program, &configuration])
        .err()
        .expect("the project has errors");
    // Each error at the line and column of the code that it names (specification 11 §6.8.1d,
    // specification 14 §6.2): `pin` and `spare` begin their lines' fifth column, the assignment of
    // `Shared` its line. In `name := 'abcdefgh';` the literal's quote is the ninth column, in
    // `copied := Missing;` the name the eleventh, and the VAR_CONFIG entry `P1.level` begins the
    // fifth column of the configuration's eighth line. (Checklist G483: these three began on the
    // space or the line end before their code.)
    let expected = [
        "file 1:10:5: error[E202]: direct address '%I*' requires VAR_CONFIG mapping",
        "file 1:11:5: error[E202]: direct address '%Q*' requires VAR_CONFIG mapping",
        "file 1:17:9: error[E304]: STRING literal length 8 exceeds STRING[4] capacity",
        "file 1:18:11: error[E101]: undefined identifier 'Missing'",
        "file 1:19:1: error[E203]: cannot assign 'DINT' to 'INT'",
        "file 2:8:5: error[E201]: VAR_CONFIG type 'DINT' does not match target type 'INT'",
    ];
    let message = error.to_string();
    let mut reported = message.lines().collect::<Vec<_>>();
    reported.sort_unstable();
    let mut sorted_expected = expected.to_vec();
    sorted_expected.sort_unstable();
    assert_eq!(reported, sorted_expected, "the same errors");
    // The two missing VAR_CONFIG mappings follow their declarations; they were listed in
    // hash order before the project analysis walked symbol tables in declaration order.
    assert_eq!(message, expected.join("\n"), "in declaration order");
}

/// A block in one file that reaches its base through that file's `USING`, extended in a third file
/// by a block whose output is named like its own base (specification 04, rule 8 of "USING
/// Directive"; checklist G436). Worked by hand: each call adds `increment`, 3, to the inherited
/// `count`, so after two cycles `count` is 6 and `Stepper`, the derived block's output named like
/// its base, is 60. Catches the base read through the importing file's directives or among the
/// derived block's own members: the analysis lost `count` and `increment`, and the build refused the
/// project with "undefined identifier".
#[test]
fn a_base_named_through_its_own_files_using_builds_and_runs_in_another_file() {
    let library = r#"
        NAMESPACE Lib
        FUNCTION_BLOCK Counter
        VAR_OUTPUT
            count : INT;
        END_VAR
        END_FUNCTION_BLOCK
        END_NAMESPACE
    "#;
    let middle = r#"
        USING Lib;
        NAMESPACE Mid
        FUNCTION_BLOCK Stepper EXTENDS Counter
        VAR_INPUT
            increment : INT;
        END_VAR
        END_FUNCTION_BLOCK
        END_NAMESPACE
    "#;
    let program = r#"
        USING Mid;
        FUNCTION_BLOCK Tally EXTENDS Stepper
        VAR_OUTPUT
            Stepper : INT;
        END_VAR
        count := count + increment;
        Stepper := count * INT#10;
        END_FUNCTION_BLOCK

        PROGRAM Main
        VAR
            t : Tally;
            total : INT;
            tens : INT;
        END_VAR
        t(increment := INT#3);
        total := t.count;
        tens := t.Stepper;
        END_PROGRAM
    "#;
    let mut harness =
        TestHarness::from_sources(&[library, middle, program]).expect("the project builds");
    for _ in 0..2 {
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "cycle errors: {:?}", cycle.errors);
    }
    harness.assert_eq("total", 6i16);
    harness.assert_eq("tens", 60i16);
}

/// Three structures named `Item`, each starting with its own `value`; two function blocks named
/// `Base`, of which only `Mid`'s has a method `Which`, answering 2; and `Lib.TON`, named like the
/// standard timer, whose `Which` answers 3.
const NEAREST_DECLARATIONS: &str = r#"
TYPE Item : STRUCT value : INT := 1; END_STRUCT END_TYPE

FUNCTION_BLOCK Base
END_FUNCTION_BLOCK

NAMESPACE Mid
TYPE Item : STRUCT value : INT := 2; END_STRUCT END_TYPE

FUNCTION_BLOCK Base
METHOD PUBLIC Which : INT
Which := 2;
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE

NAMESPACE Lib
TYPE Item : STRUCT value : INT := 3; END_STRUCT END_TYPE

FUNCTION_BLOCK TON
METHOD PUBLIC Which : INT
Which := 3;
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE
"#;

/// Functions that each read the `value` of an `Item` they name from a different place, a structure
/// of `Mid.Inner` with an `Item`, a block in `Mid` that extends `Base`, a function with a `TON`, and
/// a program that keeps what each gives. The file's `USING Lib` is in the global namespace.
const NEAREST_READERS: &str = r#"
USING Lib;

NAMESPACE Mid
FUNCTION InNamespace : INT
VAR x : Item; END_VAR
InNamespace := x.value;
END_FUNCTION

FUNCTION OwnUsingInNamespace : INT
USING Lib;
VAR x : Item; END_VAR
OwnUsingInNamespace := x.value;
END_FUNCTION

FUNCTION_BLOCK Derived EXTENDS Base
END_FUNCTION_BLOCK
END_NAMESPACE

NAMESPACE Mid.Inner
TYPE Holder : STRUCT x : Item; END_STRUCT END_TYPE
END_NAMESPACE

NAMESPACE User
USING Lib;
FUNCTION NamespaceUsing : INT
VAR x : Item; END_VAR
NamespaceUsing := x.value;
END_FUNCTION
END_NAMESPACE

FUNCTION OwnUsing : INT
USING Lib;
VAR x : Item; END_VAR
OwnUsing := x.value;
END_FUNCTION

FUNCTION TopLevel : INT
VAR x : Item; END_VAR
TopLevel := x.value;
END_FUNCTION

FUNCTION GlobalUsing : INT
VAR t : TON; END_VAR
GlobalUsing := t.Which();
END_FUNCTION

PROGRAM Main
VAR
    d : Mid.Derived;
    h : Mid.Inner.Holder;
    gotInNamespace : INT;
    gotInInner : INT;
    gotOwnUsingInNamespace : INT;
    gotNamespaceUsing : INT;
    gotOwnUsing : INT;
    gotTopLevel : INT;
    gotBase : INT;
    gotGlobalUsing : INT;
END_VAR
gotInNamespace := Mid.InNamespace();
gotInInner := h.x.value;
gotOwnUsingInNamespace := Mid.OwnUsingInNamespace();
gotNamespaceUsing := User.NamespaceUsing();
gotOwnUsing := OwnUsing();
gotTopLevel := TopLevel();
gotBase := d.Which();
gotGlobalUsing := GlobalUsing();
END_PROGRAM
"#;

/// Specification 04 §9, rule 5: a type's name names its nearest declaration, each scope's own
/// declarations before the names its `USING` directives bring in and a standard function block
/// after every scope, in one file and with the declarations in another file alike. Worked by hand:
/// `Mid`'s function reads `Mid.Item`'s 2, and so does the structure of `Mid.Inner`, which `Mid`
/// encloses; a function with its own `USING Lib`, in `Mid` or not, and one in a namespace with
/// `USING Lib` read `Lib.Item`'s 3; the global function reads the global `Item`'s 1, the global
/// namespace's own declaration before its `USING Lib`; `Mid.Derived` extends `Mid.Base`, whose
/// `Which` gives 2; and the global `TON` is `Lib.TON`, whose `Which` gives 3. Catches the runtime
/// build looking a name up as the global name first (G438): every reader gives 1, the global
/// `Item`'s, and the build fails, as neither the global `Base` nor the standard timer has a
/// `Which`.
#[test]
fn a_type_name_names_its_nearest_declaration_in_the_running_program() {
    use trust_runtime::value::Value;
    let one_file = format!("{NEAREST_DECLARATIONS}{NEAREST_READERS}");
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, sources) in [
        ("one file", vec![one_file.as_str()]),
        ("two files", vec![NEAREST_DECLARATIONS, NEAREST_READERS]),
    ] {
        let read = match TestHarness::from_sources(&sources) {
            Ok(mut harness) => {
                harness.cycle();
                [
                    "gotInNamespace",
                    "gotInInner",
                    "gotOwnUsingInNamespace",
                    "gotNamespaceUsing",
                    "gotOwnUsing",
                    "gotTopLevel",
                    "gotBase",
                    "gotGlobalUsing",
                ]
                .into_iter()
                .map(|name| (name, harness.get_output(name)))
                .collect()
            }
            Err(error) => vec![("the build", Some(Value::String(error.to_string().into())))],
        };
        actual.push((case, read));
        expected.push((
            case,
            vec![
                ("gotInNamespace", Some(Value::Int(2))),
                ("gotInInner", Some(Value::Int(2))),
                ("gotOwnUsingInNamespace", Some(Value::Int(3))),
                ("gotNamespaceUsing", Some(Value::Int(3))),
                ("gotOwnUsing", Some(Value::Int(3))),
                ("gotTopLevel", Some(Value::Int(1))),
                ("gotBase", Some(Value::Int(2))),
                ("gotGlobalUsing", Some(Value::Int(3))),
            ],
        ));
    }
    assert_eq!(actual, expected);
}

/// Three structures named `Shape`, each starting its `kind` at its own value.
const SHAPE_BASES: &str = r#"
TYPE Shape : STRUCT kind : INT := 1; END_STRUCT END_TYPE

NAMESPACE Mid
TYPE Shape : STRUCT kind : INT := 2; END_STRUCT END_TYPE
END_NAMESPACE

NAMESPACE Lib
TYPE Shape : STRUCT kind : INT := 3; END_STRUCT END_TYPE
END_NAMESPACE
"#;

/// Structures that each extend a `Shape` they name from a different place, and a program that keeps
/// the `kind` each starts with and the `kind` of a `Mid.Shape` that a derived structure is copied
/// to. The file's `USING Lib` is in the global namespace.
const SHAPE_EXTENSIONS: &str = r#"
USING Lib;

NAMESPACE Mid
TYPE InNamespace EXTENDS Shape : STRUCT own : INT; END_STRUCT END_TYPE
END_NAMESPACE

NAMESPACE Mid.Inner
TYPE InInner EXTENDS Shape : STRUCT own : INT; END_STRUCT END_TYPE
END_NAMESPACE

NAMESPACE User
USING Lib;
TYPE NamespaceUsing EXTENDS Shape : STRUCT own : INT; END_STRUCT END_TYPE
END_NAMESPACE

TYPE TopLevel EXTENDS Shape : STRUCT own : INT; END_STRUCT END_TYPE

TYPE Qualified EXTENDS Mid.Shape : STRUCT own : INT; END_STRUCT END_TYPE

PROGRAM Main
VAR
    inNamespace : Mid.InNamespace;
    inInner : Mid.Inner.InInner;
    namespaceUsing : User.NamespaceUsing;
    topLevel : TopLevel;
    qualified : Qualified;
    copied : Mid.Shape;
    gotInNamespace : INT;
    gotInInner : INT;
    gotNamespaceUsing : INT;
    gotTopLevel : INT;
    gotQualified : INT;
    gotCopied : INT;
END_VAR
gotInNamespace := inNamespace.kind;
gotInInner := inInner.kind;
gotNamespaceUsing := namespaceUsing.kind;
gotTopLevel := topLevel.kind;
gotQualified := qualified.kind;
inNamespace.kind := 20;
copied := inNamespace;
gotCopied := copied.kind;
END_PROGRAM
"#;

/// Specification 02 §3.5.1 with rule 5 of specification 04 §9: a structure's base is the nearest
/// declaration of its name from where the structure is declared, in one file and with the bases in
/// another file alike, and a qualified base the declaration of that name. Worked by hand: the
/// structure of `Mid` starts at `Mid.Shape`'s 2, and so does the one of `Mid.Inner`, which `Mid`
/// encloses; the one in `User`, whose `USING Lib` brings in `Lib.Shape`, starts at 3; the global
/// one at the global `Shape`'s 1, the global namespace's own declaration before its `USING Lib`;
/// the one that extends `Mid.Shape` at 2; and the structure of `Mid`, its `kind` set to 20 after it
/// was read, copies 20 to a `Mid.Shape`. Catches a base looked up as a global name: the
/// structures of `Mid`, `Mid.Inner` and `User` start at the global `Shape`'s 1; and a qualified
/// base ignored, as the runtime build did before G443, so that its structure has no `kind` and the
/// build fails ("the member kind is not compiled yet").
#[test]
fn a_structures_base_names_its_nearest_declaration_in_the_running_program() {
    use trust_runtime::value::Value;
    let one_file = format!("{SHAPE_BASES}{SHAPE_EXTENSIONS}");
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, sources) in [
        ("one file", vec![one_file.as_str()]),
        ("two files", vec![SHAPE_BASES, SHAPE_EXTENSIONS]),
    ] {
        let read = match TestHarness::from_sources(&sources) {
            Ok(mut harness) => {
                harness.cycle();
                [
                    "gotInNamespace",
                    "gotInInner",
                    "gotNamespaceUsing",
                    "gotTopLevel",
                    "gotQualified",
                    "gotCopied",
                ]
                .into_iter()
                .map(|name| (name, harness.get_output(name)))
                .collect()
            }
            Err(error) => vec![("the build", Some(Value::String(error.to_string().into())))],
        };
        actual.push((case, read));
        expected.push((
            case,
            vec![
                ("gotInNamespace", Some(Value::Int(2))),
                ("gotInInner", Some(Value::Int(2))),
                ("gotNamespaceUsing", Some(Value::Int(3))),
                ("gotTopLevel", Some(Value::Int(1))),
                ("gotQualified", Some(Value::Int(2))),
                ("gotCopied", Some(Value::Int(20))),
            ],
        ));
    }
    assert_eq!(actual, expected);
}
