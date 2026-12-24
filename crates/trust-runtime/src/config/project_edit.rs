//! One TOML writer for the configuration inspector and communication forms.

use super::io_driver_list_edit::remove_list_entry;
use super::table_set::{give_list_heading, list_heading, set_fields, Layout};
use serde_json::{Map, Value};
use toml_edit::DocumentMut;

/// The device settings accepted by the portable runtime.
#[must_use]
pub fn device_settings_schema() -> Value {
    schemars::schema_for!(trust_runtime_services::device_settings::DeviceSettings).into()
}

/// Check a local device draft. Only the actual device can check its available
/// interfaces and clock range when the user explicitly sends the settings.
///
/// # Errors
/// A malformed device setting, without secret values or TOML source lines.
pub fn validate_device_settings(draft: &Value) -> Result<(), String> {
    use trust_runtime_services::device_settings::{DeviceInterfaces, DeviceSettings};
    // Validate the actual device.set payload. Routing a JSON number via a
    // TOML serializer can change its type with serde_json arbitrary precision.
    let settings: DeviceSettings = serde_json::from_value(draft.clone())
        .map_err(|_| "Check the device settings and their types.".to_owned())?;
    settings.check(&DeviceInterfaces {
        model: "project draft",
        wifi: true,
        bluetooth: true,
        ethernet: true,
        crystal_hz: (1, u32::MAX),
    })
}

/// Render changed settings in place, retaining the original spelling, layout
/// and comments of the stored file. The caller validates the result with the
/// reader for the selected file before publishing it.
///
/// # Errors
/// Refuses invalid input or settings that TOML cannot represent.
pub fn edit_project_settings(source: &str, updated: &Map<String, Value>) -> Result<String, String> {
    edit_project_lists(source, updated, &[])
}

/// Keep comments attached to their own entries even when removing an earlier
/// row and editing the next one in a single save. Paths use the indices the
/// user saw at each removal, in order. New entries are appended, so removing
/// one beyond the stored list needs no change to the original document.
///
/// # Errors
/// Rejects invalid source and any result that differs from the requested values.
pub fn edit_project_lists(
    source: &str,
    updated: &Map<String, Value>,
    removed: &[Vec<String>],
) -> Result<String, String> {
    let original = source
        .parse::<toml::Table>()
        .map_err(|_| "Cannot read this TOML file.")?;
    let original =
        serde_json::to_value(original).map_err(|_| "Cannot represent these settings.")?;
    let mut changes = Map::new();
    for (name, value) in updated {
        if original.get(name) != Some(value) {
            changes.insert(name.clone(), value.clone());
        }
    }
    if let Some(fields) = original.as_object() {
        for key in fields.keys().filter(|key| !updated.contains_key(*key)) {
            changes.insert(key.clone(), Value::Null);
        }
    }
    if changes.is_empty() {
        return Ok(source.to_owned());
    }
    if removed.is_empty()
        && let Some(text) = replace_scalars(source, &original, &changes)
    {
        return verify_edit(text, updated);
    }
    // toml_edit attaches the preamble to the first table. Materializing a
    // previously implicit parent (or a new top-level setting) would put it
    // above that preamble. For removals, list_heading instead distinguishes
    // a file heading from comments that belong to the deleted item.
    let prefix = if removed.is_empty() {
        source
            .split_inclusive('\n')
            .take_while(|line| line.trim().is_empty() || line.trim_start().starts_with('#'))
            .map(str::len)
            .sum()
    } else {
        0
    };
    let (heading, body) = source.split_at(prefix);
    let mut doc = body
        .parse::<DocumentMut>()
        .map_err(|_| "Cannot read this TOML file.")?;
    for path in removed {
        remove_entry(doc.as_item_mut(), path);
    }
    let layout = Layout {
        headers: true,
        ..Layout::BY_PLACE
    };
    set_fields(doc.as_table_mut(), &changes, false, layout)?;
    let mut text = heading.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&doc.to_string());
    let text = if source.contains("\r\n") {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text
    };
    verify_edit(text, updated)
}

fn verify_edit(text: String, updated: &Map<String, Value>) -> Result<String, String> {
    let parsed = text
        .parse::<toml::Table>()
        .map_err(|_| "Cannot write these settings as TOML.")?;
    let saved = serde_json::to_value(parsed).map_err(|_| "Cannot verify the changes.")?;
    if saved.as_object() != Some(updated) {
        return Err("The proposed edit would change other settings. No file was written.".into());
    }
    Ok(text)
}

/// The common connection form may have serialized a parsed document.
/// Preserve the source bytes on the same terms as the settings inspector.
/// A structural change already has its own table and list placement.
pub(crate) fn original_layout(before: &str, proposed: &str) -> Option<String> {
    let old = before.parse::<toml::Table>().ok()?;
    let new = proposed.parse::<toml::Table>().ok()?;
    if old.len() != new.len() {
        return None;
    }
    let old = serde_json::to_value(old).ok()?;
    let new = serde_json::to_value(new).ok()?;
    let fields = new.as_object()?;
    let formatted = replace_scalars(before, &old, fields)?;
    verify_edit(formatted, fields).ok()
}

/// For edits to existing values the original file is the template. Reprinting
/// a document can change mixed line endings, dotted keys and the final newline.
/// Keep structural edits on the list/table writer and verify both paths below.
fn replace_scalars(source: &str, original: &Value, changes: &Map<String, Value>) -> Option<String> {
    let doc = toml_edit::Document::parse(source).ok()?;
    let mut edits = Vec::new();
    for (name, value) in changes {
        scalar_edits(
            source,
            doc.as_item().get(name.as_str())?,
            original.get(name)?,
            value,
            &mut edits,
        )?;
    }
    edits.sort_unstable_by_key(|(span, _)| span.start);
    let mut output = source.to_owned();
    for (span, replacement) in edits.into_iter().rev() {
        output.replace_range(span, &replacement);
    }
    Some(output)
}

fn scalar_edits(
    source: &str,
    item: &toml_edit::Item,
    before: &Value,
    after: &Value,
    edits: &mut Vec<(std::ops::Range<usize>, String)>,
) -> Option<()> {
    if before == after {
        return Some(());
    }
    match (before, after) {
        (Value::Object(old), Value::Object(new)) if old.len() == new.len() => {
            for (key, next) in new {
                scalar_edits(source, item.get(key.as_str())?, old.get(key)?, next, edits)?;
            }
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
            for (index, (old, new)) in old.iter().zip(new).enumerate() {
                scalar_edits(source, item.get(index)?, old, new, edits)?;
            }
        }
        (Value::Object(_) | Value::Array(_), _)
        | (_, Value::Object(_) | Value::Array(_) | Value::Null) => return None,
        _ => {
            let span = item.as_value()?.span()?;
            let old = source.get(span.clone())?;
            let replacement = match after {
                Value::String(value)
                    if old.starts_with('\'')
                        && !value.contains('\'')
                        && !value.chars().any(char::is_control) =>
                {
                    format!("'{value}'")
                }
                _ => super::key_edit::toml_value(after).ok()?.to_string(),
            };
            edits.push((span, replacement));
        }
    }
    Some(())
}

fn remove_entry(mut item: &mut toml_edit::Item, path: &[String]) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    for part in parents {
        let next = if item.is_array() || item.is_array_of_tables() {
            part.parse::<usize>().ok().and_then(|i| item.get_mut(i))
        } else {
            item.get_mut(part.as_str())
        };
        let Some(next) = next else { return };
        item = next;
    }
    let Ok(i) = last.parse::<usize>() else { return };
    if let Some(list) = item.as_array_mut()
        && i < list.len()
    {
        if list.len() == 1 {
            list.clear();
        } else {
            remove_list_entry(list, i);
        }
    } else if let Some(tables) = item.as_array_of_tables_mut()
        && i < tables.len()
    {
        let heading = (i == 0).then(|| list_heading(tables)).flatten();
        tables.remove(i);
        give_list_heading(tables, 0, heading);
    }
}

#[cfg(test)]
mod scalar_edit_regression_tests {
    use super::edit_project_settings;
    use serde_json::json;

    #[test]
    fn scalar_spans_preserve_mixed_newlines_quotes_and_comments() {
        // §5.9. Only two values change, even inside a quoted table or an
        // inline mapping. The last line has no newline.
        let source = concat!(
            "# installation\r\n",
            "[equipment.'Main.Pump']\n",
            "title = 'old'  # keep this note\r\n",
            "nested = [[1, 2], [3, 4]]\n",
            "hex_value = 0x0F\r\n",
            "ratio = 1.50",
        );
        let updated = json!({"equipment":{"Main.Pump":{
            "title":"new", "nested":[[1,2],[3,9]], "hex_value":15, "ratio":1.5
        }}});
        let edited = edit_project_settings(source, updated.as_object().unwrap()).unwrap();
        assert_eq!(
            edited,
            source.replace("'old'", "'new'").replace("[3, 4]", "[3, 9]")
        );
    }

    #[test]
    fn a_new_section_gets_its_own_header() {
        // §5.9. The first setting of a section that the file does not have yet. A table that is squeezed
        // into one line above the lists reads like nothing that a person would write.
        let source = "# Our plant\n[[computers]]\naddress = \"192.168.1.30\" # the press\n";
        let updated = json!({
            "computers": [{ "address": "192.168.1.30" }],
            "discover": { "ignored": ["dev:ip:192.168.1.9"], "protocols": ["usb"] },
        });
        let edited = edit_project_settings(source, updated.as_object().unwrap()).unwrap();
        assert_eq!(
            edited,
            format!(
                "{source}\n[discover]\nignored = [\"dev:ip:192.168.1.9\"]\nprotocols = [\"usb\"]\n"
            )
        );
    }

    #[test]
    fn a_new_section_of_a_section_gets_its_own_header() {
        // §5.9. `[runtime.mesh]` in a file that names only other sections of `runtime`: neither the
        // parent nor its other sections change.
        let source = "[runtime.control]\nmode = \"production\" # as delivered\n";
        let updated = json!({ "runtime": {
            "control": { "mode": "production" },
            "mesh": { "enabled": true, "subscribe": { "a/b": "Pump" } },
        }});
        let edited = edit_project_settings(source, updated.as_object().unwrap()).unwrap();
        assert_eq!(
            edited,
            format!(
                "{source}\n[runtime.mesh]\nenabled = true\n\n[runtime.mesh.subscribe]\n\"a/b\" = \"Pump\"\n"
            )
        );
    }

    #[test]
    fn new_string_cannot_inject_a_second_field() {
        // A quote and a line break in a label must stay inside the value.
        let source = "title = 'old'  # trailing note\nnumber = 1.50\n";
        let updated = json!({"title":"It's\ninjected = 42","number":1.5});
        let edited = edit_project_settings(source, updated.as_object().unwrap()).unwrap();
        let reread = edited.parse::<toml::Table>().unwrap();
        assert_eq!(reread.len(), 2);
        assert_eq!(reread["title"].as_str(), Some("It's\ninjected = 42"));
        assert!(edited.ends_with("  # trailing note\nnumber = 1.50\n"));
    }
}
