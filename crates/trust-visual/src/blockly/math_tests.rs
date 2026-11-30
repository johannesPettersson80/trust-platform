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
    // §3.3: π, e, φ, √2 and √½ as REAL literals to 15 significant digits, more than a REAL holds
    // and about what an LREAL does (π = 3.141592653589793…, e = 2.718281828459045…,
    // φ = 1.618033988749894…, √2 = 1.414213562373095…, √½ = 0.707106781186547…, each rounded at
    // its 15th digit); infinity has no Structured Text literal. Catches a wrong or swapped
    // constant, an untyped literal that is an LREAL inside a function, and an infinity written as
    // some large number.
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
fn math_round_gives_an_int_and_keeps_an_integer() {
    // §3.3: ROUND is REAL_TO_INT, which rounds a half to the even neighbour (IEC 61131-3
    // Table 22); ROUNDUP and ROUNDDOWN count from it and add or take 1 when it is below or above
    // the number. The result is an INT, the type of the workspace's other whole numbers, which an
    // INT, DINT or REAL variable takes; a value of an integer type stays as it is. Catches a DINT
    // result, which an INT counter, an INT FOR bound and a REAL operand refuse; ROUNDUP written as
    // REAL_TO_INT(x + 0.5), which rounds 1.0 up to 2 after the half-to-even rounding of 1.5; a
    // rounding through TRUNC_INT, which truST's native code did not compile (G368); and a
    // rounding of an INT that converts it as though it were a REAL. The values it computes are
    // tested in trust-lsp (`visual_blockly_run_tests.rs`).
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
        "nearest := REAL_TO_INT(level);\n\
         up := (REAL_TO_INT(level) + BOOL_TO_INT((INT_TO_REAL(REAL_TO_INT(level)) < level)));\n\
         down := (REAL_TO_INT(level) - BOOL_TO_INT((INT_TO_REAL(REAL_TO_INT(level)) > level)));\n\
         same := count;\n\
         half_up := (REAL_TO_INT(REAL#2.5) + BOOL_TO_INT((INT_TO_REAL(REAL_TO_INT(REAL#2.5)) < REAL#2.5)));"
    );
    assert_eq!(
        declarations(&body)[2..],
        [
            "nearest : INT",
            "up : INT",
            "down : INT",
            "same : INT",
            "half_up : INT"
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
    // warning, and so does PRIME, whose method takes a DINT. Catches a REAL passed to MOD, which
    // truST refuses, and a REAL passed to the prime test's DINT input.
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
        set("s2", "prime", property("f2", "PRIME", get("g2", "level"))),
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
         prime := (* The prime test takes an integer *);\n\
         fifth := (* The divisible-by test takes integers *);"
    );
    assert_eq!(
        warnings,
        [
            "The even and odd tests take an integer: f1",
            "The prime test takes an integer: f2",
            "The divisible-by test takes integers: f3",
        ]
    );
}

#[test]
fn empty_inputs_and_unknown_choices_read_as_blockly_does() {
    // §3.3: an empty input reads 0 (REAL#0.0 where a function takes a REAL), and an unknown
    // choice is the dropdown's first: the square root, the sine, π, and ROUND. Catches an empty
    // argument written as nothing (`SQRT()`), an empty ABS typed BOOL, which nothing assigns, and
    // a choice that reads as no block at all.
    let program = chain(vec![
        set("s1", "root", block("f1", "math_single", "", &[])),
        set(
            "s2",
            "sine",
            function("f2", "math_trig", "OP", "XYZ", "NUM", number("n2", "90")),
        ),
        set("s3", "rounded", block("f3", "math_round", "", &[])),
        set(
            "s4",
            "whole",
            block("f4", "math_number_property", r#""PROPERTY": "WHOLE""#, &[]),
        ),
        set(
            "s5",
            "constant",
            block("f5", "math_constant", r#""CONSTANT": "XYZ""#, &[]),
        ),
        set(
            "s6",
            "absolute",
            block("f6", "math_single", r#""OP": "ABS""#, &[]),
        ),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("root", ""),
            ("sine", ""),
            ("rounded", ""),
            ("whole", ""),
            ("constant", ""),
            ("absolute", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "root := SQRT(REAL#0.0);\n\
         sine := SIN((REAL#90.0 * 0.0174532925199433));\n\
         rounded := 0;\n\
         whole := TRUE;\n\
         constant := REAL#3.14159265358979;\n\
         absolute := ABS(0);"
    );
    assert_eq!(
        declarations(&body),
        [
            "root : REAL",
            "sine : REAL",
            "rounded : INT",
            "whole : BOOL",
            "constant : REAL",
            "absolute : INT",
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_divisible_by_test_of_0_or_of_nothing_is_a_warning() {
    // §3.3: MOD by zero faults truST (docs/IEC_DEVIATIONS.md DEV-023), where Blockly answers
    // false, so a divisor that is empty, as the toolbox's block starts, or the number 0 makes the
    // block a comment and a warning, as a FOR that counts by 0 does; a variable divisor stays.
    // Catches `((count MOD 0) = 0)`, which faults at every scan.
    let divisible = |id: &str, divisor: Option<String>| {
        let mut inputs = vec![("NUMBER_TO_CHECK", get(&format!("{id}-n"), "count"))];
        if let Some(divisor) = divisor {
            inputs.push(("DIVISOR", divisor));
        }
        block(
            id,
            "math_number_property",
            r#""PROPERTY": "DIVISIBLE_BY""#,
            &inputs,
        )
    };
    let program = chain(vec![
        set("s1", "empty", divisible("f1", None)),
        set("s2", "zero", divisible("f2", Some(number("n2", "0")))),
        set("s3", "stepped", divisible("f3", Some(get("g3", "step")))),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("count", "INT"),
            ("step", "INT"),
            ("empty", ""),
            ("zero", ""),
            ("stepped", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "empty := (* A divisible-by test of 0 faults when it runs *);\n\
         zero := (* A divisible-by test of 0 faults when it runs *);\n\
         stepped := ((count MOD step) = 0);"
    );
    assert_eq!(
        warnings,
        [
            "A divisible-by test of 0 faults when it runs: f1",
            "A divisible-by test of 0 faults when it runs: f2",
        ]
    );
}

#[test]
fn a_value_too_long_to_repeat_is_a_warning() {
    // §3.3: ROUNDUP and ROUNDDOWN write their value three times and WHOLE twice, so a value
    // longer than 4096 characters makes the block a comment and a warning, and nested blocks
    // cannot multiply the text without bound; ROUND writes it once and stays. Catches a lowering
    // that repeats a value of any length, which a nest of roundings over arithmetic grows
    // threefold per level.
    let long = "l".repeat(5000);
    let program = chain(vec![
        set(
            "s1",
            "up",
            function("f1", "math_round", "OP", "ROUNDUP", "NUM", get("g1", &long)),
        ),
        set(
            "s2",
            "whole",
            function(
                "f2",
                "math_number_property",
                "PROPERTY",
                "WHOLE",
                "NUMBER_TO_CHECK",
                get("g2", &long),
            ),
        ),
        set(
            "s3",
            "nearest",
            function("f3", "math_round", "OP", "ROUND", "NUM", get("g3", &long)),
        ),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            (long.as_str(), "REAL"),
            ("up", ""),
            ("whole", ""),
            ("nearest", ""),
        ],
    ));
    let lines: Vec<&str> = statements(&body).lines().collect();
    assert_eq!(
        lines[..2],
        [
            "up := (* The value is too long to repeat here; set a variable to it first *);",
            "whole := (* The value is too long to repeat here; set a variable to it first *);",
        ]
    );
    assert_eq!(lines[2], format!("nearest := REAL_TO_INT({long});"));
    assert_eq!(
        warnings,
        [
            "The value is too long to repeat here; set a variable to it first: f1",
            "The value is too long to repeat here; set a variable to it first: f2",
        ]
    );
}

#[test]
fn numbers_with_a_decimal_point_or_an_exponent_are_real_literals() {
    // §3.3: a number with a decimal point or an exponent is a REAL literal, its exponent after a
    // decimal point (IEC 61131-3 Table 5), so that arithmetic of numbers inside a function stays a
    // REAL: an untyped real literal there is an LREAL (specification 05 §5.2.1). Blockly saves
    // 0.0000001 as 1e-7 and 1.5 × 10²¹ as 1.5e+21, as JavaScript writes them. Catches `1e-7`,
    // which is no Structured Text literal, and `SQRT((2.5 * 2.5))`, an LREAL that the REAL
    // variable refuses.
    let program = chain(vec![
        set("s1", "tiny", number("n1", "1e-7")),
        set("s2", "huge", number("n2", "1.5e21")),
        set(
            "s3",
            "root",
            function(
                "f3",
                "math_single",
                "OP",
                "ROOT",
                "NUM",
                block(
                    "a3",
                    "math_arithmetic",
                    r#""OP": "MULTIPLY""#,
                    &[("A", number("n3a", "2.5")), ("B", number("n3b", "2.5"))],
                ),
            ),
        ),
        set("s4", "whole_number", number("n4", "5")),
        set("s5", "negative", number("n5", "-0.5")),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("tiny", ""),
            ("huge", ""),
            ("root", ""),
            ("whole_number", ""),
            ("negative", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "tiny := REAL#1.0e-7;\n\
         huge := REAL#1.5e+21;\n\
         root := SQRT((REAL#2.5 * REAL#2.5));\n\
         whole_number := 5;\n\
         negative := REAL#-0.5;"
    );
    assert_eq!(
        declarations(&body),
        [
            "tiny : REAL",
            "huge : REAL",
            "root : REAL",
            "whole_number : INT",
            "negative : REAL",
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_number_test_of_another_type_is_a_warning() {
    // §3.3: the number tests decide by the value's type, and an LREAL, which a file written by
    // hand may declare though the editor offers BOOL, INT, DINT and REAL, is neither an integer
    // nor a REAL: WHOLE and EVEN become a comment and a warning, and POSITIVE compares with 0.
    // Catches WHOLE answering TRUE for an LREAL, as it did for every type that is not REAL.
    let property = |id: &str, name: &str| {
        function(
            id,
            "math_number_property",
            "PROPERTY",
            name,
            "NUMBER_TO_CHECK",
            get(&format!("{id}-g"), "big"),
        )
    };
    let program = chain(vec![
        set("s1", "whole", property("f1", "WHOLE")),
        set("s2", "even", property("f2", "EVEN")),
        set("s3", "positive", property("f3", "POSITIVE")),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("big", "LREAL"),
            ("whole", "BOOL"),
            ("even", "BOOL"),
            ("positive", ""),
        ],
    ));
    assert_eq!(
        statements(&body),
        "whole := (* The whole-number test takes an integer or a REAL *);\n\
         even := (* The even and odd tests take an integer *);\n\
         positive := (big > 0);"
    );
    assert_eq!(
        warnings,
        [
            "The whole-number test takes an integer or a REAL: f1",
            "The even and odd tests take an integer: f2",
        ]
    );
}

#[test]
fn the_prime_test_calls_one_method_that_the_companion_declares() {
    // §3.3: Structured Text has no prime function, so the companion declares the private method
    // `is_prime` once, after the variables and before the body, and each PRIME block calls it with
    // its value: an INT and a number widen to its DINT input, and a UDINT goes through
    // UDINT_TO_DINT. Below 2 nothing is prime, 2 and 3 are, and an odd number from 5 is when no
    // odd divisor up to its square root divides it, bounded by `divisor <= n / divisor`. Catches a
    // method declared twice, a UDINT passed to a DINT input, which truST refuses, and a bound
    // `divisor * divisor <= n`, which overflows a DINT near its largest prime.
    let prime = |id: &str, value: String| {
        function(
            id,
            "math_number_property",
            "PROPERTY",
            "PRIME",
            "NUMBER_TO_CHECK",
            value,
        )
    };
    let program = chain(vec![
        set("s1", "small", prime("f1", get("g1", "count"))),
        set("s2", "large", prime("f2", get("g2", "big"))),
        set("s3", "seven", prime("f3", number("n3", "7"))),
    ]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("count", "INT"),
            ("big", "UDINT"),
            ("small", ""),
            ("large", ""),
            ("seven", ""),
        ],
    ));
    assert_eq!(
        body,
        "\nVAR\n  count : INT;\n  big : UDINT;\n  small : BOOL;\n  large : BOOL;\n  seven : BOOL;\n\
         END_VAR\n\n\
         METHOD PRIVATE is_prime : BOOL\nVAR_INPUT\n  n : DINT;\nEND_VAR\nVAR\n  divisor : DINT;\n\
         END_VAR\nis_prime := FALSE;\nIF (n < 2) THEN\n  RETURN;\nEND_IF;\nIF (n < 4) THEN\n  \
         is_prime := TRUE;\n  RETURN;\nEND_IF;\nIF ((n MOD 2) = 0) THEN\n  RETURN;\nEND_IF;\n\
         divisor := 3;\nWHILE (divisor <= (n / divisor)) DO\n  IF ((n MOD divisor) = 0) THEN\n    \
         RETURN;\n  END_IF;\n  divisor := (divisor + 2);\nEND_WHILE;\nis_prime := TRUE;\n\
         END_METHOD\n\n(* Generated from Blockly *)\n\n\
         small := is_prime(n := count);\n\
         large := is_prime(n := UDINT_TO_DINT(big));\n\
         seven := is_prime(n := 7);"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn the_prime_method_takes_a_name_that_nothing_else_has() {
    // §3.3 and IEC 61131-3 §6.1.2: a variable named `IS_PRIME` (names compare without case) keeps
    // its name, so the method is `is_prime_2`. Catches a method that clashes with a variable.
    let program = chain(vec![set(
        "s1",
        "result",
        function(
            "f1",
            "math_number_property",
            "PROPERTY",
            "PRIME",
            "NUMBER_TO_CHECK",
            get("g1", "IS_PRIME"),
        ),
    )]);
    let (body, warnings) = generated(&workspace(
        &[program],
        &[("IS_PRIME", "INT"), ("result", "")],
    ));
    assert!(
        body.contains("METHOD PRIVATE is_prime_2 : BOOL\n"),
        "{body}"
    );
    assert_eq!(statements(&body), "result := is_prime_2(n := IS_PRIME);");
    assert_eq!(warnings, Vec::<String>::new());
}
