//! The rows of a socket block of the running program (specification 25 §5.13; specification 11
//! §6.8.1a, "Program socket blocks"): its link's name, which a `Comm.Link` block takes, and its
//! latest error while it has one, with its cause and what to check, as the runtime gives them
//! (specification 49 §7).

use super::fields::{non_empty, scalar};
use super::row;
use crate::texts::connections as texts;
use crate::topology::Endpoint;
use crate::view::types::Row;

/// The protocols of the program's socket blocks (specification 42 §2).
const SOCKET_PROTOCOLS: [&str; 2] = ["tcp", "tcp_server"];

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
/// error; none for a connection that is no socket block.
pub(super) fn rows(endpoint: &Endpoint) -> Vec<Row> {
    if !SOCKET_PROTOCOLS.contains(&endpoint.protocol.trim()) {
        return Vec::new();
    }
    let link = endpoint
        .params
        .as_ref()
        .and_then(|params| params.get("link"));
    let live = |field| endpoint.live.as_ref().and_then(|live| live.get(field));
    [
        (texts::ROW_LINK, link),
        (texts::ROW_LAST_ERROR, live("last_error")),
        (texts::ROW_CAUSE, live("cause")),
        (texts::ROW_CHECK, live("check")),
    ]
    .into_iter()
    .filter_map(|(label, value)| non_empty(scalar(value)).map(|text| row(label, text)))
    .collect()
}
