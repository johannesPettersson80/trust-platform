//! The text of a client's sidecar that an Apply writes: the stored file with the
//! Apply's connections set in place, so that the file keeps its comments, its blank lines and the
//! order of what it holds (specification 11, communication apply mutation). Without a stored file,
//! a new one.

use std::path::Path;

use super::super::{field_error, CommFieldError};

/// The text of the OPC UA client file at `path` with `connections`, each polled every
/// `default_poll_interval_ms` where it gives no `poll_interval_ms` of its own and the Apply gives
/// that default.
pub(super) fn opcua_client_toml(
    path: &Path,
    connections: &[toml::Value],
    default_poll_interval_ms: Option<i64>,
) -> Result<String, CommFieldError> {
    let connections = connections
        .iter()
        .cloned()
        .map(|mut connection| {
            if let (Some(default_poll_interval_ms), Some(table)) =
                (default_poll_interval_ms, connection.as_table_mut())
            {
                table
                    .entry("poll_interval_ms")
                    .or_insert(toml::Value::Integer(default_poll_interval_ms));
            }
            connection
        })
        .collect::<Vec<_>>();
    with_connections(path, &connections)
}

/// The text of the ADS file at `path` with `connections`.
pub(super) fn ads_toml(path: &Path, connections: &[toml::Value]) -> Result<String, CommFieldError> {
    with_connections(path, connections)
}

/// The file at `path`, or a new one where there is none, with `connections` set in place.
pub(super) fn with_connections(
    path: &Path,
    connections: &[toml::Value],
) -> Result<String, CommFieldError> {
    let stored = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            return Err(field_error(
                "_",
                format!("failed to read {}: {error}", path.display()),
            ));
        }
    };
    let connections = connections
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            field_error("_", format!("failed to render {}: {error}", path.display()))
        })?;
    crate::config::set_connections(&stored, &connections)
        .map_err(|error| field_error("_", format!("{}: {error}", path.display())))
}

#[cfg(test)]
#[path = "sidecar_text_tests.rs"]
mod tests;
