//! Setting and leaving out parameters of one driver of an `io.toml` text, keeping every other line
//! and comment. The Web IDE's Hardware tab saves a change of a module's field this way
//! (specification 11, I/O configuration routes): the runtime edits the stored text in place, so
//! that the other drivers, the comments and the form of the file stay as they are written.

use serde_json::{Map, Value as Json};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

use super::key_edit::{format_inline, toml_value};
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
    if set_fields(entries, params, false).map_err(invalid)? {
        format_inline(table);
    }
    Ok(document.to_string())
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

/// Sets each of `fields` in `table`, leaving out a key whose value is `null`. Where `whole` is
/// true, `fields` is the whole table, and a key that it does not name is left out too. Gives
/// whether the table gained or lost a key.
fn set_fields(
    table: &mut dyn TableLike,
    fields: &Map<String, Json>,
    whole: bool,
) -> Result<bool, String> {
    let mut reshaped = false;
    if whole {
        let unnamed: Vec<String> = table
            .iter()
            .map(|(key, _)| key.to_string())
            .filter(|key| !fields.contains_key(key))
            .collect();
        for key in unnamed {
            table.remove(&key);
            reshaped = true;
        }
    }
    for (key, value) in fields {
        if value.is_null() {
            reshaped |= table.remove(key).is_some();
            continue;
        }
        match table.get_mut(key) {
            Some(item) if !item.is_none() => {
                let replacement =
                    set_item(item, value).map_err(|reason| format!("{key}: {reason}"))?;
                if let Some(value) = replacement {
                    // Inserted over the table, with the key laid out as a key of a value.
                    table.insert(key, Item::Value(value));
                }
            }
            _ => {
                let value = toml_value(value).map_err(|reason| format!("{key}: {reason}"))?;
                table.insert(key, Item::Value(value));
                reshaped = true;
            }
        }
    }
    Ok(reshaped)
}

/// Sets `item` to `value`. A table with a header of its own stays one where `value` is an object,
/// and an array of tables where `value` is an array of objects; for any other value, gives the
/// value that takes the place of such a table in the table around it.
fn set_item(item: &mut Item, value: &Json) -> Result<Option<Value>, String> {
    if same_item(item, value) {
        return Ok(None);
    }
    match (item, value) {
        (Item::Value(old), _) => set_value(old, value).map(|()| None),
        (Item::Table(table), Json::Object(fields)) => set_fields(table, fields, true).map(|_| None),
        (Item::ArrayOfTables(tables), Json::Array(entries))
            if !entries.is_empty() && entries.iter().all(Json::is_object) =>
        {
            set_tables(tables, entries).map(|()| None)
        }
        _ => toml_value(value).map(Some),
    }
}

/// Sets the tables of an array of tables to `entries`, objects each, table by table: a table that
/// is kept keeps its header and its comments, and a new one is written after the last.
fn set_tables(tables: &mut ArrayOfTables, entries: &[Json]) -> Result<(), String> {
    while tables.len() > entries.len() {
        tables.remove(tables.len() - 1);
    }
    for (index, fields) in entries.iter().filter_map(Json::as_object).enumerate() {
        if let Some(table) = tables.get_mut(index) {
            set_fields(table, fields, true)?;
        } else {
            let mut table = Table::new();
            set_fields(&mut table, fields, true)?;
            tables.push(table);
        }
    }
    Ok(())
}

/// Sets `old` to `value`, keeping the comments around it: an array is set entry by entry where it
/// has entries and `value` has some, and an inline table key by key.
fn set_value(old: &mut Value, value: &Json) -> Result<(), String> {
    if same_value(old, value) {
        return Ok(());
    }
    match (&mut *old, value) {
        (Value::Array(array), Json::Array(entries)) if !array.is_empty() && !entries.is_empty() => {
            return set_array(array, entries);
        }
        (Value::InlineTable(table), Json::Object(fields)) => {
            if set_fields(table, fields, true)? {
                table.fmt();
            }
            return Ok(());
        }
        _ => {}
    }
    let mut new = toml_value(value)?;
    *new.decor_mut() = old.decor().clone();
    *old = new;
    Ok(())
}

/// Sets the entries of `array`, which has some, to `entries`, entry by entry: an entry that is kept
/// keeps its layout, a new one is laid out as the last entry is, and what stood after the last
/// entry, before the closing bracket, stays after the last.
fn set_array(array: &mut Array, entries: &[Json]) -> Result<(), String> {
    let old_last = array.len() - 1;
    let last = array.get(old_last).map(|value| value.decor().clone());
    while array.len() > entries.len() {
        array.remove(array.len() - 1);
    }
    for (index, entry) in entries.iter().enumerate() {
        if let Some(old) = array.get_mut(index) {
            set_value(old, entry)?;
            continue;
        }
        let mut value = toml_value(entry)?;
        // The first entry of `[1]` has no space before it; a later one gets TOML's.
        if let Some(prefix) = last
            .as_ref()
            .and_then(|decor| decor.prefix())
            .filter(|prefix| prefix.as_str() != Some(""))
        {
            value.decor_mut().set_prefix(prefix.clone());
        }
        array.push_formatted(value);
    }
    let new_last = array.len() - 1;
    if new_last != old_last
        && let Some(closing) = last.as_ref().and_then(|decor| decor.suffix())
    {
        if let Some(value) = array.get_mut(old_last) {
            value.decor_mut().set_suffix("");
        }
        if let Some(value) = array.get_mut(new_last) {
            value.decor_mut().set_suffix(closing.clone());
        }
    }
    Ok(())
}

/// Whether `item` holds `value`, as the runtime reads both.
fn same_item(item: &Item, value: &Json) -> bool {
    match (item, value) {
        (Item::Value(old), _) => same_value(old, value),
        (Item::Table(table), Json::Object(fields)) => same_fields(table, fields),
        (Item::ArrayOfTables(tables), Json::Array(entries)) => {
            tables.len() == entries.len()
                && tables.iter().zip(entries).all(|(table, entry)| {
                    entry
                        .as_object()
                        .is_some_and(|fields| same_fields(table, fields))
                })
        }
        _ => false,
    }
}

fn same_fields(table: &dyn TableLike, fields: &Map<String, Json>) -> bool {
    table.len() == fields.len()
        && fields
            .iter()
            .all(|(key, value)| table.get(key).is_some_and(|item| same_item(item, value)))
}

/// Whether `old` holds `value`, as the runtime reads both: `0x02` holds 2 and `'a'` holds "a".
fn same_value(old: &Value, value: &Json) -> bool {
    match (old, value) {
        (Value::String(old), Json::String(value)) => old.value() == value,
        (Value::Integer(old), Json::Number(value)) => value.as_i64() == Some(*old.value()),
        (Value::Float(old), Json::Number(value)) => value.as_f64() == Some(*old.value()),
        (Value::Boolean(old), Json::Bool(value)) => old.value() == value,
        (Value::Array(old), Json::Array(values)) => {
            old.len() == values.len()
                && old
                    .iter()
                    .zip(values)
                    .all(|(old, value)| same_value(old, value))
        }
        (Value::InlineTable(old), Json::Object(fields)) => {
            old.len() == fields.len()
                && fields
                    .iter()
                    .all(|(key, value)| old.get(key).is_some_and(|old| same_value(old, value)))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
