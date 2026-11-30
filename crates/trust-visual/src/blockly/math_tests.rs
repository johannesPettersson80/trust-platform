//! The math blocks of specification 17 §3.3: `math_single`, `math_trig`, `math_constant`,
//! `math_round` and `math_number_property`, and the types they give a variable. Every expected
//! text is worked out by hand from that section.

use super::lowering_tests::{block, generated, get, number, set, then, workspace};

/// The blocks `blocks` joined into one chain, in order.
fn chain(blocks: Vec<String>) -> String {
    blocks
        .into_iter()
        .rev()
        .reduce(|next, block| then(&block, &next))
        .expect("at least one block")
}

/// A math block of `kind` whose dropdown `field` reads `choice`, with the value `value` in its
/// input `input`.
fn function(id: &str, kind: &str, field: &str, choice: &str, input: &str, value: String) -> String {
    block(
        id,
        kind,
        &format!(r#""{field}": "{choice}""#),
        &[(input, value)],
    )
}

/// The function block's body after its variables: the statements, one per line.
fn statements(body: &str) -> &str {
    body.split_once("(* Generated from Blockly *)\n\n")
        .expect("the generated statements")
        .1
}

/// The variables the function block declares, `name : TYPE` each.
fn declarations(body: &str) -> Vec<&str> {
    body.split_once("VAR\n")
        .and_then(|(_, rest)| rest.split_once("END_VAR"))
        .expect("the variables")
        .0
        .lines()
        .map(|line| line.trim().trim_end_matches(';'))
        .collect()
}

#[test]
fn math_single_gives_each_function_a_real_argument() {
    // §3.3: SQRT, LN, LOG and EXP take ANY_REAL (IEC 61131-3 Table 28), so a number is a REAL
    // literal and an integer variable goes through its `<type>_TO_REAL`; ABS and the negation keep
    // their argument and its type, and 10ˣ is EXPT with the base REAL#10.0. Catches an INT passed
    // where truST wants a REAL, an untyped literal that makes the result an LREAL, which truST
    // does not store in a REAL, LOG10 written as IEC's natural LN, and a negation of a negative
    // number written as `--5`.
    let single =
        |id: &str, op: &str, value: String| function(id, "math_single", "OP", op, "NUM", value);
    let program = chain(vec![
        set("s1", "root", single("f1", "ROOT", number("n1", "16"))),
        set("s2", "absolute", single("f2", "ABS", get("g2", "count"))),
        set("s3", "negated", single("f3", "NEG", number("n3", "-5"))),
        set("s4", "opposite", single("f4", "NEG", get("g4", "level"))),
        set("s5", "natural", single("f5", "LN", get("g5", "count"))),
        set("s6", "decimal", single("f6", "LOG10", get("g6", "level"))),
        set("s7", "growth", single("f7", "EXP", number("n7", "2.5"))),
        set("s8", "power", single("f8", "POW10", number("n8", "3"))),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("count", "DINT"),
            ("level", "REAL"),
            ("root", ""),
            ("absolute", ""),
            ("negated", ""),
            ("opposite", ""),
            ("natural", ""),
            ("decimal", ""),
            ("growth", ""),
            ("power", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "root := SQRT(REAL#16.0);\n\
         absolute := ABS(count);\n\
         negated := (-(-5));\n\
         opposite := (-level);\n\
         natural := LN(DINT_TO_REAL(count));\n\
         decimal := LOG(level);\n\
         growth := EXP(REAL#2.5);\n\
         power := EXPT(REAL#10.0, 3);"
    );
    assert_eq!(
        declarations(&body),
        [
            "count : DINT",
            "level : REAL",
            "root : REAL",
            "absolute : DINT",
            "negated : INT",
            "opposite : REAL",
            "natural : REAL",
            "decimal : REAL",
            "growth : REAL",
            "power : REAL",
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn math_trig_counts_degrees_as_blockly_does() {
    // §3.3: Blockly's trigonometry counts degrees and IEC's radians, so SIN, COS and TAN take the
    // angle times π/180, and ASIN, ACOS and ATAN give theirs times 180/π. Catches an angle passed
    // in degrees (SIN of 30 would read 30 radians), an inverse left in radians, and an INT angle
    // passed unconverted, and a literal angle that makes the result an LREAL.
    let trig =
        |id: &str, op: &str, value: String| function(id, "math_trig", "OP", op, "NUM", value);
    let program = chain(vec![
        set("s1", "sine", trig("f1", "SIN", number("n1", "30"))),
        set("s2", "cosine", trig("f2", "COS", get("g2", "angle"))),
        set("s3", "tangent", trig("f3", "TAN", get("g3", "level"))),
        set("s4", "arc_sine", trig("f4", "ASIN", number("n4", "0.5"))),
        set("s5", "arc_cosine", trig("f5", "ACOS", get("g5", "level"))),
        set("s6", "arc_tangent", trig("f6", "ATAN", number("n6", "1"))),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("angle", "INT"),
            ("level", "REAL"),
            ("sine", ""),
            ("cosine", ""),
            ("tangent", ""),
            ("arc_sine", ""),
            ("arc_cosine", ""),
            ("arc_tangent", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "sine := SIN((REAL#30.0 * 0.0174532925199433));\n\
         cosine := COS((INT_TO_REAL(angle) * 0.0174532925199433));\n\
         tangent := TAN((level * 0.0174532925199433));\n\
         arc_sine := (ASIN(REAL#0.5) * 57.2957795130823);\n\
         arc_cosine := (ACOS(level) * 57.2957795130823);\n\
         arc_tangent := (ATAN(REAL#1.0) * 57.2957795130823);"
    );
    assert_eq!(
        declarations(&body)[2..],
        [
            "sine : REAL",
            "cosine : REAL",
            "tangent : REAL",
            "arc_sine : REAL",
            "arc_cosine : REAL",
            "arc_tangent : REAL",
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn math_constant_writes_real_literals_and_infinity_is_a_warning() {
    // §3.3: π, e, φ, √2 and √½ as REAL literals to 15 significant digits, more than a REAL or an
    // LREAL holds (π = 3.141592653589793…, e = 2.718281828459045…, φ = 1.618033988749894…,
    // √2 = 1.414213562373095…, √½ = 0.707106781186547…, each rounded at its 15th digit); infinity
    // has no Structured Text literal. Catches a wrong or swapped constant, an untyped literal that
    // is an LREAL inside a function, and an infinity written as some large number.
    let constant = |id: &str, name: &str| {
        block(
            id,
            "math_constant",
            &format!(r#""CONSTANT": "{name}""#),
            &[],
        )
    };
    let program = chain(vec![
        set("s1", "pi", constant("c1", "PI")),
        set("s2", "e", constant("c2", "E")),
        set("s3", "phi", constant("c3", "GOLDEN_RATIO")),
        set("s4", "root_two", constant("c4", "SQRT2")),
        set("s5", "root_half", constant("c5", "SQRT1_2")),
        set("s6", "endless", constant("c6", "INFINITY")),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("pi", ""),
            ("e", ""),
            ("phi", ""),
            ("root_two", ""),
            ("root_half", ""),
            ("endless", "REAL"),
        ],
    ));
    assert_eq!(
        statements(&body),
        "pi := REAL#3.14159265358979;\n\
         e := REAL#2.71828182845905;\n\
         phi := REAL#1.61803398874989;\n\
         root_two := REAL#1.4142135623731;\n\
         root_half := REAL#0.707106781186548;\n\
         endless := (* Infinity has no Structured Text literal *);"
    );
    assert_eq!(
        declarations(&body)[..5],
        [
            "pi : REAL",
            "e : REAL",
            "phi : REAL",
            "root_two : REAL",
            "root_half : REAL"
        ]
    );
    assert_eq!(warnings, ["Infinity has no Structured Text literal: c6"]);
}

#[test]
fn math_round_gives_a_dint_and_keeps_an_integer() {
    // §3.3: ROUND is REAL_TO_DINT, which rounds a half to the even neighbour (IEC 61131-3
    // Table 22); ROUNDUP and ROUNDDOWN count from it and add or take 1 when it is below or above
    // the number. A value of an integer type stays as it is. Catches ROUNDUP written as
    // REAL_TO_DINT(x + 0.5), which rounds 1.0 up to 2 after the half-to-even rounding of 1.5, a
    // rounding through TRUNC_DINT, which truST's native code does not compile yet
    // (specification 44 NX-09), and a rounding of an INT that converts it as though it were a
    // REAL. The values it computes are tested in trust-lsp (`visual_blockly_run_tests.rs`).
    let round =
        |id: &str, op: &str, value: String| function(id, "math_round", "OP", op, "NUM", value);
    let program = chain(vec![
        set("s1", "nearest", round("f1", "ROUND", get("g1", "level"))),
        set("s2", "up", round("f2", "ROUNDUP", get("g2", "level"))),
        set("s3", "down", round("f3", "ROUNDDOWN", get("g3", "level"))),
        set("s4", "same", round("f4", "ROUND", get("g4", "count"))),
        set("s5", "half_up", round("f5", "ROUNDUP", number("n5", "2.5"))),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("level", "REAL"),
            ("count", "INT"),
            ("nearest", ""),
            ("up", ""),
            ("down", ""),
            ("same", ""),
            ("half_up", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "nearest := REAL_TO_DINT(level);\n\
         up := (REAL_TO_DINT(level) + BOOL_TO_DINT((DINT_TO_REAL(REAL_TO_DINT(level)) < level)));\n\
         down := (REAL_TO_DINT(level) - BOOL_TO_DINT((DINT_TO_REAL(REAL_TO_DINT(level)) > level)));\n\
         same := count;\n\
         half_up := (REAL_TO_DINT(2.5) + BOOL_TO_DINT((DINT_TO_REAL(REAL_TO_DINT(2.5)) < 2.5)));"
    );
    assert_eq!(
        declarations(&body)[2..],
        [
            "nearest : DINT",
            "up : DINT",
            "down : DINT",
            "same : INT",
            "half_up : DINT"
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn math_number_property_tests_integers_with_mod() {
    // §3.3: EVEN, ODD and DIVISIBLE_BY through MOD, which takes integers (IEC 61131-3 Table 29);
    // POSITIVE and NEGATIVE compare with 0, with 0.0 for a REAL; WHOLE is TRUE for an integer and
    // compares a REAL with its nearest whole number. Catches ODD written as `MOD 2 = 1`, which is
    // FALSE for -3 because MOD keeps the sign of the dividend, and a divisor read from the wrong
    // input.
    let property = |id: &str, name: &str, value: String| {
        function(
            id,
            "math_number_property",
            "PROPERTY",
            name,
            "NUMBER_TO_CHECK",
            value,
        )
    };
    let divisible = block(
        "f7",
        "math_number_property",
        r#""PROPERTY": "DIVISIBLE_BY""#,
        &[
            ("NUMBER_TO_CHECK", get("g7", "count")),
            ("DIVISOR", number("n7", "4")),
        ],
    );
    let program = chain(vec![
        set("s1", "even", property("f1", "EVEN", get("g1", "count"))),
        set("s2", "odd", property("f2", "ODD", get("g2", "count"))),
        set(
            "s3",
            "positive",
            property("f3", "POSITIVE", get("g3", "level")),
        ),
        set(
            "s4",
            "negative",
            property("f4", "NEGATIVE", get("g4", "count")),
        ),
        set("s5", "whole", property("f5", "WHOLE", get("g5", "level"))),
        set(
            "s6",
            "whole_count",
            property("f6", "WHOLE", get("g6", "count")),
        ),
        set("s7", "fourth", divisible),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("count", "INT"),
            ("level", "REAL"),
            ("even", ""),
            ("odd", ""),
            ("positive", ""),
            ("negative", ""),
            ("whole", ""),
            ("whole_count", ""),
            ("fourth", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "even := ((count MOD 2) = 0);\n\
         odd := ((count MOD 2) <> 0);\n\
         positive := (level > 0.0);\n\
         negative := (count < 0);\n\
         whole := (DINT_TO_REAL(REAL_TO_DINT(level)) = level);\n\
         whole_count := TRUE;\n\
         fourth := ((count MOD 4) = 0);"
    );
    assert!(
        declarations(&body)[2..]
            .iter()
            .all(|line| line.ends_with(" : BOOL")),
        "{body}"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_number_property_that_structured_text_cannot_test_is_a_warning() {
    // §3.3: MOD takes integers, so EVEN, ODD and DIVISIBLE_BY of a REAL become a comment and a
    // warning, and so does PRIME, which has no Structured Text expression. Catches a REAL passed
    // to MOD, which truST refuses, and a prime test dropped without a word.
    let property = |id: &str, name: &str, value: String| {
        function(
            id,
            "math_number_property",
            "PROPERTY",
            name,
            "NUMBER_TO_CHECK",
            value,
        )
    };
    let divisible = block(
        "f3",
        "math_number_property",
        r#""PROPERTY": "DIVISIBLE_BY""#,
        &[
            ("NUMBER_TO_CHECK", get("g3", "count")),
            ("DIVISOR", number("n3", "2.5")),
        ],
    );
    let program = chain(vec![
        set("s1", "even", property("f1", "EVEN", get("g1", "level"))),
        set("s2", "prime", property("f2", "PRIME", get("g2", "count"))),
        set("s3", "fifth", divisible),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("count", "INT"),
            ("level", "REAL"),
            ("even", ""),
            ("prime", ""),
            ("fifth", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "even := (* The even and odd tests take an integer *);\n\
         prime := (* The prime test has no Structured Text expression *);\n\
         fifth := (* The divisible-by test takes integers *);"
    );
    assert_eq!(
        warnings,
        [
            "The even and odd tests take an integer: f1",
            "The prime test has no Structured Text expression: f2",
            "The divisible-by test takes integers: f3",
        ]
    );
}
