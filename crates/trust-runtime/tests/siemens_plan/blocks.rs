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
