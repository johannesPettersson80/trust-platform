//! The meaning of each value that a hover lists (specification 25 §12.2): in every configuration
//! file and in the settings of every driver, each value of a setting of fixed choices says what it
//! means in a sentence for the user of the file, which begins with a capital letter, a digit or a
//! code span and ends with a full stop, and which names no specification or checklist, as those
//! are for truST's developers.

use serde_json::Value;

/// The schema of each configuration file, and of the settings of each driver that takes settings,
/// each with the name by which a failure names it.
fn schemas() -> Vec<(String, Value)> {
    let mut schemas = vec![
        (
            "runtime.toml".to_owned(),
            trust_runtime::config::runtime_toml_schema(),
        ),
        (
            "io.toml".to_owned(),
            trust_runtime::config::io_toml_schema(),
        ),
        (
            "simulation.toml".to_owned(),
            trust_runtime::simulation::simulation_toml_schema(),
        ),
        ("ads.toml".to_owned(), trust_runtime::ads::ads_toml_schema()),
        (
            "opcua_client.toml".to_owned(),
            trust_runtime::opcua::opcua_client_toml_schema(),
        ),
        (
            "fleet.toml".to_owned(),
            trust_runtime::config::fleet_manifest::fleet_toml_schema(),
        ),
        (
            "trust.toml".to_owned(),
            trust_runtime::native::rust_pous::trust_toml_schema(),
        ),
        (
            "trust-lsp.toml".to_owned(),
            crate::config_documents::settings_file::settings_file_schema(),
        ),
    ];
    for driver in [
        "modbus-tcp",
        "mqtt",
        "gpio",
        "ethercat",
        "analog",
        "pwm",
        "counter",
        "can",
    ] {
        let schema = trust_runtime::config::io_driver_settings_schema(driver).expect(driver);
        schemas.push((format!("io.toml, {driver}"), schema));
    }
    schemas
}

/// Each value of a setting of fixed choices that `schema` holds, the `const` of a branch of a
/// `oneOf`, with what it means, after `at`, where it is.
fn meanings(schema: &Value, at: &str, found: &mut Vec<(String, String)>) {
    match schema {
        Value::Object(map) => {
            if let Some(Value::Array(branches)) = map.get("oneOf") {
                for branch in branches {
                    if let Some(value) = branch.get("const") {
                        let meaning = branch.get("description").and_then(Value::as_str);
                        found.push((format!("{at} {value}"), meaning.unwrap_or("").to_owned()));
                    }
                }
            }
            for (key, child) in map {
                meanings(child, &format!("{at}/{key}"), found);
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                meanings(child, &format!("{at}/{index}"), found);
            }
        }
        _ => {}
    }
}

/// Each value's meaning is a sentence for the user of the file, in every file, a driver's settings
/// and a table of names' entries included. Wrong behaviour caught: a value listed without what it
/// means, a meaning that runs on without a full stop, or one that sends the user to a
/// specification or a checklist.
#[test]
fn each_value_that_a_hover_lists_says_what_it_means_in_a_sentence() {
    let mut found = Vec::new();
    for (file, schema) in schemas() {
        meanings(&schema, &file, &mut found);
    }
    for sample in [
        "runtime.toml",
        "\"token\"",
        "io.toml, modbus-tcp",
        "\"read_coils\"",
        "simulation.toml",
        "\"dropout\"",
        "trust-lsp.toml",
        "\"hint\"",
    ] {
        assert!(
            found.iter().any(|(value, _)| value.contains(sample)),
            "no value found for {sample}"
        );
    }
    for (value, meaning) in &found {
        let begins = meaning.chars().next().is_some_and(|first| {
            first.is_ascii_uppercase() || first.is_ascii_digit() || first == '`'
        });
        assert!(begins && meaning.ends_with('.'), "{value}: {meaning:?}");
        for word in ["specification", "checklist", "§"] {
            assert!(!meaning.contains(word), "{value}: {meaning:?}");
        }
    }
}
