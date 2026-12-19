//! Specification 53 §4.1. Test the compiler and CLI together with
//! independent source fragments, including byte offsets after Unicode.

use super::{fs, json, Demo, Value, MAIN};

fn text_at<'a>(source: &'a str, span: &Value) -> &'a str {
    let offset = |end: &str| usize::try_from(span[end].as_u64().unwrap()).unwrap();
    &source[offset("start")..offset("end")]
}

#[test]
fn siemens_counter_has_state_and_typed_operands() {
    let demo = Demo::new();
    let src = format!("// æ中🛠\n{MAIN}")
        .replace("\r\n", "\n")
        .replace("#Count + 1", "#cOuNt + 2")
        .replace('\n', "\r\n");
    fs::write(demo.0.join("src/Main.st"), &src).unwrap();
    let report = demo.report();
    let block = &report["application"]["function_blocks"][0];
    let body = &block["body"];
    assert_eq!(body["status"], "described", "{block}");
    assert_eq!(body["fields"][2]["storage"], "instance");
    let statements = &body["statements"];
    assert_eq!(statements[1]["target"], "LastEnable");
    let value = &statements[0]["then"][0]["value"];
    assert_eq!(value["ty"], "DINT");
    assert_eq!(text_at(&src, &value["span"]), "#cOuNt + 2");
    let add = &value["operation"];
    assert_eq!(add["op"], "add");
    assert_eq!(add["left"]["operation"]["field"], "Count");
    assert_eq!(text_at(&src, &add["left"]["span"]), "#cOuNt");
    assert_eq!(add["right"]["operation"], json!({"op":"dint","value":2}));
    assert_eq!(text_at(&src, &add["right"]["span"]), "2");
}

#[test]
fn unknown_expression_blocks_generation_without_truncating_the_source_preview() {
    let demo = Demo::new();
    let original = MAIN.replace("\r\n", "\n");
    for (from, to, reason, fragment) in [
        ("#Count + 1", "#Count * 2", "binary_operation", "#Count * 2"),
        (
            "END_IF;",
            "ELSE #Count := 0;\nEND_IF;",
            "statement",
            "ELSE #Count := 0;",
        ),
        (
            "LastEnable : BOOL;",
            "LastEnable : BOOL := TRUE;",
            "field_declaration",
            "TRUE",
        ),
        (
            "VAR\n    LastEnable",
            "VAR RETAIN\n    LastEnable",
            "storage_qualifier",
            "VAR RETAIN\n    LastEnable : BOOL;\nEND_VAR",
        ),
    ] {
        let src = original.replace(from, to);
        fs::write(demo.0.join("src/Main.st"), &src).unwrap();
        let report = demo.report();
        let block = &report["application"]["function_blocks"][0];
        let body = &block["body"];
        assert_eq!(body["status"], "unsupported", "{to}: {body}");
        assert_eq!(body["reason"], reason);
        assert_eq!(text_at(&src, &body["span"]), fragment);
        assert!(body.get("statements").is_none());
        assert_eq!(
            report["application"]["bindings"][1]["path"],
            "P1.CountNonZero"
        );
        assert_eq!(report["status"], "incomplete");
    }
}

#[test]
fn hash_global_is_never_reported_as_a_local_read() {
    let demo = Demo::new();
    let src = MAIN.replace("#Count + 1", "#Count + #Delta");
    fs::write(demo.0.join("src/Main.st"), &src).unwrap();
    fs::write(
        demo.0.join("src/Shared.st"),
        "VAR_GLOBAL Delta : DINT; END_VAR",
    )
    .unwrap();
    let report = demo.report();
    let body = &report["application"]["function_blocks"][0]["body"];
    assert_eq!(body["status"], "unsupported", "{body}");
    assert_eq!(body["reason"], "nonlocal_operand");
    assert_eq!(text_at(&src, &body["span"]), "#Delta");
}

#[test]
fn each_root_keeps_its_own_instances_and_ordered_calls() {
    let demo = Demo::new();
    let src = MAIN
        .replace("Counter : FB_EdgeCounter;", "Counter : FB_EdgeCounter;\n    NextCounter : FB_EdgeCounter;")
        .replace("#Counter(Enable := #Pulse);",
            "#Counter(Enable := #Pulse);\n#nextCounter(enable := NOT #Pulse);\n#Counter(Enable := #Pulse);")
        .replace("#Counter.Count", "#NextCounter.cOunt");
    fs::write(demo.0.join("src/Main.st"), &src).unwrap();
    let config = super::CONFIG.replace(
        "PROGRAM P1 WITH Cycle : Main;",
        "PROGRAM P2 WITH Cycle : Main;\nPROGRAM P1 WITH Cycle : Main;",
    );
    fs::write(demo.0.join("src/Configuration.st"), config).unwrap();
    let report = demo.report();
    let app = &report["application"];
    assert_eq!(app["tasks"][0]["programs"], json!(["P2", "P1"]));
    assert_eq!(app["function_blocks"].as_array().unwrap().len(), 1);
    assert_eq!(app["programs"].as_array().unwrap().len(), 1);
    let body = &app["programs"][0]["body"];
    assert_eq!(body["status"], "described", "{body}");
    let statements = body["statements"].as_array().unwrap();
    assert_eq!(statements.len(), 5);
    for (index, instance) in ["Counter", "NextCounter", "Counter"].iter().enumerate() {
        assert_eq!(statements[index]["op"], "call");
        assert_eq!(statements[index]["instance"], *instance);
        assert_eq!(statements[index]["inputs"][0]["parameter"], "Enable");
    }
    let inverted = &statements[1]["inputs"][0]["value"];
    assert_eq!(inverted["operation"]["op"], "not");
    assert_eq!(text_at(&src, &inverted["span"]), "NOT #Pulse");
    assert_eq!(
        statements[3]["value"]["operation"],
        json!({"op":"output","instance":"NextCounter","field":"Count"})
    );
    assert_eq!(statements[4]["value"]["operation"]["op"], "greater");
}

#[test]
fn incomplete_call_never_becomes_a_parameterless_call_or_partial_program() {
    let demo = Demo::new();
    for (from, to, reason) in [
        ("Enable := #Pulse", "#Pulse, #Total", "argument_form"),
        (
            "Enable := #Pulse",
            "Enable := #Pulse, Count => #Total",
            "argument_form",
        ),
        ("Enable := #Pulse", "", "omitted_input"),
        ("#Count + 1", "#Count * 2", "unsupported_block"),
        ("#Total > 0", "1 > 0", "binary_operation"),
    ] {
        fs::write(demo.0.join("src/Main.st"), MAIN.replace(from, to)).unwrap();
        let report = demo.report();
        let body = &report["application"]["programs"][0]["body"];
        assert_eq!(body["status"], "unsupported", "{to}: {body}");
        assert_eq!(body["reason"], reason);
        assert!(body.get("statements").is_none());
    }
}

#[test]
fn cross_file_call_preserves_named_input_order() {
    let demo = Demo::new();
    let (definition, program) = MAIN.split_once("PROGRAM Main").unwrap();
    let block = definition.replacen("Enable : BOOL;", "Enable : BOOL; Second : BOOL;", 1);
    fs::write(demo.0.join("src/Other.st"), block).unwrap();
    let source = format!("PROGRAM Main{program}")
        .replace("Enable := #Pulse", "Second := NOT #Pulse, Enable := #Pulse");
    fs::write(demo.0.join("src/Main.st"), &source).unwrap();
    let report = demo.report();
    let app = &report["application"];
    assert_eq!(app["function_blocks"][0]["file"], "src/Other.st");
    assert_eq!(app["programs"][0]["file"], "src/Main.st");
    let inputs = &app["programs"][0]["body"]["statements"][0]["inputs"];
    assert_eq!(inputs[0]["parameter"], "Second");
    assert_eq!(text_at(&source, &inputs[0]["span"]), "Second := NOT #Pulse");
    assert_eq!(inputs[1]["parameter"], "Enable");
    assert_eq!(text_at(&source, &inputs[1]["span"]), "Enable := #Pulse");
}

#[test]
fn malformed_calls_fail_analysis_before_projection() {
    let demo = Demo::new();
    for (arguments, diagnostic) in [
        ("#Pulse", "E204"),
        ("Enable := #Pulse, Count := #Total", "E205"),
    ] {
        fs::write(
            demo.0.join("src/Main.st"),
            MAIN.replace("Enable := #Pulse", arguments),
        )
        .unwrap();
        let output = demo.preview();
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(message.contains(diagnostic), "{message}");
        assert!(output.stdout.is_empty());
    }
}
