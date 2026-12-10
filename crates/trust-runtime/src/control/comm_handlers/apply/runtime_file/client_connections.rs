//! The OPC UA client's connections that a request writes, as the client file holds them
//! (specification 11, communication apply mutation). The fleet topology gives each connection
//! with facts that it derives, and without the connection's login, so a form that shows the client
//! sends the facts back and never holds the login (checklist G584: a Save of the client's form was
//! refused with ``unknown field `username_set` ``; G570: then until each login was typed again).

use toml::map::Map;
use toml::Value;

use crate::opcua::{parse_opcua_client_access, OPCUA_CLIENT_USERNAME_AUTH};

/// The fact that the topology derives for a connection whose login it never gives: whether a user
/// name is set.
const USERNAME_SET: &str = "username_set";

/// Writes `connections`, the OPC UA client's connections that a request gives, as the client file
/// holds them: without the facts that the fleet topology derives for each, and with each value of
/// a connection's login that the request leaves out or blank kept from `stored`, the text of the
/// client file that `runtime.toml` names, as [`keep_login`] keeps it.
pub(super) fn as_file_connections(connections: &mut [Value], stored: Option<&str>) {
    let stored = stored_connections(stored);
    for connection in connections.iter_mut().filter_map(Value::as_table_mut) {
        connection.remove(USERNAME_SET);
        if let Some(points) = connection.get_mut("points").and_then(Value::as_array_mut) {
            for point in points.iter_mut().filter_map(Value::as_table_mut) {
                drop_derived_writable(point);
            }
        }
        keep_login(connection, &stored);
    }
}

/// The connections of the client file whose text is `stored`; none where there is no file or it
/// is no TOML with a list of connections.
fn stored_connections(stored: Option<&str>) -> Vec<Map<String, Value>> {
    let file = stored.and_then(|text| toml::from_str::<Map<String, Value>>(text).ok());
    file.as_ref()
        .and_then(|file| file.get("connections"))
        .and_then(Value::as_array)
        .map(|connections| {
            connections
                .iter()
                .filter_map(Value::as_table)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Takes out of `point` a `writable` that follows its `access`, as the topology derives it; one
/// that contradicts the access stays, for the client file to refuse.
fn drop_derived_writable(point: &mut Map<String, Value>) {
    let derived = match (
        point.get("access").and_then(Value::as_str),
        point.get("writable").and_then(Value::as_bool),
    ) {
        (Some(access), Some(writable)) => parse_opcua_client_access(Some(access), None)
            .is_ok_and(|access| access.can_write() == writable),
        _ => false,
    };
    if derived {
        point.remove("writable");
    }
}

/// Puts in `connection`, where its `auth` signs in with a user name, each value of its login that
/// it leaves out or blank from the connection of `stored` with the same name, while it keeps that
/// connection's `endpoint_url`: the user name, and the password beside the stored user name. A
/// stored value that is blank is no login and is not kept.
fn keep_login(connection: &mut Map<String, Value>, stored: &[Map<String, Value>]) {
    let signs_in = connection
        .get("auth")
        .and_then(Value::as_str)
        .is_some_and(|auth| {
            OPCUA_CLIENT_USERNAME_AUTH.contains(&auth.trim().to_ascii_lowercase().as_str())
        });
    if !signs_in {
        return;
    }
    let Some(saved) = stored.iter().find(|saved| {
        text(saved, "name").is_some_and(|name| text(connection, "name") == Some(name))
            && text(saved, "endpoint_url")
                .is_some_and(|endpoint| text(connection, "endpoint_url") == Some(endpoint))
    }) else {
        return;
    };
    if !given(connection, "username")
        && let Some(username) = text(saved, "username")
    {
        connection.insert("username".to_owned(), Value::String(username.to_owned()));
    }
    let same_user = text(saved, "username")
        .is_some_and(|username| text(connection, "username") == Some(username));
    if same_user
        && !given(connection, "password")
        && let Some(password) = text(saved, "password")
    {
        connection.insert("password".to_owned(), Value::String(password.to_owned()));
    }
}

/// The text of `key` in `table` without its surrounding blanks, as the client file reads it; `None`
/// where it is no text or blank.
fn text<'a>(table: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    table
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Whether `table` gives `key`: a value that is no blank text. Another value counts as given, for
/// the client file to refuse.
fn given(table: &Map<String, Value>, key: &str) -> bool {
    table
        .get(key)
        .is_some_and(|value| value.as_str().is_none_or(|text| !text.trim().is_empty()))
}

#[cfg(test)]
#[path = "client_connections_tests.rs"]
mod tests;
