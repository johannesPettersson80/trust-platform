//! Setting and removing keys of a `runtime.toml` text, keeping every other line and comment. The
//! Web IDE's Hardware tab saves a communication link's fields this way (specification 11, "Unified
//! Web IDE hardware and settings interaction contract"): the runtime edits the text that the tab
//! read, and the tab writes the result through its usual save, with the revision or version that
//! it read.

use serde::Deserialize;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};

use crate::error::RuntimeError;

/// A key of `runtime.toml`: `key` in the table `section`, a dotted table name such as
/// `runtime.web`.
#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeTomlKey {
    /// The dotted name of the key's table.
    pub section: String,
    /// The key's name in its table.
    pub key: String,
}

/// A value for a key of `runtime.toml`, given as JSON: a string, a boolean, a number, an array, or
/// an object, which becomes an inline table.
#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeTomlValue {
    /// The dotted name of the key's table.
    pub section: String,
    /// The key's name in its table.
    pub key: String,
    /// The key's new value.
    pub value: serde_json::Value,
}

/// `text` with each value of `set` written at its key, then each key of `remove` removed. A
/// missing table of `set` is created in the form of the table around it; a missing table or key of
/// `remove` is left as it is. Every other line and comment is kept, and so is the comment after a
/// value that is replaced. An inline table that gains or loses a key is laid out again as TOML
/// writes one, `{ a = 1, b = 2 }`.
///
/// # Errors
///
/// Returns an error when `text` is not valid TOML, when a section passes through a key that holds
/// no table, when `set` would replace a table that has a header of its own, or when a value is
/// `null` or a number that TOML cannot hold.
pub fn edit_runtime_toml_keys(
    text: &str,
    set: &[RuntimeTomlValue],
    remove: &[RuntimeTomlKey],
) -> Result<String, RuntimeError> {
    let mut document = text.parse::<DocumentMut>().map_err(|error| {
        RuntimeError::InvalidConfig(format!("runtime.toml does not parse: {error}").into())
    })?;
    for entry in set {
        let value = toml_value(&entry.value)
            .map_err(|reason| invalid(format!("[{}] {}: {reason}", entry.section, entry.key)))?;
        let item = table_for_write(document.as_item_mut(), &entry.section)?;
        if let Some(table) = item.as_table_like_mut() {
            match table.get_mut(&entry.key) {
                Some(Item::Value(old)) => {
                    let mut value = value;
                    *value.decor_mut() = old.decor().clone();
                    *old = value;
                }
                Some(Item::None) | None => {
                    table.insert(&entry.key, Item::Value(value));
                }
                Some(Item::Table(_) | Item::ArrayOfTables(_)) => {
                    return Err(invalid(format!(
                        "[{}] {} is a table; set its keys instead",
                        entry.section, entry.key
                    )));
                }
            }
        }
        format_inline(item);
    }
    for entry in remove {
        if let Some(item) = existing_table(document.as_item_mut(), &entry.section)? {
            if let Some(table) = item.as_table_like_mut() {
                table.remove(&entry.key);
            }
            format_inline(item);
        }
    }
    Ok(super::with_line_ends_of(text, document.to_string()))
}

fn invalid(message: String) -> RuntimeError {
    RuntimeError::InvalidConfig(message.into())
}

/// Lays out an inline table that gained or lost a key as TOML writes one, `{ a = 1, b = 2 }`, so
/// that no space that stood before its closing brace is left before a comma.
pub(super) fn format_inline(item: &mut Item) {
    if let Some(table) = item.as_inline_table_mut() {
        table.fmt();
    }
}

/// The item of the table `section` below `root`, created where it is missing in the form of the
/// table around it: inside an inline table as an inline table, inside a table of dotted keys as
/// dotted keys, elsewhere as a table with a header of its own, which TOML prints after a blank line
/// once the table holds a key.
fn table_for_write<'a>(root: &'a mut Item, section: &str) -> Result<&'a mut Item, RuntimeError> {
    let mut current = root;
    for part in section.split('.') {
        let inline = current.is_inline_table();
        let dotted = current.as_table().is_some_and(Table::is_dotted);
        let table = current
            .as_table_like_mut()
            .ok_or_else(|| not_a_table(section, part))?;
        if !table.contains_key(part) {
            let created = if inline {
                Item::Value(Value::InlineTable(InlineTable::new()))
            } else {
                let mut created = Table::new();
                created.set_implicit(true);
                created.set_dotted(dotted);
                Item::Table(created)
            };
            table.insert(part, created);
            format_inline(current);
        }
        current = current
            .as_table_like_mut()
            .and_then(|table| table.get_mut(part))
            .ok_or_else(|| not_a_table(section, part))?;
    }
    if current.is_table_like() {
        Ok(current)
    } else {
        Err(not_a_table(section, last_part(section)))
    }
}

/// The item of the table `section` below `root`, or `None` when a part of it is missing.
fn existing_table<'a>(
    root: &'a mut Item,
    section: &str,
) -> Result<Option<&'a mut Item>, RuntimeError> {
    let mut current = root;
    for part in section.split('.') {
        let Some(table) = current.as_table_like_mut() else {
            return Err(not_a_table(section, part));
        };
        let Some(next) = table.get_mut(part) else {
            return Ok(None);
        };
        current = next;
    }
    if current.is_table_like() {
        Ok(Some(current))
    } else {
        Err(not_a_table(section, last_part(section)))
    }
}

fn last_part(section: &str) -> &str {
    section.rsplit('.').next().unwrap_or(section)
}

fn not_a_table(section: &str, part: &str) -> RuntimeError {
    invalid(format!("[{section}]: `{part}` holds no table"))
}

/// `value` as a TOML value, or why TOML cannot hold it.
pub(super) fn toml_value(value: &serde_json::Value) -> Result<Value, String> {
    Ok(match value {
        serde_json::Value::Null => {
            return Err("a value cannot be null; remove the key instead".to_string());
        }
        serde_json::Value::Bool(value) => Value::from(*value),
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Value::from(integer)
            } else if number.is_f64() {
                Value::from(number.as_f64().ok_or("a number TOML cannot hold")?)
            } else {
                return Err(format!("{number} is beyond TOML's 64-bit integers"));
            }
        }
        serde_json::Value::String(text) => Value::from(text.as_str()),
        serde_json::Value::Array(items) => {
            let mut array = Array::new();
            for item in items {
                array.push(toml_value(item)?);
            }
            array.fmt();
            Value::Array(array)
        }
        serde_json::Value::Object(fields) => {
            let mut table = InlineTable::new();
            for (key, item) in fields {
                table.insert(key.as_str(), toml_value(item)?);
            }
            table.fmt();
            Value::InlineTable(table)
        }
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const RUNTIME_TOML: &str = r#"# Plant line A
[resource]
name = "LineA" # the PLC name

[runtime.web]
listen = "127.0.0.1:8080" # the address the HMI uses
auth = "local"

[runtime.log]
level = "info"
"#;

    fn set(section: &str, key: &str, value: serde_json::Value) -> RuntimeTomlValue {
        RuntimeTomlValue {
            section: section.to_string(),
            key: key.to_string(),
            value,
        }
    }

    fn key(section: &str, key: &str) -> RuntimeTomlKey {
        RuntimeTomlKey {
            section: section.to_string(),
            key: key.to_string(),
        }
    }

    /// Catches an edit that rewrites the file from its values, which drops the comments, or one
    /// that drops the comment after a replaced value.
    #[test]
    fn values_are_set_in_place_and_every_other_line_and_comment_is_kept() {
        let text = edit_runtime_toml_keys(
            RUNTIME_TOML,
            &[
                set("runtime.web", "listen", json!("0.0.0.0:8080")),
                set("runtime.web", "tls", json!(true)),
            ],
            &[],
        )
        .expect("edit");

        assert_eq!(
            text,
            r#"# Plant line A
[resource]
name = "LineA" # the PLC name

[runtime.web]
listen = "0.0.0.0:8080" # the address the HMI uses
auth = "local"
tls = true

[runtime.log]
level = "info"
"#
        );
    }

    /// Catches a set that fails on a table the file does not have yet, such as the first OPC UA
    /// setting of a project.
    #[test]
    fn a_missing_table_is_created_after_a_blank_line() {
        let text = edit_runtime_toml_keys(
            RUNTIME_TOML,
            &[set("runtime.discovery", "service_name", json!("line-a"))],
            &[],
        )
        .expect("edit");

        assert_eq!(
            text,
            format!("{RUNTIME_TOML}\n[runtime.discovery]\nservice_name = \"line-a\"\n")
        );
    }

    /// The link editor writes a runtime's links and mesh peers as whole lists. Catches arrays or
    /// objects written as strings, and keys of an object written in another form than TOML's
    /// inline table.
    #[test]
    fn arrays_and_objects_become_toml_arrays_and_inline_tables() {
        let text = edit_runtime_toml_keys(
            "[runtime.mesh]\nenabled = true\n",
            &[
                set(
                    "runtime.mesh",
                    "connect",
                    json!(["10.0.0.2:5200", "10.0.0.3:5200"]),
                ),
                set(
                    "runtime.cloud.links",
                    "transports",
                    json!([{ "source": "Cpu", "target": "Edge", "transport": "zenoh" }]),
                ),
                set("runtime.web", "port", json!(8080)),
                set("runtime.retain", "save_ratio", json!(0.5)),
            ],
            &[],
        )
        .expect("edit");

        assert_eq!(
            text,
            "[runtime.mesh]\nenabled = true\nconnect = [\"10.0.0.2:5200\", \"10.0.0.3:5200\"]\n\n[runtime.cloud.links]\ntransports = [{ source = \"Cpu\", target = \"Edge\", transport = \"zenoh\" }]\n\n[runtime.web]\nport = 8080\n\n[runtime.retain]\nsave_ratio = 0.5\n"
        );
    }

    /// Catches a removal that leaves the key, and one that fails on a table the file lacks.
    #[test]
    fn keys_are_removed_and_a_missing_key_or_table_is_left_alone() {
        let text = edit_runtime_toml_keys(
            RUNTIME_TOML,
            &[],
            &[
                key("runtime.web", "auth"),
                key("runtime.web", "tls"),
                key("runtime.mesh", "connect"),
            ],
        )
        .expect("edit");

        assert_eq!(text, RUNTIME_TOML.replace("auth = \"local\"\n", ""));
    }

    /// A key inside an inline table stays in it: catches a new table header for a table that the
    /// file writes inline.
    #[test]
    fn a_key_of_an_inline_table_is_set_inside_it() {
        let text = edit_runtime_toml_keys(
            "[runtime]\nweb = { listen = \"127.0.0.1:8080\" }\n",
            &[
                set("runtime.web", "auth", json!("token")),
                set("runtime.web.tls_files", "cert", json!("web.pem")),
            ],
            &[],
        )
        .expect("edit");

        assert_eq!(
            text,
            "[runtime]\nweb = { listen = \"127.0.0.1:8080\", auth = \"token\", tls_files = { cert = \"web.pem\" } }\n"
        );
    }

    /// A table inside an inline table is created inline, and the inline table around it is laid out
    /// again: catches a header for a table inside an inline table, and the space that stood before
    /// the closing brace left before a comma, `{ listen = "127.0.0.1:8080" , tls_files = … }`.
    #[test]
    fn a_table_created_inside_an_inline_table_is_inline() {
        let text = edit_runtime_toml_keys(
            "[runtime]\nweb = { listen = \"127.0.0.1:8080\" }\n",
            &[set("runtime.web.tls_files", "cert", json!("web.pem"))],
            &[],
        )
        .expect("edit");

        assert_eq!(
            text,
            "[runtime]\nweb = { listen = \"127.0.0.1:8080\", tls_files = { cert = \"web.pem\" } }\n"
        );
    }

    /// A table inside a table of dotted keys is written as dotted keys too: catches a header of its
    /// own for a table that the file writes with dotted keys.
    #[test]
    fn a_table_created_inside_dotted_keys_is_written_with_dotted_keys() {
        let text = edit_runtime_toml_keys(
            "[runtime]\ncloud.profile = \"plant\"\n",
            &[set(
                "runtime.cloud.links",
                "transports",
                json!([{ "source": "Cpu", "target": "Edge", "transport": "realtime" }]),
            )],
            &[],
        )
        .expect("edit");

        assert_eq!(
            text,
            "[runtime]\ncloud.profile = \"plant\"\ncloud.links.transports = [{ source = \"Cpu\", target = \"Edge\", transport = \"realtime\" }]\n"
        );
    }

    /// Catches a value that TOML cannot hold being written, a section through a value being
    /// replaced by a table, and a table with a header of its own being replaced by a value.
    #[test]
    fn a_null_value_a_huge_number_a_section_through_a_value_a_table_and_bad_toml_are_refused() {
        for (set_values, why) in [
            (vec![set("runtime.web", "listen", json!(null))], "null"),
            (
                vec![set("runtime.web", "port", json!(u64::MAX))],
                "beyond 64-bit integers",
            ),
            (
                vec![set("resource.name", "first", json!("x"))],
                "a section through the string resource.name",
            ),
            (
                vec![set("runtime", "web", json!("0.0.0.0:8080"))],
                "the table [runtime.web] replaced by a string",
            ),
        ] {
            assert!(
                edit_runtime_toml_keys(RUNTIME_TOML, &set_values, &[]).is_err(),
                "{why}"
            );
        }
        assert!(
            edit_runtime_toml_keys(RUNTIME_TOML, &[], &[key("resource.name", "first")]).is_err(),
            "a removal through the string resource.name"
        );
        assert!(edit_runtime_toml_keys("not = [valid", &[], &[]).is_err());
    }
}
