//! The description of the `can` driver's settings (specification 14 §6.6.12; specification 25
//! §12.2) against the keys and the rules of specification 11 §6.5, which the driver reads.

use alloc::format;
use alloc::string::{String, ToString};

use serde_json::{json, Value};

use super::super::{CanParams, BIT_RATES, KEYS, RECEIVE_KEYS, TRANSMIT_KEYS};
use super::settings_schema;
use crate::io_drivers::settings_support::{
    assert_described_for_the_user, described, keys_and_required, needed_keys, setting,
};
use crate::io_drivers::OnError;

/// The key of the `params` text `text` that the driver refuses, `None` when it takes the text.
fn refused(text: &str) -> Option<String> {
    CanParams::from_json(text).err().map(|error| error.key)
}

/// A Linux bus whose table, receive and transmit give every key, `tx` and `rx` apart, which a
/// microcontroller gives together.
fn every_key() -> Value {
    json!({
        "line": "can0",
        "bitrate": 500_000,
        "on_error": "warn",
        "receive": [{
            "id": 0x181, "extended": false, "address": "%IB0", "length": 8, "timeout_ms": 100
        }],
        "transmit": [{
            "id": 0x201, "extended": false, "address": "%QB0", "length": 2, "period_ms": 50
        }]
    })
}

/// `bus` with `key` set to `value` in its table at `place`, a JSON pointer, as a `params` text.
fn with(bus: &Value, place: &str, key: &str, value: Value) -> String {
    let mut bus = bus.clone();
    if let Some(table) = bus.pointer_mut(place).and_then(Value::as_object_mut) {
        table.insert(key.into(), value);
    }
    bus.to_string()
}

/// The schema describes the keys that specification 11 §6.5 gives the table, a receive and a
/// transmit, which are the keys that the driver reads, each with the kind of value that the
/// driver reads: text for the controller, its pins and `on_error`, a whole number for the rate, an
/// identifier, a length and a time, `true` or `false` for `extended`, and a list for `receive` and
/// `transmit`. Wrong behaviour caught: a key that the driver reads without a hover, a described
/// key that the driver refuses as unknown, or a hover that offers a kind of value that the driver
/// refuses.
#[test]
fn the_schema_describes_the_keys_that_the_driver_reads_with_their_kinds() {
    let schema = settings_schema();
    let table = [
        "bitrate", "line", "on_error", "receive", "rx", "transmit", "tx",
    ];
    let receive = ["address", "extended", "id", "length", "timeout_ms"];
    let transmit = ["address", "extended", "id", "length", "period_ms"];
    assert_eq!(
        (KEYS, RECEIVE_KEYS, TRANSMIT_KEYS),
        (table, receive, transmit)
    );
    assert_eq!(keys_and_required(&schema).0, table);
    assert_eq!(
        keys_and_required(setting(&schema, &["receive", "[]"])).0,
        receive
    );
    assert_eq!(
        keys_and_required(setting(&schema, &["transmit", "[]"])).0,
        transmit
    );
    let mut kinds = alloc::vec![
        (alloc::vec!["line"], "string"),
        (alloc::vec!["tx"], "string"),
        (alloc::vec!["rx"], "string"),
        (alloc::vec!["bitrate"], "integer"),
        (alloc::vec!["on_error"], "string"),
        (alloc::vec!["receive"], "array"),
        (alloc::vec!["transmit"], "array"),
        (alloc::vec!["receive", "[]", "timeout_ms"], "integer"),
        (alloc::vec!["transmit", "[]", "period_ms"], "integer"),
    ];
    for list in ["receive", "transmit"] {
        kinds.push((alloc::vec![list, "[]", "id"], "integer"));
        kinds.push((alloc::vec![list, "[]", "extended"], "boolean"));
        kinds.push((alloc::vec![list, "[]", "address"], "string"));
        kinds.push((alloc::vec![list, "[]", "length"], "integer"));
    }
    assert_eq!(kinds.len(), 17);
    for (path, kind) in kinds {
        assert_eq!(setting(&schema, &path)["type"], kind, "{path:?}");
    }
}

/// The schema requires the keys whose absence the driver refuses: the table's `line` and
/// `bitrate`; a frame's `id`, `address` and `length`; and a transmit's `period_ms`. A receive's
/// `timeout_ms`, `extended` and `on_error` are optional. Wrong behaviour caught: a hover that
/// calls optional a key that the driver needs, such as `bitrate`, or one that calls `timeout_ms`
/// required.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = settings_schema();
    let bus = every_key();
    let required = keys_and_required(&schema).1;
    assert_eq!(required, ["bitrate", "line"]);
    assert_eq!(needed_keys(&bus, "", "", refused), required);
    for (list, expected) in [
        ("receive", &["address", "id", "length"][..]),
        ("transmit", &["address", "id", "length", "period_ms"]),
    ] {
        let required = keys_and_required(setting(&schema, &[list, "[]"])).1;
        assert_eq!(required, expected, "{list}");
        let (place, prefix) = (format!("/{list}/0"), format!("{list}[0]."));
        assert_eq!(
            needed_keys(&bus, &place, &prefix, refused),
            required,
            "{list}"
        );
    }
}

/// Each of the seventeen settings has a description for the user, and each "Absent: …" is the
/// driver's default for a table that gives only what it must: `fault`, no receives or transmits,
/// an 11-bit identifier, and a receive without a timeout. Wrong behaviour caught: a hover without
/// words, one that sends the user to an internal document, or one that states another default
/// than the driver applies.
#[test]
fn every_setting_is_described_with_the_drivers_defaults() {
    let schema = settings_schema();
    assert_described_for_the_user(&schema, 17);
    let bus = json!({ "line": "can0", "bitrate": 250_000 }).to_string();
    let bus = CanParams::from_json(&bus).expect("a bus with only what it must give");
    assert_eq!(bus.on_error, OnError::Fault);
    assert!(bus.receive.is_empty() && bus.transmit.is_empty());
    let frames = json!({
        "line": "can0", "bitrate": 250_000,
        "receive": [{ "id": 1, "address": "%IB0", "length": 1 }],
        "transmit": [{ "id": 2, "address": "%QB0", "length": 1, "period_ms": 10 }]
    });
    let frames =
        CanParams::from_json(&frames.to_string()).expect("frames with what they must give");
    assert!(!frames.receive[0].id.extended && !frames.transmit[0].id.extended);
    assert_eq!(frames.receive[0].timeout_ms, None);
    for (path, absent) in [
        (&["on_error"][..], "Absent: `fault`."),
        (&["receive"], "Absent: none."),
        (&["transmit"], "Absent: none."),
        (&["receive", "[]", "extended"], "Absent: `false`."),
        (&["transmit", "[]", "extended"], "Absent: `false`."),
        (&["receive", "[]", "timeout_ms"], "Absent: no timeout."),
    ] {
        assert!(described(&schema, path).ends_with(absent), "{path:?}");
    }
}

/// Each word and bound that a description names is the driver's (specification 11 §6.5): the
/// nine rates of `CiA 301` and no other; `on_error` as `fault`, `warn`, `warning` or `ignore`,
/// trimmed and in any case; an identifier to 0x7FF, or to 0x1FFFFFFF with `extended`; a length
/// from 0 to 8; `timeout_ms` and `period_ms` from 1 to 60000. Wrong behaviour caught: a
/// description that names a rate, a word or a bound that the driver does not keep.
#[test]
fn each_word_and_bound_that_a_description_names_is_the_drivers() {
    let schema = settings_schema();
    let bus = every_key();
    let bitrate = described(&schema, &["bitrate"]);
    assert!(
        bitrate.contains("10000, 20000, 50000, 100000, 125000, 250000, 500000, 800000 or 1000000"),
        "{bitrate}"
    );
    assert_eq!(
        BIT_RATES,
        [10_000, 20_000, 50_000, 100_000, 125_000, 250_000, 500_000, 800_000, 1_000_000]
    );
    for rate in BIT_RATES {
        assert_eq!(
            refused(&with(&bus, "", "bitrate", json!(rate))),
            None,
            "{rate}"
        );
    }
    for rate in [0, 9_600, 83_333, 1_000_001] {
        let refusal = refused(&with(&bus, "", "bitrate", json!(rate)));
        assert_eq!(refusal.as_deref(), Some("bitrate"), "{rate}");
    }
    let on_error = described(&schema, &["on_error"]);
    for word in [
        "`fault`",
        "`warn`",
        "`warning`",
        "`ignore`",
        "in any case",
        "on Linux, a send or a receive that the interface fails",
    ] {
        assert!(on_error.contains(word), "{word}");
    }
    for (written, policy) in [
        ("fault", OnError::Fault),
        (" WARNING ", OnError::Warn),
        ("Warn", OnError::Warn),
        ("IGNORE", OnError::Ignore),
    ] {
        let params = CanParams::from_json(&with(&bus, "", "on_error", json!(written)))
            .unwrap_or_else(|error| panic!("{written}: {error}"));
        assert_eq!(params.on_error, policy, "{written}");
    }
    let id = described(&schema, &["receive", "[]", "id"]);
    // The largest 11-bit and 29-bit identifiers, 2^11 - 1 and 2^29 - 1, in both notations.
    assert!(
        id.contains("0 to 0x7FF (2047)") && id.contains("to 0x1FFFFFFF (536870911)"),
        "{id}"
    );
    assert_eq!((0x7FF, 0x1FFF_FFFF), ((1 << 11) - 1, (1 << 29) - 1));
    for (extended, last) in [(false, 0x7FF), (true, 0x1FFF_FFFF)] {
        let mut frame = bus.clone();
        frame["receive"][0]["extended"] = json!(extended);
        assert_eq!(
            refused(&with(&frame, "/receive/0", "id", json!(last))),
            None
        );
        let beyond = refused(&with(&frame, "/receive/0", "id", json!(last + 1)));
        assert_eq!(beyond.as_deref(), Some("receive[0].id"), "{extended}");
    }
    for (list, time) in [("receive", "timeout_ms"), ("transmit", "period_ms")] {
        let place = format!("/{list}/0");
        let length = described(&schema, &[list, "[]", "length"]);
        assert!(length.contains("from 0 to 8"), "{length}");
        for taken in [0, 8] {
            assert_eq!(refused(&with(&bus, &place, "length", json!(taken))), None);
        }
        let refusal = refused(&with(&bus, &place, "length", json!(9)));
        assert_eq!(refusal, Some(format!("{list}[0].length")));
        let text = described(&schema, &[list, "[]", time]);
        assert!(text.contains("1 to 60000"), "{text}");
        for taken in [1, 60_000] {
            assert_eq!(refused(&with(&bus, &place, time, json!(taken))), None);
        }
        for beyond in [0, 60_001] {
            let refusal = refused(&with(&bus, &place, time, json!(beyond)));
            assert_eq!(refusal, Some(format!("{list}[0].{time}")), "{beyond}");
        }
    }
}

/// Each rule that a description names is the driver's (specification 11 §6.5): `tx` and `rx`
/// refused one without the other, as a microcontroller requires both and Linux refuses both
/// (its backend's tests pin these), and never the same pin; two receives, or two transmits, never
/// with the same `id` and `extended`, while a receive and a transmit may share one; and the
/// frames of one list on bytes of their own. Wrong behaviour caught: a description that names a
/// rule that the driver does not keep.
#[test]
fn each_rule_that_a_description_names_is_the_drivers() {
    let schema = settings_schema();
    let bus = every_key();
    let tx = described(&schema, &["tx"]);
    let rx = described(&schema, &["rx"]);
    for pin in [&tx, &rx] {
        assert!(pin.starts_with("On a microcontroller, required:"), "{pin}");
        assert!(pin.contains("Linux refuses it"), "{pin}");
    }
    let pins = |tx: Option<&str>, rx: Option<&str>| {
        let mut bus = every_key();
        bus["line"] = json!("TWAI0");
        for (key, pin) in [("tx", tx), ("rx", rx)] {
            if let Some(pin) = pin {
                bus[key] = json!(pin);
            }
        }
        refused(&bus.to_string())
    };
    assert_eq!(pins(Some("GPIO10"), Some("GPIO11")), None);
    assert_eq!(pins(Some("GPIO10"), None).as_deref(), Some("rx"));
    assert_eq!(pins(None, Some("GPIO11")).as_deref(), Some("tx"));
    assert!(
        tx.contains("No other setting of the driver names the same pin"),
        "{tx}"
    );
    assert_eq!(pins(Some("GPIO10"), Some("GPIO10")).as_deref(), Some("rx"));
    let receive = described(&schema, &["receive"]);
    assert!(
        receive.contains("No two receives have the same `id` and `extended`"),
        "{receive}"
    );
    let transmit = described(&schema, &["transmit"]);
    assert!(
        transmit.contains("a receive may have the same `id`"),
        "{transmit}"
    );
    let mut shared = bus.clone();
    shared["transmit"][0]["id"] = json!(0x181);
    assert_eq!(refused(&shared.to_string()), None);
    for list in ["receive", "transmit"] {
        let first = bus[list][0].clone();
        let mut second = first.clone();
        second["address"] = json!(if list == "receive" { "%IB8" } else { "%QB8" });
        let mut two = bus.clone();
        two[list] = json!([first, second.clone()]);
        assert_eq!(
            refused(&two.to_string()),
            Some(format!("{list}[1].id")),
            "{list}"
        );
        second["extended"] = json!(true);
        two[list] = json!([bus[list][0].clone(), second]);
        assert_eq!(
            refused(&two.to_string()),
            None,
            "{list}: an extended id is another"
        );
    }
    assert!(receive.contains("no two share a byte"), "{receive}");
    let mut overlapping = bus.clone();
    overlapping["receive"] = json!([
        { "id": 1, "address": "%IB0", "length": 8 },
        { "id": 2, "address": "%IB4", "length": 1 }
    ]);
    let refusal = refused(&overlapping.to_string());
    assert_eq!(refusal.as_deref(), Some("receive[1].address"));
    assert!(transmit.contains("no two share a byte"), "{transmit}");
    let mut overlapping = bus.clone();
    overlapping["transmit"] = json!([
        { "id": 1, "address": "%QB0", "length": 8, "period_ms": 100 },
        { "id": 2, "address": "%QB4", "length": 1, "period_ms": 100 }
    ]);
    let refusal = refused(&overlapping.to_string());
    assert_eq!(refusal.as_deref(), Some("transmit[1].address"));
}
