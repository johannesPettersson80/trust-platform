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

/// `block` with the block `next` after it.
fn then(block: &str, next: &str) -> String {
    let open = block.strip_suffix(" }").expect("a block object");
    format!(r#"{open}, "next": {{ "block": {next} }} }}"#)
}

/// `variable := value`.
fn set(variable: &str, value: String) -> String {
    block(
        "variables_set",
        &format!(r#""VAR": {{ "id": "{variable}" }}"#),
        &[("VALUE", value)],
    )
}

/// A workspace of the statements `statements`, in one chain, with the variables `variables`
/// (name, type; an empty type leaves the variable to the inference).
fn workspace_of(statements: Vec<String>, variables: &[(&str, &str)]) -> String {
    let chain = statements
        .into_iter()
        .rev()
        .reduce(|next, block| then(&block, &next))
        .expect("a statement");
    let variables: Vec<String> = variables
        .iter()
        .map(|(name, ty)| {
            if ty.is_empty() {
                format!(r#"{{ "id": "{name}", "name": "{name}" }}"#)
            } else {
                format!(r#"{{ "id": "{name}", "name": "{name}", "type": "{ty}" }}"#)
            }
        })
        .collect();
    format!(
        r#"{{ "blocks": {{ "languageVersion": 0, "blocks": [{chain}] }}, "variables": [{}] }}"#,
        variables.join(", ")
    )
}

/// A workspace that sets each variable of `assignments` in order, in one chain; the variables of
/// `typed` are declared with their types and the others are left to the inference.
fn workspace(assignments: &[(&str, String)], typed: &[(&str, &str)]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for (name, _) in assignments {
        if !names.contains(name) {
            names.push(name);
        }
    }
    let variables: Vec<(&str, &str)> = names
        .into_iter()
        .map(|name| {
            let ty = typed
                .iter()
                .find(|(variable, _)| *variable == name)
                .map_or("", |(_, ty)| *ty);
            (name, ty)
        })
        .collect();
    let statements = assignments
        .iter()
        .map(|(variable, value)| set(variable, value.clone()))
        .collect();
    workspace_of(statements, &variables)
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

    fn int(&self, name: &str) -> i16 {
        match self.value(name) {
            Value::Int(value) => value,
            other => panic!("{name} is {other:?}, not an INT"),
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
/// acos 0.5 = 60°, atan 1 = 45°; π, e, φ = (1 + √5) / 2, √2 and √½ to a REAL's precision;
/// √(2.5 × 2.5) = 2.5 and 10⁻⁷ × 10⁷ = 1, from numbers with a decimal point and an exponent.
/// Catches a literal that makes a result an LREAL, which truST does not store in a REAL (the
/// companion would not compile), an exponent written without a decimal point, an angle read as
/// radians (sin 30 = -0.988), LOG10 written as LN (6.908) and an inverse left in radians
/// (asin 0.5 = 0.524).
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
            (
                "nested",
                single(
                    "ROOT",
                    block(
                        "math_arithmetic",
                        r#""OP": "MULTIPLY""#,
                        &[("A", number("2.5")), ("B", number("2.5"))],
                    ),
                ),
            ),
            (
                "tiny",
                block(
                    "math_arithmetic",
                    r#""OP": "MULTIPLY""#,
                    &[("A", number("1e-7")), ("B", number("10000000"))],
                ),
            ),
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
            ("nested", 2.5),
            ("tiny", 1.0),
        ],
    );
}

/// Worked by hand: ROUND rounds a half to the even neighbour (IEC 61131-3 Table 22), so 2.5 and
/// -2.5 become 2 and -2; ROUNDUP gives 3 for 2.5 and -2 for -2.5, ROUNDDOWN 2 and -3, and 2.0 (2.5
/// less 0.5, a REAL: Blockly saves the number 2.0 as 2, an integer) stays 2 both ways. -3 MOD 2
/// is -1, as MOD keeps the dividend's sign (Table 29), so -3 is odd and not even; 9 is divisible
/// by 3; 2.5 is not whole and 9 is; -2.5 is not positive and -3 is negative.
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
    let roundings: Vec<(&str, i16)> = [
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
    .map(|name| (name, run.int(name)))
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

/// §3.3: a rounding gives an INT, the type of the workspace's other whole numbers, which an INT,
/// a DINT and a REAL take and which mixes with a REAL in arithmetic and comparisons (IEC 61131-3
/// §6.6.1.6, `docs/IEC_DECISIONS.md` 2026-07-15). Worked by hand, with half = 2.5 and
/// setpoint = 1.5: the INT counter takes ROUND 2.5 = 2 and then 2 + ROUNDUP 2.5 = 5; 2 > 1.5; the
/// FOR loop counts 1 TO 2 and adds 1 + 2 = 3; ROUNDDOWN 2.5 × 1.5 = 3.0; the REAL and the DINT
/// take 2; and ROUND (37 × 0.1) = ROUND 3.7 = 4. Catches a DINT rounding, which the INT counter,
/// the INT FOR bound and the REAL operands refuse (the companion would not compile), and a ROUND
/// that takes 2.5 up (the counter would be 6).
#[test]
fn a_rounding_mixes_with_the_workspaces_ints_and_reals() {
    let round = |op: &str, value: String| math("math_round", "OP", op, "NUM", value);
    let change = |variable: &str, delta: String| {
        block(
            "math_change",
            &format!(r#""VAR": {{ "id": "{variable}" }}"#),
            &[("DELTA", delta)],
        )
    };
    let count_up = block(
        "controls_for",
        r#""VAR": { "id": "i" }"#,
        &[
            ("FROM", number("1")),
            ("TO", round("ROUND", get("half"))),
            ("BY", number("1")),
            ("DO", change("total", get("i"))),
        ],
    );
    let run = Run::new(&workspace_of(
        vec![
            set("half", number("2.5")),
            set("setpoint", number("1.5")),
            set("counter", number("0")),
            set("counter", round("ROUND", get("half"))),
            change("counter", round("ROUNDUP", get("half"))),
            set(
                "above",
                block(
                    "logic_compare",
                    r#""OP": "GT""#,
                    &[("A", round("ROUND", get("half"))), ("B", get("setpoint"))],
                ),
            ),
            set("total", number("0")),
            count_up,
            set(
                "scaled",
                block(
                    "math_arithmetic",
                    r#""OP": "MULTIPLY""#,
                    &[
                        ("A", round("ROUNDDOWN", get("half"))),
                        ("B", get("setpoint")),
                    ],
                ),
            ),
            set("level", round("ROUND", get("half"))),
            set("wide", round("ROUND", get("half"))),
            set("small", number("37")),
            set(
                "share",
                round(
                    "ROUND",
                    block(
                        "math_arithmetic",
                        r#""OP": "MULTIPLY""#,
                        &[("A", get("small")), ("B", number("0.1"))],
                    ),
                ),
            ),
        ],
        &[
            ("half", ""),
            ("setpoint", ""),
            ("counter", ""),
            ("above", ""),
            ("total", ""),
            ("i", ""),
            ("scaled", ""),
            ("level", "REAL"),
            ("wide", "DINT"),
            ("small", ""),
            ("share", ""),
        ],
    ));
    assert_eq!(run.errors, Vec::<RuntimeError>::new());
    assert_eq!(run.int("counter"), 5);
    assert!(run.flag("above"));
    assert_eq!(run.int("total"), 3);
    assert_reals(&run, &[("scaled", 3.0), ("level", 2.0)]);
    assert_eq!(run.dint("wide"), 2);
    assert_eq!(run.int("share"), 4);
}

/// §3.3: beside a REAL, a DINT or a UDINT goes through its `<type>_TO_REAL`, as only SINT and INT
/// widen to a REAL implicitly (IEC 61131-3 §6.6.1.6, `docs/IEC_DECISIONS.md` 2026-07-15). Worked by
/// hand, with the DINT count = 3, level = 1.5 and the UDINT unsigned = 4: 3 × 1.5 = 4.5, 3 > 1.5,
/// and 4 × 0.5 = 2.0. Catches the operands written as they are, which truST refuses (the companion
/// would not compile).
#[test]
fn a_dint_and_a_real_mix_in_arithmetic_and_comparisons() {
    let arithmetic = |a: String, b: String| {
        block(
            "math_arithmetic",
            r#""OP": "MULTIPLY""#,
            &[("A", a), ("B", b)],
        )
    };
    let run = Run::new(&workspace(
        &[
            ("count", number("3")),
            ("level", number("1.5")),
            ("unsigned", number("4")),
            ("scaled", arithmetic(get("count"), number("1.5"))),
            (
                "above",
                block(
                    "logic_compare",
                    r#""OP": "GT""#,
                    &[("A", get("count")), ("B", get("level"))],
                ),
            ),
            ("share", arithmetic(get("unsigned"), number("0.5"))),
        ],
        &[("count", "DINT"), ("unsigned", "UDINT")],
    ));
    assert_eq!(run.errors, Vec::<RuntimeError>::new());
    assert_reals(&run, &[("scaled", 4.5), ("share", 2.0)]);
    assert!(run.flag("above"));
}

/// A procedure definition with its parameters, statements and, for one with a result, its value.
fn definition(
    name: &str,
    params: &[&str],
    stack: Option<String>,
    result: Option<String>,
) -> String {
    let kind = if result.is_some() {
        "procedures_defreturn"
    } else {
        "procedures_defnoreturn"
    };
    let params: Vec<String> = params
        .iter()
        .map(|param| format!(r#"{{ "name": "{param}", "id": "{param}" }}"#))
        .collect();
    let mut inputs = Vec::new();
    if let Some(stack) = stack {
        inputs.push(format!(r#""STACK": {{ "block": {stack} }}"#));
    }
    if let Some(result) = result {
        inputs.push(format!(r#""RETURN": {{ "block": {result} }}"#));
    }
    format!(
        r#"{{ "id": "def-{name}", "type": "{kind}", "fields": {{ "NAME": "{name}" }}, "extraState": {{ "params": [{}] }}, "inputs": {{ {} }} }}"#,
        params.join(", "),
        inputs.join(", ")
    )
}

/// A call of the procedure `name`, a value when `value`.
fn procedure_call(name: &str, value: bool, arguments: Vec<String>) -> String {
    let kind = if value {
        "procedures_callreturn"
    } else {
        "procedures_callnoreturn"
    };
    let inputs: Vec<(String, String)> = arguments
        .into_iter()
        .enumerate()
        .map(|(place, argument)| (format!("ARG{place}"), argument))
        .collect();
    let inputs: Vec<(&str, String)> = inputs
        .iter()
        .map(|(name, argument)| (name.as_str(), argument.clone()))
        .collect();
    let call = block(kind, "", &inputs);
    let open = call.strip_suffix(" }").expect("a block object");
    format!(r#"{open}, "extraState": {{ "name": "{name}" }} }}"#)
}

/// A `procedures_ifreturn` that gives `value` when `condition` holds.
fn if_return(condition: String, value: String) -> String {
    block(
        "procedures_ifreturn",
        "",
        &[("CONDITION", condition), ("VALUE", value)],
    )
}

/// `(a <op> b)` of `logic_compare` or `math_arithmetic`.
fn binary(kind: &str, op: &str, a: String, b: String) -> String {
    block(kind, &format!(r#""OP": "{op}""#), &[("A", a), ("B", b)])
}

/// §3.3: procedures are methods of the function block that the program calls. Worked by hand:
/// `bump` adds `increment` = 3 to `count` at each call, so two calls make 6; `clamp` gives `low`
/// below it, `high` above it and the value between, so 5, 50 and 120 in 10 to 90 give 10, 50 and
/// 90; `factorial` calls itself, 5! = 120; `countdown` changes its parameter, so 4 + 3 + 2 + 1 =
/// 10; `half` of 5 is 5 × 0.5, the REAL 2.5; and `move`, named like a standard function the
/// conversion does not write, runs once. Catches procedures dropped, a return that does not leave
/// its method (the clamps would give their value), arguments passed in the wrong order, a
/// procedure that cannot call itself, a parameter assigned as an input (the companion would not
/// compile), and a REAL result typed INT.
#[test]
fn procedures_run_as_methods_of_the_function_block() {
    let bump = definition(
        "bump",
        &[],
        Some(block(
            "math_change",
            r#""VAR": { "id": "count" }"#,
            &[("DELTA", get("increment"))],
        )),
        None,
    );
    let clamp = definition(
        "clamp",
        &["value", "low", "high"],
        Some(then(
            &if_return(
                binary("logic_compare", "LT", get("value"), get("low")),
                get("low"),
            ),
            &if_return(
                binary("logic_compare", "GT", get("value"), get("high")),
                get("high"),
            ),
        )),
        Some(get("value")),
    );
    let factorial = definition(
        "factorial",
        &["n"],
        Some(if_return(
            binary("logic_compare", "LTE", get("n"), number("1")),
            number("1"),
        )),
        Some(binary(
            "math_arithmetic",
            "MULTIPLY",
            get("n"),
            procedure_call(
                "factorial",
                true,
                vec![binary("math_arithmetic", "MINUS", get("n"), number("1"))],
            ),
        )),
    );
    let countdown = definition(
        "countdown",
        &["n"],
        Some(block(
            "controls_whileUntil",
            r#""MODE": "WHILE""#,
            &[
                ("BOOL", binary("logic_compare", "GT", get("n"), number("0"))),
                (
                    "DO",
                    then(
                        &set(
                            "total",
                            binary("math_arithmetic", "ADD", get("total"), get("n")),
                        ),
                        &set(
                            "n",
                            binary("math_arithmetic", "MINUS", get("n"), number("1")),
                        ),
                    ),
                ),
            ],
        )),
        None,
    );
    let half = definition(
        "half",
        &["x"],
        None,
        Some(binary(
            "math_arithmetic",
            "MULTIPLY",
            get("x"),
            number("0.5"),
        )),
    );
    let moving = definition(
        "move",
        &[],
        Some(block(
            "math_change",
            r#""VAR": { "id": "moves" }"#,
            &[("DELTA", number("1"))],
        )),
        None,
    );
    let clamped = |value: &str| {
        procedure_call(
            "clamp",
            true,
            vec![number(value), number("10"), number("90")],
        )
    };
    let main = [
        set("increment", number("3")),
        set("count", number("0")),
        procedure_call("bump", false, Vec::new()),
        procedure_call("bump", false, Vec::new()),
        set("below", clamped("5")),
        set("between", clamped("50")),
        set("above", clamped("120")),
        set("five", procedure_call("factorial", true, vec![number("5")])),
        set("total", number("0")),
        procedure_call("countdown", false, vec![number("4")]),
        set("share", procedure_call("half", true, vec![number("5")])),
        set("moves", number("0")),
        procedure_call("move", false, Vec::new()),
    ]
    .into_iter()
    .rev()
    .reduce(|next, block| then(&block, &next))
    .expect("statements");
    let variables: Vec<String> = [
        "increment",
        "count",
        "value",
        "low",
        "high",
        "n",
        "below",
        "between",
        "above",
        "five",
        "total",
        "x",
        "share",
        "moves",
    ]
    .iter()
    .map(|name| format!(r#"{{ "id": "{name}", "name": "{name}" }}"#))
    .collect();
    let run = Run::new(&format!(
        r#"{{ "blocks": {{ "languageVersion": 0, "blocks": [{bump}, {clamp}, {factorial}, {countdown}, {half}, {moving}, {main}] }}, "variables": [{}] }}"#,
        variables.join(", ")
    ));
    assert_eq!(run.errors, Vec::<RuntimeError>::new());
    let values: Vec<(&str, i16)> = [
        "count", "below", "between", "above", "five", "total", "moves",
    ]
    .into_iter()
    .map(|name| (name, run.int(name)))
    .collect();
    assert_eq!(
        values,
        [
            ("count", 6),
            ("below", 10),
            ("between", 50),
            ("above", 90),
            ("five", 120),
            ("total", 10),
            ("moves", 1),
        ]
    );
    assert_reals(&run, &[("share", 2.5)]);
}

/// §3.3: `/` and `**` compute as IEC 61131-3 does (Table 29), where Blockly counts in real numbers.
/// Worked by hand, with the INTs five = 5, minus = -5 and two = 2 and the REAL half = 2.5: an
/// integer division truncates toward zero, so five / two = 2 and minus / two = -2 (Blockly: 2.5 and
/// -2.5); five / half = 2.0 is a real division; 5 / 2 of two numbers set into the REAL `fraction`
/// is 2.5, as an untyped literal takes the type it meets; two ** 3 = 8 is an INT
/// (`docs/IEC_DEVIATIONS.md` DEV-021). A division by zero faults (`DivisionByZero`, specification
/// 07), where Blockly answers Infinity, and so do a negative whole exponent (`TypeMismatch`), where
/// Blockly answers 0.5, and 32767 + 1 in an INT (`Overflow`), where Blockly answers 32768. Catches
/// a lowering that divides real numbers (2 and -2 would be 2.5 and -2.5), a floor division (-3),
/// and one that hides a fault behind a default value.
#[test]
fn division_and_power_compute_as_iec_does_where_blockly_counts_in_real_numbers() {
    let arithmetic = |op: &str, a: String, b: String| binary("math_arithmetic", op, a, b);
    let run = Run::new(&workspace(
        &[
            ("five", number("5")),
            ("minus", number("-5")),
            ("two", number("2")),
            ("half", number("2.5")),
            ("quotient", arithmetic("DIVIDE", get("five"), get("two"))),
            ("negative", arithmetic("DIVIDE", get("minus"), get("two"))),
            ("ratio", arithmetic("DIVIDE", get("five"), get("half"))),
            ("fraction", arithmetic("DIVIDE", number("5"), number("2"))),
            ("power", arithmetic("POWER", get("two"), number("3"))),
        ],
        &[("fraction", "REAL")],
    ));
    assert_eq!(run.errors, Vec::<RuntimeError>::new());
    assert_eq!(
        (run.int("quotient"), run.int("negative"), run.int("power")),
        (2, -2, 8)
    );
    assert_reals(&run, &[("ratio", 2.0), ("fraction", 2.5)]);

    let by_zero = Run::new(&workspace(
        &[
            ("five", number("5")),
            ("zero", number("0")),
            ("quotient", arithmetic("DIVIDE", get("five"), get("zero"))),
        ],
        &[],
    ));
    assert!(
        matches!(by_zero.errors.as_slice(), [RuntimeError::DivisionByZero]),
        "{:?}",
        by_zero.errors
    );
    let inverse = Run::new(&workspace(
        &[
            ("two", number("2")),
            ("minus", number("-1")),
            ("inverse", arithmetic("POWER", get("two"), get("minus"))),
        ],
        &[],
    ));
    assert!(
        matches!(inverse.errors.as_slice(), [RuntimeError::TypeMismatch]),
        "{:?}",
        inverse.errors
    );
    let overflow = Run::new(&workspace(
        &[
            ("largest", number("32767")),
            ("beyond", arithmetic("ADD", get("largest"), number("1"))),
        ],
        &[],
    ));
    assert!(
        matches!(overflow.errors.as_slice(), [RuntimeError::Overflow]),
        "{:?}",
        overflow.errors
    );
}

/// §3.3: a function outside its range faults truST where Blockly answers NaN or false: the square
/// root of -4 is outside the real numbers (`Overflow`, specification 07), and divisible by a
/// variable that holds 0 takes `MOD` by zero (`ModuloByZero`, `docs/IEC_DEVIATIONS.md` DEV-023;
/// the number 0 is a warning, tested in trust-visual). Catches a lowering that hides the fault
/// behind a default value.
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

/// §3.3: the prime test runs as the method the companion declares. Worked by hand: 2, 3, 5, the INT
/// 97, the UDINT 7919 and 2147483647 (2³¹ - 1, the largest DINT, a Mersenne prime) are prime; 0, 1,
/// 4, 9, 91 (7 × 13), 7917 (3 × 7 × 13 × 29) and 2147483646 (even) are not, and neither is -7.
/// Catches a method that calls 1 or 9 prime, a bound that overflows at the largest DINT (which
/// faults the scan), and a UDINT argument passed to the DINT input, which truST refuses.
#[test]
fn the_prime_test_runs_as_the_method_the_companion_declares() {
    // Each tested variable and the value that its prime test takes.
    let primes = [
        ("two", number("2")),
        ("three", number("3")),
        ("five", number("5")),
        ("ninety_seven", get("small")),
        ("large_prime", get("large")),
        ("largest", number("2147483647")),
    ];
    let others = [
        ("zero", number("0")),
        ("one", number("1")),
        ("four", number("4")),
        ("nine", number("9")),
        ("ninety_one", number("91")),
        ("composite", number("7917")),
        ("even", number("2147483646")),
        ("negative", number("-7")),
    ];
    let mut assignments = vec![("small", number("97")), ("large", number("7919"))];
    assignments.extend(primes.iter().chain(&others).map(|(name, value)| {
        let tested = math(
            "math_number_property",
            "PROPERTY",
            "PRIME",
            "NUMBER_TO_CHECK",
            value.clone(),
        );
        (*name, tested)
    }));
    let run = Run::new(&workspace(
        &assignments,
        &[("small", "INT"), ("large", "UDINT")],
    ));
    assert_eq!(run.errors, Vec::<RuntimeError>::new());
    let wrong: Vec<&str> = primes
        .iter()
        .filter(|(name, _)| !run.flag(name))
        .chain(others.iter().filter(|(name, _)| run.flag(name)))
        .map(|(name, _)| *name)
        .collect();
    assert!(wrong.is_empty(), "wrongly tested: {wrong:?}");
}
