//! The procedures of specification 17 §3.3: each procedure of the Functions category is a private
//! method of the companion function block, declared after its variables and before its body; its
//! calls name its parameters, and a return inside it leaves it. Every expected text is worked out
//! by hand from that section.

use super::lowering_tests::{block, generated, get, number, set, workspace};

/// A procedure definition: `procedures_defreturn` when `result` holds its result's value, else
/// `procedures_defnoreturn`, with its parameters and the statements `stack`.
fn definition(
    id: &str,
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
        .map(|param| format!(r#"{{ "name": "{param}", "id": "var-{param}" }}"#))
        .collect();
    let mut inputs = Vec::new();
    if let Some(stack) = stack {
        inputs.push(format!(r#""STACK": {{ "block": {stack} }}"#));
    }
    if let Some(result) = result {
        inputs.push(format!(r#""RETURN": {{ "block": {result} }}"#));
    }
    format!(
        r#"{{ "id": "{id}", "type": "{kind}", "fields": {{ "NAME": "{name}" }}, "extraState": {{ "params": [{}] }}, "inputs": {{ {} }} }}"#,
        params.join(", "),
        inputs.join(", ")
    )
}

/// A call of the procedure `name` with the arguments `arguments`: `procedures_callreturn` when
/// `value`, else `procedures_callnoreturn`.
fn call(id: &str, name: &str, value: bool, arguments: &[String]) -> String {
    let kind = if value {
        "procedures_callreturn"
    } else {
        "procedures_callnoreturn"
    };
    let inputs: Vec<String> = arguments
        .iter()
        .enumerate()
        .map(|(place, argument)| format!(r#""ARG{place}": {{ "block": {argument} }}"#))
        .collect();
    format!(
        r#"{{ "id": "{id}", "type": "{kind}", "extraState": {{ "name": "{name}" }}, "inputs": {{ {} }} }}"#,
        inputs.join(", ")
    )
}

/// A `procedures_ifreturn` with its condition and, in a procedure with a result, its value.
fn if_return(id: &str, condition: &str, value: Option<&str>) -> String {
    let mut inputs = vec![format!(r#""CONDITION": {{ "block": {condition} }}"#)];
    if let Some(value) = value {
        inputs.push(format!(r#""VALUE": {{ "block": {value} }}"#));
    }
    format!(
        r#"{{ "id": "{id}", "type": "procedures_ifreturn", "inputs": {{ {} }} }}"#,
        inputs.join(", ")
    )
}

/// `block` with the block `next` after it.
fn then(block: &str, next: &str) -> String {
    let open = block.strip_suffix(" }").expect("a block object");
    format!(r#"{open}, "next": {{ "block": {next} }} }}"#)
}

fn boolean(id: &str, value: &str) -> String {
    block(id, "logic_boolean", &format!(r#""BOOL": "{value}""#), &[])
}

#[test]
fn a_procedure_becomes_a_private_method_before_the_body() {
    // §3.3: the procedure `do something` is the private method `do_something`, declared after
    // the variables and before the body, and it changes the workspace's variable `count` as the
    // Blockly procedure does; its call is a statement. Catches a procedure dropped as an unknown
    // block, a method declared after the body, which IEC 61131-3 places before it, and a call
    // under the Blockly name with its space.
    let change = block(
        "m1",
        "math_change",
        r#""VAR": { "id": "var-count" }"#,
        &[("DELTA", number("n1", "1"))],
    );
    let program = vec![
        definition("d1", "do something", &[], Some(change), None),
        call("c1", "do something", false, &[]),
    ];
    let (body, warnings) = generated(&workspace(&program, &[("count", "")]));
    assert_eq!(
        body,
        "\nVAR\n  count : INT;\nEND_VAR\n\nMETHOD PRIVATE do_something\ncount := (count + 1);\nEND_METHOD\n\n\
         (* Generated from Blockly *)\n\ndo_something();"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_procedure_with_a_result_takes_its_parameters_by_name() {
    // §3.3: `scale` gives a result, so its method has the result's type and assigns it at its
    // end; its parameters are inputs, typed by the first call's arguments (4 an INT, 2.5 a REAL),
    // and the variables of their names take those types; its result is a REAL, (INT * REAL), and
    // the variable the call's result is assigned to takes it. Catches parameters passed by place
    // in the wrong order, a result typed before its parameters (`result` would be an INT, which
    // the REAL result does not fit), and a result left unassigned.
    let product = block(
        "a1",
        "math_arithmetic",
        r#""OP": "MULTIPLY""#,
        &[("A", get("g1", "raw")), ("B", get("g2", "factor"))],
    );
    let program = vec![
        definition("d1", "scale", &["raw", "factor"], None, Some(product)),
        set(
            "s1",
            "result",
            call(
                "c1",
                "scale",
                true,
                &[number("n1", "4"), number("n2", "2.5")],
            ),
        ),
    ];
    let (body, warnings) = generated(&workspace(
        &program,
        &[("raw", ""), ("factor", ""), ("result", "")],
    ));
    assert_eq!(
        body,
        "\nVAR\n  raw : INT;\n  factor : REAL;\n  result : REAL;\nEND_VAR\n\n\
         METHOD PRIVATE scale : REAL\nVAR_INPUT\n  raw : INT;\n  factor : REAL;\nEND_VAR\n\
         scale := (raw * factor);\nEND_METHOD\n\n(* Generated from Blockly *)\n\n\
         result := scale(raw := 4, factor := REAL#2.5);"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_return_inside_a_procedure_leaves_it() {
    // §3.3: `procedures_ifreturn` assigns the result and returns in a procedure with a result, and
    // only returns in one without. Catches a return that does not leave the method (the result
    // would be overwritten by the end), and a result assigned in a procedure that has none, which
    // Structured Text refuses.
    let above = block(
        "cmp",
        "logic_compare",
        r#""OP": "GT""#,
        &[("A", get("g1", "level")), ("B", number("n1", "10"))],
    );
    let check = definition(
        "d1",
        "check",
        &["level"],
        Some(if_return("r1", &above, Some(&boolean("t1", "TRUE")))),
        Some(boolean("f1", "FALSE")),
    );
    let stop = definition(
        "d2",
        "stop if",
        &[],
        Some(if_return("r2", &get("g2", "flag"), None)),
        None,
    );
    let program = vec![
        check,
        stop,
        then(
            &set(
                "s1",
                "alarm",
                call("c1", "check", true, &[number("n2", "12")]),
            ),
            &call("c2", "stop if", false, &[]),
        ),
    ];
    let (body, warnings) = generated(&workspace(
        &program,
        &[("level", ""), ("flag", "BOOL"), ("alarm", "")],
    ));
    assert_eq!(
        body,
        "\nVAR\n  level : INT;\n  flag : BOOL;\n  alarm : BOOL;\nEND_VAR\n\n\
         METHOD PRIVATE check : BOOL\nVAR_INPUT\n  level : INT;\nEND_VAR\n\
         IF (level > 10) THEN\n  check := TRUE;\n  RETURN;\nEND_IF;\ncheck := FALSE;\nEND_METHOD\n\n\
         METHOD PRIVATE stop_if\nIF flag THEN\n  RETURN;\nEND_IF;\nEND_METHOD\n\n\
         (* Generated from Blockly *)\n\nalarm := check(level := 12);\nstop_if();"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_procedure_structured_text_cannot_declare_is_a_warning() {
    // §3.3: a procedure name that is a variable's or names a function the conversion writes, or
    // that names another procedure too without regard to case, and a parameter name that is no
    // identifier, make the procedure and its calls a comment and a warning, and so do a call of a
    // procedure that the workspace does not define, a definition inside another block and a
    // return outside a procedure; a standard function's name that the conversion does not write,
    // such as `move`, stays, as the method hides it only inside the function block. Catches a
    // method `count` beside the variable `count`, a method `abs` that the math blocks' ABS would
    // call, two methods that Structured Text, which ignores case, cannot tell apart, and an input
    // named `to`, which Structured Text cannot declare.
    let nested = block(
        "if1",
        "controls_if",
        "",
        &[
            ("IF0", boolean("t2", "TRUE")),
            ("DO0", definition("d7", "inner", &[], None, None)),
        ],
    );
    let program = vec![
        definition("d1", "count", &[], None, None),
        definition("d2", "abs", &[], None, None),
        definition("d3", "do it", &[], None, None),
        definition("d4", "Do_It", &[], None, None),
        definition("d5", "move", &[], None, None),
        definition("d6", "check", &["to"], None, None),
        then(
            &call("c1", "count", false, &[]),
            &then(
                &call("c2", "missing", false, &[]),
                &then(&if_return("r1", &boolean("t1", "TRUE"), None), &nested),
            ),
        ),
    ];
    let (body, warnings) = generated(&workspace(&program, &[("count", "INT")]));
    assert_eq!(
        body,
        "\nVAR\n  count : INT;\nEND_VAR\n\n\
         (* The procedure name count is also a variable's name *)\n\n\
         (* The procedure name abs names a function the conversion writes *)\n\n\
         (* The procedure name do_it names another procedure too *)\n\n\
         (* The procedure name Do_It names another procedure too *)\n\n\
         METHOD PRIVATE move\nEND_METHOD\n\n\
         (* The procedure check has a parameter name that is no identifier: 'to' *)\n\n\
         (* Generated from Blockly *)\n\n\
         (* A call of a procedure that Structured Text cannot declare *)\n\
         (* A call of a procedure that the workspace does not define *)\n\
         (* A return outside a procedure *)\n\
         IF TRUE THEN\n  (* A procedure definition inside another block *)\nEND_IF;"
    );
    assert_eq!(
        warnings,
        [
            "The procedure name count is also a variable's name: d1",
            "The procedure name abs names a function the conversion writes: d2",
            "The procedure name do_it names another procedure too: d3",
            "The procedure name Do_It names another procedure too: d4",
            "The procedure check has a parameter name that is no identifier: 'to': d6",
            "A call of a procedure that Structured Text cannot declare: c1",
            "A call of a procedure that the workspace does not define: c2",
            "A return outside a procedure: r1",
            "A procedure definition inside another block: d7",
        ]
    );
}

#[test]
fn a_timer_named_like_a_procedure_is_a_warning_on_both() {
    // §3.3: a procedure and a timer may not share a name, compared without case, as the method and
    // the instance would: the procedure and the timer both become a comment and a warning.
    // Catches a method and an instance of one name in one function block.
    let timer = block(
        "t1",
        "timer_ton",
        r#""NAME": "Pulse", "Q": { "id": "var-done" }"#,
        &[],
    );
    let program = vec![definition("d1", "pulse", &[], None, None), timer];
    let (_, warnings) = generated(&workspace(&program, &[("done", "")]));
    assert_eq!(
        warnings,
        [
            "The procedure name pulse is also a timer's or counter's name: d1",
            "The TON block's name Pulse is also a procedure's name",
        ]
    );
}

#[test]
fn a_parameter_the_procedure_changes_is_copied_from_its_input() {
    // §3.3: an input cannot be assigned (truST refuses it, as IEC 61131-3 does), but a Blockly
    // parameter is a local the procedure may change, so a parameter that the procedure assigns
    // arrives as the input `n_in` and is the local `n`, which the procedure sets from it first;
    // its call names `n_in`. Catches `n := (n - 1);` on the input itself, which does not compile,
    // and a call that still names `n`.
    let countdown = block(
        "w1",
        "controls_whileUntil",
        r#""MODE": "WHILE""#,
        &[
            (
                "BOOL",
                block(
                    "cmp",
                    "logic_compare",
                    r#""OP": "GT""#,
                    &[("A", get("g1", "n")), ("B", number("n0", "0"))],
                ),
            ),
            (
                "DO",
                then(
                    &set(
                        "s1",
                        "total",
                        block(
                            "a1",
                            "math_arithmetic",
                            r#""OP": "ADD""#,
                            &[("A", get("g2", "total")), ("B", get("g3", "n"))],
                        ),
                    ),
                    &set(
                        "s2",
                        "n",
                        block(
                            "a2",
                            "math_arithmetic",
                            r#""OP": "MINUS""#,
                            &[("A", get("g4", "n")), ("B", number("n1", "1"))],
                        ),
                    ),
                ),
            ),
        ],
    );
    let program = vec![
        definition("d1", "countdown", &["n"], Some(countdown), None),
        call("c1", "countdown", false, &[number("n2", "4")]),
    ];
    let (body, warnings) = generated(&workspace(&program, &[("n", ""), ("total", "")]));
    assert_eq!(
        body,
        "\nVAR\n  n : INT;\n  total : INT;\nEND_VAR\n\n\
         METHOD PRIVATE countdown\nVAR_INPUT\n  n_in : INT;\nEND_VAR\nVAR\n  n : INT;\nEND_VAR\nn := n_in;\n\
         WHILE (n > 0) DO\n  total := (total + n);\n  n := (n - 1);\nEND_WHILE;\nEND_METHOD\n\n\
         (* Generated from Blockly *)\n\ncountdown(n_in := 4);"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_parameter_takes_the_unified_type_of_its_procedures_calls() {
    // §3.3: a parameter takes the type of all its own procedure's calls' arguments, unified as a
    // number adapts (2 an INT, 2.5 a REAL, `big` a DINT: a REAL), and a DINT argument to a REAL
    // parameter goes through DINT_TO_REAL; `flash` and `scale` both name a parameter `x`, and each
    // input takes its own calls' type, a BOOL and an INT. Catches the first call deciding alone
    // (`x : INT`, which the 2.5 does not fit), a DINT passed to a REAL input as it is, and one
    // procedure's parameter type given to another's parameter of the same name.
    let scaled = block(
        "a1",
        "math_arithmetic",
        r#""OP": "MULTIPLY""#,
        &[("A", get("g1", "x")), ("B", number("n1", "2"))],
    );
    let program = vec![
        definition("d1", "scaled", &["x"], None, Some(scaled)),
        definition("d2", "flash", &["x"], None, None),
        definition("d3", "scale", &["x"], None, None),
        then(
            &set("s1", "a", call("c1", "scaled", true, &[number("n2", "2")])),
            &then(
                &set(
                    "s2",
                    "b",
                    call("c2", "scaled", true, &[number("n3", "2.5")]),
                ),
                &then(
                    &set("s3", "c", call("c3", "scaled", true, &[get("g2", "big")])),
                    &then(
                        &call("c4", "flash", false, &[boolean("t1", "TRUE")]),
                        &call("c5", "scale", false, &[number("n4", "5")]),
                    ),
                ),
            ),
        ),
    ];
    let (body, warnings) = generated(&workspace(
        &program,
        &[("x", ""), ("big", "DINT"), ("a", ""), ("b", ""), ("c", "")],
    ));
    assert_eq!(
        body,
        "\nVAR\n  x : REAL;\n  big : DINT;\n  a : REAL;\n  b : REAL;\n  c : REAL;\nEND_VAR\n\n\
         METHOD PRIVATE scaled : REAL\nVAR_INPUT\n  x : REAL;\nEND_VAR\nscaled := (x * 2);\nEND_METHOD\n\n\
         METHOD PRIVATE flash\nVAR_INPUT\n  x : BOOL;\nEND_VAR\nEND_METHOD\n\n\
         METHOD PRIVATE scale\nVAR_INPUT\n  x : INT;\nEND_VAR\nEND_METHOD\n\n\
         (* Generated from Blockly *)\n\n\
         a := scaled(x := 2);\nb := scaled(x := REAL#2.5);\nc := scaled(x := DINT_TO_REAL(big));\n\
         flash(x := TRUE);\nscale(x := 5);"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn calls_that_pass_a_boolean_and_a_number_for_one_parameter_are_a_warning() {
    // §3.3: TRUE and 5 do not unify, so the parameter keeps the first call's type and a warning
    // names it. Catches the second call passed silently to a BOOL input, which truST refuses.
    let program = vec![
        definition("d1", "pulse", &["lit"], None, None),
        then(
            &call("c1", "pulse", false, &[boolean("t1", "TRUE")]),
            &call("c2", "pulse", false, &[number("n1", "5")]),
        ),
    ];
    let (_, warnings) = generated(&workspace(&program, &[("lit", "")]));
    assert_eq!(
        warnings,
        ["The calls of pulse pass different kinds of values for lit: d1"]
    );
}

#[test]
fn a_result_unifies_its_value_with_its_returns() {
    // §3.3: a result takes the type of its value and of every `procedures_ifreturn` value, unified:
    // 0 and 1.5 make a REAL, which the variable that takes the call's result takes too (a REAL,
    // where nothing typing it would leave the BOOL default). Catches a result typed from its value
    // alone (`sign : INT`, which `sign := REAL#1.5` does not fit).
    let negative = block(
        "cmp",
        "logic_compare",
        r#""OP": "LT""#,
        &[("A", get("g1", "x")), ("B", number("n0", "0"))],
    );
    let program = vec![
        definition(
            "d1",
            "sign",
            &["x"],
            Some(if_return("r1", &negative, Some(&number("n1", "1.5")))),
            Some(number("n2", "0")),
        ),
        set(
            "s1",
            "ratio",
            call("c1", "sign", true, &[number("n3", "2")]),
        ),
    ];
    let (body, warnings) = generated(&workspace(&program, &[("x", ""), ("ratio", "")]));
    assert_eq!(
        body,
        "\nVAR\n  x : INT;\n  ratio : REAL;\nEND_VAR\n\n\
         METHOD PRIVATE sign : REAL\nVAR_INPUT\n  x : INT;\nEND_VAR\n\
         IF (x < 0) THEN\n  sign := REAL#1.5;\n  RETURN;\nEND_IF;\nsign := 0;\nEND_METHOD\n\n\
         (* Generated from Blockly *)\n\nratio := sign(x := 2);"
    );
    assert_eq!(warnings, Vec::<String>::new());
}
