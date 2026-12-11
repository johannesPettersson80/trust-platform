//! The description of the `pwm` driver's settings (specification 14 §6.6.12; specification 25
//! §12.2) against the keys and the rules of specification 11 §6.5, which the driver reads.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde_json::{json, Value};

use super::super::{duty_nanos, duty_ticks, PwmParams, KEYS, OUTPUT_KEYS};
use super::settings_schema;
use crate::io_drivers::settings_support::{
    assert_described_for_the_user, described, keys_and_required, needed_keys, setting,
};

/// The key of the `params` text `text` that the driver refuses, `None` when it takes the text.
fn refused(text: &str) -> Option<String> {
    PwmParams::from_json(text).err().map(|error| error.key)
}

/// A table whose output gives every key.
fn every_key() -> Value {
    json!({
        "outputs": [{ "address": "%QW0", "line": "GPIO4", "frequency_hz": 1000, "initial": 2500 }]
    })
}

/// An output at `frequency_hz` that starts at `initial`, as a `params` text.
fn output(frequency_hz: i64, initial: i64) -> String {
    json!({ "outputs": [{
        "address": "%QW0", "line": "GPIO4", "frequency_hz": frequency_hz, "initial": initial
    }] })
    .to_string()
}

/// The schema describes the keys that specification 11 §6.5 gives the table (`outputs`) and an
/// output (`address`, `line`, `frequency_hz`, `initial`), which are the keys that the driver
/// reads, each with the kind of value that the driver reads: a list, text for an address and a
/// line, and a whole number for `frequency_hz` and `initial`. Wrong behaviour caught: a key that
/// the driver reads without a hover, a described key that the driver refuses as unknown, or a
/// hover that offers a kind of value that the driver refuses.
#[test]
fn the_schema_describes_the_keys_that_the_driver_reads_with_their_kinds() {
    let schema = settings_schema();
    let table = ["outputs"];
    let output = ["address", "frequency_hz", "initial", "line"];
    assert_eq!((KEYS, OUTPUT_KEYS), (table, output));
    assert_eq!(keys_and_required(&schema).0, table);
    assert_eq!(
        keys_and_required(setting(&schema, &["outputs", "[]"])).0,
        output
    );
    for (path, kind) in [
        (&["outputs"][..], "array"),
        (&["outputs", "[]", "address"], "string"),
        (&["outputs", "[]", "line"], "string"),
        (&["outputs", "[]", "frequency_hz"], "integer"),
        (&["outputs", "[]", "initial"], "integer"),
    ] {
        assert_eq!(setting(&schema, path)["type"], kind, "{path:?}");
    }
}

/// The schema requires the keys whose absence the driver refuses: an output's `address`, `line`
/// and `frequency_hz`, and neither `outputs` nor `initial`. Wrong behaviour caught: a hover that
/// calls `frequency_hz` optional, which the driver needs, or one that calls `initial` required.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = settings_schema();
    let table = every_key();
    let none: [&str; 0] = [];
    assert_eq!(keys_and_required(&schema).1, none);
    assert_eq!(needed_keys(&table, "", "", refused), none);
    let required = keys_and_required(setting(&schema, &["outputs", "[]"])).1;
    assert_eq!(required, ["address", "frequency_hz", "line"]);
    assert_eq!(
        needed_keys(&table, "/outputs/0", "outputs[0].", refused),
        required
    );
}

/// Each of the five settings has a description for the user, and each "Absent: …" is the
/// driver's default for a table that gives only what it must: no outputs, and an output that
/// starts at a duty cycle of 0. Wrong behaviour caught: a hover without words, one that sends the
/// user to an internal document, or one that states another default than the driver applies.
#[test]
fn every_setting_is_described_with_the_drivers_defaults() {
    let schema = settings_schema();
    assert_described_for_the_user(&schema, 5);
    let empty = PwmParams::from_json("{}");
    assert_eq!(
        empty,
        Ok(PwmParams {
            outputs: Vec::new()
        })
    );
    let output = json!({ "outputs": [{ "address": "%QW0", "line": "GPIO4", "frequency_hz": 50 }] });
    let output = PwmParams::from_json(&output.to_string()).expect("an output without `initial`");
    assert_eq!(output.outputs[0].initial, 0);
    for (path, absent) in [
        (&["outputs"][..], "Absent: none."),
        (&["outputs", "[]", "initial"], "Absent: `0`."),
    ] {
        assert!(described(&schema, path).ends_with(absent), "{path:?}");
    }
}

/// Each bound and rule that a description names is the driver's (specification 11 §6.5):
/// `frequency_hz` from 1 to 1000000; `initial` from 0 to 10000; a word of two bytes, so `%QW1`
/// overlaps `%QW0` and `%QW2` does not; a line used by one output alone; and a duty cycle above
/// 10000 driven as 100 %, the whole period and every count of the timer. Wrong behaviour caught: a
/// description that names a bound or a rule that the driver does not keep.
#[test]
fn each_bound_that_a_description_names_is_the_drivers() {
    let schema = settings_schema();
    let frequency = described(&schema, &["outputs", "[]", "frequency_hz"]);
    assert!(frequency.contains("from 1 to 1000000"), "{frequency}");
    for taken in [1, 1_000_000] {
        assert_eq!(refused(&output(taken, 0)), None, "{taken} Hz");
    }
    for beyond in [0, 1_000_001] {
        let refusal = refused(&output(beyond, 0));
        assert_eq!(
            refusal.as_deref(),
            Some("outputs[0].frequency_hz"),
            "{beyond} Hz"
        );
    }
    let initial = described(&schema, &["outputs", "[]", "initial"]);
    assert!(initial.contains("from 0 to 10000"), "{initial}");
    for taken in [0, 10_000] {
        assert_eq!(refused(&output(1000, taken)), None, "{taken}");
    }
    for beyond in [-1, 10_001] {
        let refusal = refused(&output(1000, beyond));
        assert_eq!(refusal.as_deref(), Some("outputs[0].initial"), "{beyond}");
    }
    let address = described(&schema, &["outputs", "[]", "address"]);
    assert!(
        address.contains("`%QW1` overlaps `%QW0`") && address.contains("`%QW2` is not"),
        "{address}"
    );
    let two = |second: u8| {
        json!({ "outputs": [
            { "address": "%QW0", "line": "GPIO4", "frequency_hz": 1000 },
            { "address": format!("%QW{second}"), "line": "GPIO5", "frequency_hz": 1000 }
        ] })
        .to_string()
    };
    assert_eq!(refused(&two(1)).as_deref(), Some("outputs[1].address"));
    assert_eq!(refused(&two(2)), None);
    let line = described(&schema, &["outputs", "[]", "line"]);
    assert!(
        line.contains("No other entry of the driver uses the same line"),
        "{line}"
    );
    let shared = json!({ "outputs": [
        { "address": "%QW0", "line": "GPIO4", "frequency_hz": 1000 },
        { "address": "%QW2", "line": "GPIO4", "frequency_hz": 1000 }
    ] });
    assert_eq!(
        refused(&shared.to_string()).as_deref(),
        Some("outputs[1].line")
    );
    assert!(address.contains("a larger value drives 100 %"), "{address}");
    assert_eq!(duty_nanos(12_000, 1_000_000), 1_000_000);
    assert_eq!(duty_ticks(12_000, 10), 1024);
}
