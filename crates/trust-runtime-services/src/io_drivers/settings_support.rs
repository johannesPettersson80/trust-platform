//! What the tests of the drivers' settings share (specification 25 §12.2): the keys that a table of
//! a schema describes and requires, a setting found by its path, every setting with its
//! description, the keys whose absence a driver refuses, and the values that a setting of fixed
//! choices offers, tied to the driver's check of them.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde_json::Value;

use crate::choices::{one_of, tie_mismatch, Choice};

/// The keys of the table that `schema` describes and those that it requires, each sorted.
pub(crate) fn keys_and_required(schema: &Value) -> (Vec<&str>, Vec<&str>) {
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

/// The setting of `schema` at `path`, whose step `[]` is an entry of a list; `Null` when the
/// schema has none there.
pub(crate) fn setting<'s>(schema: &'s Value, path: &[&str]) -> &'s Value {
    path.iter().fold(schema, |node, step| {
        if *step == "[]" {
            &node["items"]
        } else {
            &node["properties"][*step]
        }
    })
}

/// The description of the setting of `schema` at `path`, empty when it has none.
pub(crate) fn described<'s>(schema: &'s Value, path: &[&str]) -> &'s str {
    setting(schema, path)["description"]
        .as_str()
        .unwrap_or_default()
}

/// Every setting of `schema`, depth first, as its path with `[]` for an entry of a list, and its
/// description.
pub(crate) fn every_setting(schema: &Value) -> Vec<(String, Option<&str>)> {
    let mut found = Vec::new();
    collect(schema, "", &mut found);
    found
}

/// The settings of the table `table` below `prefix`, and those of each list's entries.
fn collect<'s>(table: &'s Value, prefix: &str, found: &mut Vec<(String, Option<&'s str>)>) {
    let Some(properties) = table["properties"].as_object() else {
        return;
    };
    for (key, setting) in properties {
        let path = format!("{prefix}{key}");
        found.push((path.clone(), setting["description"].as_str()));
        collect(setting, &format!("{path}."), found);
        collect(&setting["items"], &format!("{path}[]."), found);
    }
}

/// Asserts that each of the `count` settings of `schema` has a description for the user, which
/// names no specification, checklist or section.
pub(crate) fn assert_described_for_the_user(schema: &Value, count: usize) {
    let settings = every_setting(schema);
    assert_eq!(settings.len(), count, "{settings:?}");
    for (path, text) in settings {
        let text = text.unwrap_or_default();
        assert!(!text.trim().is_empty(), "{path} has no description");
        for word in ["specification", "checklist", "§"] {
            assert!(!text.contains(word), "{path} names {word}: {text}");
        }
    }
}

/// The keys of the table at `place`, a JSON pointer into `table`, whose absence the driver
/// refuses, sorted: `table` is a `params` table that the driver takes, and `refused` reads a
/// `params` text and gives the key that the driver refuses in it, `None` when it takes the text.
/// A key is needed when the table without it is refused for that key, which the refusal names
/// after `prefix`, such as `outputs[0].`; a refusal of another key fails the test.
pub(crate) fn needed_keys<'t>(
    table: &'t Value,
    place: &str,
    prefix: &str,
    refused: impl Fn(&str) -> Option<String>,
) -> Vec<&'t str> {
    assert_eq!(
        refused(&table.to_string()),
        None,
        "the driver takes {table}"
    );
    let keys = table
        .pointer(place)
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("{table} has a table at {place:?}"));
    let mut needed = Vec::new();
    for key in keys.keys() {
        let mut without = table.clone();
        if let Some(entry) = without.pointer_mut(place).and_then(Value::as_object_mut) {
            entry.remove(key);
        }
        match refused(&without.to_string()) {
            None => {}
            Some(refusal) if refusal == format!("{prefix}{key}") => needed.push(key.as_str()),
            Some(other) => panic!("{without} is refused for {other}, not for {prefix}{key}"),
        }
    }
    needed.sort_unstable();
    needed
}

/// Asserts that the setting of `schema` at `path` offers the values of `list`, and that `check`,
/// the driver's check of the setting's value, takes each value and each of its other spellings to
/// the variant at its place in `variants` and refuses a value of none of them.
pub(crate) fn assert_offered<T: PartialEq + core::fmt::Debug, E>(
    schema: &Value,
    path: &[&str],
    list: &[Choice],
    check: impl Fn(&str) -> Result<T, E>,
    variants: &[T],
) {
    let key = path.join(".");
    assert_eq!(setting(schema, path)["oneOf"], one_of(list), "{key}");
    assert_eq!(tie_mismatch(list, check, variants), None, "{key}");
}

/// The forms in which a driver that trims a value, reads it in any case and reads `-` as `_` takes
/// it: as written, in capitals with a space on each side, and with `-` for `_`. A value without `_`
/// is the same in the last form, so a driver that reads `-` only as itself takes it too.
pub(crate) fn forms() -> [fn(&str) -> String; 3] {
    [
        |text| text.into(),
        |text| format!(" {} ", text.to_ascii_uppercase()),
        |text| text.replace('_', "-"),
    ]
}
