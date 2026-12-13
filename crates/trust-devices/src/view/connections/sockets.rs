//! The rows of a socket block of the running program (specification 25 §5.13; specification 11
//! §6.8.1a, "Program socket blocks"): its link's name, which a `Comm.Link` block takes, and its
//! latest error while it has one.

use super::fields::{non_empty, scalar};
use super::row;
use crate::texts::connections as texts;
use crate::topology::Endpoint;
use crate::view::types::Row;

/// The protocols of the program's socket blocks (specification 42 §2).
const SOCKET_PROTOCOLS: [&str; 2] = ["tcp", "tcp_server"];

/// The `Link` row, then the `Last error` row while the block has an error; none for a connection
/// that is no socket block.
pub(super) fn rows(endpoint: &Endpoint) -> Vec<Row> {
    if !SOCKET_PROTOCOLS.contains(&endpoint.protocol.trim()) {
        return Vec::new();
    }
    let link = endpoint.params.as_ref().map(|params| params.get("link"));
    let error = endpoint.live.as_ref().map(|live| live.get("last_error"));
    [
        (texts::ROW_LINK, link.flatten()),
        (texts::ROW_LAST_ERROR, error.flatten()),
    ]
    .into_iter()
    .filter_map(|(label, value)| non_empty(scalar(value)).map(|text| row(label, text)))
    .collect()
}
