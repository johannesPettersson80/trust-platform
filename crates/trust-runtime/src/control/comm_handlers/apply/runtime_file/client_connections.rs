//! The OPC UA client's connections that a request writes, as the client file holds them
//! (specification 11, communication apply mutation and security). The fleet topology gives each
//! connection with facts that it derives, and without the connection's login, so a form that shows
//! the client sends the facts back and never holds the login (checklist G584: a Save of the
//! client's form was refused with ``unknown field `username_set` ``; G570: then until each login
//! was typed again). An Add writes its connections beside those that the file holds (checklist
//! G585: it wrote only its own, and every stored connection was gone).

use toml::map::Map;
use toml::Value;

use crate::opcua::{
    parse_opcua_client_access, OpcUaMessageSecurityMode, OpcUaSecurityPolicy,
    OPCUA_CLIENT_USERNAME_AUTH,
};

/// Restore masked OPC UA credentials under the same server and security
/// checks as the communication form. A re-entered credential is explicit.
///
/// # Errors
/// A changed destination or login requires fresh credentials.
pub fn restore_project_client_logins(
    stored: &str,
    edited: &mut serde_json::Value,
) -> Result<(), String> {
    let Some(entries) = edited
        .get_mut("connections")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return Ok(());
    };
    let previous = stored_connections(Some(stored));
    for entry in entries {
        let masked: Vec<_> = ["username", "password"]
            .into_iter()
            .filter(|key| entry[*key] == crate::security::SECRET_MARKER)
            .collect();
        if masked.is_empty() {
            continue;
        }
        let mut candidate = super::json_to_toml(entry);
        let connection = candidate
            .as_table_mut()
            .ok_or("Check the OPC UA connection.")?;
        for key in &masked {
            connection.remove(*key);
        }
        keep_login(connection, &previous);
        for key in masked {
            let value = connection
                .get(key)
                .and_then(Value::as_str)
                .ok_or("The OPC UA destination or login changed. Enter replacement credentials.")?;
            entry[key] = value.into();
        }
    }
    Ok(())
}

/// `target`, the connection that a test or a browse reaches, with the login that the client file of
/// the project at `project_root` stores for it. The panel never holds a stored login, so it names the
/// connection and leaves the login out; [`keep_login`]'s rules decide whether the stored one goes to
/// that server.
pub(in crate::control::comm_handlers) fn with_stored_login(
    project_root: Option<&std::path::Path>,
    target: &serde_json::Value,
) -> serde_json::Value {
    let mut target = target.clone();
    let stored = project_root.and_then(|root| {
        let runtime = std::fs::read_to_string(root.join("runtime.toml")).ok()?;
        let runtime = toml::from_str::<Map<String, Value>>(&runtime).ok()?;
        let file = runtime
            .get("runtime")
            .and_then(|runtime| runtime.get("opcua_client"))
            .and_then(|client| client.get("config_path"))
            .and_then(Value::as_str)
            .unwrap_or("opcua_client.toml");
        let path = super::path_policy::project_sidecar_path(root, file).ok()?;
        std::fs::read_to_string(path).ok()
    });
    let (Some(stored), Some(given)) = (stored, target.as_object_mut()) else {
        return target;
    };
    for key in ["username", "password"] {
        if given.get(key).and_then(serde_json::Value::as_str)
            == Some(crate::security::SECRET_MARKER)
        {
            given.remove(key);
        }
    }
    let mut candidate = super::json_to_toml(&serde_json::Value::Object(given.clone()));
    if let Some(connection) = candidate.as_table_mut() {
        keep_login(connection, &stored_connections(Some(&stored)));
        for key in ["username", "password"] {
            if let Some(value) = text(connection, key) {
                given.insert(key.to_owned(), value.into());
            }
        }
    }
    target
}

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
        drop_derived(connection);
        keep_login(connection, &stored);
    }
}

/// Takes the facts that the fleet topology derives out of `connection`.
pub(super) fn drop_derived(connection: &mut Map<String, Value>) {
    connection.remove(USERNAME_SET);
    if let Some(points) = connection.get_mut("points").and_then(Value::as_array_mut) {
        for point in points.iter_mut().filter_map(Value::as_table_mut) {
            drop_derived_writable(point);
        }
    }
}

/// Whether `connection` may keep the password that `saved`, the same connection before a change,
/// holds: it has a new one, or it goes to the same server, for the same user and with the same
/// security. One without a saved password has none to keep.
pub(super) fn keeps_login(
    connection: &Map<String, Value>,
    saved: &Map<String, Value>,
    entered: bool,
) -> bool {
    let same = |key: &str| text(connection, key) == text(saved, key);
    entered
        || text(connection, "password").is_none()
        || (same("endpoint_url") && same("username") && same_security(connection, saved))
}

/// The connections that an Add of `added` writes into the client file whose text is `stored`
/// (specification 11, communication apply mutation and security): every connection that the file
/// holds, as it holds it, and after the last each connection of `added` that the file does not hold
/// under its `name` for its `endpoint_url`. A connection that the file holds so gets each point of
/// the added one that it does not bind yet, after its last point, and keeps everything else, its
/// login among it. Any other connection or point is written as it is given, for the client file to
/// refuse as a name declared twice or a variable bound twice.
pub(super) fn with_added(added: &[Value], stored: Option<&str>) -> Vec<Value> {
    let mut connections: Vec<Value> = stored_connections(stored)
        .into_iter()
        .map(Value::Table)
        .collect();
    for connection in added {
        let held = connection.as_table().and_then(|given| {
            let at = connections
                .iter()
                .position(|held| held.as_table().is_some_and(|held| same_server(held, given)))?;
            Some((at, given))
        });
        match held {
            Some((at, given)) => add_points(&mut connections[at], given),
            None => connections.push(connection.clone()),
        }
    }
    connections
}

/// Whether `held`, a connection of the client file, is the one that `given` names: the same `name`
/// for the same `endpoint_url`, as the client file reads both.
fn same_server(held: &Map<String, Value>, given: &Map<String, Value>) -> bool {
    text(held, "name").is_some_and(|name| text(given, "name") == Some(name))
        && text(held, "endpoint_url")
            .is_some_and(|endpoint| text(given, "endpoint_url") == Some(endpoint))
}

/// Gives `held`, a connection of the client file, each point of `given` that it does not bind yet,
/// after its last point. A stored `points` that is no list stays as it is, for the client file to
/// refuse.
fn add_points(held: &mut Value, given: &Map<String, Value>) {
    let Some(held) = held.as_table_mut() else {
        return;
    };
    let new: Vec<Value> = given
        .get("points")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|point| !binds(held, point))
        .cloned()
        .collect();
    if new.is_empty() {
        return;
    }
    match held.get_mut("points") {
        Some(Value::Array(points)) => points.extend(new),
        Some(_) => {}
        None => {
            held.insert("points".to_owned(), Value::Array(new));
        }
    }
}

/// Whether `held`, a connection of the client file, binds `point`: holds a point of its `var` and
/// its `node_id`.
fn binds(held: &Map<String, Value>, point: &Value) -> bool {
    let Some(point) = point.as_table() else {
        return false;
    };
    held.get("points")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
        .any(|bound| {
            text(bound, "var").is_some_and(|var| text(point, "var") == Some(var))
                && text(bound, "node_id").is_some_and(|node| text(point, "node_id") == Some(node))
        })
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
/// connection's `endpoint_url`: the user name, and the password beside the stored user name while
/// it keeps the stored connection's security, as [`same_security`] reads it. A stored value that
/// is blank is no login and is not kept.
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
        && same_security(connection, saved)
        && !given(connection, "password")
        && let Some(password) = text(saved, "password")
    {
        connection.insert("password".to_owned(), Value::String(password.to_owned()));
    }
}

/// Whether `connection` keeps the security of `saved`, as the client file reads both: its
/// `security_policy` and `security_mode`, each `none` where it is left out, and its
/// `trust_server_certificate`, `false` where it is left out. A value that the client file refuses
/// keeps nothing. A stored password goes only over the connection's security that it was saved
/// with, never without encryption or to a server whose certificate is not checked unless it was
/// saved so (review of checklist G584).
fn same_security(connection: &Map<String, Value>, saved: &Map<String, Value>) -> bool {
    let policy_of = |table: &Map<String, Value>| {
        setting(table, "security_policy").and_then(OpcUaSecurityPolicy::parse)
    };
    let mode_of = |table: &Map<String, Value>| {
        setting(table, "security_mode").and_then(OpcUaMessageSecurityMode::parse)
    };
    let trusts_any_of = |table: &Map<String, Value>| {
        table
            .get("trust_server_certificate")
            .map_or(Some(false), Value::as_bool)
    };
    policy_of(connection).is_some_and(|policy| policy_of(saved) == Some(policy))
        && mode_of(connection).is_some_and(|mode| mode_of(saved) == Some(mode))
        && trusts_any_of(connection).is_some_and(|trusts| trusts_any_of(saved) == Some(trusts))
}

/// The text of the security setting `key` in `table`, the client file's `none` where it is left
/// out; `None` where it is no text.
fn setting<'a>(table: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    table.get(key).map_or(Some("none"), Value::as_str)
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
