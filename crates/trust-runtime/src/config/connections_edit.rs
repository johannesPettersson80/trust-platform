//! Setting the connections of an `ads.toml` or an `opcua_client.toml` in place (specification 11,
//! communication apply mutation, and ADS symbol-import apply and merge). Devices & Connections and
//! the ADS symbol import save the connections this way, so that the file keeps its comments, its
//! blank lines and the order of what it holds.

use serde_json::{Map, Value as Json};
use toml_edit::DocumentMut;

use super::table_set::{set_fields, Layout};
use crate::error::RuntimeError;

/// A connection is named by its `name`, and a point by its `var`, the program variable that it
/// binds. A new list, such as the points of a new connection, gets a header for each entry.
const CONNECTIONS: Layout = Layout {
    names: &["name", "var"],
    list_headers: true,
};

/// `text`, an `ads.toml` or an `opcua_client.toml`, or the empty text of a new one, with its
/// `connections` set to `connections`, tables each, in place.
///
/// A connection that the file holds under its `name` is set where it stands. It keeps the
/// comments above and after its parts, each part that keeps its value is left as it is written,
/// and each of its points that it holds under the point's `var` is set the same way. A new
/// connection or point is written after the one before it, each entry of a list with a header of
/// its own, and a connection or point that `connections` leaves out is left out with the comments
/// above it. Every other line and comment of the file stays.
///
/// # Errors
///
/// Returns an error when `text` does not parse, or when a value is a number that TOML cannot
/// hold. No error quotes `text`, which may hold credentials.
pub(crate) fn set_connections(text: &str, connections: &[Json]) -> Result<String, RuntimeError> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|_| RuntimeError::InvalidConfig("the stored file does not parse".into()))?;
    let mut fields = Map::new();
    fields.insert("connections".to_owned(), Json::Array(connections.to_vec()));
    set_fields(document.as_table_mut(), &fields, false, CONNECTIONS)
        .map_err(|reason| RuntimeError::InvalidConfig(reason.into()))?;
    Ok(super::with_line_ends_of(text, document.to_string()))
}

#[cfg(test)]
mod tests;
