//! A namespace declared by a qualified name runs like one declared by nested `NAMESPACE` keywords
//! (IEC 61131-3 Ed.3 §6.9.2, Table 65: the lexically nested form, the form with a fully qualified
//! name and the mixed form all add to the same namespace, also from different files; §6.9.3: an
//! element is named from outside by all its namespaces, and from inside without them).

use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;

/// Table 65's three forms, each adding one function to `Lab.Timers.Fine`, and a global
/// `TimeResolution`, which answers 200.
const DECLARATIONS: &str = "
NAMESPACE Lab
NAMESPACE Timers
NAMESPACE Fine
FUNCTION TimeTick : INT
TimeTick := 1;
END_FUNCTION
END_NAMESPACE
END_NAMESPACE
END_NAMESPACE

NAMESPACE Lab.Timers
NAMESPACE Fine
FUNCTION TimeLimit : INT
TimeLimit := 3;
END_FUNCTION
END_NAMESPACE
END_NAMESPACE

FUNCTION TimeResolution : INT
TimeResolution := 200;
END_FUNCTION
";

/// `Lab.Timers.Fine` declared by its qualified name: `TimeResolution`, which answers 2, a block
/// `Counter` that adds 5 and answers 50, and `Sum`, which calls the namespace's three functions
/// without naming the namespace. Then a global function with its own `USING`, and a program that
/// names each from outside.
const QUALIFIED: &str = "
NAMESPACE Lab.Timers.Fine
FUNCTION TimeResolution : INT
TimeResolution := 2;
END_FUNCTION

FUNCTION_BLOCK Counter
VAR_OUTPUT
    count : INT;
END_VAR
count := count + 5;
METHOD PUBLIC Answer : INT
Answer := 50;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION Sum : INT
Sum := TimeTick() + TimeResolution() + TimeLimit();
END_FUNCTION
END_NAMESPACE

FUNCTION ViaUsing : INT
USING Lab.Timers.Fine;
VAR
    k : Counter;
END_VAR
k();
ViaUsing := k.count + TimeLimit();
END_FUNCTION

PROGRAM Main
VAR
    c : Lab.Timers.Fine.Counter;
    gotTick : INT;
    gotResolution : INT;
    gotLimit : INT;
    gotSum : INT;
    gotGlobal : INT;
    gotCount : INT;
    gotAnswer : INT;
    gotViaUsing : INT;
END_VAR
gotTick := Lab.Timers.Fine.TimeTick();
gotResolution := Lab.Timers.Fine.TimeResolution();
gotLimit := Lab.Timers.Fine.TimeLimit();
gotSum := Lab.Timers.Fine.Sum();
gotGlobal := TimeResolution();
c();
gotCount := c.count;
gotAnswer := c.Answer();
gotViaUsing := ViaUsing();
END_PROGRAM
";

/// Table 65 and §6.9.3: every element of `Lab.Timers.Fine` runs under its full name whichever
/// form declared its namespace, in one file and in two. Worked by hand for one cycle: the three
/// functions give 1, 2 and 3; `Sum`, inside the namespace, 1 + 2 + 3 = 6; the global
/// `TimeResolution` 200; the block's body 0 + 5 = 5 and its method 50; `ViaUsing` 5 + 3 = 8.
/// Catches a namespace declared by a qualified name left out of its POUs' names (G442): the
/// build refuses the calls, or a POU named like the global one takes its place.
#[test]
fn a_namespace_declared_by_a_qualified_name_runs_like_a_nested_one() {
    let one_file = format!("{DECLARATIONS}{QUALIFIED}");
    let names = [
        "gotTick",
        "gotResolution",
        "gotLimit",
        "gotSum",
        "gotGlobal",
        "gotCount",
        "gotAnswer",
        "gotViaUsing",
    ];
    let numbers = [1, 2, 3, 6, 200, 5, 50, 8];
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, sources) in [
        ("one file", vec![one_file.as_str()]),
        ("two files", vec![DECLARATIONS, QUALIFIED]),
    ] {
        let read = match TestHarness::from_sources(&sources) {
            Ok(mut harness) => {
                harness.cycle();
                names
                    .iter()
                    .map(|name| (*name, harness.get_output(name)))
                    .collect()
            }
            Err(error) => vec![("the build", Some(Value::String(error.to_string().into())))],
        };
        actual.push((case, read));
        expected.push((
            case,
            names
                .iter()
                .zip(numbers)
                .map(|(name, number)| (*name, Some(Value::Int(number))))
                .collect::<Vec<_>>(),
        ));
    }
    assert_eq!(actual, expected);
}
