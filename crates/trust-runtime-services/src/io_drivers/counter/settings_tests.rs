//! The description of the `counter` driver's settings (specification 14 §6.6.12; specification
//! 25 §12.2) against the keys and the rules of specification 11 §6.5, which the driver reads.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::mem::discriminant;

use serde_json::{json, Value};

use super::super::{CounterMode, CounterParams, Edge, WideCount, INPUT_KEYS, KEYS};
use super::{settings_schema, EDGE, MODE};
use crate::io_drivers::settings_support::{
    assert_described_for_the_user, assert_offered, described, keys_and_required, needed_keys,
    setting,
};

/// The key of the `params` text `text` that the driver refuses, `None` when it takes the text.
fn refused(text: &str) -> Option<String> {
    CounterParams::from_json(text).err().map(|error| error.key)
}

/// The mode of the one input `input`, a JSON table, as the driver reads it.
fn mode(input: &Value) -> CounterMode {
    let text = json!({ "inputs": [input] }).to_string();
    let params = CounterParams::from_json(&text).unwrap_or_else(|error| panic!("{error}"));
    params.inputs[0].mode.clone()
}

/// The schema describes the keys that specification 11 §6.5 gives the table (`inputs`) and an
/// input (`address`, `line`, `mode`, `edge`, `line_b`), which are the keys that the driver reads,
/// each with the kind of value that the driver reads: a list for `inputs` and text for the rest.
/// Wrong behaviour caught: a key that the driver reads without a hover, a described key that the
/// driver refuses as unknown, or a hover that offers a kind of value that the driver refuses.
#[test]
fn the_schema_describes_the_keys_that_the_driver_reads_with_their_kinds() {
    let schema = settings_schema();
    let table = ["inputs"];
    let input = ["address", "edge", "line", "line_b", "mode"];
    assert_eq!((KEYS, INPUT_KEYS), (table, input));
    assert_eq!(keys_and_required(&schema).0, table);
    assert_eq!(
        keys_and_required(setting(&schema, &["inputs", "[]"])).0,
        input
    );
    assert_eq!(setting(&schema, &["inputs"])["type"], "array");
    for key in input {
        assert_eq!(
            setting(&schema, &["inputs", "[]", key])["type"],
            "string",
            "{key}"
        );
    }
}

/// The schema requires the keys whose absence the driver refuses: an input's `address` and
/// `line`, and not `inputs`, `mode`, `edge` or `line_b`, which a quadrature input may leave out
/// where its hardware counts B itself. Wrong behaviour caught: a hover that calls optional a key
/// that the driver needs, or one that calls `mode` or `line_b` required.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = settings_schema();
    let pulse = json!({ "inputs": [
        { "address": "%ID0", "line": "GPIO5", "mode": "pulse", "edge": "both" }
    ] });
    let none: [&str; 0] = [];
    assert_eq!(keys_and_required(&schema).1, none);
    assert_eq!(needed_keys(&pulse, "", "", refused), none);
    let required = keys_and_required(setting(&schema, &["inputs", "[]"])).1;
    assert_eq!(required, ["address", "line"]);
    assert_eq!(
        needed_keys(&pulse, "/inputs/0", "inputs[0].", refused),
        required
    );
    let quadrature = json!({ "address": "%ID0", "line": "GPIO5", "mode": "quadrature" });
    assert_eq!(mode(&quadrature), CounterMode::Quadrature { line_b: None });
}

/// Each of the six settings has a description for the user, and each "Absent: …" is the driver's
/// default for a table that gives only what it must: no inputs, and an input that counts rising
/// edges. Wrong behaviour caught: a hover without words, one that sends the user to an internal
/// document, or one that states another default than the driver applies.
#[test]
fn every_setting_is_described_with_the_drivers_defaults() {
    let schema = settings_schema();
    assert_described_for_the_user(&schema, 6);
    let empty = CounterParams::from_json("{}");
    assert_eq!(empty, Ok(CounterParams { inputs: Vec::new() }));
    let input = json!({ "address": "%ID0", "line": "GPIO5" });
    assert_eq!(mode(&input), CounterMode::Pulse { edge: Edge::Rising });
    for (path, absent) in [
        (&["inputs"][..], "Absent: none."),
        (&["inputs", "[]", "mode"], "Absent: `pulse`."),
        (&["inputs", "[]", "edge"], "Absent: `rising`."),
    ] {
        assert!(described(&schema, path).ends_with(absent), "{path:?}");
    }
}

/// Each value that the hover lists and each rule that a description names is the driver's
/// (specification 11 §6.5): the modes and the edges that the hover lists, each exactly as written,
/// and a word of none of them or in capitals refused; `edge` refused with `quadrature` and `line_b`
/// with `pulse`; a double word of four bytes, so `%ID2` overlaps `%ID0` and `%ID4` does not; a
/// line, `line_b` among them, used by one input alone; a count that wraps from 4294967295 to 0; and
/// at most 32767 counts of a 16-bit counter between two reads, as one more counts down. Wrong
/// behaviour caught: a description that names a word the driver refuses or a rule it does not keep.
#[test]
fn each_word_and_rule_that_a_description_names_is_the_drivers() {
    let schema = settings_schema();
    let taken = |input: Value| CounterParams::from_json(&json!({ "inputs": [input] }).to_string());
    // A pulse counter refuses `line_b`, which a quadrature counter takes.
    let counting = |mode: &str| {
        taken(json!({ "address": "%ID0", "line": "GPIO5", "line_b": "GPIO7", "mode": mode }))
            .or_else(|_| taken(json!({ "address": "%ID0", "line": "GPIO5", "mode": mode })))
            .map(|params| discriminant(&params.inputs[0].mode))
    };
    assert_offered(
        &schema,
        &["inputs", "[]", "mode"],
        &MODE,
        counting,
        &[
            discriminant(&CounterMode::Pulse { edge: Edge::Rising }),
            discriminant(&CounterMode::Quadrature { line_b: None }),
        ],
    );
    assert_offered(
        &schema,
        &["inputs", "[]", "edge"],
        &EDGE,
        |edge| {
            taken(json!({ "address": "%ID0", "line": "GPIO5", "edge": edge }))
                .map(|params| params.inputs[0].mode.clone())
        },
        &[
            CounterMode::Pulse { edge: Edge::Rising },
            CounterMode::Pulse {
                edge: Edge::Falling,
            },
            CounterMode::Pulse { edge: Edge::Both },
        ],
    );
    let edge_text = described(&schema, &["inputs", "[]", "edge"]);
    let quadrature =
        json!({ "address": "%ID0", "line": "GPIO5", "line_b": "GPIO7", "mode": "quadrature" });
    let one = |input: Value| json!({ "inputs": [input] }).to_string();
    for (key, value) in [("mode", "Pulse"), ("edge", "RISING")] {
        let input = json!({ "address": "%ID0", "line": "GPIO5", key: value });
        let refusal = refused(&one(input));
        assert_eq!(refusal, Some(format!("inputs[0].{key}")), "{value}");
    }
    assert!(
        edge_text.contains("`quadrature` counter counts every edge"),
        "{edge_text}"
    );
    let mut with_edge = quadrature.clone();
    with_edge["edge"] = json!("both");
    assert_eq!(refused(&one(with_edge)).as_deref(), Some("inputs[0].edge"));
    let line_b = described(&schema, &["inputs", "[]", "line_b"]);
    assert!(
        line_b.contains("`pulse` counter counts one line"),
        "{line_b}"
    );
    let pulse_b = json!({ "address": "%ID0", "line": "GPIO5", "line_b": "GPIO7" });
    assert_eq!(refused(&one(pulse_b)).as_deref(), Some("inputs[0].line_b"));
    let address = described(&schema, &["inputs", "[]", "address"]);
    assert!(
        address.contains("`%ID2` overlaps `%ID0`") && address.contains("`%ID4` is not"),
        "{address}"
    );
    let two = |second: u8, line_b: &str| {
        json!({ "inputs": [
            { "address": "%ID0", "line": "GPIO5" },
            {
                "address": format!("%ID{second}"),
                "line": "GPIO6",
                "line_b": line_b,
                "mode": "quadrature"
            }
        ] })
        .to_string()
    };
    assert_eq!(
        refused(&two(2, "GPIO7")).as_deref(),
        Some("inputs[1].address")
    );
    assert_eq!(refused(&two(4, "GPIO7")), None);
    assert!(
        line_b.contains("No other entry of the driver uses the same line"),
        "{line_b}"
    );
    assert_eq!(
        refused(&two(4, "GPIO5")).as_deref(),
        Some("inputs[1].line_b")
    );
    assert!(address.contains("wraps from 4294967295 to 0"), "{address}");
    let mut count = WideCount {
        last: 0,
        total: u32::MAX,
    };
    assert_eq!(count.update(1), 0);
    let inputs = described(&schema, &["inputs"]);
    assert!(inputs.contains("at most 32767 counts"), "{inputs}");
    assert_eq!(WideCount::new(0).update(32_767), 32_767);
    assert_eq!(WideCount::new(0).update(-32_768), u32::MAX - 32_767);
}
