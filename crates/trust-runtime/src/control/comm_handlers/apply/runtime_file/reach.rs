//! What a project may reach (specification 49 §3): `[runtime.sockets]` of `runtime.toml`. An S7
//! connection reaches only an address on that list (specification 51 §3). Who adds a PLC, gives it
//! another address or turns the client on allows just that, so the same change puts the address on
//! the list, and takes an address off that no PLC of the client has any more.

use std::net::Ipv4Addr;
use std::path::Path;

use toml_edit::{Array, DocumentMut, Item, Table, Value};
use trust_runtime_core::sockets::{ConnectEntry, ListenEntry, NameCheck, SocketAllowList};

use super::ensure_table;
use super::publish::write_project_files;
use crate::config::{push_list_entry, remove_list_entry};

/// The TCP port of an S7 connection that names none (specification 51 §4 item 1).
const S7_PORT: i64 = 102;

/// `runtime`, the text of `runtime.toml`, for the client `protocol` whose file changes from
/// `before` to `after`. `None` when it stays as it is.
pub(super) fn for_client(
    protocol: &str,
    runtime: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Option<String> {
    if protocol != "s7" {
        return None;
    }
    let (before, after) = (addresses(before), addresses(after));
    let mut document = runtime.parse::<DocumentMut>().ok()?;
    // `PLC1` and `plc1` are one host.
    let has = |list: &[(String, u16)], (host, port): &(String, u16)| {
        list.iter()
            .any(|(other, its)| its == port && other.eq_ignore_ascii_case(host))
    };
    let gone = before.iter().filter(|address| !has(&after, address));
    let new: Vec<_> = after
        .iter()
        .filter(|address| !has(&before, address))
        .collect();
    let mut changed = false;
    if let Some(list) = list(&mut document, "connect", !new.is_empty()) {
        for (host, port) in gone {
            let entry = format!("{host}:{port}");
            while let Some(place) = place_of(list, &entry) {
                take(list, place);
                changed = true;
            }
        }
        for (host, port) in new {
            if !allowed(list, host, *port) {
                push(list, format!("{host}:{port}").into());
                changed = true;
            }
        }
    }
    changed.then(|| document.to_string())
}

/// Where the address `entry` stands in `list`.
fn place_of(list: &Array, entry: &str) -> Option<usize> {
    list.iter().position(|value| {
        value
            .as_str()
            .is_some_and(|text| text.trim().eq_ignore_ascii_case(entry))
    })
}

/// Lets the project at `project_root` reach `address`, `<host>:<port>` for its `connect` list and
/// a port or `<address>:<port>` for its `listen` list, and answers that list as it is then.
///
/// # Errors
///
/// What is wrong with the address, with `runtime.toml` or with its file.
pub fn allow_address(
    project_root: &Path,
    list_name: &str,
    address: &str,
) -> Result<serde_json::Value, String> {
    let entry = match list_name {
        "connect" => address
            .parse::<ConnectEntry>()
            .map(|entry| Value::from(entry.to_string())),
        _ => address.parse::<u16>().map_or_else(
            |_| {
                address
                    .parse::<ListenEntry>()
                    .map(|entry| Value::from(entry.to_string()))
            },
            |port| Ok(Value::from(i64::from(port))),
        ),
    }
    .map_err(|error| format!("{address}: {error}."))?;
    let path = project_root.join("runtime.toml");
    let text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|error| error.to_string())?;
    let list = list(&mut document, list_name, true)
        .ok_or_else(|| format!("[runtime.sockets] {list_name} is no list."))?;
    let same = |value: &Value| {
        value.as_integer() == entry.as_integer()
            && value.as_str().map(str::trim) == entry.as_str().map(str::trim)
    };
    if !list.iter().any(same) {
        push(list, entry);
    }
    let after = list
        .iter()
        .map(|value| match value.as_integer() {
            Some(port) => serde_json::json!(port),
            None => serde_json::json!(value.as_str().unwrap_or_default().trim()),
        })
        .collect();
    let text = document.to_string();
    crate::config::validate_runtime_toml_text(&text).map_err(|error| error.to_string())?;
    write_project_files(&[(path, Some(text))])?;
    Ok(after)
}

/// The addresses of the PLCs in the client's file `text`. A mistake elsewhere in the file hides
/// none of them.
fn addresses(text: Option<&str>) -> Vec<(String, u16)> {
    let file = text.and_then(|text| text.parse::<toml::Table>().ok());
    file.as_ref()
        .and_then(|file| file.get("connections")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(|plc| {
            let host = plc.get("host")?.as_str()?.trim();
            let port = plc
                .get("port")
                .map_or(Some(S7_PORT), toml::Value::as_integer)?;
            Some((host.to_owned(), u16::try_from(port).ok()?))
        })
        .filter(|(host, port)| format!("{host}:{port}").parse::<ConnectEntry>().is_ok())
        .collect()
}

/// The list `name` of `[runtime.sockets]`; a missing one is made when `make` says so.
fn list<'a>(document: &'a mut DocumentMut, name: &str, make: bool) -> Option<&'a mut Array> {
    let there = document
        .get("runtime")
        .and_then(|runtime| runtime.get("sockets")?.get(name))
        .is_some();
    if !there && !make {
        return None;
    }
    let runtime = ensure_table(document.as_table_mut(), "runtime").ok()?;
    let sockets: &mut Table = ensure_table(runtime, "sockets").ok()?;
    if !there {
        sockets.insert(name, Item::Value(Value::Array(Array::new())));
    }
    sockets.get_mut(name)?.as_array_mut()
}

/// Whether an entry of `list` allows `port` of `host`. A name is allowed by its own entry alone:
/// what it resolves to is known only when the program connects.
fn allowed(list: &Array, host: &str, port: u16) -> bool {
    let entries = list
        .iter()
        .filter_map(|entry| entry.as_str()?.trim().parse::<ConnectEntry>().ok())
        .collect();
    let list = SocketAllowList::new(entries, Vec::new());
    host.parse::<Ipv4Addr>().map_or_else(
        |_| list.check_name(host, port) == NameCheck::Allowed,
        |address| list.allows_address(address, port),
    )
}

/// Adds `entry` to `list`, on a line of its own where the others have one each.
fn push(list: &mut Array, entry: Value) {
    if list.is_empty() {
        list.push(entry);
    } else {
        push_list_entry(list, entry);
    }
}

/// Removes the entry at `place` of `list`, with its own comment and no other.
fn take(list: &mut Array, place: usize) {
    if list.len() > 1 {
        remove_list_entry(list, place);
    } else {
        list.remove(place);
    }
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
