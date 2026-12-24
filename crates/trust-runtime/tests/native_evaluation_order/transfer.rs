//! What a call gives to the instance it calls and takes back from it (specification 06 §3.1;
//! specification 10 §7.5): the inputs are set once every actual is evaluated, and the outputs are
//! all taken before the first of their variables is written.

use trust_hir::Dialect;
use trust_runtime::native::{load, Device, NoHooks, Target};
use trust_runtime::value::{Duration, Value};

use super::{assert_after_one_scan, image_of};

/// Under the CODESYS profile a value given to a `REF_TO` input goes to the variable that the input
/// names (docs/IEC_DEVIATIONS.md DEV-031), also when a later actual runs code: `result` takes 7.
/// Catches the value written through a temporary that names nothing, which stops the program with
/// `NullReference`.
#[test]
fn a_value_for_a_reference_input_reaches_the_variable_that_the_input_names() {
    let source = "
FUNCTION Zero : DINT
Zero := 0;
END_FUNCTION

FUNCTION_BLOCK Gate
VAR_INPUT r : REF_TO DINT; n : DINT; END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR g : Gate; result : DINT := 1; END_VAR
g.r := REF(result);
g(r := 7, n := Zero());
END_PROGRAM
";
    assert_after_one_scan(source, "through", Dialect::Codesys, &[("RESULT", 7)]);
}

/// The outputs of a program called by its name under the CODESYS profile are taken before any
/// variable is written, so a variable that is itself an output of the program changes none of them:
/// `second` is 7 though `first`, 3, is written to it, and `data[0]` is 5 though `count`, 4, is
/// written to it, by its name and through a pointer. Catches 3 and 4, the values written first.
#[test]
fn an_output_that_takes_another_output_changes_no_later_copy() {
    let source = "
PROGRAM Give
VAR_OUTPUT
    first : DINT;
    second : DINT;
    count : DINT;
    data : ARRAY[0..1] OF DINT;
END_VAR
first := 3;
second := 7;
count := 4;
data[0] := 5;
data[1] := 6;
END_PROGRAM

PROGRAM Main
VAR
    result : DINT;
    named : ARRAY[0..1] OF DINT;
    pointed : ARRAY[0..1] OF DINT;
    p : POINTER TO DINT;
    byName : DINT;
    byPointer : DINT;
END_VAR
Give(second => result, first => Give.second);
Give(data => named, count => Give.data[0]);
byName := named[0];
p := ADR(Give.data[0]);
Give(data => pointed, count => p^);
byPointer := pointed[0];
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "taken",
        Dialect::Codesys,
        &[("RESULT", 7), ("BYNAME", 5), ("BYPOINTER", 5)],
    );
}

/// An output whose value does not fit its variable stops the call before any variable is written:
/// `second` is 7 and `n` holds 0 to 5, so `result` stays 9. Catches 3, `first` written before the
/// value of `second` was checked.
#[test]
fn an_output_that_does_not_fit_leaves_every_variable_as_it_was() {
    let source = "
TYPE Small : DINT (0..5); END_TYPE

FUNCTION_BLOCK Give
VAR_OUTPUT first : DINT; second : DINT; END_VAR
first := 3;
second := 7;
END_FUNCTION_BLOCK

PROGRAM Main
VAR g : Give; result : DINT := 9; n : Small; END_VAR
g(second => n, first => result);
END_PROGRAM
";
    for hooks in [true, false] {
        let image = image_of(source, "whole", Dialect::Iec, hooks).expect("the program builds");
        let device = Device {
            target: Target::this_cpu().expect("a computer target"),
            program_memory: 1 << 20,
            task_stack: 1 << 20,
            max_statements: 10_000,
            trusted_keys: &[],
            components: &trust_runtime_core::components::Component::ALL,
            wall_clock: true,
        };
        let image: &'static [u8] = Box::leak(image.into_boxed_slice());
        let mut program = load(image, &device).expect("the image loads");
        program.cold_start(Duration::ZERO).expect("the cold start");
        let fault = program
            .scan(Duration::from_millis(10), &mut NoHooks)
            .expect_err("7 does not fit 0..5");
        assert!(
            format!("{fault:?}").contains("Subrange"),
            "hooks {hooks}: {fault:?}"
        );
        assert_eq!(
            program.value("MAIN.RESULT"),
            Some(Value::DInt(9)),
            "hooks {hooks}"
        );
    }
}

/// `EN` reads `TRUE` in the body of a call it enables (specification 44 §6.6), though a later
/// actual's call clears the instance's `EN`. Catches 0, the cleared `EN`.
#[test]
fn an_enabled_body_reads_en_as_true() {
    let source = "
FUNCTION Clear : DINT
VAR_IN_OUT b : BOOL; END_VAR
b := FALSE;
Clear := 0;
END_FUNCTION

FUNCTION_BLOCK Gate
VAR_INPUT EN : BOOL := TRUE; n : DINT; END_VAR
VAR_OUTPUT y : DINT; END_VAR
IF EN THEN y := 1; END_IF;
END_FUNCTION_BLOCK

PROGRAM Main
VAR g : Gate; result : DINT; END_VAR
g(EN := TRUE, n := Clear(g.EN), y => result);
END_PROGRAM
";
    assert_after_one_scan(source, "enabled", Dialect::Iec, &[("RESULT", 1)]);
}

/// An output cannot go to a property: its value would reach the result of the `GET`, and the `SET`
/// would not run. The build names the assignment to write instead, with the property in
/// parentheses and at an `ARRAY[*]` output too. Catches a program that builds and loses the value.
#[test]
fn an_output_connected_to_a_property_is_refused() {
    let program = |statement: &str| {
        format!(
            "
TYPE Row : ARRAY[0..1] OF DINT; END_TYPE

FUNCTION Give : DINT
VAR_OUTPUT values : ARRAY[*] OF DINT; END_VAR
values[0] := 7;
Give := 1;
END_FUNCTION

FUNCTION_BLOCK Holder
VAR_OUTPUT y : Row; END_VAR
VAR kept : Row; END_VAR
PUBLIC PROPERTY Data : Row
GET
Data := kept;
END_GET
SET
kept := Data;
END_SET
END_PROPERTY
y[0] := 5;
END_FUNCTION_BLOCK

PROGRAM Main
VAR h : Holder; n : DINT; END_VAR
{statement}
END_PROGRAM
"
        )
    };
    for statement in [
        "h(y => h.Data);",
        "h(y => (h.Data));",
        "n := Give(values => h.Data);",
    ] {
        let refusal = image_of(&program(statement), "property", Dialect::Iec, false)
            .expect_err(statement)
            .to_string();
        assert!(
            refusal.contains("connected to a property"),
            "{statement}: {refusal}"
        );
    }
}

/// A function's result that holds an instance reaches a block's input and a function's whole, a
/// standard block's state included: the counter in it stands at 1, and the edge has been seen.
/// Catches the two forms refused by the build, and a standard block's state left out.
#[test]
fn a_result_that_holds_an_instance_is_given_whole() {
    let source = "
FUNCTION_BLOCK Counter
VAR_OUTPUT n : DINT; END_VAR
n := n + 1;
END_FUNCTION_BLOCK

TYPE
    Pack : STRUCT f : Counter; END_STRUCT;
    Edges : STRUCT edge : R_TRIG; END_STRUCT;
END_TYPE

FUNCTION Echo : Pack
VAR_INPUT v : Pack; END_VAR
Echo := v;
END_FUNCTION

FUNCTION EchoEdges : Edges
VAR_INPUT v : Edges; END_VAR
EchoEdges := v;
END_FUNCTION

FUNCTION HasSeen : DINT
VAR_INPUT v : Edges; END_VAR
IF v.edge.Q THEN HasSeen := 1; ELSE HasSeen := 2; END_IF;
END_FUNCTION

FUNCTION_BLOCK Holder
VAR_INPUT v : Pack; END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR a : Pack; e : Edges; h : Holder; counted : DINT; seen : DINT; END_VAR
a.f();
h(v := Echo(a));
counted := h.v.f.n;
e.edge(CLK := TRUE);
seen := HasSeen(EchoEdges(e));
END_PROGRAM
";
    assert_after_one_scan(source, "held", Dialect::Iec, &[("COUNTED", 1), ("SEEN", 1)]);
}
