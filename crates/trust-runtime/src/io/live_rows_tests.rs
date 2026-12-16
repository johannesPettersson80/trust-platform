//! The I/O state as Live Values shows it (specification 25 §4.3).

use serde_json::json;

use super::{IoRow, IoSnapshot};

fn entry(address: &str, value: &str, value_type: Option<&str>, source: Option<&str>) -> IoRow {
    IoRow {
        name: Some(format!("name of {address}")),
        address: address.to_owned(),
        source: source.map(str::to_owned),
        value_type: value_type.map(str::to_owned),
        value: value.to_owned(),
        forced: false,
        writable: Some(true),
    }
}

fn inputs(entries: Vec<IoRow>) -> IoSnapshot {
    IoSnapshot {
        scan: Some(7),
        inputs: entries,
        outputs: Vec::new(),
        memory: Vec::new(),
    }
}

/// A truth value is `TRUE` or `FALSE` and a number its digits, `USInt` included; any other value
/// stays as the runtime wrote it. Catches `Bool(true)` in the Value column, and an unsigned short
/// shown as `USInt(5)`, as before 26 October 2026.
#[test]
fn values_are_shown_in_iec_text() {
    let shown = inputs(vec![
        entry("%IX0.0", "Bool(true)", Some("bool"), None),
        entry("%IX0.1", " BOOL(FALSE) ", None, None),
        entry("%IW0", "Int(-12)", Some("int"), None),
        entry("%IB2", "USInt(5)", None, None),
        entry("%ID1", "LReal(2.5)", None, None),
        entry("%IX0.2", "Time(1s)", None, None),
        entry("%IX0.3", "unresolved", None, None),
    ])
    .shown();
    let values: Vec<&str> = shown
        .inputs
        .iter()
        .map(|entry| entry.value.as_str())
        .collect();
    assert_eq!(
        values,
        ["TRUE", "FALSE", "-12", "5", "2.5", "Time(1s)", "unresolved"]
    );
    assert_eq!(shown.scan, Some(7));
    assert_eq!(shown.inputs[0].value_type.as_deref(), Some("BOOL"));
    assert_eq!(shown.inputs[2].value_type.as_deref(), Some("INT"));
    assert_eq!(shown.inputs[0].writable, Some(true));
}

/// The runtime's value type wins, in capitals; without one, the address's size names it, also
/// without a size prefix (`%I0.3` is a bit); a byte window or a global has none. Catches the type
/// taken from the address over the runtime's (`%IW0` declared `INT`), a bit address without a size
/// prefix left without a type, and a global given one.
#[test]
fn a_value_type_is_the_runtimes_else_the_one_its_address_names() {
    let shown = inputs(vec![
        entry("%IW0", "Int(-12)", Some("int"), None),
        entry("%IX0.1", "Bool(true)", None, None),
        entry("%I0.3", "Bool(false)", None, None),
        entry("%IB2", "Byte(5)", None, None),
        entry("%IW4", "Word(7)", None, None),
        entry("%ID8", "DWord(9)", None, None),
        entry("%IL16", "LWord(11)", None, None),
        entry("global:Speed", "Real(1.5)", None, None),
    ])
    .shown();
    let types: Vec<Option<&str>> = shown
        .inputs
        .iter()
        .map(|entry| entry.value_type.as_deref())
        .collect();
    assert_eq!(
        types,
        [
            Some("INT"),
            Some("BOOL"),
            Some("BOOL"),
            Some("BYTE"),
            Some("WORD"),
            Some("DWORD"),
            Some("LWORD"),
            None,
        ]
    );
}

/// An entry without an address or a value is left out, and the globals an ADS tag binds are listed
/// apart, in the order inputs, outputs, memory. Catches an ADS tag shown twice, among the outputs
/// and as an ADS value, and an empty row.
#[test]
fn ads_globals_are_listed_apart() {
    let snapshot = IoSnapshot {
        scan: None,
        inputs: vec![
            entry("", "Bool(true)", None, None),
            entry("%IX0.0", "", None, None),
            entry("global:Speed", "Real(1.5)", None, Some("ADS line1.speed")),
        ],
        outputs: vec![
            entry("global:Mode", "Int(2)", None, Some(" ADS ")),
            entry("global:Other", "Int(3)", None, Some("ADSX")),
            entry("%QX0.0", "Bool(false)", None, Some("ADS tag")),
        ],
        memory: vec![entry("global:Flag", "Bool(true)", None, Some("ads"))],
    };
    let shown = snapshot.shown();
    assert!(shown.inputs.is_empty());
    let addresses = |entries: &[IoRow]| -> Vec<String> {
        entries.iter().map(|entry| entry.address.clone()).collect()
    };
    assert_eq!(addresses(&shown.outputs), ["global:Other", "%QX0.0"]);
    assert_eq!(
        addresses(&shown.ads),
        ["global:Speed", "global:Mode", "global:Flag"]
    );
    assert!(shown.memory.is_empty());
}

/// Specification 11 §6.8.1: `io.read` answers `{"snapshot": null}` before the first scan, else one
/// scan's inputs, outputs and memory, a value as a text or a JSON value and the force marks of that
/// scan. Catches a pre-scan answer read as an error, a JSON value dropped, a type named
/// `value_type` or `type` missed, and an entry without an address kept.
#[test]
fn an_io_read_answer_is_read_whole() {
    assert_eq!(
        IoSnapshot::from_read(&json!({ "snapshot": null })),
        IoSnapshot::default()
    );
    let snapshot = IoSnapshot::from_read(&json!({
        "snapshot": {
            "scan": 12,
            "inputs": [
                { "name": "Start", "address": "%IX0.0", "value": "Bool(true)", "forced": true,
                  "writable": true, "valueType": "BOOL" },
                { "address": "%IW1", "value": 7, "value_type": "INT" },
                { "name": "no address", "value": "Bool(false)" },
            ],
            "outputs": [{ "address": "%QX0.0", "value": "Bool(false)", "type": "BOOL",
                          "source": "main.st" }],
            "memory": [],
        }
    }));
    assert_eq!(snapshot.scan, Some(12));
    assert_eq!(
        snapshot.inputs,
        [
            IoRow {
                name: Some("Start".to_owned()),
                address: "%IX0.0".to_owned(),
                source: None,
                value_type: Some("BOOL".to_owned()),
                value: "Bool(true)".to_owned(),
                forced: true,
                writable: Some(true),
            },
            IoRow {
                name: None,
                address: "%IW1".to_owned(),
                source: None,
                value_type: Some("INT".to_owned()),
                value: "7".to_owned(),
                forced: false,
                writable: None,
            },
        ]
    );
    assert_eq!(snapshot.outputs[0].value_type.as_deref(), Some("BOOL"));
    assert_eq!(snapshot.outputs[0].source.as_deref(), Some("main.st"));
    assert!(snapshot.memory.is_empty());
}
