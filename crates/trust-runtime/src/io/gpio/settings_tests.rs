//! The description of the `gpio` driver's settings (specification 14 §6.6.12; specification 25
//! §12.2) against the keys and the rules of specification 11 §6.5, which the driver takes.

use std::path::PathBuf;

use serde_json::Value;

use super::super::config::{GpioBackendKind, GpioConfig, INPUT_KEYS, KEYS, OUTPUT_KEYS};
use super::{GpioDriver, BACKEND};
use crate::config::choices::{one_of, tie_mismatch};
use crate::error::RuntimeError;

/// The keys of the table that `schema` describes and those that it requires, each sorted.
fn keys_and_required(schema: &Value) -> (Vec<&str>, Vec<&str>) {
    let mut keys: Vec<&str> = schema["properties"]
        .as_object()
        .map(|properties| properties.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    required.sort_unstable();
    (keys, required)
}

/// `keys`, sorted.
fn sorted<'k>(keys: &[&'k str]) -> Vec<&'k str> {
    let mut keys = keys.to_vec();
    keys.sort_unstable();
    keys
}

/// The driver's reading of the `params` table `text`, written as TOML.
fn parsed(text: &str) -> Result<GpioConfig, RuntimeError> {
    GpioConfig::parse(&toml::from_str(text).expect("a TOML table"))
}

/// The schema of the setting at `path` below the root, each step a key or `[]` for a list's
/// entries.
fn setting<'s>(schema: &'s Value, path: &[&str]) -> &'s Value {
    let mut place = schema;
    for step in path {
        place = if *step == "[]" {
            &place["items"]
        } else {
            &place["properties"][*step]
        };
    }
    place
}

/// The description of the setting at `path`, as [`setting`] finds it.
fn described<'s>(schema: &'s Value, path: &[&str]) -> &'s str {
    setting(schema, path)["description"]
        .as_str()
        .unwrap_or_else(|| panic!("{path:?} has no description"))
}

/// The schema describes the keys that specification 11 §6.5 gives the table, an input and an
/// output, which are the keys that the driver takes: `backend`, `chip`, `sysfs_base`, `inputs` and
/// `outputs`; an input's `address`, `line`, `pin`, `invert` and `debounce_ms`; an output's
/// `address`, `line`, `pin`, `invert` and `initial`. Wrong behaviour caught: a key that the driver
/// takes without a hover, or a described key that the driver refuses as unknown.
#[test]
fn the_schema_describes_the_keys_that_the_driver_takes() {
    let schema = GpioDriver::settings_schema();
    let table = ["backend", "chip", "inputs", "outputs", "sysfs_base"];
    let input = ["address", "debounce_ms", "invert", "line", "pin"];
    let output = ["address", "initial", "invert", "line", "pin"];
    let tables: [(&str, &Value, &[&str], &[&str]); 3] = [
        ("the table", &schema, &KEYS, &table),
        (
            "an input",
            &schema["properties"]["inputs"]["items"],
            &INPUT_KEYS,
            &input,
        ),
        (
            "an output",
            &schema["properties"]["outputs"]["items"],
            &OUTPUT_KEYS,
            &output,
        ),
    ];
    for (what, described, taken, expected) in tables {
        assert_eq!(
            keys_and_required(described).0,
            expected,
            "{what} as described"
        );
        assert_eq!(sorted(taken), expected, "{what} as the driver takes it");
    }
}

/// The schema requires what the driver refuses a table without (specification 11 §6.5): nothing
/// at the root, and an entry's `address` and `line`, for which an entry may give `pin`. Wrong
/// behaviour caught: a key called optional that the driver needs, or one called required that
/// the driver does without.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = GpioDriver::settings_schema();
    assert!(keys_and_required(&schema).1.is_empty());
    for list in ["inputs", "outputs"] {
        let entries = &schema["properties"][list]["items"];
        assert_eq!(keys_and_required(entries).1, ["address", "line"], "{list}");
    }
    assert!(parsed("").is_ok(), "a table without keys");
    let (input, output) = ("address = \"%IX0.0\"", "address = \"%QX0.0\"");
    for (list, address) in [("inputs", input), ("outputs", output)] {
        let taken = parsed(&format!("{list} = [{{ {address}, line = 17 }}]"));
        assert!(taken.is_ok(), "{list}: {taken:?}");
        assert_eq!(
            parsed(&format!("{list} = [{{ line = 17 }}]")).map(|_| ()),
            Err(RuntimeError::InvalidConfig(
                "gpio entry missing 'address'".into()
            )),
            "{list} without its address"
        );
        assert_eq!(
            parsed(&format!("{list} = [{{ {address} }}]")).map(|_| ()),
            Err(RuntimeError::InvalidConfig(
                "gpio entry requires 'line' (BCM)".into()
            )),
            "{list} without its line"
        );
    }
    let config = parsed(&format!("inputs = [{{ {input}, pin = 18 }}]")).expect("pin for line");
    assert_eq!(config.inputs[0].line, 18);
}

/// Each of the fifteen settings has a description for the user, which names no specification,
/// checklist or section. Wrong behaviour caught: a hover without words, or one that sends the user
/// to an internal document.
#[test]
fn every_setting_has_a_description_for_the_user() {
    let schema = GpioDriver::settings_schema();
    let mut settings = Vec::new();
    for key in KEYS {
        settings.push(vec![key]);
    }
    for (list, keys) in [("inputs", INPUT_KEYS), ("outputs", OUTPUT_KEYS)] {
        for key in keys {
            settings.push(vec![list, "[]", key]);
        }
    }
    assert_eq!(settings.len(), 5 + 5 + 5);
    for path in settings {
        let text = described(&schema, &path);
        assert!(!text.trim().is_empty(), "{path:?} has no description");
        for word in ["specification", "checklist", "§"] {
            assert!(!text.contains(word), "{path:?} names {word}: {text}");
        }
    }
}

/// Each "Absent: …" of a description is the driver's default for a table that gives only what it
/// must (specification 11 §6.5): the character device `/dev/gpiochip0`, the sysfs folder
/// `/sys/class/gpio`, no inputs or outputs, and an entry neither inverted nor debounced whose
/// output starts low. Wrong behaviour caught: a description that states another default than the
/// driver applies.
#[test]
fn each_default_that_a_description_states_is_the_drivers() {
    let schema = GpioDriver::settings_schema();
    let config = parsed("").expect("a table without keys");
    assert_eq!(config.backend, GpioBackendKind::Chardev);
    assert_eq!(config.chip_path, PathBuf::from("/dev/gpiochip0"));
    assert_eq!(config.sysfs_base, PathBuf::from("/sys/class/gpio"));
    assert!(config.inputs.is_empty() && config.outputs.is_empty());
    let config = parsed(
        "inputs = [{ address = \"%IX0.0\", line = 17 }]\n\
         outputs = [{ address = \"%QX0.0\", line = 27 }]\n",
    )
    .expect("entries with only what they must give");
    let (input, output) = (&config.inputs[0], &config.outputs[0]);
    assert_eq!((input.invert, input.debounce_ms), (false, 0));
    assert_eq!((output.invert, output.initial), (false, false));
    for (path, absent) in [
        (&["backend"][..], "Absent: `chardev`."),
        (&["chip"], "Absent: `/dev/gpiochip0`."),
        (&["sysfs_base"], "Absent: `/sys/class/gpio`."),
        (&["inputs"], "Absent: none."),
        (&["outputs"], "Absent: none."),
        (&["inputs", "[]", "invert"], "Absent: `false`."),
        (&["inputs", "[]", "debounce_ms"], "Absent: `0`."),
        (&["outputs", "[]", "invert"], "Absent: `false`."),
        (&["outputs", "[]", "initial"], "Absent: `false`."),
    ] {
        assert!(described(&schema, path).ends_with(absent), "{path:?}");
    }
}

/// Each word and bound that a description names is the driver's (specification 11 §6.5): the
/// backends that the hover lists, as written and in capitals, and no other word; a line from 0 to
/// 4294967295; an address's bit from 0 to 7; and `invert` as a number, `true` unless 0, or as the
/// text `true`, `false`, `1` or `0` in any case. Wrong behaviour caught: a description that names a
/// word the driver refuses or a bound it does not keep.
#[test]
fn each_word_and_bound_that_a_description_names_is_the_drivers() {
    let schema = GpioDriver::settings_schema();
    assert_eq!(schema["properties"]["backend"]["oneOf"], one_of(&BACKEND));
    let _ = |kind: GpioBackendKind| match kind {
        GpioBackendKind::Chardev | GpioBackendKind::Sysfs => (),
    };
    let forms: [fn(&str) -> String; 2] = [str::to_owned, str::to_ascii_uppercase];
    for written in forms {
        let backend = |text: &str| {
            parsed(&format!("backend = \"{}\"", written(text))).map(|config| config.backend)
        };
        let kinds = [GpioBackendKind::Chardev, GpioBackendKind::Sysfs];
        assert_eq!(tie_mismatch(&BACKEND, backend, &kinds), None);
    }
    let line = described(&schema, &["inputs", "[]", "line"]);
    assert!(line.contains("0 to 4294967295"), "{line}");
    let entry = |line: &str| format!("inputs = [{{ address = \"%IX0.0\", line = {line} }}]");
    assert_eq!(
        parsed(&entry("4294967295")).expect("the last line").inputs[0].line,
        u32::MAX
    );
    for line in ["4294967296", "-1"] {
        assert!(parsed(&entry(line)).is_err(), "line {line}");
    }
    let address = described(&schema, &["inputs", "[]", "address"]);
    assert!(address.contains("whose bit is 0 to 7"), "{address}");
    let bit = |bit: u8| format!("inputs = [{{ address = \"%IX0.{bit}\", line = 17 }}]");
    assert!(parsed(&bit(7)).is_ok());
    assert!(parsed(&bit(8)).is_err());
    let invert = described(&schema, &["inputs", "[]", "invert"]);
    assert!(
        invert.contains("`true` unless 0") && invert.contains("in any case"),
        "{invert}"
    );
    for (written, value) in [
        ("2", true),
        ("0", false),
        ("\"TRUE\"", true),
        ("\" 0 \"", false),
    ] {
        let text = format!("inputs = [{{ address = \"%IX0.0\", line = 17, invert = {written} }}]");
        assert_eq!(
            parsed(&text).expect("an invert").inputs[0].invert,
            value,
            "{written}"
        );
    }
}

/// Each setting is described with the kind of value that the driver reads (specification 11
/// §6.5): text for the backend, the two paths and an address; a whole number or a text for a line
/// and `pin`, because a computer numbers its lines and a chip names its pins; a whole number for
/// `debounce_ms`; `true` or `false` for `invert` and `initial`; a list for `inputs` and `outputs`.
/// Wrong behaviour caught: a hover that offers a kind of value that the driver refuses, such as a
/// number for `chip`, a list for a setting that takes one value, and settings that take no name
/// for a chip's pin.
#[test]
fn each_setting_has_the_kind_of_value_that_the_driver_reads() {
    let schema = GpioDriver::settings_schema();
    let mut kinds = vec![
        (vec!["backend"], "string"),
        (vec!["chip"], "string"),
        (vec!["sysfs_base"], "string"),
        (vec!["inputs"], "array"),
        (vec!["outputs"], "array"),
        (vec!["inputs", "[]", "debounce_ms"], "integer"),
        (vec!["outputs", "[]", "initial"], "boolean"),
    ];
    for list in ["inputs", "outputs"] {
        kinds.push((vec![list, "[]", "address"], "string"));
        kinds.push((vec![list, "[]", "invert"], "boolean"));
        for key in ["line", "pin"] {
            assert_eq!(
                setting(&schema, &[list, "[]", key])["anyOf"],
                serde_json::json!([{ "type": "integer" }, { "type": "string" }]),
                "{list} {key}"
            );
        }
    }
    assert_eq!(kinds.len() + 4, 15);
    for (path, kind) in kinds {
        assert_eq!(setting(&schema, &path)["type"], kind, "{path:?}");
    }
}
