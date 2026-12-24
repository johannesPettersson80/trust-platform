//! Giving the values of I/O devices their places in an `io.toml` text, keeping every other line and
//! comment (specification 11, "Values by name").

use serde_json::{json, Map, Value as Json};
use toml_edit::{DocumentMut, Item};

use super::io_driver_edit::driver_item;
use super::key_edit::format_inline;
use super::table_set::{set_fields, Layout};
use crate::error::RuntimeError;

/// The place that a value of a device takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValuePlace {
    /// The device's place among the drivers of the file, the first at 0.
    pub(crate) driver: usize,
    /// The list of its parameters that holds the value.
    pub(crate) list: &'static str,
    /// The value's place in that list.
    pub(crate) index: usize,
    /// The first byte in the process image.
    pub(crate) byte: u32,
    /// The bit of that byte, for a value of one bit.
    pub(crate) bit: Option<u8>,
}

/// `text`, an `io.toml`, with the places of `values`, and with the address of each safe output of
/// `safe`, which names it by its place among the entries of `io.safe_state`.
///
/// # Errors
///
/// Returns an error when `text` does not parse or holds no such value or safe output. No error quotes
/// `text`, which may hold credentials.
pub(crate) fn place_io_values(
    text: &str,
    values: &[ValuePlace],
    safe: &[(usize, String)],
) -> Result<String, RuntimeError> {
    if values.is_empty() && safe.is_empty() {
        return Ok(text.to_owned());
    }
    let mut document: DocumentMut = text.parse().map_err(|_| missing("a readable text"))?;
    for value in values {
        let entry = driver_item(&mut document, value.driver)?
            .get_mut("params")
            .and_then(|params| params.get_mut(value.list))
            .and_then(|list| list.get_mut(value.index))
            .ok_or_else(|| missing(value.list))?;
        let mut fields = Map::from_iter([("image_offset".to_owned(), json!(value.byte))]);
        if let Some(bit) = value.bit {
            fields.insert("image_bit".to_owned(), json!(bit));
        }
        set(entry, &fields)?;
    }
    for (index, address) in safe {
        let entry = document
            .get_mut("io")
            .and_then(|io| io.get_mut("safe_state"))
            .and_then(|entries| entries.get_mut(*index))
            .ok_or_else(|| missing("safe_state"))?;
        set(
            entry,
            &Map::from_iter([("address".to_owned(), Json::from(address.as_str()))]),
        )?;
    }
    let edited = document.to_string();
    Ok(if text.contains("\r\n") {
        edited.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        edited
    })
}

fn set(entry: &mut Item, fields: &Map<String, Json>) -> Result<(), RuntimeError> {
    let table = entry
        .as_table_like_mut()
        .ok_or_else(|| missing("a table"))?;
    if set_fields(table, fields, false, Layout::BY_PLACE).map_err(|reason| missing(&reason))? {
        format_inline(entry);
    }
    Ok(())
}

fn missing(what: &str) -> RuntimeError {
    RuntimeError::InvalidConfig(format!("io.toml: no place can be written: {what}").into())
}
