//! A POU of a namespace runs its own statements, also when a POU of the global namespace or of
//! another namespace has its name (specification 44 §6.4, the `NAMESPACE` row: each POU of a
//! namespace is its own generated item, named `ns__pou`; IEC 61131-3 Ed.3 §6.9).

use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;

/// A function `Helper` and a function block `Counter` with a method `Answer`, in the global
/// namespace and in `A`, each answering its own numbers: 1, 1 and 10 in the global namespace, 2,
/// 2 and 20 in `A`.
const LIBRARY: &str = "
FUNCTION Helper : INT
Helper := 1;
END_FUNCTION

FUNCTION_BLOCK Counter
VAR_OUTPUT
    count : INT;
END_VAR
count := count + 1;
METHOD PUBLIC Answer : INT
Answer := 10;
END_METHOD
END_FUNCTION_BLOCK

NAMESPACE A
FUNCTION Helper : INT
Helper := 2;
END_FUNCTION

FUNCTION_BLOCK Counter
VAR_OUTPUT
    count : INT;
END_VAR
count := count + 2;
METHOD PUBLIC Answer : INT
Answer := 20;
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// `B`'s `Helper` and `Counter`, answering 3, 3 and 30, and a program that calls each of the three
/// once.
const PROGRAM: &str = "
NAMESPACE B
FUNCTION Helper : INT
Helper := 3;
END_FUNCTION

FUNCTION_BLOCK Counter
VAR_OUTPUT
    count : INT;
END_VAR
count := count + 3;
METHOD PUBLIC Answer : INT
Answer := 30;
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE

PROGRAM Main
VAR
    c : Counter;
    ca : A.Counter;
    cb : B.Counter;
    gotHelper : INT;
    gotHelperA : INT;
    gotHelperB : INT;
    gotCount : INT;
    gotCountA : INT;
    gotCountB : INT;
    gotAnswer : INT;
    gotAnswerA : INT;
    gotAnswerB : INT;
END_VAR
gotHelper := Helper();
gotHelperA := A.Helper();
gotHelperB := B.Helper();
c();
ca();
cb();
gotCount := c.count;
gotCountA := ca.count;
gotCountB := cb.count;
gotAnswer := c.Answer();
gotAnswerA := ca.Answer();
gotAnswerB := cb.Answer();
END_PROGRAM
";

/// Specification 44 §6.4: each function, block body and method runs its own statements, in one
/// file and with the namespaces in two files alike. Worked by hand for one cycle from the sources:
/// the global ones give 1, 1 and 10, `A`'s 2, 2 and 20, and `B`'s 3, 3 and 30. Catches the native
/// build taking a POU's statements by the last part of its name, the first match in the sources
/// (G441): `A`'s and `B`'s give the global ones' 1, 1 and 10.
#[test]
fn a_pou_of_a_namespace_runs_its_own_statements() {
    let one_file = format!("{LIBRARY}{PROGRAM}");
    let names = [
        "gotHelper",
        "gotHelperA",
        "gotHelperB",
        "gotCount",
        "gotCountA",
        "gotCountB",
        "gotAnswer",
        "gotAnswerA",
        "gotAnswerB",
    ];
    let numbers = [1, 2, 3, 1, 2, 3, 10, 20, 30];
    let mut expected = Vec::new();
    let mut actual = Vec::new();
    for (case, sources) in [
        ("one file", vec![one_file.as_str()]),
        ("two files", vec![LIBRARY, PROGRAM]),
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
