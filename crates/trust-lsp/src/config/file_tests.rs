//! The schema of `trust-lsp.toml` describes every setting that the language server reads from the
//! file, for the hover on the file (specification 14 §6.6.12; specification 25 §12.2).

use serde_json::Value;

use super::trust_lsp_toml_schema;

/// The schema that `schema` names by its `$ref`, or `schema` itself.
fn definition<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
    match schema.get("$ref").and_then(Value::as_str) {
        Some(reference) => &root["$defs"][reference.trim_start_matches("#/$defs/")],
        None => schema,
    }
}

/// The table that `schema` stands for: its definition, or, for a value that is a text or a table,
/// the table.
fn table<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
    let schema = definition(root, schema);
    match schema.get("anyOf").and_then(Value::as_array) {
        Some(branches) => branches
            .iter()
            .map(|branch| definition(root, branch))
            .find(|branch| branch.get("properties").is_some())
            .expect("a branch that is a table"),
        None => schema,
    }
}

fn section<'s>(root: &'s Value, name: &str) -> &'s Value {
    table(root, &root["properties"][name])
}

/// The table of an entry of the list `list` of the table `parent`.
fn entry<'s>(root: &'s Value, parent: &'s Value, list: &str) -> &'s Value {
    table(
        root,
        &definition(root, &parent["properties"][list])["items"],
    )
}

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

/// Each property of the schema's root and of each of its definitions, named `table.property`,
/// with its description.
fn properties(schema: &Value) -> Vec<(String, Option<String>)> {
    let mut tables = vec![("root".to_owned(), schema)];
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

/// `trust-lsp.toml`'s schema holds the file's tables that the language server reads, none of which
/// the file must give, and in each the keys that the language server reads: `[[targets]]` and
/// `[[libraries]]` entries must give their `name` and `path`, a library's dependency in table form
/// its `name`, and a package in `[dependencies]` in table form none of its keys, as the language
/// server reads each. Wrong behaviour caught: a key that the language server reads but the hover
/// does not know, such as `[package] version` of a package's own file, or a key shown as required
/// that the file may leave out, such as a library's `name`, which defaults to its folder's.
#[test]
fn trust_lsp_toml_holds_the_keys_that_the_language_server_reads() {
    let schema = trust_lsp_toml_schema();
    assert_eq!(
        keys_and_required(&schema),
        (
            vec![
                "build",
                "dependencies",
                "dependency_policy",
                "diagnostics",
                "indexing",
                "libraries",
                "package",
                "project",
                "runtime",
                "targets",
                "telemetry",
                "workspace",
            ],
            vec![],
        )
    );
    let sections: [(&str, &[&str]); 9] = [
        (
            "project",
            &["include_paths", "library_paths", "stdlib", "vendor_profile"],
        ),
        ("workspace", &["priority", "visibility"]),
        (
            "indexing",
            &[
                "cache",
                "cache_dir",
                "evict_to_percent",
                "max_files",
                "max_ms",
                "memory_budget_mb",
                "throttle_active_ms",
                "throttle_active_window_ms",
                "throttle_idle_ms",
                "throttle_max_ms",
            ],
        ),
        (
            "diagnostics",
            &[
                "external_paths",
                "rule_pack",
                "severity_overrides",
                "warn_complexity",
                "warn_deprecated",
                "warn_implicit_conversion",
                "warn_missing_else",
                "warn_nondeterminism",
                "warn_numeric_hazards",
                "warn_shadowed",
                "warn_unreachable",
                "warn_unused",
            ],
        ),
        ("runtime", &["control_auth_token", "control_endpoint"]),
        ("telemetry", &["enabled", "flush_every", "path"]),
        (
            "dependency_policy",
            &["allow_http", "allow_ssh", "allowed_git_hosts"],
        ),
        (
            "build",
            &[
                "defines",
                "dependencies_locked",
                "dependencies_offline",
                "dependency_lockfile",
                "flags",
                "profile",
                "target",
            ],
        ),
        ("package", &["version"]),
    ];
    for (name, keys) in sections {
        assert_eq!(
            keys_and_required(section(&schema, name)),
            (keys.to_vec(), vec![]),
            "[{name}]"
        );
    }
    assert_eq!(
        keys_and_required(entry(&schema, &schema, "targets")),
        (vec!["defines", "flags", "name", "profile"], vec!["name"])
    );
    let library = entry(&schema, &schema, "libraries");
    assert_eq!(
        keys_and_required(library),
        (
            vec!["dependencies", "docs", "name", "path", "version"],
            vec!["path"]
        )
    );
    assert_eq!(
        keys_and_required(entry(&schema, library, "dependencies")),
        (vec!["name", "version"], vec!["name"])
    );
    let package = table(
        &schema,
        &schema["properties"]["dependencies"]["additionalProperties"],
    );
    assert_eq!(
        keys_and_required(package),
        (
            vec!["branch", "git", "path", "rev", "tag", "version"],
            vec![]
        )
    );
}

/// Each of `trust-lsp.toml`'s 73 settings has a description, and none points into truST's own
/// documents: 12 tables at the root; `[project]` 4 keys, `[workspace]` 2, `[indexing]` 10,
/// `[diagnostics]` 12, `[runtime]` 2, `[telemetry]` 3, `[dependency_policy]` 3, `[build]` 7,
/// `[package]` 1; a target 4, a library 5, a library's dependency 2 and a package in
/// `[dependencies]` 6. Wrong behaviour caught: a setting without hover text, or one that names a
/// specification that the user does not have.
#[test]
fn every_trust_lsp_toml_setting_has_a_description_for_the_user() {
    let properties = properties(&trust_lsp_toml_schema());
    assert_eq!(properties.len(), 73, "the file's settings: {properties:?}");
    for (name, description) in properties {
        let text = description.unwrap_or_default();
        assert!(!text.trim().is_empty(), "{name} has no description");
        let lower = text.to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!lower.contains(internal), "{name} names {internal}: {text}");
        }
    }
}
