//! The driver whose setting a key inside `params` in `io.toml` is (specification 25 §12.2): the
//! driver that the key's entry of `[io] drivers` names, by `name` or `driver`, or in the
//! single-driver form the `[io]` table's `driver`. The driver describes its own settings.

use std::ops::Range;

use serde_json::Value;

use super::key_path::{Entries, NamedKey};

/// For a driver's `params` in `io.toml`, or a key inside it: how many of its names reach `params`,
/// all of them for `params` itself, whose hover lists the driver's settings, and the schema of the
/// driver's settings, from the driver that the key's entry names. `None` for any other key, and
/// where the entry names no driver that describes its settings.
pub(super) fn settings_below(key: &NamedKey, entries: &Entries) -> Option<(usize, Value)> {
    let (params, driver) = params_driver(&key.path, key.start, entries)?;
    Some((
        params,
        trust_runtime::config::io_driver_settings_schema(driver)?,
    ))
}

/// For a key inside a driver's `params`, `path` at byte `at`: how many of its names reach
/// `params`, and the driver that the key's entry names. `None` for any other key, and where the
/// entry names no driver.
pub(super) fn params_driver<'a>(
    path: &[String],
    at: usize,
    entries: &'a Entries,
) -> Option<(usize, &'a str)> {
    if path.len() >= 2 && path[..2] == ["io", "params"] {
        Some((2, single_driver(entries)?))
    } else if path.len() >= 3 && path[..3] == ["io", "drivers", "params"] {
        Some((3, entry_driver(at, entries)?))
    } else {
        None
    }
}

/// The driver of the single-driver form: the `[io]` table's `driver`.
fn single_driver(entries: &Entries) -> Option<&str> {
    entries
        .strings
        .iter()
        .find(|(key, ..)| *key == ["io", "driver"])
        .map(|(.., text)| text.as_str())
}

/// The driver that the entry of `[io] drivers` around byte `at` names, by `name` or `driver`. The
/// entry is the inline table of the list that holds the byte, or else the part of the document
/// from the last `[[io.drivers]]` heading before the byte up to the next one.
fn entry_driver(at: usize, entries: &Entries) -> Option<&str> {
    let list = ["io", "drivers"];
    let entry: Range<usize> = match entries
        .inline_entries
        .iter()
        .find(|(key, bytes)| *key == list && bytes.contains(&at))
    {
        Some((_, bytes)) => bytes.clone(),
        None => {
            let headings: Vec<usize> = entries
                .list_headings
                .iter()
                .filter(|(key, _)| *key == list)
                .map(|(_, start)| *start)
                .collect();
            let index = headings.iter().rposition(|start| *start < at)?;
            headings[index]..headings.get(index + 1).copied().unwrap_or(usize::MAX)
        }
    };
    entries
        .strings
        .iter()
        .find(|(key, start, _)| {
            entry.contains(start)
                && (*key == ["io", "drivers", "name"] || *key == ["io", "drivers", "driver"])
        })
        .map(|(.., text)| text.as_str())
}

#[cfg(test)]
#[path = "io_drivers_tests.rs"]
mod tests;
