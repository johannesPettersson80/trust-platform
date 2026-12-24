//! The hover's schema of `trust-lsp.toml` holds the settings of both programs that read the file,
//! the language server and the runtime (specification 14 §6.6.12; specification 25 §12.2).

use serde_json::Value;

use super::settings_file_schema;

/// The schema that `schema` names by its `$ref`, or `schema` itself.
fn definition<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
    match schema.get("$ref").and_then(Value::as_str) {
        Some(reference) => &root["$defs"][reference.trim_start_matches("#/$defs/")],
        None => schema,
    }
}

fn keys(schema: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = schema["properties"]
        .as_object()
        .map(|properties| properties.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    keys
}

/// The runtime's keys join the language server's: `[signing]`, a section that only the runtime
/// reads, at the root, with its `key`, and `debug` and `embed_source` in `[build]`, beside the
/// language server's keys there; the file must give none of them. Wrong behaviour caught: a key
/// that the runtime reads, such as `[signing] key`, unknown to the hover, or a runtime section that
/// replaces the language server's section of the same name, which would lose its keys.
#[test]
fn the_runtimes_settings_join_the_language_servers() {
    let schema = settings_file_schema();
    assert_eq!(
        keys(&schema),
        [
            "build",
            "dependencies",
            "dependency_policy",
            "diagnostics",
            "indexing",
            "libraries",
            "native",
            "package",
            "project",
            "runtime",
            "signing",
            "targets",
            "telemetry",
            "workspace",
        ]
    );
    assert!(
        schema.get("required").is_none(),
        "the file requires a section"
    );
    let build = definition(&schema, &schema["properties"]["build"]);
    assert_eq!(
        keys(build),
        [
            "debug",
            "defines",
            "dependencies_locked",
            "dependencies_offline",
            "dependency_lockfile",
            "embed_source",
            "flags",
            "profile",
            "target",
        ]
    );
    let signing = definition(&schema, &schema["properties"]["signing"]);
    assert_eq!(keys(signing), ["key"]);
    for table in [build, signing] {
        assert!(table.get("required").is_none(), "{table}");
    }
}

/// Each of the 79 settings of the hover's schema has a description, and none points into truST's
/// own documents: the language server's 73 and the runtime's `[signing]`, its `key`, and `[build]`
/// `debug` and `embed_source`. Wrong behaviour caught: a runtime setting without hover text, or one
/// that names a specification that the user does not have.
#[test]
fn every_setting_of_the_settings_file_has_a_description_for_the_user() {
    let schema = settings_file_schema();
    let mut tables = vec![("root".to_owned(), &schema)];
    if let Some(definitions) = schema["$defs"].as_object() {
        tables.extend(
            definitions
                .iter()
                .map(|(name, table)| (name.clone(), table)),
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
    assert_eq!(count, 79);
}
