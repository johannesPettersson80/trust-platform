//! A mesh sample writes the variable, member or array element that its subscription names, as a
//! variable mutation is written (specification 11, "Data sharing"): a constant keeps its value.
//!
//! The tests need the toolchain of specification 44 §4.6 at TRUST_TOOLCHAIN.

use indexmap::IndexMap;
use smol_str::SmolStr;
use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;

const SOURCE: &str = "
FUNCTION_BLOCK Tank
VAR_OUTPUT
    Level : REAL;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Speed : INT;
    Tank1 : Tank;
    Levels : ARRAY[1..3] OF INT;
END_VAR
VAR CONSTANT
    Limit : INT := 5;
END_VAR
END_PROGRAM
";

/// The values of `names` as the program holds them, read as the mesh reads a published name.
fn values(harness: &TestHarness, names: &[&str]) -> IndexMap<SmolStr, Value> {
    let names: Vec<SmolStr> = names.iter().copied().map(SmolStr::new).collect();
    harness.runtime().snapshot_globals(&names)
}

/// Specification 11, "Data sharing": a value of `subscribe` names the variable, member or array
/// element that each sample writes. Worked by hand: samples of 7 for `Main.Speed`, 2.5 for the
/// function block's member `Main.Tank1.Level` and 9 for the element `Main.Levels[2]` leave those
/// values after the next scan, and the elements beside it stay 0. Catches a sample written only
/// to a variable that the symbol table names (a global or a program instance's own variable), as
/// until 12 December 2026, when the member's and the element's samples were refused.
#[test]
fn a_sample_writes_the_variable_member_or_element_that_its_subscription_names() {
    let mut harness = TestHarness::from_source(SOURCE).expect("the program builds");
    harness.cycle();
    harness.runtime_mut().apply_mesh_updates(&IndexMap::from([
        (SmolStr::new("Main.Speed"), Value::Int(7)),
        (SmolStr::new("Main.Tank1.Level"), Value::Real(2.5)),
        (SmolStr::new("Main.Levels[2]"), Value::Int(9)),
    ]));
    harness.cycle();

    assert_eq!(
        values(
            &harness,
            &[
                "Main.Speed",
                "Main.Tank1.Level",
                "Main.Levels[1]",
                "Main.Levels[2]",
                "Main.Levels[3]"
            ]
        ),
        IndexMap::from([
            (SmolStr::new("Main.Speed"), Value::Int(7)),
            (SmolStr::new("Main.Tank1.Level"), Value::Real(2.5)),
            (SmolStr::new("Main.Levels[1]"), Value::Int(0)),
            (SmolStr::new("Main.Levels[2]"), Value::Int(9)),
            (SmolStr::new("Main.Levels[3]"), Value::Int(0)),
        ])
    );
}

/// Specification 11, "Data sharing": a sample for a constant is refused, and the constant keeps
/// its value (IEC 61131-3 §6.5.4, `CONSTANT`). Worked by hand: a sample of 9 for `Main.Limit`,
/// declared `Limit : INT := 5` in `VAR CONSTANT`, leaves 5, and the sample beside it for
/// `Main.Speed` is still written. Catches a sample that overwrites a constant, as until 12
/// December 2026, and a refusal that drops the other samples of the same update.
#[test]
fn a_sample_for_a_constant_is_refused_and_the_constant_keeps_its_value() {
    let mut harness = TestHarness::from_source(SOURCE).expect("the program builds");
    harness.cycle();
    harness.runtime_mut().apply_mesh_updates(&IndexMap::from([
        (SmolStr::new("Main.Limit"), Value::Int(9)),
        (SmolStr::new("Main.Speed"), Value::Int(7)),
    ]));
    harness.cycle();

    assert_eq!(
        values(&harness, &["Main.Limit", "Main.Speed"]),
        IndexMap::from([
            (SmolStr::new("Main.Limit"), Value::Int(5)),
            (SmolStr::new("Main.Speed"), Value::Int(7)),
        ])
    );
}
