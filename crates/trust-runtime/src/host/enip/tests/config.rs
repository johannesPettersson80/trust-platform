//! Specification 50 §5 item 2: `enip.toml`, its keys, defaults and refusals.

use std::time::Duration;

use super::super::{parse_enip_toml, Access};

/// The file of the specification's own example.
const EXAMPLE: &str = r#"
[[connections]]
name = "line1"
host = "192.168.1.10"
slot = 0

[[connections.points]]
var = "line1_speed"
tag = "Line1_Speed"
access = "read"

[[connections.points]]
var = "line1_setpoint"
tag = "Program:MainProgram.Setpoint"
access = "write"
"#;

/// Catches a default that is not the table's (`port` 44818, `slot` 0, `cycle_ms` 100, `timeout_ms`
/// 1000, `retry_ms` 5000, `access` read) and a point that loses its tag or its access.
#[test]
fn the_specifications_example_reads_with_the_defaults_of_the_table() {
    let config = parse_enip_toml(EXAMPLE).expect("the example is valid");
    assert_eq!(config.connections.len(), 1);
    let line = &config.connections[0];
    assert_eq!(line.name, "line1");
    assert_eq!(line.host, "192.168.1.10");
    assert_eq!(line.port, 44818);
    assert_eq!(line.slot, 0);
    assert_eq!(line.cycle, Duration::from_millis(100));
    assert_eq!(line.timeout, Duration::from_millis(1_000));
    assert_eq!(line.retry, Duration::from_millis(5_000));
    assert_eq!(line.points.len(), 2);
    assert_eq!(line.points[0].var, "line1_speed");
    assert_eq!(line.points[0].tag, "Line1_Speed");
    assert_eq!(line.points[0].access, Access::Read);
    assert_eq!(line.points[1].tag, "Program:MainProgram.Setpoint");
    assert_eq!(line.points[1].access, Access::Write);
    // `access` absent is `read`.
    let bare = EXAMPLE.replace("access = \"read\"\n", "");
    let config = parse_enip_toml(&bare).expect("valid");
    assert_eq!(config.connections[0].points[0].access, Access::Read);
}

/// Catches a `type` that is lost or taken for another one, and a type that no global of a point has.
#[test]
fn a_points_type_is_one_of_the_types_of_a_single_value() {
    let typed = EXAMPLE.replace(
        "tag = \"Line1_Speed\"",
        "tag = \"Line1_Speed\"\ntype = \"real\"",
    );
    let points = &parse_enip_toml(&typed).expect("valid").connections[0].points;
    assert_eq!(points[0].ty, Some("REAL"));
    assert_eq!(points[1].ty, None, "the program declares this one itself");
    let refused = parse_enip_toml(&typed.replace("real", "FLOAT")).expect_err("no IEC type");
    assert!(
        refused
            .to_string()
            .contains("point 'line1_speed': type 'FLOAT': write one of BOOL"),
        "{refused}"
    );
}

/// Catches a refusal that does not name what is wrong: each of these says the connection, the point
/// where there is one, and the key. The numbers are the table's limits: `cycle_ms` at least 10,
/// `timeout_ms` at least 10, `retry_ms` at least 100, `slot` 0 to 255.
#[test]
fn a_refusal_names_the_connection_the_point_and_the_key() {
    let with = |old: &str, new: &str| EXAMPLE.replace(old, new);
    let cases = [
        (
            with("slot = 0", "slot = 256"),
            "connection 'line1': slot 256",
        ),
        (
            with("slot = 0", "cycle_ms = 9"),
            "connection 'line1': cycle_ms 9: write a number from 10",
        ),
        (
            with("slot = 0", "timeout_ms = 9"),
            "connection 'line1': timeout_ms 9",
        ),
        (
            with("slot = 0", "retry_ms = 99"),
            "connection 'line1': retry_ms 99",
        ),
        (
            with("slot = 0", "colour = 3"),
            "connection 'line1': unknown key 'colour'",
        ),
        (
            with("Line1_Speed", "1Speed"),
            "point 'line1_speed': tag '1Speed' is not a tag name",
        ),
        (
            with("access = \"read\"", "access = \"both\""),
            "point 'line1_speed': access 'both'",
        ),
        (
            with("var = \"line1_setpoint\"", "var = \"line1_speed\""),
            "point 'line1_speed': var 'line1_speed' is bound twice",
        ),
    ];
    for (text, expected) in cases {
        let error = parse_enip_toml(&text).expect_err("refused").to_string();
        assert!(error.contains(expected), "wanted '{expected}' in '{error}'");
        assert!(error.starts_with("invalid config: enip.toml: ") || error.contains("enip.toml"));
    }
}

/// Catches a file without a connection or a connection without a point being accepted: neither
/// exchanges anything, and a file the engineer wrote for one is a mistake.
#[test]
fn a_file_without_a_connection_or_a_point_is_refused() {
    assert!(parse_enip_toml("").is_err());
    let error = parse_enip_toml("[[connections]]\nname = \"a\"\nhost = \"10.0.0.1\"\n")
        .expect_err("no points")
        .to_string();
    assert!(error.contains("connection 'a': points"), "{error}");
}

/// Catches two connections of one name being accepted: the name is the link's (`enip:<name>`).
#[test]
fn a_name_is_used_once() {
    let twice = format!("{EXAMPLE}\n{}", EXAMPLE.replace("line1_", "other_"));
    let error = parse_enip_toml(&twice).expect_err("refused").to_string();
    assert!(error.contains("name 'line1' is used twice"), "{error}");
}
