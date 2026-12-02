//! The blocks of specification 17 §3.3 beyond the first set: `controls_if`'s `ELSIF` and `ELSE`
//! branches, `logic_operation`, `logic_negate`, `controls_for`, `controls_flow_statements`,
//! `math_change`, `comment`, and the `TON` and `CTU` instances of `timer_ton` and `counter_ctu`.
//! Every expected text is worked out by hand from that section.

use super::generate;
use crate::Json;

/// A block of `kind` with the id `id`, its fields and its inputs (each `"NAME": block`).
pub(super) fn block(id: &str, kind: &str, fields: &str, inputs: &[(&str, String)]) -> String {
    let inputs: Vec<String> = inputs
        .iter()
        .map(|(name, value)| format!(r#""{name}": {{ "block": {value} }}"#))
        .collect();
    format!(
        r#"{{ "id": "{id}", "type": "{kind}", "fields": {{ {fields} }}, "inputs": {{ {} }} }}"#,
        inputs.join(", ")
    )
}

pub(super) fn number(id: &str, value: &str) -> String {
    block(id, "math_number", &format!(r#""NUM": {value}"#), &[])
}

fn boolean(id: &str, value: &str) -> String {
    block(id, "logic_boolean", &format!(r#""BOOL": "{value}""#), &[])
}

pub(super) fn get(id: &str, variable: &str) -> String {
    block(
        id,
        "variables_get",
        &format!(r#""VAR": {{ "id": "var-{variable}" }}"#),
        &[],
    )
}

pub(super) fn set(id: &str, variable: &str, value: String) -> String {
    block(
        id,
        "variables_set",
        &format!(r#""VAR": {{ "id": "var-{variable}" }}"#),
        &[("VALUE", value)],
    )
}

/// `block` with the block `next` after it.
pub(super) fn then(block: &str, next: &str) -> String {
    let open = block.strip_suffix(" }").expect("a block object");
    format!(r#"{open}, "next": {{ "block": {next} }} }}"#)
}

/// A workspace of the top-level chains `roots`, with the variables `variables` (name, type; an
/// empty type leaves the variable untyped).
pub(super) fn workspace(roots: &[String], variables: &[(&str, &str)]) -> Json {
    let variables: Vec<String> = variables
        .iter()
        .map(|(name, ty)| {
            if ty.is_empty() {
                format!(r#"{{ "id": "var-{name}", "name": "{name}" }}"#)
            } else {
                format!(r#"{{ "id": "var-{name}", "name": "{name}", "type": "{ty}" }}"#)
            }
        })
        .collect();
    let text = format!(
        r#"{{ "blocks": {{ "languageVersion": 0, "blocks": [{}] }}, "variables": [{}] }}"#,
        roots.join(", "),
        variables.join(", ")
    );
    Json::parse(&text).expect("valid workspace JSON")
}

/// The function block's declarations and body, without the comment of its warnings above it and
/// its frame, and its warnings.
pub(super) fn generated(workspace: &Json) -> (String, Vec<String>) {
    let generated = generate(workspace, "case").expect("a Blockly workspace");
    let body = generated
        .function_block
        .split_once("FUNCTION_BLOCK FB_case_BLOCKLY\n")
        .and_then(|(_, rest)| rest.strip_suffix("\n\nEND_FUNCTION_BLOCK"))
        .expect("the function block's frame")
        .to_owned();
    (body, generated.warnings)
}

#[test]
fn an_if_lowers_its_elsif_and_else_branches() {
    // §3.3: the conditions IF0, IF1 and the statements DO0, DO1 and ELSE, as many as the block's
    // extraState or its inputs name. Catches the earlier lowering, which read IF0 and DO0 only
    // and dropped every ELSIF and ELSE branch.
    let compare = |id: &str, value: &str| {
        block(
            id,
            "logic_compare",
            r#""OP": "EQ""#,
            &[
                ("A", get(&format!("{id}-a"), "x")),
                ("B", number(&format!("{id}-b"), value)),
            ],
        )
    };
    let with_state = then(
        &block(
            "if-1",
            "controls_if",
            "",
            &[
                ("IF0", compare("c0", "1")),
                ("DO0", set("s0", "lamp", boolean("t0", "TRUE"))),
                ("IF1", compare("c1", "2")),
                ("DO1", set("s1", "lamp", boolean("t1", "FALSE"))),
                ("ELSE", set("s2", "x", number("n2", "0"))),
            ],
        )
        .replace(
            r#""fields": {  }"#,
            r#""extraState": { "elseIfCount": 1, "hasElse": true }"#,
        ),
        &set("after", "lamp", boolean("t3", "TRUE")),
    );
    let (body, warnings) = generated(&workspace(&[with_state], &[("x", "INT"), ("lamp", "BOOL")]));
    assert_eq!(
        body,
        "\nVAR\n  x : INT;\n  lamp : BOOL;\nEND_VAR\n\n(* Generated from Blockly *)\n\n\
         IF (x = 1) THEN\n  lamp := TRUE;\nELSIF (x = 2) THEN\n  lamp := FALSE;\nELSE\n  x := 0;\nEND_IF;\n\
         lamp := TRUE;"
    );
    assert_eq!(warnings, Vec::<String>::new());

    // Without an extraState, the inputs name the ELSE branch.
    let from_inputs = block(
        "if-2",
        "controls_if",
        "",
        &[
            ("IF0", boolean("c", "TRUE")),
            ("ELSE", set("s", "lamp", boolean("t", "FALSE"))),
        ],
    );
    let (body, _) = generated(&workspace(&[from_inputs], &[("lamp", "BOOL")]));
    assert!(
        body.ends_with("IF TRUE THEN\nELSE\n  lamp := FALSE;\nEND_IF;"),
        "{body}"
    );
}

#[test]
fn logic_operations_read_an_empty_operand_as_blockly_does() {
    // §3.3: (a AND b), (a OR b), (NOT a); an empty operand reads TRUE in AND and FALSE in OR, both
    // empty read FALSE, and an empty NOT reads (NOT TRUE). A variable assigned a logic operation
    // is BOOL. Catches operators lowered to comments (they were unknown blocks), an empty operand
    // that changes the result (FALSE in AND), and an untyped result variable typed INT.
    let operation = |id: &str, op: &str, a: Option<String>, b: Option<String>| {
        let mut inputs = Vec::new();
        if let Some(a) = a {
            inputs.push(("A", a));
        }
        if let Some(b) = b {
            inputs.push(("B", b));
        }
        block(id, "logic_operation", &format!(r#""OP": "{op}""#), &inputs)
    };
    let negate = |id: &str, a: Option<String>| {
        let inputs: Vec<(&str, String)> = a.into_iter().map(|a| ("BOOL", a)).collect();
        block(id, "logic_negate", "", &inputs)
    };
    let chain = [
        set(
            "r1",
            "both",
            operation("o1", "AND", Some(get("g1", "a")), Some(get("g2", "b"))),
        ),
        set(
            "r2",
            "left",
            operation("o2", "OR", Some(get("g3", "a")), None),
        ),
        set(
            "r3",
            "right",
            operation("o3", "AND", None, Some(get("g4", "b"))),
        ),
        set("r4", "neither", operation("o4", "AND", None, None)),
        set("r5", "inverted", negate("o5", Some(get("g5", "a")))),
        set("r6", "blank", negate("o6", None)),
    ]
    .into_iter()
    .rev()
    .reduce(|next, block| then(&block, &next))
    .expect("a chain");
    let variables = [
        ("a", "BOOL"),
        ("b", "BOOL"),
        ("both", ""),
        ("left", "BOOL"),
        ("right", "BOOL"),
        ("neither", "BOOL"),
        ("inverted", "BOOL"),
        ("blank", "BOOL"),
    ];
    let (body, warnings) = generated(&workspace(&[chain], &variables));
    assert!(body.contains("\n  both : BOOL;\n"), "{body}");
    assert!(
        body.ends_with(
            "both := (a AND b);\nleft := (a OR FALSE);\nright := (TRUE AND b);\n\
             neither := (FALSE AND FALSE);\ninverted := (NOT a);\nblank := (NOT TRUE);"
        ),
        "{body}"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_for_loop_counts_as_blockly_does() {
    // §3.3: FOR v := from TO to BY by; with numbers it counts down when FROM is greater than TO,
    // by the size of BY either way; with a value that is not a number it counts by BY as given
    // (`10 TO n BY -2` stays), an empty FROM reading 0. Its variable takes the type of the
    // integer variable among its bounds, else FROM's (INT both ways here), and the change inside
    // adds to a variable typed by the sum (INT). Catches a FOR lowered to a comment, `10 TO 1 BY
    // 1`, which IEC 61131-3 runs zero times where Blockly counts down, a negative BY kept on an
    // upward count, and the numbers' rule applied to a bound that is no number.
    let for_loop = |id: &str, from: Option<&str>, to: String, by: &str| {
        let mut inputs = Vec::new();
        if let Some(from) = from {
            inputs.push(("FROM", number(&format!("{id}-from"), from)));
        }
        inputs.push(("TO", to));
        inputs.push(("BY", number(&format!("{id}-by"), by)));
        inputs.push((
            "DO",
            block(
                &format!("{id}-add"),
                "math_change",
                r#""VAR": { "id": "var-total" }"#,
                &[("DELTA", get(&format!("{id}-i"), "i"))],
            ),
        ));
        block(id, "controls_for", r#""VAR": { "id": "var-i" }"#, &inputs)
    };
    let chain = [
        for_loop("f1", Some("1"), number("t1", "10"), "2"),
        for_loop("f2", Some("10"), number("t2", "1"), "1"),
        for_loop("f3", Some("10"), number("t3", "1"), "-2"),
        for_loop("f4", Some("1"), number("t4", "10"), "-2"),
        for_loop("f5", None, get("t5", "n"), "1"),
        for_loop("f6", Some("10"), get("t6", "n"), "-2"),
    ]
    .into_iter()
    .rev()
    .reduce(|next, block| then(&block, &next))
    .expect("a chain");
    let (body, warnings) = generated(&workspace(
        &[chain],
        &[("i", ""), ("total", ""), ("n", "INT")],
    ));
    let add = "  total := (total + i);\nEND_FOR;";
    assert_eq!(
        body,
        format!(
            "\nVAR\n  i : INT;\n  total : INT;\n  n : INT;\nEND_VAR\n\n(* Generated from Blockly *)\n\n\
             FOR i := 1 TO 10 BY 2 DO\n{add}\nFOR i := 10 TO 1 BY -1 DO\n{add}\n\
             FOR i := 10 TO 1 BY -2 DO\n{add}\nFOR i := 1 TO 10 BY 2 DO\n{add}\n\
             FOR i := 0 TO n BY 1 DO\n{add}\nFOR i := 10 TO n BY -2 DO\n{add}"
        )
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_for_loop_that_counts_by_zero_is_a_warning() {
    // §3.3: a BY of 0 makes truST fault when the loop starts (specification 06 §7, rule 7), so
    // the block becomes a comment and a warning. Catches a generated loop that stops the program
    // with a fault.
    let for_loop = block(
        "zero",
        "controls_for",
        r#""VAR": { "id": "var-i" }"#,
        &[
            ("FROM", number("from", "1")),
            ("TO", number("to", "10")),
            ("BY", number("by", "0")),
        ],
    );
    let (body, warnings) = generated(&workspace(&[for_loop], &[("i", "INT")]));
    assert!(
        body.ends_with("(* A for loop that counts by 0 faults when it starts *)"),
        "{body}"
    );
    assert_eq!(
        warnings,
        ["A for loop that counts by 0 faults when it starts: zero"]
    );
}

#[test]
fn exit_and_continue_stay_inside_a_loop() {
    // §3.3: BREAK is EXIT; and CONTINUE is CONTINUE; inside a loop; outside one the block is a
    // comment and a warning. Catches both blocks lowered to comments inside a loop (they were
    // unknown), and an EXIT outside a loop, which is no Structured Text.
    let flow = |id: &str, kind: &str| {
        block(
            id,
            "controls_flow_statements",
            &format!(r#""FLOW": "{kind}""#),
            &[],
        )
    };
    let inside = block(
        "loop",
        "controls_whileUntil",
        r#""MODE": "WHILE""#,
        &[
            ("BOOL", get("cond", "running")),
            (
                "DO",
                then(&flow("continue", "CONTINUE"), &flow("break", "BREAK")),
            ),
        ],
    );
    let program = then(&inside, &flow("outside", "BREAK"));
    let (body, warnings) = generated(&workspace(&[program], &[("running", "BOOL")]));
    assert!(
        body.ends_with(
            "WHILE running DO\n  CONTINUE;\n  EXIT;\nEND_WHILE;\n(* EXIT outside a loop *)"
        ),
        "{body}"
    );
    assert_eq!(warnings, ["EXIT outside a loop: outside"]);
}

#[test]
fn a_for_loop_variable_takes_the_integer_type_of_a_bound_variable() {
    // §3.3 with IEC 61131-3 §7.3.3.4.2 (one integer type for the control variable and its
    // values): a number adapts, so the untyped control variable takes the type of the first of
    // FROM, TO and BY that is an integer variable. Catches `i : INT` beside `TO n` with `n : DINT`,
    // which the compiler refuses.
    let to_dint = block(
        "f1",
        "controls_for",
        r#""VAR": { "id": "var-i" }"#,
        &[("FROM", number("f1-from", "1")), ("TO", get("f1-to", "n"))],
    );
    let from_lint = block(
        "f2",
        "controls_for",
        r#""VAR": { "id": "var-j" }"#,
        &[
            ("FROM", get("f2-from", "start")),
            ("TO", number("f2-to", "10")),
        ],
    );
    let (body, warnings) = generated(&workspace(
        &[then(&to_dint, &from_lint)],
        &[("n", "DINT"), ("start", "LINT"), ("i", ""), ("j", "")],
    ));
    assert!(
        body.starts_with(
            "\nVAR\n  n : DINT;\n  start : LINT;\n  i : DINT;\n  j : LINT;\nEND_VAR\n"
        ),
        "{body}"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn exit_after_an_inner_loop_stays_in_the_outer_one() {
    // §3.3: EXIT and CONTINUE belong inside a loop, so an EXIT after an inner loop, inside an IF,
    // still belongs to the outer loop. Catches a loop depth that the inner loop resets instead of
    // lowering it by one, which refused that EXIT.
    let inner = block(
        "inner",
        "controls_for",
        r#""VAR": { "id": "var-i" }"#,
        &[
            ("FROM", number("from", "1")),
            ("TO", number("to", "3")),
            (
                "DO",
                block(
                    "next",
                    "controls_flow_statements",
                    r#""FLOW": "CONTINUE""#,
                    &[],
                ),
            ),
        ],
    );
    let leave = block(
        "leave",
        "controls_if",
        "",
        &[
            ("IF0", get("stop", "running")),
            (
                "DO0",
                block(
                    "break",
                    "controls_flow_statements",
                    r#""FLOW": "BREAK""#,
                    &[],
                ),
            ),
        ],
    );
    let outer = block(
        "outer",
        "controls_whileUntil",
        r#""MODE": "WHILE""#,
        &[
            ("BOOL", get("cond", "running")),
            ("DO", then(&inner, &leave)),
        ],
    );
    let (body, warnings) = generated(&workspace(&[outer], &[("running", "BOOL"), ("i", "INT")]));
    assert!(
        body.ends_with(
            "WHILE running DO\n  FOR i := 1 TO 3 BY 1 DO\n    CONTINUE;\n  END_FOR;\n  \
             IF running THEN\n    EXIT;\n  END_IF;\nEND_WHILE;"
        ),
        "{body}"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_logic_value_types_its_variable_bool() {
    // §3.3: an untyped variable takes the type of the first value assigned to it, BOOL for a
    // logic operation or a negation. Catches those blocks giving no type, which left the later
    // number to type the variable INT.
    let and = block(
        "and",
        "logic_operation",
        r#""OP": "AND""#,
        &[("A", get("a", "ready")), ("B", get("b", "ready"))],
    );
    let not = block("not", "logic_negate", "", &[("BOOL", get("c", "ready"))]);
    let program = then(
        &set("s1", "x", and),
        &then(
            &set("s2", "x", number("one", "1")),
            &then(&set("s3", "y", not), &set("s4", "y", number("two", "2"))),
        ),
    );
    let (body, _) = generated(&workspace(
        &[program],
        &[("ready", "BOOL"), ("x", ""), ("y", "")],
    ));
    assert!(
        body.starts_with("\nVAR\n  ready : BOOL;\n  x : BOOL;\n  y : BOOL;\nEND_VAR\n"),
        "{body}"
    );
}

#[test]
fn an_if_takes_its_branches_from_its_extra_state() {
    // §3.3: as many ELSIF and ELSE branches as the block's extraState names, an empty condition
    // reading FALSE. Catches an if that counts only the inputs it holds, so it dropped a branch
    // that the editor shows empty.
    let if_block = block(
        "if",
        "controls_if",
        "",
        &[
            ("IF0", get("c", "ready")),
            ("DO0", set("s", "lamp", boolean("t", "TRUE"))),
        ],
    )
    .replace(
        r#""fields": {  }"#,
        r#""extraState": { "elseIfCount": 1, "hasElse": true }"#,
    );
    let (body, warnings) = generated(&workspace(
        &[if_block],
        &[("ready", "BOOL"), ("lamp", "BOOL")],
    ));
    assert!(
        body.ends_with("IF ready THEN\n  lamp := TRUE;\nELSIF FALSE THEN\nELSE\nEND_IF;"),
        "{body}"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_comment_that_mentions_an_address_declares_no_global() {
    // Specification 25 §11.4: the runtime entry declares the addresses that a program names; a
    // comment block only mentions one. Catches the comment rewritten to the address's global and
    // the program gaining an external global for an address it does not use.
    let note = block("note", "comment", r#""TEXT": "lamp is %QX0.0""#, &[]);
    let generated = generate(&workspace(&[note], &[]), "case").expect("a Blockly workspace");
    assert!(
        generated
            .function_block
            .ends_with("(* lamp is %QX0.0 *)\n\nEND_FUNCTION_BLOCK"),
        "{}",
        generated.function_block
    );
    assert!(!generated.function_block.contains("VAR_EXTERNAL"));
    assert_eq!(generated.globals, Vec::new());
}

#[test]
fn math_change_adds_to_its_variable_and_a_comment_is_a_comment() {
    // §3.3: v := (v + delta), an empty DELTA reading 0, the variable typed by the sum (REAL with
    // a REAL delta); a comment block is (* text *), its text unable to end the comment. Catches
    // both blocks lowered as unknown blocks, and a REAL sum declared INT.
    let change = |id: &str, variable: &str, delta: Option<String>| {
        let inputs: Vec<(&str, String)> = delta.into_iter().map(|delta| ("DELTA", delta)).collect();
        block(
            id,
            "math_change",
            &format!(r#""VAR": {{ "id": "var-{variable}" }}"#),
            &inputs,
        )
    };
    let note = block("note", "comment", r#""TEXT": "count *) here""#, &[]);
    let last = then(&change("c3", "level", Some(number("half", "0.5"))), &note);
    let program = then(
        &change("c1", "count", Some(number("one", "1"))),
        &then(&change("c2", "count", None), &last),
    );
    let (body, warnings) = generated(&workspace(&[program], &[("count", ""), ("level", "")]));
    assert_eq!(
        body,
        "\nVAR\n  count : INT;\n  level : REAL;\nEND_VAR\n\n(* Generated from Blockly *)\n\n\
         count := (count + 1);\ncount := (count + 0);\nlevel := (level + REAL#0.5);\n(* count * ) here *)"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

/// A `timer_ton` block named `name` with the variable `q` in `Q` and its inputs (`IN`, `PT`).
fn timer(id: &str, name: &str, q: &str, inputs: &[(&str, String)]) -> String {
    block(
        id,
        "timer_ton",
        &format!(r#""NAME": "{name}", "Q": {{ "id": "var-{q}" }}"#),
        inputs,
    )
}

/// A `counter_ctu` block named `name` with the variable `q` in `Q` and its inputs (`CU`, `R`,
/// `PV`).
fn counter(id: &str, name: &str, q: &str, inputs: &[(&str, String)]) -> String {
    block(
        id,
        "counter_ctu",
        &format!(r#""NAME": "{name}", "Q": {{ "id": "var-{q}" }}"#),
        inputs,
    )
}

#[test]
fn a_timer_calls_its_ton_instance_and_copies_its_q() {
    // §3.3: name(IN := in, PT := pt); and q := name.Q;, with name : TON; declared after the
    // variables; PT a whole number of milliseconds as a TIME literal; the Q variable typed BOOL;
    // an empty IN reads FALSE and an empty PT T#0ms. Catches the earlier lowering (a comment and
    // an unknown-block warning), an instance left undeclared, and PT read as seconds.
    let blink = timer(
        "t1",
        "blink",
        "blink_q",
        &[
            ("PT", number("pt", "500")),
            (
                "IN",
                block("not", "logic_negate", "", &[("BOOL", get("q", "blink_q"))]),
            ),
        ],
    );
    let idle = timer("t2", "idle", "idle_q", &[]);
    let (body, warnings) = generated(&workspace(
        &[then(&blink, &idle)],
        &[("blink_q", ""), ("idle_q", "")],
    ));
    assert_eq!(
        body,
        "\nVAR\n  blink_q : BOOL;\n  idle_q : BOOL;\n  blink : TON;\n  idle : TON;\nEND_VAR\n\n\
         (* Generated from Blockly *)\n\n\
         blink(IN := (NOT blink_q), PT := T#500ms);\nblink_q := blink.Q;\n\
         idle(IN := FALSE, PT := T#0ms);\nidle_q := idle.Q;"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_timer_converts_a_computed_preset_from_milliseconds() {
    // §3.3 with specification 07 §2.3 and §2.4: a value of an integer type T becomes
    // DWORD_TO_TIME(T_TO_DWORD(MAX(pt, 0))), without the MAX for an unsigned type, and a REAL one,
    // a decimal number among them, is rounded to a DINT first, DWORD_TO_TIME(DINT_TO_DWORD(
    // MAX(REAL_TO_DINT(pt), 0))); a negative number is T#0ms, as a TON reads a negative preset as
    // zero; arithmetic over a DINT variable is a DINT. Catches a REAL preset passed through
    // REAL_TO_DWORD, which transfers its bits, a DINT passed to INT_TO_DWORD, which the compiler
    // refuses, a negative preset turned into a timer of 49 days, and a computed preset written as a
    // TIME literal.
    let scaled = block(
        "mul",
        "math_arithmetic",
        r#""OP": "MULTIPLY""#,
        &[("A", get("d", "delay")), ("B", number("k", "1.5"))],
    );
    let seconds = block(
        "secs",
        "math_arithmetic",
        r#""OP": "MULTIPLY""#,
        &[("A", get("s", "secs")), ("B", number("ms", "1000"))],
    );
    let presets = [
        ("a", get("pt1", "delay")),
        ("b", scaled),
        ("c", number("half", "2.5")),
        ("d", get("pt4", "long_delay")),
        ("e", seconds),
        ("f", number("negative", "-5")),
        ("g", get("pt7", "unsigned_delay")),
    ];
    let program = presets
        .into_iter()
        .map(|(name, preset)| {
            timer(
                &format!("t-{name}"),
                name,
                &format!("{name}_q"),
                &[("PT", preset)],
            )
        })
        .rev()
        .reduce(|next, block| then(&block, &next))
        .expect("a chain");
    let mut variables = vec![
        ("delay", "INT"),
        ("long_delay", "DINT"),
        ("secs", "DINT"),
        ("unsigned_delay", "UDINT"),
    ];
    let outputs = ["a_q", "b_q", "c_q", "d_q", "e_q", "f_q", "g_q"];
    variables.extend(outputs.iter().map(|output| (*output, "BOOL")));
    let (body, warnings) = generated(&workspace(&[program], &variables));
    let calls: Vec<&str> = body
        .lines()
        .filter(|line| line.contains("(IN :="))
        .collect();
    assert_eq!(
        calls,
        [
            "a(IN := FALSE, PT := DWORD_TO_TIME(INT_TO_DWORD(MAX(delay, 0))));",
            "b(IN := FALSE, PT := DWORD_TO_TIME(DINT_TO_DWORD(MAX(REAL_TO_DINT((delay * REAL#1.5)), 0))));",
            "c(IN := FALSE, PT := DWORD_TO_TIME(DINT_TO_DWORD(MAX(REAL_TO_DINT(REAL#2.5), 0))));",
            "d(IN := FALSE, PT := DWORD_TO_TIME(DINT_TO_DWORD(MAX(long_delay, 0))));",
            "e(IN := FALSE, PT := DWORD_TO_TIME(DINT_TO_DWORD(MAX((secs * 1000), 0))));",
            "f(IN := FALSE, PT := T#0ms);",
            "g(IN := FALSE, PT := DWORD_TO_TIME(UDINT_TO_DWORD(unsigned_delay)));",
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn a_counter_calls_its_ctu_instance_and_copies_its_q() {
    // §3.3: name(CU := cu, R := r, PV := pv); and q := name.Q;, with name : CTU; declared; an
    // empty CU or R reads FALSE and an empty PV 0; PV is an INT (IEC 61131-3 Table 45), so a REAL
    // one becomes REAL_TO_INT(pv) and a DINT one DINT_TO_INT(pv). Catches the earlier comment, CU
    // and R swapped, and a REAL or a DINT passed to the INT preset, which the compiler refuses.
    let presses = counter(
        "c1",
        "presses",
        "done",
        &[
            ("PV", number("five", "5")),
            ("CU", get("b", "button")),
            ("R", get("r", "clear")),
        ],
    );
    let rounded = counter("c2", "half", "half_q", &[("PV", number("pv", "2.5"))]);
    let idle = counter("c3", "idle", "idle_q", &[]);
    let wide = counter("c4", "wide", "wide_q", &[("PV", get("lim", "limit"))]);
    let (body, warnings) = generated(&workspace(
        &[then(&presses, &then(&rounded, &then(&idle, &wide)))],
        &[
            ("button", "BOOL"),
            ("clear", "BOOL"),
            ("done", ""),
            ("half_q", ""),
            ("idle_q", ""),
            ("limit", "DINT"),
            ("wide_q", ""),
        ],
    ));
    assert_eq!(
        body,
        "\nVAR\n  button : BOOL;\n  clear : BOOL;\n  done : BOOL;\n  half_q : BOOL;\n  idle_q : BOOL;\
         \n  limit : DINT;\n  wide_q : BOOL;\n  presses : CTU;\n  half : CTU;\n  idle : CTU;\n  wide : CTU;\
         \nEND_VAR\n\n(* Generated from Blockly *)\n\n\
         presses(CU := button, R := clear, PV := 5);\ndone := presses.Q;\n\
         half(CU := FALSE, R := FALSE, PV := REAL_TO_INT(REAL#2.5));\nhalf_q := half.Q;\n\
         idle(CU := FALSE, R := FALSE, PV := 0);\nidle_q := idle.Q;\n\
         wide(CU := FALSE, R := FALSE, PV := DINT_TO_INT(limit));\nwide_q := wide.Q;"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn blocks_of_one_name_call_one_instance_and_a_name_must_fit() {
    // §3.3: blocks with one NAME call that one instance, declared once, names compared without
    // case (IEC 61131-3 §6.1.2); a NAME that is no identifier (§6.1.2: a space, a trailing
    // underscore, a keyword), that a variable has, or that names an instance of the other block
    // makes its block a comment and a warning. Catches a second declaration of one instance, also
    // as `Pulse` beside `pulse`, which does not compile, a name the compiler would refuse, and a
    // block dropped without a word.
    let program = then(
        &timer("t1", "pulse", "lamp", &[("PT", number("p1", "100"))]),
        &then(
            &timer("t2", "Pulse", "lamp", &[("PT", number("p2", "200"))]),
            &then(
                &counter("c1", "PULSE", "lamp", &[]),
                &then(
                    &timer("t3", "my timer", "lamp", &[]),
                    &then(
                        &timer("t4", "timer_", "lamp", &[]),
                        &then(
                            &counter("c2", "IF", "lamp", &[]),
                            &timer("t5", "LAMP", "lamp", &[]),
                        ),
                    ),
                ),
            ),
        ),
    );
    let (body, warnings) = generated(&workspace(&[program], &[("lamp", "")]));
    assert_eq!(
        body,
        "\nVAR\n  lamp : BOOL;\n  pulse : TON;\nEND_VAR\n\n(* Generated from Blockly *)\n\n\
         pulse(IN := FALSE, PT := T#100ms);\nlamp := pulse.Q;\n\
         Pulse(IN := FALSE, PT := T#200ms);\nlamp := Pulse.Q;\n\
         (* The CTU block's name PULSE already names a TON *)\n\
         (* The TON block's name is no identifier: 'my timer' *)\n\
         (* The TON block's name is no identifier: 'timer_' *)\n\
         (* The CTU block's name is no identifier: 'IF' *)\n\
         (* The TON block's name LAMP is also a variable's name *)"
    );
    assert_eq!(
        warnings,
        [
            "The CTU block's name PULSE already names a TON",
            "The TON block's name is no identifier: 'my timer'",
            "The TON block's name is no identifier: 'timer_'",
            "The CTU block's name is no identifier: 'IF'",
            "The TON block's name LAMP is also a variable's name",
        ]
    );
}

#[test]
fn a_timer_inside_an_if_keeps_its_call_and_its_q_in_the_branch() {
    // §3.3: a timer block is two statements, the call and the copy of Q, and both belong to the
    // branch that holds the block. Catches the copy of Q left outside the IF, where it would run
    // whether or not the branch calls the timer.
    let guarded = block(
        "if",
        "controls_if",
        "",
        &[
            ("IF0", get("c", "ready")),
            (
                "DO0",
                timer("t", "delay", "done", &[("PT", number("pt", "100"))]),
            ),
        ],
    );
    let (body, warnings) = generated(&workspace(&[guarded], &[("ready", "BOOL"), ("done", "")]));
    assert!(
        body.ends_with(
            "IF ready THEN\n  delay(IN := FALSE, PT := T#100ms);\n  done := delay.Q;\nEND_IF;"
        ),
        "{body}"
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn an_integer_that_does_not_widen_goes_through_its_conversion_beside_a_real() {
    // §3.3: beside a REAL, an operand of an integer type other than SINT and INT goes through
    // `<type>_TO_REAL`, as only those two widen to a REAL implicitly (IEC 61131-3 §6.6.1.6;
    // docs/IEC_DECISIONS.md 2026-07-15); an INT beside a REAL, and two DINTs, stay as they are.
    // Catches `(count * REAL#1.5)` with `count` a DINT, which the variable panel offers and truST
    // refuses, and a conversion written where none is needed.
    let arithmetic = |id: &str, op: &str, a: String, b: String| {
        block(
            id,
            "math_arithmetic",
            &format!(r#""OP": "{op}""#),
            &[("A", a), ("B", b)],
        )
    };
    let compare = |id: &str, a: String, b: String| {
        block(id, "logic_compare", r#""OP": "GT""#, &[("A", a), ("B", b)])
    };
    let program = then(
        &set(
            "s1",
            "scaled",
            arithmetic("a1", "MULTIPLY", get("g1", "count"), number("n1", "1.5")),
        ),
        &then(
            &set(
                "s2",
                "above",
                compare("c2", get("g2a", "count"), get("g2b", "level")),
            ),
            &then(
                &set(
                    "s3",
                    "sum",
                    arithmetic("a3", "ADD", get("g3a", "small"), get("g3b", "level")),
                ),
                &then(
                    &set(
                        "s4",
                        "both",
                        arithmetic("a4", "ADD", get("g4a", "count"), get("g4b", "count")),
                    ),
                    &set(
                        "s5",
                        "share",
                        arithmetic("a5", "MULTIPLY", get("g5", "unsigned"), number("n5", "2.5")),
                    ),
                ),
            ),
        ),
    );
    let (body, warnings) = generated(&workspace(
        &[program],
        &[
            ("count", "DINT"),
            ("level", "REAL"),
            ("small", "INT"),
            ("unsigned", "UDINT"),
            ("scaled", ""),
            ("above", ""),
            ("sum", ""),
            ("both", ""),
            ("share", ""),
        ],
    ));
    assert_eq!(
        body,
        "\nVAR\n  count : DINT;\n  level : REAL;\n  small : INT;\n  unsigned : UDINT;\n  scaled : REAL;\
         \n  above : BOOL;\n  sum : REAL;\n  both : DINT;\n  share : REAL;\nEND_VAR\n\n(* Generated from Blockly *)\n\n\
         scaled := (DINT_TO_REAL(count) * REAL#1.5);\nabove := (DINT_TO_REAL(count) > level);\n\
         sum := (small + level);\nboth := (count + count);\nshare := (UDINT_TO_REAL(unsigned) * REAL#2.5);"
    );
    assert_eq!(warnings, Vec::<String>::new());
}
