//! The Blockly companion executed (specification 17 §3.3): a workspace's companion and runtime
//! entry, as `trust-lsp.visualCompanion` answers them, compiled and scanned on the runtime. The
//! math blocks lower to the functions of IEC 61131-3 Table 28 with conversions whose types only
//! the compiler checks, so these tests compile what the editor writes and read what one scan
//! computes. Every expected value is worked out by hand from §3.3 and IEC 61131-3; a value of a
//! transcendental function is compared within 0.0001, the precision of a REAL there, as the
//! platforms' libraries round its last digit apart.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::sync::atomic::{AtomicUsize, Ordering};

use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration, Value};

/// A block of `kind` with its fields and the blocks plugged into its inputs, under an id of its own.
fn block(kind: &str, fields: &str, inputs: &[(&str, String)]) -> String {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let inputs: Vec<String> = inputs
        .iter()
        .map(|(name, value)| format!(r#""{name}": {{ "block": {value} }}"#))
        .collect();
    format!(
        r#"{{ "id": "b{id}", "type": "{kind}", "fields": {{ {fields} }}, "inputs": {{ {} }} }}"#,
        inputs.join(", ")
    )
}

fn number(value: &str) -> String {
    block("math_number", &format!(r#""NUM": {value}"#), &[])
}

fn get(variable: &str) -> String {
    block(
        "variables_get",
        &format!(r#""VAR": {{ "id": "{variable}" }}"#),
        &[],
    )
}

/// A math block whose dropdown `field` reads `choice`, with `value` in its input `input`.
fn math(kind: &str, field: &str, choice: &str, input: &str, value: String) -> String {
    block(
        kind,
        &format!(r#""{field}": "{choice}""#),
        &[(input, value)],
    )
}

/// A workspace that sets each variable of `assignments` in order, in one chain; the variables of
/// `typed` are declared with their types and the others are left to the inference.
fn workspace(assignments: &[(&str, String)], typed: &[(&str, &str)]) -> String {
    let mut chain = String::new();
    for (index, (variable, value)) in assignments.iter().enumerate().rev() {
        let next = if chain.is_empty() {
            String::new()
        } else {
            format!(r#", "next": {{ "block": {chain} }}"#)
        };
        chain = format!(
            r#"{{ "id": "set-{index}", "type": "variables_set", "fields": {{ "VAR": {{ "id": "{variable}" }} }}, "inputs": {{ "VALUE": {{ "block": {value} }} }}{next} }}"#
        );
    }
    let mut names: Vec<&str> = Vec::new();
    for (name, _) in assignments {
        if !names.contains(name) {
            names.push(name);
        }
    }
    let variables: Vec<String> = names
        .into_iter()
        .map(
            |name| match typed.iter().find(|(variable, _)| *variable == name) {
                Some((_, ty)) => {
                    format!(r#"{{ "id": "{name}", "name": "{name}", "type": "{ty}" }}"#)
                }
                None => format!(r#"{{ "id": "{name}", "name": "{name}" }}"#),
            },
        )
        .collect();
    format!(
        r#"{{ "blocks": {{ "languageVersion": 0, "blocks": [{chain}] }}, "variables": [{}] }}"#,
        variables.join(", ")
    )
}

/// A workspace's companion and runtime entry, compiled, after one activation of the entry's task.
struct Run {
    harness: TestHarness,
    errors: Vec<RuntimeError>,
}

impl Run {
    fn new(workspace: &str) -> Self {
        let files = trust_visual::companion::companion("math.blockly.json", workspace)
            .unwrap_or_else(|error| panic!("a companion: {error:?}"));
        assert_eq!(
            files.warnings,
            Vec::<String>::new(),
            "{}",
            files.companion_text
        );
        let mut harness = TestHarness::from_sources(&[
            files.companion_text.as_str(),
            files.runtime_entry_text.as_str(),
        ])
        .unwrap_or_else(|error| {
            panic!(
                "the companion compiles: {error}\n{}\n{}",
                files.companion_text, files.runtime_entry_text
            )
        });
        harness.advance_time(Duration::from_millis(20));
        let errors = harness.cycle().errors;
        Self { harness, errors }
    }

    fn value(&self, name: &str) -> Value {
        let path = format!("fb_math.{name}");
        self.harness
            .try_get_output(&path)
            .unwrap_or_else(|error| panic!("{path}: {error:?}"))
    }

    fn real(&self, name: &str) -> f32 {
        match self.value(name) {
            Value::Real(value) => value,
            other => panic!("{name} is {other:?}, not a REAL"),
        }
    }

    fn dint(&self, name: &str) -> i32 {
        match self.value(name) {
            Value::DInt(value) => value,
            other => panic!("{name} is {other:?}, not a DINT"),
        }
    }

    fn flag(&self, name: &str) -> bool {
        match self.value(name) {
            Value::Bool(value) => value,
            other => panic!("{name} is {other:?}, not a BOOL"),
        }
    }
}

/// Each of `expected` (a variable and its value) against the run, within 0.0001.
fn assert_reals(run: &Run, expected: &[(&str, f32)]) {
    let wrong: Vec<String> = expected
        .iter()
        .filter(|(name, value)| (run.real(name) - value).abs() > 0.0001)
        .map(|(name, value)| format!("{name} = {} (not {value})", run.real(name)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Worked by hand: √16 = 4 and √9 = 3; |-2.5| = 2.5 and -(2.5) = -2.5; ln 1 = 0, log₁₀ 1000 = 3,
/// e⁰ = 1 and 10³ = 1000; sin 30° = 0.5, cos 60° = 0.5, tan 45° = 1, and back asin 0.5 = 30°,
/// acos 0.5 = 60°, atan 1 = 45°; π, e, φ = (1 + √5) / 2, √2 and √½ to a REAL's precision. Catches a literal that
/// makes a result an LREAL, which truST does not store in a REAL (the companion would not compile),
/// an angle read as radians (sin 30 = -0.988), LOG10 written as LN (6.908) and an inverse left in
/// radians (asin 0.5 = 0.524).
#[test]
fn the_math_functions_compute_what_blockly_shows() {
    let single = |op: &str, value: String| math("math_single", "OP", op, "NUM", value);
    let trig = |op: &str, value: String| math("math_trig", "OP", op, "NUM", value);
    let constant = |name: &str| block("math_constant", &format!(r#""CONSTANT": "{name}""#), &[]);
    let run = Run::new(&workspace(
        &[
            ("count", number("9")),
            ("half", number("2.5")),
            ("root", single("ROOT", number("16"))),
            ("root_of_count", single("ROOT", get("count"))),
            ("absolute", single("ABS", number("-2.5"))),
            ("negated", single("NEG", get("half"))),
            ("natural", single("LN", number("1"))),
            ("decimal", single("LOG10", number("1000"))),
            ("growth", single("EXP", number("0"))),
            ("power", single("POW10", number("3"))),
            ("sine", trig("SIN", number("30"))),
            ("cosine", trig("COS", number("60"))),
            ("tangent", trig("TAN", number("45"))),
            ("arc_sine", trig("ASIN", number("0.5"))),
            ("arc_cosine", trig("ACOS", number("0.5"))),
            ("arc_tangent", trig("ATAN", number("1"))),
            ("pi", constant("PI")),
            ("e", constant("E")),
            ("phi", constant("GOLDEN_RATIO")),
            ("root_two", constant("SQRT2")),
            ("root_half", constant("SQRT1_2")),
        ],
        &[("count", "DINT")],
    ));
    assert_eq!(run.errors, Vec::<RuntimeError>::new());
    assert_reals(
        &run,
        &[
            ("root", 4.0),
            ("root_of_count", 3.0),
            ("absolute", 2.5),
            ("negated", -2.5),
            ("natural", 0.0),
            ("decimal", 3.0),
            ("growth", 1.0),
            ("power", 1000.0),
            ("sine", 0.5),
            ("cosine", 0.5),
            ("tangent", 1.0),
            ("arc_sine", 30.0),
            ("arc_cosine", 60.0),
            ("arc_tangent", 45.0),
            ("pi", std::f32::consts::PI),
            ("e", std::f32::consts::E),
            ("phi", (1.0 + 5.0_f32.sqrt()) / 2.0),
            ("root_two", std::f32::consts::SQRT_2),
            ("root_half", std::f32::consts::FRAC_1_SQRT_2),
        ],
    );
}

/// Worked by hand: ROUND rounds a half to the even neighbour (IEC 61131-3 Table 22), so 2.5 and
/// -2.5 become 2 and -2; ROUNDUP gives 3 for 2.5 and -2 for -2.5, ROUNDDOWN 2 and -3, and 2.0 (2.5
/// less 0.5, a REAL: Blockly saves the number 2.0 as 2, an integer) stays 2 both ways. -3 MOD 2 is -1, as MOD keeps the dividend's sign (Table 29), so -3 is odd and not
/// even; 9 is divisible by 3; 2.5 is not whole and 9 is; -2.5 is not positive and -3 is negative.
/// Catches a rounding up or down that counts from the half-to-even neighbour without correcting it
/// (ROUNDUP of 2.5 would be 2), one that rounds -2.5 toward zero (ROUNDDOWN would be -2), and ODD
/// written as `MOD 2 = 1` (FALSE for -3).
#[test]
fn the_roundings_and_number_tests_compute_what_blockly_shows() {
    let round = |op: &str, value: String| math("math_round", "OP", op, "NUM", value);
    let property = |name: &str, value: String| {
        math(
            "math_number_property",
            "PROPERTY",
            name,
            "NUMBER_TO_CHECK",
            value,
        )
    };
    let divisible = block(
        "math_number_property",
        r#""PROPERTY": "DIVISIBLE_BY""#,
        &[("NUMBER_TO_CHECK", get("count")), ("DIVISOR", number("3"))],
    );
    let run = Run::new(&workspace(
        &[
            ("count", number("9")),
            ("odd_count", number("-3")),
            ("half", number("2.5")),
            ("minus_half", number("-2.5")),
            (
                "two",
                block(
                    "math_arithmetic",
                    r#""OP": "MINUS""#,
                    &[("A", get("half")), ("B", number("0.5"))],
                ),
            ),
            ("nearest", round("ROUND", get("half"))),
            ("nearest_minus", round("ROUND", get("minus_half"))),
            ("up", round("ROUNDUP", get("half"))),
            ("up_minus", round("ROUNDUP", get("minus_half"))),
            ("up_two", round("ROUNDUP", get("two"))),
            ("down", round("ROUNDDOWN", get("half"))),
            ("down_minus", round("ROUNDDOWN", get("minus_half"))),
            ("down_two", round("ROUNDDOWN", get("two"))),
            ("is_even", property("EVEN", get("odd_count"))),
            ("is_odd", property("ODD", get("odd_count"))),
            ("is_third", divisible),
            ("is_whole", property("WHOLE", get("half"))),
            ("is_whole_count", property("WHOLE", get("count"))),
            ("is_positive", property("POSITIVE", get("minus_half"))),
            ("is_negative", property("NEGATIVE", get("odd_count"))),
        ],
        &[("count", "DINT")],
    ));
    assert_eq!(run.errors, Vec::<RuntimeError>::new());
    let roundings: Vec<(&str, i32)> = [
        "nearest",
        "nearest_minus",
        "up",
        "up_minus",
        "up_two",
        "down",
        "down_minus",
        "down_two",
    ]
    .into_iter()
    .map(|name| (name, run.dint(name)))
    .collect();
    assert_eq!(
        roundings,
        [
            ("nearest", 2),
            ("nearest_minus", -2),
            ("up", 3),
            ("up_minus", -2),
            ("up_two", 2),
            ("down", 2),
            ("down_minus", -3),
            ("down_two", 2),
        ]
    );
    let tests: Vec<(&str, bool)> = [
        "is_even",
        "is_odd",
        "is_third",
        "is_whole",
        "is_whole_count",
        "is_positive",
        "is_negative",
    ]
    .into_iter()
    .map(|name| (name, run.flag(name)))
    .collect();
    assert_eq!(
        tests,
        [
            ("is_even", false),
            ("is_odd", true),
            ("is_third", true),
            ("is_whole", false),
            ("is_whole_count", true),
            ("is_positive", false),
            ("is_negative", true),
        ]
    );
}

/// §3.3: a function outside its range faults truST where Blockly answers NaN or false: the square
/// root of -4 is outside the real numbers (`Overflow`, specification 07), and divisible by 0 takes
/// `MOD` by zero (`ModuloByZero`, Table 29). Catches a lowering that hides the fault behind a
/// default value.
#[test]
fn a_math_block_outside_its_range_faults_the_scan() {
    let root = Run::new(&workspace(
        &[(
            "root",
            math("math_single", "OP", "ROOT", "NUM", number("-4")),
        )],
        &[],
    ));
    assert!(
        matches!(root.errors.as_slice(), [RuntimeError::Overflow]),
        "{:?}",
        root.errors
    );
    let by_zero = block(
        "math_number_property",
        r#""PROPERTY": "DIVISIBLE_BY""#,
        &[("NUMBER_TO_CHECK", get("seven")), ("DIVISOR", get("zero"))],
    );
    let modulo = Run::new(&workspace(
        &[
            ("seven", number("7")),
            ("zero", number("0")),
            ("divisible", by_zero),
        ],
        &[],
    ));
    assert!(
        matches!(modulo.errors.as_slice(), [RuntimeError::ModuloByZero]),
        "{:?}",
        modulo.errors
    );
}
