//! A name with its namespace in front in a compiled program (specification 09 §1.3; IEC 61131-3
//! §6.9.3): `Codes.x` is the variable `x` of the namespace `Codes`, whatever else is named `x`.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_hir::Dialect;
use trust_runtime::harness::SourceFile;
use trust_runtime::native::{
    build_with_language, load, Device, NoHooks, Options, Target, Toolchain,
};
use trust_runtime::value::{Duration, Value};

/// Builds `source` under both language profiles, runs it for one scan and checks the `DINT`
/// variables of `MAIN` against `expected`.
fn assert_after_one_scan(source: &str, name: &str, expected: &[(&str, i32)]) {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let target = Target::this_cpu().expect("a computer target");
    let options = Options {
        target,
        hooks: false,
    };
    for (dialect, profile) in [(Dialect::Iec, "iec"), (Dialect::Codesys, "codesys")] {
        let work =
            trust_test_support::unique_temp_path(&format!("trust-namespace-{name}-{profile}"));
        let sources = [SourceFile::new(source)];
        let built = build_with_language(&sources, &[], &options, dialect, &toolchain, &work)
            .unwrap_or_else(|error| panic!("{profile}: {name} builds: {error}"));
        let _ = std::fs::remove_dir_all(&work);
        let device = Device {
            target,
            program_memory: 1 << 20,
            task_stack: 1 << 20,
            max_statements: 10_000,
            trusted_keys: &[],
            components: &trust_runtime_core::components::Component::ALL,
            wall_clock: true,
        };
        let mut program = load(&built.image, &device).expect("the image loads");
        program.cold_start(Duration::ZERO).expect("the cold start");
        program
            .scan(Duration::from_millis(10), &mut NoHooks)
            .unwrap_or_else(|error| panic!("{profile}: {name}: the scan runs: {error}"));
        let found: Vec<(&str, i32)> = expected
            .iter()
            .map(
                |(variable, _)| match program.value(&format!("MAIN.{variable}")) {
                    Some(Value::DInt(value)) => (*variable, value),
                    other => panic!("{profile}: {variable} is {other:?}"),
                },
            )
            .collect();
        assert_eq!(found, expected, "{profile}");
    }
}

/// `Codes.x` starts at 7. A function, a method, a block and a program that each have an `x` of
/// their own read 7 through the name, the program's write and in-out reach the namespace's
/// variable, 8 and then 9, and its own `x` stays 3. Catches a lookup of the last name alone, which
/// finds the POU's own `x`.
#[test]
fn a_name_with_its_namespace_is_never_a_variable_of_the_pou() {
    let source = "
NAMESPACE Codes
VAR_GLOBAL
    x : DINT := 7;
END_VAR
END_NAMESPACE

FUNCTION OfFunction : DINT
VAR
    x : DINT := 300;
END_VAR
OfFunction := Codes.x;
END_FUNCTION

FUNCTION Bump : DINT
VAR_IN_OUT
    v : DINT;
END_VAR
v := v + 1;
Bump := v;
END_FUNCTION

FUNCTION_BLOCK Reader
VAR_OUTPUT
    of_block : DINT;
END_VAR
VAR
    x : DINT := 30;
END_VAR
METHOD PUBLIC OfMethod : DINT
VAR
    x : DINT := 3000;
END_VAR
OfMethod := Codes.x;
END_METHOD
of_block := Codes.x;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    x : DINT := 3;
    reader : Reader;
    of_function : DINT;
    of_method : DINT;
    of_block : DINT;
    of_program : DINT;
    written : DINT;
    bumped : DINT;
    own : DINT;
END_VAR
of_function := OfFunction();
of_method := reader.OfMethod();
reader(of_block => of_block);
of_program := Codes.x;
Codes.x := 8;
written := Codes.x;
bumped := Bump(Codes.x);
own := x;
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "locals",
        &[
            ("OF_FUNCTION", 7),
            ("OF_METHOD", 7),
            ("OF_BLOCK", 7),
            ("OF_PROGRAM", 7),
            ("WRITTEN", 8),
            ("BUMPED", 9),
            ("OWN", 3),
        ],
    );
}

/// Three globals are named `x`: one of no namespace, 1, and one of each namespace, 7 and 40. Each
/// name reaches its own, and inside `Codes` the bare name is the namespace's (specification 09
/// §1.2), which its function raises to 8. Catches `Codes.x` read as the global of no namespace.
#[test]
fn a_name_with_its_namespace_is_never_a_global_of_another() {
    let source = "
VAR_GLOBAL
    x : DINT := 1;
END_VAR

NAMESPACE Codes
VAR_GLOBAL
    x : DINT := 7;
END_VAR
FUNCTION Raise : DINT
x := x + 1;
Raise := x;
END_FUNCTION
END_NAMESPACE

NAMESPACE Others
VAR_GLOBAL
    x : DINT := 40;
END_VAR
END_NAMESPACE

PROGRAM Main
VAR
    plain : DINT;
    code : DINT;
    other : DINT;
    raised : DINT;
    plain_after : DINT;
END_VAR
plain := x;
code := Codes.x;
other := Others.x;
raised := Codes.Raise();
plain_after := x;
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "globals",
        &[
            ("PLAIN", 1),
            ("CODE", 7),
            ("OTHER", 40),
            ("RAISED", 8),
            ("PLAIN_AFTER", 1),
        ],
    );
}

/// `code` is 4, which `Codes.Errors.BLOCKED` is and `Others.BLOCKED`, 5, is not, so the third label
/// is chosen; a `BOOL` constant is a label of a `BOOL` too, alone and with its namespace, and a
/// constant without an initial value is 0; in parentheses each is the same, and -4 is the negated 4.
/// Catches a constant with its namespaces in front, in parentheses or negated that is refused as a
/// label (specification 06 §6 rule 2), and one read as another namespace's constant of the name.
#[test]
fn a_constant_with_its_namespaces_in_front_is_a_case_label() {
    let source = "
VAR_GLOBAL CONSTANT
    IS_OPEN : BOOL := FALSE;
END_VAR

NAMESPACE Codes
NAMESPACE Errors
VAR_GLOBAL CONSTANT
    OK : DINT := 0;
    BLOCKED : DINT := 4;
    READY : BOOL := TRUE;
    NOTHING : DINT;
END_VAR
END_NAMESPACE
END_NAMESPACE

NAMESPACE Others
VAR_GLOBAL CONSTANT
    BLOCKED : DINT := 5;
END_VAR
END_NAMESPACE

PROGRAM Main
VAR
    code : DINT := 4;
    ready : BOOL := TRUE;
    rest : DINT;
    found : DINT;
    flag : DINT;
    nothing : DINT;
    bracketed : DINT;
    negated : DINT;
END_VAR
CASE code OF
    Codes.Errors.OK: found := 1;
    Others.BLOCKED: found := 2;
    Codes.Errors.BLOCKED: found := 3;
END_CASE;
CASE ready OF
    IS_OPEN: flag := 1;
    Codes.Errors.READY: flag := 2;
END_CASE;
CASE rest OF
    Codes.Errors.BLOCKED: nothing := 1;
    Codes.Errors.NOTHING: nothing := 2;
END_CASE;
CASE ready OF
    (IS_OPEN): bracketed := 1;
    (Codes.Errors.READY): bracketed := 2;
END_CASE;
CASE -code OF
    (Codes.Errors.NOTHING): negated := 1;
    -Codes.Errors.BLOCKED: negated := 2;
END_CASE;
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "case_labels",
        &[
            ("FOUND", 3),
            ("FLAG", 2),
            ("NOTHING", 2),
            ("BRACKETED", 2),
            ("NEGATED", 2),
        ],
    );
}
