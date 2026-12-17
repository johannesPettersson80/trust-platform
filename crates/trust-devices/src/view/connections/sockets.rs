//! The rows of a socket block of the running program (specification 25 §5.13; specification 11
//! §6.8.1a, "Program socket blocks"): its link's name, which a `Comm.Link` block takes, its latest
//! error while it has one, with its cause and what to check (specification 49 §7), and its link's
//! counters (§8 item 7), as the runtime gives them.

use serde_json::Value;
use trust_runtime::runtime_core::sockets::history::bytes;
use trust_runtime_client::traffic::utc;

use super::fields::{non_empty, scalar};
use super::row;
use crate::texts::connections as texts;
use crate::topology::Endpoint;
use crate::view::types::Row;

/// The protocols of the program's socket blocks (specification 42 §2).
const SOCKET_PROTOCOLS: [&str; 3] = ["tcp", "tcp_server", "udp"];

/// The link of a socket block's connection, which `Comm.Link` takes and whose traffic its
/// inspector's `Traffic` opens (`tcp:Main.Scale`); none for a connection that is no socket block.
pub(crate) fn link(endpoint: &Endpoint) -> Option<String> {
    if !SOCKET_PROTOCOLS.contains(&endpoint.protocol.trim()) {
        return None;
    }
    non_empty(scalar(
        endpoint
            .params
            .as_ref()
            .and_then(|params| params.get("link")),
    ))
}

/// The `Link` row, then the rows `Last error`, `Cause` and `What to check` while the block has an
/// error, then the [`counters`]; none for a connection that is no socket block.
pub(super) fn rows(endpoint: &Endpoint) -> Vec<Row> {
    if !SOCKET_PROTOCOLS.contains(&endpoint.protocol.trim()) {
        return Vec::new();
    }
    let link = endpoint
        .params
        .as_ref()
        .and_then(|params| params.get("link"));
    let live = |field: &str| endpoint.live.as_ref().and_then(|live| live.get(field));
    let mut rows: Vec<Row> = [
        (texts::ROW_LINK, link),
        (texts::ROW_LAST_ERROR, live("last_error")),
        (texts::ROW_CAUSE, live("cause")),
        (texts::ROW_CHECK, live("check")),
    ]
    .into_iter()
    .filter_map(|(label, value)| non_empty(scalar(value)).map(|text| row(label, text)))
    .collect();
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
