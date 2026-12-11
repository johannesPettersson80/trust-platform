//! The description of `trust.toml` (specification 14 §6.6.12) against specification 48 Appendix B,
//! RU-63 and RU-66, the keys that the file's readers take, and the settings of a service that the
//! build accepts.

use serde_json::Value;

use super::super::production_profile;
use super::super::services::SETTINGS;
use super::{trust_toml_schema, PROFILE};
use crate::config::choices::{one_of, tie_mismatch};

/// The table that `schema` describes, through its `$ref` when it has one.
fn table<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
    match schema.get("$ref").and_then(Value::as_str) {
        Some(reference) => &root["$defs"][reference.trim_start_matches("#/$defs/")],
        None => schema,
    }
}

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

/// The schema holds Appendix B's sections, none of which the file must give, and in each the keys
/// that the readers take: `[rust] crate`; `[timing] profile`, `budgets` and `measured`, a
/// measurement's `longest` and `code`, which the build requires, and `device`; a service's
/// settings, the very list that the build accepts, of which a service needs its `heartbeat` and
/// its `credentials` to start; `[resource] name`; a task's `interval` or `event` (RU-66) and its
/// required `priority`; a program instance's `type` and `task`; a global's `type` and its `init`.
/// Wrong behaviour caught: a key that a reader takes without a hover, a service setting described
/// although the build refuses it, or a key shown as optional although its reader refuses the table
/// without it.
#[test]
fn the_schema_describes_the_sections_and_settings_of_appendix_b() {
    let schema = trust_toml_schema();
    assert_eq!(
        keys_and_required(&schema),
        (
            vec![
                "bindings", "globals", "programs", "resource", "rust", "services", "tasks",
                "timing",
            ],
            vec![]
        )
    );
    let section = |name: &str| table(&schema, &schema["properties"][name]);
    let entry = |name: &str| table(&schema, &section(name)["additionalProperties"]);
    assert_eq!(keys_and_required(section("rust")), (vec!["crate"], vec![]));
    assert_eq!(
        keys_and_required(section("timing")),
        (vec!["budgets", "measured", "profile"], vec![])
    );
    let measurement = table(
        &schema,
        &section("timing")["properties"]["measured"]["additionalProperties"]
            ["additionalProperties"],
    );
    assert_eq!(
        keys_and_required(measurement),
        (vec!["code", "device", "longest"], vec!["code", "longest"])
    );
    let mut accepted = SETTINGS.to_vec();
    accepted.sort_unstable();
    assert_eq!(
        keys_and_required(entry("services")),
        (accepted, vec!["credentials", "heartbeat"])
    );
    assert_eq!(
        keys_and_required(section("resource")),
        (vec!["name"], vec!["name"])
    );
    assert_eq!(
        keys_and_required(entry("tasks")),
        (vec!["event", "interval", "priority"], vec!["priority"])
    );
    assert_eq!(
        keys_and_required(entry("programs")),
        (vec!["task", "type"], vec!["task", "type"])
    );
    assert_eq!(
        keys_and_required(entry("globals")),
        (vec!["init", "type"], vec!["type"])
    );
    assert_eq!(
        section("bindings")["additionalProperties"]["type"],
        "string",
        "a binding is a directly represented variable"
    );
}

/// Each of the 28 settings of `trust.toml` has a description, and none points into truST's own
/// documents: its 8 sections; `[rust]` 1 key, `[timing]` 3, a measurement 3, a service 5,
/// `[resource]` 1, a task 3, a program instance 2 and a global 2. Wrong behaviour caught: a setting
/// without hover text, or one that names a specification that the user does not have.
#[test]
fn every_setting_of_trust_toml_has_a_description_for_the_user() {
    let schema = trust_toml_schema();
    let mut tables = vec![("root", &schema)];
    for name in ["rust", "timing", "resource"] {
        tables.push((name, &schema["properties"][name]));
    }
    if let Some(definitions) = schema["$defs"].as_object() {
        tables.extend(
            definitions
                .iter()
                .map(|(name, table)| (name.as_str(), table)),
        );
    }
    let mut count = 0;
    for (table, definition) in tables {
        for (name, property) in definition["properties"].as_object().into_iter().flatten() {
            count += 1;
            let text = property["description"].as_str().unwrap_or_default();
            assert!(!text.trim().is_empty(), "{table}.{name} has no description");
            let lower = text.to_lowercase();
            for internal in ["specification", "checklist", "§"] {
                assert!(
                    !lower.contains(internal),
                    "{table}.{name} names {internal}: {text}"
                );
            }
        }
    }
    assert_eq!(count, 28);
}

/// Each profile that the hover of `[timing] profile` lists is one that the build takes, exactly as
/// written, and the build refuses another one, also `Production` (specification 48 RU-47). Wrong
/// behaviour caught: a hover that offers a profile that stops the build, or that promises that
/// the case does not matter.
#[test]
fn each_profile_that_the_hover_lists_is_one_that_the_build_takes() {
    let schema = trust_toml_schema();
    let timing = &schema["properties"]["timing"]["properties"];
    assert_eq!(timing["profile"]["oneOf"], one_of(&PROFILE));
    assert_eq!(
        tie_mismatch(&PROFILE, production_profile, &[false, true]),
        None
    );
    assert!(production_profile("Production").is_err());
}
