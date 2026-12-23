//! Adding, removing and replacing the drivers of an `io.toml` text, keeping every other line and
//! comment. The Web IDE's Hardware tab saves a module that is added or removed, and a preset, this
//! way (specification 11, I/O configuration routes).

use serde_json::Value as Json;
use toml_edit::{
    Array, ArrayOfTables, DocumentMut, InlineTable, Item, Key, RawString, Table, Value,
};

use super::key_edit::{format_inline, toml_value};
use super::table_set::{give_list_heading, list_heading};
use crate::error::RuntimeError;

/// The parameters of a driver to write, in the order in which they are written.
pub(crate) type DriverParams = [(String, Json)];

/// The driver that takes the place of the last driver that is removed: the loopback driver without
/// parameters, the configuration that a runtime without an `io.toml` reads.
const LAST_DRIVER: &str = "loopback";

/// The refusal of a file that names its drivers in both forms.
pub(crate) const BOTH_DRIVER_FORMS: &str = "use either io.driver/io.params or io.drivers, not both";

/// How the `[io]` table of a file holds its drivers.
enum Form {
    /// One driver, as `driver` and `params`.
    Single,
    /// `[[io.drivers]]` tables.
    Tables,
    /// A `drivers = [ … ]` list with entries.
    List,
    /// No driver: no `drivers`, or an empty list.
    Empty,
}

/// Only a driver in a list can be disabled. Preserve the existing single
/// driver's parameters and comments when it first needs an enabled flag.
pub(crate) fn set_driver_enabled(
    text: &str,
    place: usize,
    enabled: bool,
) -> Result<String, RuntimeError> {
    let mut document = parse(text)?;
    let io = io_table(&mut document)?;
    if matches!(form(io)?, Form::Single) {
        let entry = single_driver_entry(io);
        put_driver_tables(io, vec![entry]);
    }
    let driver = io
        .get_mut("drivers")
        .and_then(|list| list.get_mut(place))
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| no_driver(place))?;
    let mut fields = serde_json::Map::new();
    fields.insert("enabled".to_owned(), Json::Bool(enabled));
    super::table_set::set_fields(driver, &fields, false, super::table_set::Layout::BY_PLACE)
        .map_err(invalid)?;
    Ok(document.to_string())
}

/// `text`, an `io.toml`, with a driver `name` that has the parameters `params` added after its last
/// driver, enabled. A file of the `driver` and `params` form then holds its driver and the new one
/// as `[[io.drivers]]` entries, the first with the stored driver's name, the comment before it and
/// its parameters as they are written; a file without a driver holds the new one as its one entry.
/// An entry of `[[io.drivers]]` holds its parameters as a table of its own, and an entry of a
/// `drivers = [ … ]` list as an inline table, laid out as the list's last entry is.
///
/// # Errors
///
/// Returns an error when `text` does not parse, when its `io` is not a table of its own or its
/// `io.drivers` is not a list of drivers, or when a value is a number that TOML cannot hold. No
/// error quotes `text`, which may hold credentials.
pub(crate) fn add_io_driver(
    text: &str,
    name: &str,
    params: &DriverParams,
) -> Result<String, RuntimeError> {
    let mut document = parse(text)?;
    let io = io_table(&mut document)?;
    match form(io)? {
        Form::Single => {
            let stored = single_driver_entry(io);
            put_driver_tables(io, vec![stored, driver_table(name, params)?]);
        }
        Form::Tables => tables(io)?.push(driver_table(name, params)?),
        Form::List => push_list_entry(list(io)?, driver_inline(name, params)?),
        Form::Empty => put_driver_tables(io, vec![driver_table(name, params)?]),
    }
    Ok(document.to_string())
}

/// `text`, an `io.toml`, without its driver at `place` among its drivers, the first at 0, counted as
/// the runtime reads them. A file needs a driver, so the last driver gives way to the loopback
/// driver without parameters, in the form that the file holds. Every other line and comment stays.
///
/// # Errors
///
/// Returns an error when `text` does not parse, when its `io` is not a table of its own, or when it
/// has no driver at `place`. No error quotes `text`.
pub(crate) fn remove_io_driver(text: &str, place: usize) -> Result<String, RuntimeError> {
    let mut document = parse(text)?;
    let io = io_table(&mut document)?;
    match form(io)? {
        Form::Single if place == 0 => set_single_driver(io, LAST_DRIVER, &[])?,
        Form::Tables => {
            let drivers = tables(io)?;
            if place >= drivers.len() {
                return Err(no_driver(place));
            }
            let heading = (place == 0).then(|| list_heading(drivers)).flatten();
            drivers.remove(place);
            if drivers.is_empty() {
                drivers.push(driver_table(LAST_DRIVER, &[])?);
            }
            give_list_heading(drivers, 0, heading);
        }
        Form::List => {
            let drivers = list(io)?;
            if place >= drivers.len() {
                return Err(no_driver(place));
            }
            if drivers.len() == 1 {
                replace_entries(drivers, driver_inline(LAST_DRIVER, &[])?);
            } else {
                remove_list_entry(drivers, place);
            }
        }
        Form::Single | Form::Empty => return Err(no_driver(place)),
    }
    Ok(document.to_string())
}

/// `text`, an `io.toml`, with its drivers replaced by one driver `name` that has the parameters
/// `params`, in the form that the file holds: a file of the `driver` and `params` form keeps its
/// parameters' form, a table of its own staying one, and a list its layout. Every other line and
/// comment stays.
///
/// # Errors
///
/// As [`add_io_driver`].
pub(crate) fn replace_io_drivers(
    text: &str,
    name: &str,
    params: &DriverParams,
) -> Result<String, RuntimeError> {
    let mut document = parse(text)?;
    let io = io_table(&mut document)?;
    match form(io)? {
        Form::Single => set_single_driver(io, name, params)?,
        Form::Tables => {
            let drivers = tables(io)?;
            let heading = list_heading(drivers);
            drivers.clear();
            drivers.push(driver_table(name, params)?);
            give_list_heading(drivers, 0, heading);
        }
        Form::List => replace_entries(list(io)?, driver_inline(name, params)?),
        Form::Empty => put_driver_tables(io, vec![driver_table(name, params)?]),
    }
    Ok(document.to_string())
}

fn parse(text: &str) -> Result<DocumentMut, RuntimeError> {
    text.parse()
        .map_err(|_| invalid("io.toml does not parse".to_string()))
}

fn invalid(message: String) -> RuntimeError {
    RuntimeError::InvalidConfig(message.into())
}

fn no_driver(place: usize) -> RuntimeError {
    invalid(format!("io.toml has no driver {place}"))
}

fn not_a_list() -> RuntimeError {
    invalid("io.drivers is not a list of drivers".to_string())
}

/// The `[io]` table of `document`, created where it has none.
fn io_table(document: &mut DocumentMut) -> Result<&mut Table, RuntimeError> {
    let root = document.as_table_mut();
    if !root.contains_key("io") {
        root.insert("io", Item::Table(Table::new()));
    }
    root.get_mut("io")
        .and_then(Item::as_table_mut)
        .ok_or_else(|| invalid("io is not a table of its own".to_string()))
}

fn form(io: &Table) -> Result<Form, RuntimeError> {
    if io.contains_key("driver") {
        // The runtime refuses such a file, and a change here would drop one of the two.
        if io.contains_key("drivers") {
            return Err(invalid(BOTH_DRIVER_FORMS.to_owned()));
        }
        return Ok(Form::Single);
    }
    match io.get("drivers") {
        Some(Item::ArrayOfTables(_)) => Ok(Form::Tables),
        Some(Item::Value(Value::Array(drivers))) if !drivers.is_empty() => Ok(Form::List),
        None | Some(Item::Value(Value::Array(_))) => Ok(Form::Empty),
        Some(_) => Err(not_a_list()),
    }
}

fn tables(io: &mut Table) -> Result<&mut ArrayOfTables, RuntimeError> {
    io.get_mut("drivers")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(not_a_list)
}

fn list(io: &mut Table) -> Result<&mut Array, RuntimeError> {
    io.get_mut("drivers")
        .and_then(Item::as_array_mut)
        .ok_or_else(not_a_list)
}

/// The driver of a file of the `driver` and `params` form as an `[[io.drivers]]` entry, taken out
/// of `io`: its name, with the comment before `driver`, and its parameters as they are written.
fn single_driver_entry(io: &mut Table) -> Table {
    let mut entry = Table::new();
    if let Some((key, name)) = io.remove_entry("driver") {
        let mut name_key = Key::new("name");
        *name_key.leaf_decor_mut() = key.leaf_decor().clone();
        entry.insert_formatted(&name_key, name);
    }
    if let Some((key, params)) = io.remove_entry("params") {
        entry.insert_formatted(&key, params);
    }
    entry
}

/// Writes `entries` as the `[[io.drivers]]` of `io`, in the place of what held its drivers, and
/// keeps its safe state after them.
fn put_driver_tables(io: &mut Table, entries: Vec<Table>) {
    let mut drivers = ArrayOfTables::new();
    for entry in entries {
        drivers.push(entry);
    }
    io.insert("drivers", Item::ArrayOfTables(drivers));
    if let Some((key, safe_state)) = io.remove_entry("safe_state") {
        io.insert_formatted(&key, safe_state);
    }
}

/// Sets the one driver of a file of the `driver` and `params` form to `name` with `params`, keeping
/// the form of its parameters: a table of its own stays one, with its header and the comment before
/// it, and an inline table is laid out again.
fn set_single_driver(
    io: &mut Table,
    name: &str,
    params: &DriverParams,
) -> Result<(), RuntimeError> {
    if let Some(driver) = io.get_mut("driver").and_then(Item::as_value_mut) {
        let mut value = Value::from(name);
        *value.decor_mut() = driver.decor().clone();
        *driver = value;
    }
    match io.get_mut("params").and_then(Item::as_table_like_mut) {
        Some(table) => {
            table.clear();
            for (key, value) in params {
                table.insert(key, Item::Value(toml_value(value).map_err(invalid)?));
            }
        }
        None => {
            io.insert("params", Item::Value(inline_params(params)?));
        }
    }
    if let Some(item) = io.get_mut("params") {
        format_inline(item);
    }
    Ok(())
}

/// A driver as an `[[io.drivers]]` entry: its name, and its parameters as a table of their own, or
/// as `params = {}` where it has none.
fn driver_table(name: &str, params: &DriverParams) -> Result<Table, RuntimeError> {
    let mut entry = Table::new();
    entry.insert("name", toml_edit::value(name));
    let params = if params.is_empty() {
        Item::Value(Value::InlineTable(InlineTable::new()))
    } else {
        let mut table = Table::new();
        for (key, value) in params {
            table.insert(key, Item::Value(toml_value(value).map_err(invalid)?));
        }
        Item::Table(table)
    };
    entry.insert("params", params);
    Ok(entry)
}

/// A driver as an entry of a `drivers = [ … ]` list: an inline table of its name and parameters.
fn driver_inline(name: &str, params: &DriverParams) -> Result<Value, RuntimeError> {
    let mut entry = InlineTable::new();
    entry.insert("name", Value::from(name));
    entry.insert("params", inline_params(params)?);
    entry.fmt();
    Ok(Value::InlineTable(entry))
}

fn inline_params(params: &DriverParams) -> Result<Value, RuntimeError> {
    let mut table = InlineTable::new();
    for (key, value) in params {
        table.insert(key, toml_value(value).map_err(invalid)?);
    }
    table.fmt();
    Ok(Value::InlineTable(table))
}

/// The text of a part of a value's layout, empty where it has none.
fn text_of(raw: Option<&RawString>) -> String {
    raw.and_then(RawString::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// `text` split after its first line end: the end of a line, with the comment that stands on it,
/// and the lines after it. Without a line end, all of `text` is after it.
fn first_line(text: &str) -> (&str, &str) {
    match text.find('\n') {
        Some(end) => text.split_at(end + 1),
        None => ("", text),
    }
}

/// The line end of `text`: Windows' where it has one.
fn line_end(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// The indentation of a value whose layout before it is `prefix`: what follows its last line end.
fn indentation(prefix: &str) -> &str {
    prefix.rsplit('\n').next().unwrap_or_default()
}

/// What stands after the last entry of `list`, which has some, up to its closing bracket: past the
/// comma that ends the entry where the list has one.
fn list_end(list: &Array) -> String {
    if list.trailing_comma() {
        text_of(Some(list.trailing()))
    } else {
        text_of(
            list.get(list.len() - 1)
                .and_then(|entry| entry.decor().suffix()),
        )
    }
}

/// Puts `end` after the last entry of `list`, which has some, before its closing bracket: past the
/// comma that ends the entry where the list has one.
fn set_list_end(list: &mut Array, end: String) {
    if list.trailing_comma() {
        list.set_trailing(end);
    } else if let Some(last) = list.get_mut(list.len() - 1) {
        last.decor_mut().set_suffix(end);
    }
}

/// Pushes `value` after the last entry of `list`, which has some. In a list on one line it follows a
/// space. In a list of lines it stands on a line of its own, indented as the last entry is; the
/// comment at the end of the last entry's line stays on that line, after its comma, and the lines
/// before the closing bracket stay after the new entry. toml_edit keeps the comment at the end of a
/// line with the value after it, so it is moved by hand.
pub(crate) fn push_list_entry(list: &mut Array, mut value: Value) {
    let last = list.len() - 1;
    let prefix = text_of(list.get(last).and_then(|entry| entry.decor().prefix()));
    let end = list_end(list);
    if !prefix.contains('\n') && !end.contains('\n') {
        value.decor_mut().set_prefix(" ");
        list.push_formatted(value);
        return;
    }
    let eol = line_end(&format!("{prefix}{end}"));
    let (comment, closing) = first_line(&end);
    value.decor_mut().set_prefix(format!(
        "{}{eol}{}",
        comment.trim_end_matches(['\r', '\n']),
        indentation(&prefix)
    ));
    let new_end = if end.contains('\n') {
        format!("{eol}{closing}")
    } else {
        end.clone()
    };
    if !list.trailing_comma()
        && let Some(entry) = list.get_mut(last)
    {
        entry.decor_mut().set_suffix("");
    }
    list.push_formatted(value);
    set_list_end(list, new_end);
}

/// Removes the entry at `place` of `list`, which has another, with what is its own: the comment
/// lines above it and the comment at the end of its line. The comment at the end of the line before
/// it stays on that line, and the lines before the closing bracket stay.
pub(crate) fn remove_list_entry(list: &mut Array, place: usize) {
    let last = list.len() - 1;
    let end = list_end(list);
    let removed = list.remove(place);
    let prefix = text_of(removed.decor().prefix());
    let (comment, _) = first_line(&prefix);
    if place < last {
        // The next entry stands where the removed one stood.
        if let Some(next) = list.get_mut(place) {
            let next_prefix = if prefix.contains('\n') {
                let own = text_of(next.decor().prefix());
                format!("{comment}{}", first_line(&own).1)
            } else {
                prefix.clone()
            };
            next.decor_mut().set_prefix(next_prefix);
        }
    } else {
        // The entry before it is the last now.
        let new_end = if end.contains('\n') {
            let comment = if comment.is_empty() {
                line_end(&end)
            } else {
                comment
            };
            format!("{comment}{}", first_line(&end).1)
        } else {
            format!("{}{end}", comment.trim_end_matches(['\r', '\n']))
        };
        set_list_end(list, new_end);
    }
}

/// Replaces every entry of `list`, which has some, with `value`: it stands where the first entry
/// stood, after the comment at the end of the line before it, and the lines before the closing
/// bracket stay. The entries' own comments go with them.
fn replace_entries(list: &mut Array, mut value: Value) {
    let prefix = text_of(list.get(0).and_then(|entry| entry.decor().prefix()));
    let end = list_end(list);
    let (opening, _) = first_line(&prefix);
    value
        .decor_mut()
        .set_prefix(format!("{opening}{}", indentation(&prefix)));
    let new_end = if end.contains('\n') {
        format!("{}{}", line_end(&end), first_line(&end).1)
    } else {
        end.clone()
    };
    list.clear();
    list.push_formatted(value);
    set_list_end(list, new_end);
}

#[cfg(test)]
mod tests;
