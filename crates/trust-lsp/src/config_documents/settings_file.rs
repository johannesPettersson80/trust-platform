//! The hover's description of the project's settings file, `trust-lsp.toml`, which two programs
//! read: the language server, for the project's sources, packages, libraries and editor features,
//! and the runtime, when it builds and runs the project. Each describes the settings that it reads,
//! beside the fields that it reads them into, and the hover shows both (specification 14 §6.6.12).

use serde_json::Value;

/// The JSON Schema of the settings file for the hover: the language server's settings and
/// `[package]` ([`crate::config::trust_lsp_toml_schema`]), with the settings that the runtime
/// reads ([`trust_runtime::native::settings_file_schema`]).
pub(super) fn settings_file_schema() -> Value {
    let mut schema = crate::config::trust_lsp_toml_schema();
    add_runtime_settings(&mut schema, &trust_runtime::native::settings_file_schema());
    schema
}

/// Adds to `schema` the sections and settings that `runtime` describes, the runtime's part of the
/// settings file: one that only the runtime reads, such as `[signing]`, with the runtime's
/// description, and one that both read, such as `[project] vendor_profile`, with the language
/// server's description and then the runtime's, each saying what its reader does with it.
fn add_runtime_settings(schema: &mut Value, runtime: &Value) {
    let Some(sections) = runtime["properties"].as_object() else {
        return;
    };
    for (name, section) in sections {
        let runtime_table = definition_name(section).map(|table| &runtime["$defs"][table]);
        let Some(own_table) = definition_name(&schema["properties"][name]) else {
            // A section that only the runtime reads, which it describes alone.
            if let Some(table) = definition_name(section) {
                schema["$defs"][table.as_str()] = runtime["$defs"][table.as_str()].clone();
            }
            schema["properties"][name] = section.clone();
            continue;
        };
        add_description(&mut schema["properties"][name], section);
        let keys = runtime_table.and_then(|table| table["properties"].as_object());
        for (key, setting) in keys.into_iter().flatten() {
            let own = &mut schema["$defs"][&own_table]["properties"][key];
            if own.is_null() {
                *own = setting.clone();
            } else {
                add_description(own, setting);
            }
        }
    }
}

/// The name of the definition that `schema` refers to, as `#/$defs/<name>`.
fn definition_name(schema: &Value) -> Option<String> {
    let reference = schema.get("$ref")?.as_str()?;
    reference.strip_prefix("#/$defs/").map(str::to_owned)
}

/// Adds `other`'s description to `own`'s, as a paragraph of its own.
fn add_description(own: &mut Value, other: &Value) {
    let Some(theirs) = other.get("description").and_then(Value::as_str) else {
        return;
    };
    let text = match own.get("description").and_then(Value::as_str) {
        Some(mine) => format!("{mine}\n\n{theirs}"),
        None => theirs.to_owned(),
    };
    own["description"] = Value::String(text);
}

#[cfg(test)]
#[path = "settings_file_tests.rs"]
mod tests;
