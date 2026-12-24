//! Setting a table of a TOML text to new values in place, keeping every other line and comment.
//! The Web IDE's Hardware tab saves a driver's parameters this way, and Devices & Connections and
//! the ADS symbol import save the connections of an `ads.toml` or an `opcua_client.toml`
//! (specification 11). A part that keeps its value is left as it is written, a value that is
//! replaced keeps the comment after it, and a table with a header of its own keeps its header and
//! the comments above it.

use serde_json::{Map, Value as Json};
use toml_edit::{Array, ArrayOfTables, Item, Table, TableLike, Value};

use super::key_edit::toml_value;

/// How [`set_fields`] matches the entries of a list with the tables of an array of tables, and
/// how it writes a list that the file does not hold yet.
#[derive(Clone, Copy)]
pub(super) struct Layout {
    /// The keys that name an entry, in the order in which they are looked up. An entry takes the
    /// table whose value at the first of them that the entry holds as text is the same text, and
    /// otherwise the table at its own place that no entry took by name. Without keys, each entry
    /// takes the table at its place.
    pub(super) names: &'static [&'static str],
    /// Whether a new key whose value is a table or a list of tables is written with headers, as TOML
    /// writes a file, and not inline.
    pub(super) headers: bool,
}

impl Layout {
    /// Entries by their place, and a new list inline: the Hardware tab's edit of a driver.
    pub(super) const BY_PLACE: Self = Self {
        names: &[],
        headers: false,
    };
}

/// Sets each of `fields` in `table`, leaving out a key whose value is `null`. Where `whole` is
/// true, `fields` is the whole table, and a key that it does not name is left out too. Gives
/// whether the table gained or lost a key. `table` is one with a header of its own where `layout`
/// writes new lists with headers.
pub(super) fn set_fields(
    table: &mut dyn TableLike,
    fields: &Map<String, Json>,
    whole: bool,
    layout: Layout,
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
                    set_item(item, value, layout).map_err(|reason| format!("{key}: {reason}"))?;
                if let Some(value) = replacement {
                    // Inserted over the table, with the key laid out as a key of a value.
                    table.insert(key, Item::Value(value));
                }
            }
            _ => {
                let item = new_item(value, layout).map_err(|reason| format!("{key}: {reason}"))?;
                table.insert(key, item);
                reshaped = true;
            }
        }
    }
    Ok(reshaped)
}

/// The item of a new key whose value is `value`: a table or an array of tables where `layout` writes
/// headers and `value` is one, and otherwise a value.
fn new_item(value: &Json, layout: Layout) -> Result<Item, String> {
    match value {
        Json::Object(fields) if layout.headers => {
            let mut table = Table::new();
            set_fields(&mut table, fields, true, layout)?;
            Ok(Item::Table(table))
        }
        Json::Array(entries) if layout.headers && is_list_of_tables(entries) => {
            let mut tables = ArrayOfTables::new();
            set_tables(&mut tables, entries, layout)?;
            Ok(Item::ArrayOfTables(tables))
        }
        _ => toml_value(value).map(Item::Value),
    }
}

/// Whether `entries` is a list of tables: objects each, and at least one.
fn is_list_of_tables(entries: &[Json]) -> bool {
    !entries.is_empty() && entries.iter().all(Json::is_object)
}

/// Sets `item` to `value`. A table with a header of its own stays one where `value` is an object,
/// and an array of tables where `value` is a list of tables; for any other value, gives the
/// value that takes the place of such a table in the table around it.
fn set_item(item: &mut Item, value: &Json, layout: Layout) -> Result<Option<Value>, String> {
    if same_item(item, value) {
        return Ok(None);
    }
    match (item, value) {
        (Item::Value(old), _) => set_value(old, value).map(|()| None),
        (Item::Table(table), Json::Object(fields)) => {
            set_fields(table, fields, true, layout).map(|_| None)
        }
        (Item::ArrayOfTables(tables), Json::Array(entries)) if is_list_of_tables(entries) => {
            set_tables(tables, entries, layout).map(|()| None)
        }
        _ => toml_value(value).map(Some),
    }
}

/// Sets the tables of an array of tables to `entries`, objects each, table by table. An entry
/// takes the table that `layout` names it by, or else the table at its own place that no entry
/// took; a table that is kept keeps its header, the comments above it and its place in the file.
/// A table that no entry takes is left out with its comments, and an entry without a table gets
/// a new one, written after the table before it. Where the first table is left out, the comment
/// above the last blank line before it, such as the file's heading, goes to the table that the
/// file then shows first.
fn set_tables(tables: &mut ArrayOfTables, entries: &[Json], layout: Layout) -> Result<(), String> {
    let heading = list_heading(tables);
    let mut old: Vec<Option<Table>> = tables.iter().cloned().map(Some).collect();
    let mut taken: Vec<Option<Table>> = entries
        .iter()
        .map(|entry| {
            let (key, name) = entry_name(entry, layout.names)?;
            let at = old.iter().position(|table| {
                table
                    .as_ref()
                    .and_then(|table| table.get(key))
                    .and_then(Item::as_str)
                    == Some(name)
            })?;
            old[at].take()
        })
        .collect();
    for (place, table) in taken.iter_mut().enumerate() {
        if table.is_none() {
            *table = old.get_mut(place).and_then(Option::take);
        }
    }
    let first_went = old.first().is_some_and(Option::is_some);
    tables.clear();
    for (entry, table) in entries.iter().zip(taken) {
        let fields = entry
            .as_object()
            .ok_or("an entry of a list of tables is not a table")?;
        let mut table = table.unwrap_or_default();
        set_fields(&mut table, fields, true, layout)?;
        tables.push(table);
    }
    if first_went && let Some(first) = shown_first(tables) {
        give_list_heading(tables, first, heading);
    }
    Ok(())
}

/// The place among `tables` of the table that the file shows first: the one with the lowest place
/// in the document, where a new table, which has none, stands directly after the table before it.
fn shown_first(tables: &ArrayOfTables) -> Option<usize> {
    let mut last = isize::MIN;
    tables
        .iter()
        .enumerate()
        .map(|(index, table)| {
            last = table.position().unwrap_or(last);
            (last, index)
        })
        .min()
        .map(|(_, index)| index)
}

/// The comment before the first of `tables` that is not its own: what stands above the last blank
/// line in it, such as the file's heading above the first driver's or connection's comment. A
/// table's own comment goes with it; this one stays with the file.
pub(super) fn list_heading(tables: &ArrayOfTables) -> Option<String> {
    let prefix = tables.get(0)?.decor().prefix()?.as_str()?;
    let mut end = 0;
    let mut offset = 0;
    let mut text_seen = false;
    for line in prefix.split_inclusive('\n') {
        offset += line.len();
        if !line.trim().is_empty() {
            text_seen = true;
        } else if text_seen {
            end = offset;
        }
    }
    (end > 0).then(|| prefix[..end].to_owned())
}

/// Puts `heading`, the heading of [`list_heading`], before the table at `at` among `tables`, above
/// its own comment.
pub(super) fn give_list_heading(tables: &mut ArrayOfTables, at: usize, heading: Option<String>) {
    let (Some(heading), Some(table)) = (heading, tables.get_mut(at)) else {
        return;
    };
    let own = table
        .decor()
        .prefix()
        .and_then(|prefix| prefix.as_str())
        .unwrap_or_default()
        .trim_start()
        .to_owned();
    table.decor_mut().set_prefix(format!("{heading}{own}"));
}

/// The first of `names` that `entry` holds as text, with its text.
fn entry_name<'a>(entry: &'a Json, names: &[&'static str]) -> Option<(&'static str, &'a str)> {
    names
        .iter()
        .find_map(|key| Some((*key, entry.get(*key)?.as_str()?)))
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
            if set_fields(table, fields, true, Layout::BY_PLACE)? {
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
