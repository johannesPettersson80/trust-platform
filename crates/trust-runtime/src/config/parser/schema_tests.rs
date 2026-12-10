//! The schema of `runtime.toml` describes every setting that the file accepts, for the language
//! server's hover (specification 14 §6.6.12; specification 25 §12.2).

use serde_json::Value;

use super::runtime_toml_schema;

/// Each property of the schema's root and of each of its definitions, named `table.property`,
/// with its description.
fn properties(schema: &Value) -> Vec<(String, Option<String>)> {
    let mut tables = vec![("runtime.toml".to_owned(), schema)];
    if let Some(definitions) = schema.get("$defs").and_then(Value::as_object) {
        tables.extend(
            definitions
                .iter()
                .map(|(name, table)| (name.clone(), table)),
        );
    }
    let mut found = Vec::new();
    for (table, schema) in tables {
        let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
            continue;
        };
        for (name, property) in properties {
            let description = property.get("description").and_then(Value::as_str);
            found.push((format!("{table}.{name}"), description.map(str::to_owned)));
        }
    }
    found
}

/// The file's three tables are in the schema, and every setting, in every section down to the
/// runtime HMI's users, has a description. Wrong behaviour caught: a setting added without a
/// description, which would then have no hover text.
#[test]
fn every_setting_has_a_description() {
    let schema = runtime_toml_schema();
    let root: Vec<&str> = schema["properties"]
        .as_object()
        .expect("the file's tables")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(root, ["bundle", "resource", "runtime"]);
    let properties = properties(&schema);
    assert!(
        properties
            .iter()
            .any(|(name, _)| name == "UserSection.role"),
        "the runtime HMI's users: {properties:?}"
    );
    let undescribed: Vec<&str> = properties
        .iter()
        .filter(|(_, description)| {
            description
                .as_deref()
                .is_none_or(|text| text.trim().is_empty())
        })
        .map(|(name, _)| name.as_str())
        .collect();
    assert!(
        undescribed.is_empty(),
        "settings without a description: {undescribed:?}"
    );
}

/// The descriptions are written for the user of the file: none points into truST's own
/// specifications or checklists, which the user does not have. Wrong behaviour caught: an internal
/// reference shown in the editor's hover.
#[test]
fn no_description_points_into_trusts_own_documents() {
    for (name, description) in properties(&runtime_toml_schema()) {
        let text = description.unwrap_or_default().to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!text.contains(internal), "{name} names {internal}: {text}");
        }
    }
}

/// The schema of the section at `path` from the file's root, through each definition and the
/// branch of an optional section that holds the section.
fn section<'s>(root: &'s Value, path: &[&str]) -> &'s Value {
    path.iter().fold(root, |schema, name| {
        resolve(root, &schema["properties"][name])
    })
}

fn resolve<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        return resolve(
            root,
            &root["$defs"][reference.trim_start_matches("#/$defs/")],
        );
    }
    let held = schema
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|branches| branches.iter().find(|branch| branch["type"] != "null"));
    match held {
        Some(section) => resolve(root, section),
        None => schema,
    }
}

/// The settings that each persistence backend's table must give, as the `runtime.toml` reference
/// lists them under "Backend tables", are required in the schema, so the hover says so. Wrong
/// behaviour caught: a setting that the runtime refuses to do without, read into an optional field
/// to word its own message, shown as optional.
#[test]
fn each_backends_table_requires_the_keys_that_the_reference_lists() {
    let schema = runtime_toml_schema();
    let remote_sql = ["ca_cert_path", "connection_url_env", "schema", "tls"];
    let backends: [(&str, &[&str]); 6] = [
        ("sqlite", &["path"]),
        ("postgresql", &remote_sql),
        ("timescaledb", &remote_sql),
        (
            "mysql",
            &["ca_cert_path", "connection_url_env", "database", "tls"],
        ),
        ("sqlserver", &remote_sql),
        (
            "influxdb3",
            &[
                "ca_cert_path",
                "database",
                "host_env",
                "max_bytes",
                "spool_path",
                "token_env",
            ],
        ),
    ];
    for (backend, keys) in backends {
        let table = section(&schema, &["runtime", "openot", "persistence", backend]);
        let mut required: Vec<&str> = table["required"]
            .as_array()
            .map(|names| names.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        required.sort_unstable();
        assert_eq!(required, keys, "runtime.openot.persistence.{backend}");
    }
}
