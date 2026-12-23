//! The rows of a socket block of the running program (specification 25 §5.13; specification 11
//! §6.8.1a, "Program socket blocks"): who uses it, what it carried and when last (specification 49 §8
//! item 7), and its link's name, which a `Comm.Link` block takes. What is wrong with it, with its cause
//! and what to check (§7), stands in the panel's problem, and only while something is wrong.

use trust_runtime::runtime_core::sockets::cause::Failure;
use trust_runtime::runtime_core::sockets::history::bytes;

use super::fields::{non_empty, scalar};
use super::row;
use crate::texts::connections as texts;
use crate::texts::graph;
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

/// The clients of a server, the library that opened the socket, the link's [`counters`], and last the
/// name by which the program finds the link; none for a connection that is no socket block.
pub(super) fn rows(endpoint: &Endpoint, now_ms: u64) -> Vec<Row> {
    if !is_socket(endpoint.protocol.trim()) {
        return Vec::new();
    }
    let live = |field: &str| endpoint.live.as_ref()?.get(field)?.as_u64();
    let library = library(endpoint).map(|library| row(texts::ROW_LIBRARY, library));
    let clients = clients(endpoint).map(|clients| row(texts::ROW_CLIENTS, clients));
    let link = link(endpoint).map(|link| Row {
        copy: Some(link.clone()),
        ..row(texts::ROW_LINK, link)
    });
    let mut rows: Vec<Row> = clients.into_iter().chain(library).collect();
    let works = endpoint.health.trim() == "connected";
    rows.extend(counters(live, works, now_ms));
    rows.extend(link);
    rows
}

/// The rows of the link's counters, which `count` gives by their names in the `live` payload
/// (specification 49 §8 item 7): what it received and sent, how long ago each happened last, the
/// datagrams that were dropped, and the attempts that failed while the link does not work.
fn counters(count: impl Fn(&str) -> Option<u64>, works: bool, now_ms: u64) -> Vec<Row> {
    let ago = |at: u64| graph::ago(now_ms.saturating_sub(at / 1_000) / 1_000);
    let mut rows = Vec::new();
    for (label, field, last, last_field) in [
        (
            texts::ROW_RECEIVED,
            "bytes_in",
            texts::ROW_LAST_IN,
            "last_in_us",
        ),
        (
            texts::ROW_SENT,
            "bytes_out",
            texts::ROW_LAST_OUT,
            "last_out_us",
        ),
    ] {
        rows.extend(count(field).map(|carried| row(label, bytes(carried))));
        rows.extend(count(last_field).map(|at| row(last, ago(at))));
    }
    for (label, field, tells) in [
        (texts::ROW_FAILURES, "failures", !works),
        (texts::ROW_DROPPED, "dropped", true),
    ] {
        let failed = count(field).filter(|failed| tells && *failed > 0);
        rows.extend(failed.map(|failed| row(label, failed.to_string())));
    }
    rows
}
