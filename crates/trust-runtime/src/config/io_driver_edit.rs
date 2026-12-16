//! Setting and leaving out parameters of one driver of an `io.toml` text, keeping every other line
//! and comment. The Web IDE's Hardware tab saves a change of a module's field this way
//! (specification 11, I/O configuration routes): the runtime edits the stored text in place, so
//! that the other drivers, the comments and the form of the file stay as they are written.

use serde_json::{Map, Value as Json};
use toml_edit::{DocumentMut, InlineTable, Item, Value};

use super::key_edit::format_inline;
use super::table_set::{set_fields, Layout};
use crate::error::RuntimeError;

/// `text`, an `io.toml`, with each parameter of `params` set to its value on the driver at `place`
/// among its drivers, the first at 0, and each parameter whose value is `null` left out. The
/// drivers are counted as the runtime reads them: the one driver of `[io] driver`, or those of
/// `io.drivers` in their order. A driver without a parameter table gets an inline one.
///
/// Every other line and comment is kept. A parameter set to the value that it holds is left as it
/// is written, and a value that is replaced keeps the comment after it. A table, an array or an
/// array of tables is set part by part: each part that keeps its value is left as written, a table
/// with a header of its own stays one where its value is an object, and an array of tables where
/// its value is an array of objects. An inline table that gains or loses a key is laid out again as
/// TOML writes one, `{ a = 1, b = 2 }`. A new key is written after the keys of its table.
///
/// # Errors
///
/// Returns an error when `text` does not parse, when it has no driver at `place`, when the
/// driver's `params` is not a table, or when a value is a number that TOML cannot hold. No error
/// quotes `text`, which may hold credentials.
pub(crate) fn set_io_driver_params(
    text: &str,
    place: usize,
    params: &Map<String, Json>,
) -> Result<String, RuntimeError> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|_| invalid("io.toml does not parse".to_string()))?;
    let driver = driver_item(&mut document, place)?;
    let table = params_item(driver)?;
    let entries = table
        .as_table_like_mut()
        .ok_or_else(|| invalid(format!("driver {place}: params is not a table")))?;
    if set_fields(entries, params, false, Layout::BY_PLACE).map_err(invalid)? {
        format_inline(table);
    }
    Ok(super::with_line_ends_of(text, document.to_string()))
}

fn invalid(message: String) -> RuntimeError {
    RuntimeError::InvalidConfig(message.into())
}

fn no_driver(place: usize) -> RuntimeError {
    invalid(format!("io.toml has no driver {place}"))
}

/// The item of the driver at `place`: `[io]` itself where it names one `driver`, and otherwise the
/// entry at `place` of `io.drivers`, a table of `[[io.drivers]]` or an inline table of a
/// `drivers = [ … ]` list.
fn driver_item(document: &mut DocumentMut, place: usize) -> Result<&mut Item, RuntimeError> {
    // `Item::get_mut` inserts a missing key, so missing keys are looked up through the table.
    let io = document
        .as_table_mut()
        .get_mut("io")
        .filter(|io| io.is_table_like())
        .ok_or_else(|| no_driver(place))?;
    let single = io
        .as_table_like()
        .is_some_and(|table| table.contains_key("driver"));
    if single {
        return if place == 0 {
            Ok(io)
        } else {
            Err(no_driver(place))
        };
    }
    io.as_table_like_mut()
        .and_then(|table| table.get_mut("drivers"))
        .and_then(|drivers| drivers.get_mut(place))
        .filter(|driver| driver.is_table_like())
        .ok_or_else(|| no_driver(place))
}

/// The parameter table of `driver`, created as an empty inline table where the driver has none: a
/// key of the driver's own table, so that it can never be read as a table of another driver.
fn params_item(driver: &mut Item) -> Result<&mut Item, RuntimeError> {
    let inline_driver = driver.is_inline_table();
    let entries = driver
        .as_table_like_mut()
        .ok_or_else(|| invalid("the driver is not a table".to_string()))?;
    if !entries.contains_key("params") {
        entries.insert(
            "params",
            Item::Value(Value::InlineTable(InlineTable::new())),
        );
        if inline_driver {
            format_inline(driver);
        }
    }
    driver
        .as_table_like_mut()
        .and_then(|entries| entries.get_mut("params"))
        .filter(|params| params.is_table_like())
        .ok_or_else(|| invalid("the driver's params is not a table".to_string()))
}

#[cfg(test)]
mod tests;
