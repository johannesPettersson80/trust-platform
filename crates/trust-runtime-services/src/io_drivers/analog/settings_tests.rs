//! The description of the `analog` driver's settings (specification 14 §6.6.12; specification 25
//! §12.2) against the keys and the rules of specification 11 §6.5, which the driver reads.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde_json::{json, Value};

use super::super::{input_value, AnalogParams, INPUT_KEYS, KEYS, OUTPUT_KEYS};
use super::settings_schema;
use crate::io_drivers::settings_support::{
    assert_described_for_the_user, described, keys_and_required, needed_keys, setting,
};

/// The key of the `params` text `text` that the driver refuses, `None` when it takes the text.
fn refused(text: &str) -> Option<String> {
    AnalogParams::from_json(text).err().map(|error| error.key)
}

/// A table that gives every key of an input and of an output.
fn every_key() -> Value {
    json!({
        "inputs": [{ "address": "%IW0", "line": "GPIO2" }],
        "outputs": [{ "address": "%QW0", "line": "DAC1", "initial": 1500 }]
    })
}

/// The schema describes the keys that specification 11 §6.5 gives the table (`inputs`,
/// `outputs`), an input (`address`, `line`) and an output (`address`, `line`, `initial`), which
/// are the keys that the driver reads, each with the kind of value that the driver reads: a list,
/// text for an address and a line, and a whole number for `initial`. Wrong behaviour caught: a key
/// that the driver reads without a hover, a described key that the driver refuses as unknown, or
/// a hover that offers a kind of value that the driver refuses.
#[test]
fn the_schema_describes_the_keys_that_the_driver_reads_with_their_kinds() {
    let schema = settings_schema();
    let table = ["inputs", "outputs"];
    let input = ["address", "line"];
    let output = ["address", "initial", "line"];
    assert_eq!((KEYS, INPUT_KEYS, OUTPUT_KEYS), (table, input, output));
    assert_eq!(keys_and_required(&schema).0, table);
    assert_eq!(
        keys_and_required(setting(&schema, &["inputs", "[]"])).0,
        input
    );
    assert_eq!(
        keys_and_required(setting(&schema, &["outputs", "[]"])).0,
        output
    );
    for (path, kind) in [
        (&["inputs"][..], "array"),
        (&["outputs"], "array"),
        (&["inputs", "[]", "address"], "string"),
        (&["inputs", "[]", "line"], "string"),
        (&["outputs", "[]", "address"], "string"),
        (&["outputs", "[]", "line"], "string"),
        (&["outputs", "[]", "initial"], "integer"),
    ] {
        assert_eq!(setting(&schema, path)["type"], kind, "{path:?}");
    }
}

/// The schema requires the keys whose absence the driver refuses: an entry's `address` and
/// `line`, and neither list nor an output's `initial`. Wrong behaviour caught: a hover that calls
/// optional a key that the driver needs, or one that calls `initial` required.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = settings_schema();
    let table = every_key();
    let none: [&str; 0] = [];
    assert_eq!(keys_and_required(&schema).1, none);
    assert_eq!(needed_keys(&table, "", "", refused), none);
    for list in ["inputs", "outputs"] {
        let required = keys_and_required(setting(&schema, &[list, "[]"])).1;
        assert_eq!(required, ["address", "line"], "{list}");
        let place = alloc::format!("/{list}/0");
        let prefix = alloc::format!("{list}[0].");
        assert_eq!(needed_keys(&table, &place, &prefix, refused), required);
    }
}

/// Each of the seven settings has a description for the user, and each "Absent: …" is the
/// driver's default for a table that gives only what it must: no inputs or outputs, and an output
/// that starts at 0 mV. Wrong behaviour caught: a hover without words, one that sends the user to
/// an internal document, or one that states another default than the driver applies.
#[test]
fn every_setting_is_described_with_the_drivers_defaults() {
    let schema = settings_schema();
    assert_described_for_the_user(&schema, 7);
    let empty = AnalogParams::from_json("{}");
    let none = AnalogParams {
        inputs: Vec::new(),
        outputs: Vec::new(),
    };
    assert_eq!(empty, Ok(none));
    let output = json!({ "outputs": [{ "address": "%QW0", "line": "DAC1" }] }).to_string();
    let output = AnalogParams::from_json(&output).expect("an output without `initial`");
    assert_eq!(output.outputs[0].initial, 0);
    for (path, absent) in [
        (&["inputs"][..], "Absent: none."),
        (&["outputs"], "Absent: none."),
        (&["outputs", "[]", "initial"], "Absent: `0`."),
    ] {
        assert!(described(&schema, path).ends_with(absent), "{path:?}");
    }
}

/// Each bound and rule that a description names is the driver's (specification 11 §6.5): an
/// output's `initial` from -32768 to 32767; a word of two bytes, so `%IW1` overlaps `%IW0` and
/// `%IW2` does not, and alike for `%QW`; a line used by one entry alone; and an input's millivolts
/// beyond an `INT` read as its limit. Wrong behaviour caught: a description that names a bound or
/// a rule that the driver does not keep.
#[test]
fn each_bound_that_a_description_names_is_the_drivers() {
    let schema = settings_schema();
    let initial = described(&schema, &["outputs", "[]", "initial"]);
    assert!(initial.contains("from -32768 to 32767"), "{initial}");
    let output = |initial: i64| {
        json!({ "outputs": [{ "address": "%QW0", "line": "DAC1", "initial": initial }] })
            .to_string()
    };
    for taken in [-32_768, 32_767] {
        assert_eq!(refused(&output(taken)), None, "{taken}");
    }
    for beyond in [-32_769, 32_768] {
        assert_eq!(
            refused(&output(beyond)).as_deref(),
            Some("outputs[0].initial"),
            "{beyond}"
        );
    }
    for (list, prefix) in [("inputs", "%IW"), ("outputs", "%QW")] {
        let address = described(&schema, &[list, "[]", "address"]);
        let overlap = alloc::format!("`{prefix}1` overlaps `{prefix}0`");
        let apart = alloc::format!("`{prefix}2` is not");
        assert!(
            address.contains(&overlap) && address.contains(&apart),
            "{address}"
        );
        let two = |second: u8| {
            json!({ list: [
                { "address": alloc::format!("{prefix}0"), "line": "A" },
                { "address": alloc::format!("{prefix}{second}"), "line": "B" }
            ] })
            .to_string()
        };
        assert_eq!(refused(&two(1)), Some(alloc::format!("{list}[1].address")));
        assert_eq!(refused(&two(2)), None);
    }
    for list in ["inputs", "outputs"] {
        let line = described(&schema, &[list, "[]", "line"]);
        assert!(
            line.contains("No other entry of the driver uses the same line"),
            "{line}"
        );
    }
    let two_inputs = json!({ "inputs": [
        { "address": "%IW0", "line": "GPIO2" },
        { "address": "%IW2", "line": "GPIO2" }
    ] });
    assert_eq!(
        refused(&two_inputs.to_string()).as_deref(),
        Some("inputs[1].line")
    );
    let shared = json!({
        "inputs": [{ "address": "%IW0", "line": "GPIO2" }],
        "outputs": [{ "address": "%QW0", "line": "GPIO2" }]
    });
    assert_eq!(
        refused(&shared.to_string()).as_deref(),
        Some("outputs[0].line")
    );
    let address = described(&schema, &["inputs", "[]", "address"]);
    assert!(
        address.contains("beyond -32768 or 32767 millivolts reads as that limit"),
        "{address}"
    );
    assert_eq!(
        (input_value(-40_000), input_value(40_000)),
        (-32_768, 32_767)
    );
}
