//! Use the same lossless TOML edits as the Web IDE. The validated instance
//! list decides what changed, and the original text supplies the layout.
use serde_json::{json, Value};
use toml_edit::{value, DocumentMut, InlineTable, Item};

use super::{field_error, same_params, CommFieldError, LoadedIoConfig};
use crate::bundle_builder::io_variables::Placed;
use crate::config::{self, IoDriverConfig};

pub(super) fn edited_io(
    loaded: &LoadedIoConfig,
    original: &[IoDriverConfig],
    removed: Option<usize>,
) -> Result<String, CommFieldError> {
    let source = loaded.source.as_deref().unwrap_or_default();
    let drivers = &loaded.drivers;
    let invalid = |e: crate::error::RuntimeError| field_error("io", e.to_string());
    if drivers.is_empty() || original.is_empty() {
        // The last removal leaves "none" as required by comm.apply. A first
        // addition replaces this placeholder rather than adding beside it.
        let mut doc = source
            .parse::<DocumentMut>()
            .map_err(|_| field_error("io", "Invalid io.toml."))?;
        if let Some(io) = doc.get_mut("io").and_then(Item::as_table_like_mut) {
            io.remove("drivers");
            io.remove("driver");
            io.remove("params");
            if drivers.is_empty() {
                io.insert("driver", value("none"));
                io.insert(
                    "params",
                    Item::Value(toml_edit::Value::InlineTable(InlineTable::new())),
                );
            }
        }
        if drivers.is_empty() {
            return Ok(doc.to_string());
        }
        return append_driver(&doc.to_string(), &drivers[0]).map_err(invalid);
    }
    if drivers.len() > original.len() {
        return append_driver(source, &drivers[original.len()]).map_err(invalid);
    }
    if drivers.len() < original.len() {
        let index =
            removed.ok_or_else(|| field_error("instance_id", "Select the driver again."))?;
        return config::remove_io_driver(source, index).map_err(invalid);
    }
    let mut text = source.to_owned();
    for (index, (before, after)) in original.iter().zip(drivers).enumerate() {
        if before.enabled != after.enabled {
            text = config::set_driver_enabled(&text, index, after.enabled).map_err(invalid)?;
        }
        let Value::Object(mut changes) = json!(after.params) else {
            return Err(field_error("params", "Expected driver parameters."));
        };
        let old = json!(before.params);
        changes.retain(|key, value| !same_params(&old[key], value));
        if let Some(existing) = old.as_object() {
            for key in existing
                .keys()
                .filter(|key| after.params.get(*key).is_none())
            {
                changes.insert(key.clone(), Value::Null);
            }
        }
        if !changes.is_empty() {
            text = config::set_io_driver_params(&text, index, &changes).map_err(invalid)?;
        }
    }
    Ok(if text != source && source.contains("\r\n") {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text
    })
}

fn append_driver(
    source: &str,
    driver: &IoDriverConfig,
) -> Result<String, crate::error::RuntimeError> {
    let fields = driver
        .params
        .as_table()
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.to_owned(), json!(value)))
        .collect::<Vec<_>>();
    config::add_io_driver(source, &driver.name, &fields)
}

/// Writes the file and the declarations that follow it as one change.
pub(super) fn save_io(loaded: &LoadedIoConfig, new: &Placed) -> Result<(), String> {
    let current = match std::fs::read_to_string(&loaded.path) {
        Ok(source) => Some(source),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Cannot read io.toml: {e}")),
    };
    if current != loaded.source {
        return Err("io.toml changed. Reopen this connection and try again.".to_string());
    }
    let mut files = new.declared.clone();
    if current.as_deref() != Some(&new.text) {
        files.push((loaded.path.clone(), Some(new.text.clone())));
    }
    super::write_project_files(&files)
}
#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use smol_str::SmolStr;

    use super::*;

    #[test]
    fn render_io_toml_adds_nested_drivers_to_safe_state_only_file() {
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-comm-io-file-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock after epoch")
                .as_nanos()
        ));
        fs::create_dir_all(&root).expect("create temp root");
        let path = root.join("io.toml");
        fs::write(
            &path,
            r#"
# setup note
[io]
safe_state = [{ address = "%QX0.0", value = "FALSE" }]
"#,
        )
        .expect("write input io.toml");

        let params = toml::toml! {
            address = "127.0.0.1:1502"
            unit_id = 1
            input_start = 0
            output_start = 0
            timeout_ms = 500
            on_error = "warn"
        };
        let rendered = append_driver(
            &fs::read_to_string(&path).expect("input"),
            &IoDriverConfig {
                name: SmolStr::new("modbus-tcp"),
                params: toml::Value::Table(params),
                enabled: true,
            },
        )
        .expect("render io.toml");

        assert!(rendered.contains("setup note"), "{rendered}");
        assert!(rendered.contains("[[io.drivers]]"), "{rendered}");
        crate::config::validate_io_toml_text(&rendered).expect("rendered io.toml should validate");
        fs::remove_dir_all(root).ok();
    }
}
