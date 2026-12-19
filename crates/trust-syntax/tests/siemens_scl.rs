//! Specification 53 §10. The normal ST entry point must not change.
use trust_syntax::parser::{parse, parse_scl};
use trust_syntax::syntax::SyntaxKind;

#[test]
fn siemens_reference_fb_parses() {
    let source = "\u{feff}// Ö\r\nFUNCTION_BLOCK \"Edges\"\r\n{ S7_Optimized_Access := 'TRUE' }\r\nVERSION : 0.1\r\nVAR_INPUT pulse : Bool; END_VAR\r\nVAR_OUTPUT total : DInt; END_VAR\r\nBEGIN\r\nIF #pulse THEN #total := #total + DINT#1; END_IF;\r\nEND_FUNCTION_BLOCK";
    let parsed = parse_scl(source);
    assert!(parsed.ok(), "{:?}", parsed.errors());
    assert_eq!(parsed.syntax().text().to_string(), source);
    assert!(!parse(source).ok());
    let root = parsed.syntax();
    let nodes = root.descendants().map(|n| n.kind()).collect::<Vec<_>>();
    assert!(nodes.contains(&SyntaxKind::IfStmt));
    assert!(nodes.contains(&SyntaxKind::AssignStmt));
    assert_eq!(
        nodes.iter().filter(|n| **n == SyntaxKind::NameRef).count(),
        3
    );
}

#[test]
fn iec_wide_text_and_typed_literals_survive() {
    let iec = r#"PROGRAM P VAR wide : WSTRING; END_VAR wide := "motor"; END_PROGRAM"#;
    let ordinary = parse(iec);
    assert!(ordinary.ok());
    assert!(ordinary
        .syntax()
        .descendants_with_tokens()
        .any(|n| n.kind() == SyntaxKind::WideStringLiteral));
    let source = r#"FUNCTION_BLOCK "Inputs" BEGIN #total := "DB".n + DINT#1; END_FUNCTION_BLOCK"#;
    let parsed = parse_scl(source);
    assert!(parsed.ok(), "{:?}", parsed.errors());
    assert!(parsed
        .syntax()
        .descendants()
        .any(|n| n.kind() == SyntaxKind::NameRef && n.text().to_string().trim() == "\"DB\""));
    assert!(parsed
        .syntax()
        .descendants()
        .any(|n| n.kind() == SyntaxKind::Literal && n.text().to_string().trim() == "DINT#1"));
}

#[test]
fn invalid_headers_preserve_offsets_and_the_next_block() {
    for (bad, needle) in [
        ("VERSION : invalid BEGIN", "invalid"),
        ("{unsupported := 'TRUE'} BEGIN", "{unsupported := 'TRUE'}"),
        ("", "END_FUNCTION_BLOCK"),
    ] {
        let text = format!("// ää\r\nFUNCTION_BLOCK \"Broken\" {bad} END_FUNCTION_BLOCK\nFUNCTION_BLOCK \"Next\" BEGIN END_FUNCTION_BLOCK");
        let p = parse_scl(&text);
        assert_eq!(p.syntax().text().to_string(), text);
        assert_eq!(
            &text[std::ops::Range::<usize>::from(p.errors()[0].range)],
            needle
        );
        assert_eq!(p.syntax().children().count(), 2);
    }
    for text in [
        "",
        "// header only",
        "FUNCTION_BLOCK \"x\" BEGIN",
        "DATA_BLOCK \"X\" BEGIN END_DATA_BLOCK",
    ] {
        assert!(!parse_scl(text).ok());
    }
}

#[test]
fn headers_and_regions_preserve_source_and_do_not_hide_statements() {
    let source = r#"FUNCTION_BLOCK "Drive"
TITLE = Transfer, begin and end
{ S7_Optimized_Access := 'FALSE' }
AUTHOR : example
VERSION : 1.0
VAR_OUTPUT pulse : Bool; END_VAR
BEGIN
REGION Input
    REGION Edge
        #pulse := TRUE;
    END_REGION
END_REGION
END_FUNCTION_BLOCK"#;
    let parsed = parse_scl(source);
    assert!(parsed.ok(), "{:?}", parsed.errors());
    assert_eq!(parsed.syntax().text().to_string(), source);
    assert_eq!(
        parsed
            .syntax()
            .descendants()
            .filter(|n| n.kind() == SyntaxKind::AssignStmt)
            .count(),
        1
    );
    for broken in [
        source.replacen("END_REGION", "", 1),
        source.replace("REGION Input", "END_REGION"),
        source.replace("TITLE =", "TITLE :"),
        source.replace("REGION Edge", "REGION Edge #pulse := FALSE;"),
        source.replace("AUTHOR : example", "AUTHOR :"),
    ] {
        assert!(!parse_scl(&broken).ok(), "{broken}");
    }
}
