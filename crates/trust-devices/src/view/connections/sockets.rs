//! The rows of a socket block of the running program (specification 25 §5.13; specification 11
//! §6.8.1a, "Program socket blocks"): its link's name, which a `Comm.Link` block takes, its latest
//! error while it has one, with its cause and what to check (specification 49 §7), and its link's
//! counters (§8 item 7), as the runtime gives them.

use serde_json::Value;
use trust_runtime::runtime_core::sockets::cause::Failure;
use trust_runtime::runtime_core::sockets::history::bytes;
use trust_runtime_client::traffic::utc;

use super::fields::{non_empty, scalar};
use super::row;
use crate::texts::connections as texts;
use crate::texts::story;
use crate::topology::Endpoint;
use crate::view::states::is_socket;
use crate::view::types::Row;

/// The link of a socket block's connection (`tcp:Main.Scale`), which `Comm.Link` takes and by which
/// its runtime gives its traffic; none for a connection that is no socket block.
pub(super) fn link(endpoint: &Endpoint) -> Option<String> {
    if !is_socket(endpoint.protocol.trim()) {
        return None;
    }
    non_empty(scalar(
        endpoint
            .params
            .as_ref()
            .and_then(|params| params.get("link")),
    ))
}

/// The library through which the program opened the socket, when that is not a block of its own.
fn library(endpoint: &Endpoint) -> Option<String> {
    non_empty(scalar(endpoint.params.as_ref()?.get("library")))
}

/// The name of a socket that a library opened for the program: what it is, and the address that it
/// reaches or listens on. The library's own name for it is a place in its table, which nobody
/// chose. None for a block that the program declares, whose name the user gave.
pub(super) fn name(endpoint: &Endpoint) -> Option<String> {
    library(endpoint)?;
    let what = crate::texts::cards::unnamed(endpoint.protocol.trim())?;
    let address = endpoint.address.as_deref().unwrap_or_default().trim();
    Some(format!("{what} {address}").trim_end().to_owned())
}

/// The clients that a server serves now, by their addresses.
fn clients(endpoint: &Endpoint) -> Option<String> {
    let clients = endpoint.live.as_ref()?.get("clients")?.as_array()?;
    let clients: Vec<&str> = clients
        .iter()
        .filter_map(|client| client.get("address")?.as_str())
        .collect();
    non_empty(clients.join(", "))
}

/// Why a link does not work: its latest error, which says more than its attempts do.
pub(super) fn reason(endpoint: &Endpoint) -> Option<String> {
    non_empty(scalar(endpoint.live.as_ref()?.get("last_error")))
}

/// What to check then, as the runtime gives it.
pub(super) fn check(endpoint: &Endpoint) -> Option<String> {
    non_empty(scalar(endpoint.live.as_ref()?.get("check")))
        .map(|check| story::what_to_check(&check))
}

/// What the program may not do yet (specification 49 §3): the list of `[runtime.sockets]`,
/// `connect` or `listen`, and the entry that the list lacks.
pub(super) fn missing_entry(endpoint: &Endpoint) -> Option<(&'static str, String)> {
    let error = reason(endpoint)?;
    Failure::missing_entry(&error).map(|(list, entry)| (list, entry.to_owned()))
}

/// The clients of a server, the library that opened the socket, the `Link` row, then the rows `Last error`, `Cause` and `What to check` while the block has an
/// error, then the [`counters`]; none for a connection that is no socket block.
pub(super) fn rows(endpoint: &Endpoint) -> Vec<Row> {
    if !is_socket(endpoint.protocol.trim()) {
        return Vec::new();
    }
    let link = endpoint
        .params
        .as_ref()
        .and_then(|params| params.get("link"));
    let live = |field: &str| endpoint.live.as_ref().and_then(|live| live.get(field));
    let library = library(endpoint).map(|library| row(texts::ROW_LIBRARY, library));
    let clients = clients(endpoint).map(|clients| row(texts::ROW_CLIENTS, clients));
    let said = [
        (texts::ROW_LINK, link),
        (texts::ROW_LAST_ERROR, live("last_error")),
        (texts::ROW_CAUSE, live("cause")),
        (texts::ROW_CHECK, live("check")),
    ]
    .into_iter()
    .filter_map(|(label, value)| non_empty(scalar(value)).map(|text| row(label, text)));
    let mut rows: Vec<Row> = clients.into_iter().chain(library).chain(said).collect();
    rows.extend(counters(|field| live(field).and_then(Value::as_u64)));
    rows
}

/// The rows of the link's counters, which `count` gives by their names in the `live` payload
/// (specification 49 §8 item 7): `Connections` and `Failures`; `Bytes`, what its connections
/// carried each way in the units of its `Detail` (§9); `Dropped`, the datagrams a UDP socket
/// dropped, for the socket that gives them; and `Last in` and `Last out`, when bytes
/// last went each way in UTC, once they went that way. A time takes the whole width, as the column
/// of values is narrower than it, so that it is not broken at a hyphen.
fn counters(count: impl Fn(&str) -> Option<u64>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (label, field) in [
        (texts::ROW_CONNECTIONS, "connections"),
        (texts::ROW_FAILURES, "failures"),
    ] {
        if let Some(counted) = count(field) {
            rows.push(row(label, counted.to_string()));
        }
    }
    if let (Some(bytes_in), Some(bytes_out)) = (count("bytes_in"), count("bytes_out")) {
        rows.push(row(
            texts::ROW_BYTES,
            texts::carried(&bytes(bytes_in), &bytes(bytes_out)),
        ));
    }
    if let Some(dropped) = count("dropped") {
        rows.push(row(texts::ROW_DROPPED, dropped.to_string()));
    }
    for (label, field) in [
        (texts::ROW_LAST_IN, "last_in_us"),
        (texts::ROW_LAST_OUT, "last_out_us"),
    ] {
        if let Some(at) = count(field) {
            rows.push(Row {
                wide: true,
                ..row(label, utc(at))
            });
        }
    }
    rows
}
