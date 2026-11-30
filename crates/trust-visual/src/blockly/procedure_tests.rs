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
    // only returns in one without; a BOOL result types the variable that takes it. Catches a
    // return that does not leave the method (the result would be overwritten by the end), and a
    // result assigned in a procedure that has none, which Structured Text refuses.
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
    // §3.3: a procedure name that is a variable's or a standard function's, or that names another
    // procedure too without regard to case, makes the procedure and its calls a comment and a
    // warning, and so do a call of a procedure that the workspace does not define and a return
    // outside a procedure. Catches a method `count` beside the variable `count`, a method `abs`
    // that the math blocks' ABS would call, and two methods that Structured Text, which ignores
    // case, cannot tell apart.
    let program = vec![
        definition("d1", "count", &[], None, None),
        definition("d2", "abs", &[], None, None),
        definition("d3", "do it", &[], None, None),
        definition("d4", "Do_It", &[], None, None),
        then(
            &call("c1", "count", false, &[]),
            &then(
                &call("c2", "missing", false, &[]),
                &if_return("r1", &boolean("t1", "TRUE"), None),
            ),
        ),
    ];
    let (body, warnings) = generated(&workspace(&program, &[("count", "INT")]));
    assert_eq!(
        body,
        "\nVAR\n  count : INT;\nEND_VAR\n\n\
         (* The procedure name count is also a variable's name *)\n\n\
         (* The procedure name abs names a standard function *)\n\n\
         (* The procedure name do_it names another procedure too *)\n\n\
         (* The procedure name Do_It names another procedure too *)\n\n\
         (* Generated from Blockly *)\n\n\
         (* A call of a procedure that Structured Text cannot declare *)\n\
         (* A call of a procedure that the workspace does not define *)\n\
         (* A return outside a procedure *)"
    );
    assert_eq!(
        warnings,
        [
            "The procedure name count is also a variable's name: d1",
            "The procedure name abs names a standard function: d2",
            "The procedure name do_it names another procedure too: d3",
            "The procedure name Do_It names another procedure too: d4",
            "A call of a procedure that Structured Text cannot declare: c1",
            "A call of a procedure that the workspace does not define: c2",
            "A return outside a procedure: r1",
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
