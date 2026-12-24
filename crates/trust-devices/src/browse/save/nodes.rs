//! The variables of an OPC UA server: each one that the user ticks becomes a point of the server's
//! connection and a variable of the program (specification 11, "Communication apply mutation and
//! security").

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};
use trust_runtime::bundle_builder::device_variables::{own_file, ProjectNames};
use trust_runtime::opcua::CLIENT_DECLARATIONS;

use super::{Choice, Refused, Saved};
use crate::browse::run::BrowsedNode;
use crate::browse::{twincat, used};
use crate::session::Session;
use crate::topology;
use crate::view::types::ItemId;

pub(super) fn save(session: &Session, choice: &Choice<'_>) -> Result<Saved, Refused> {
    let folder = choice.program()?;
    let before = used::of(&choice.resolved);
    let mut taken: BTreeSet<String> = choice
        .runtime
        .connections
        .iter()
        .filter(|connection| connection.protocol == choice.resolved.protocol)
        .filter_map(|connection| connection.params.get("points")?.as_array())
        .flatten()
        .filter_map(|point| point["var"].as_str())
        .map(|name| used::global_name(name).to_ascii_uppercase())
        .collect();
    let declared = own_file(folder, CLIENT_DECLARATIONS);
    let names = ProjectNames::of(folder, &declared);
    let mut added = Vec::new();
    let leaves: Vec<&BrowsedNode> = choice.leaves().into_iter().map(|(_, node)| node).collect();
    let new: Vec<Value> = leaves
        .iter()
        .filter_map(|node| {
            let data_type = data_type(node)?;
            let name = names.free_name(&wanted(node, &leaves), Some(data_type), &taken);
            taken.insert(name.to_ascii_uppercase());
            added.push(name.clone());
            let access = if choice.writable && node.writable == Some(true) {
                "read_write"
            } else {
                "read"
            };
            Some(json!({
                "var": name, "node_id": node.node_id, "type": data_type, "access": access,
            }))
        })
        .collect();
    let removed = before
        .into_iter()
        .filter(|used| choice.remove.contains(&used.key))
        .map(|used| used.variable.unwrap_or(used.source))
        .collect();
    let (item, written) = if let Some(connection) = choice.known() {
        let mut points: Vec<Value> = connection
            .params
            .get("points")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|point| {
                let node = point["node_id"].as_str().unwrap_or_default();
                !choice.remove.iter().any(|gone| gone == node)
            })
            .cloned()
            .collect();
        points.extend(new);
        if points.is_empty() {
            return Err(Refused::Last);
        }
        let written = choice.edit(&choice.writes, connection, |params| {
            params.insert("points".to_owned(), Value::Array(points));
            if connection.disabled {
                // Who chooses its variables uses it, as with a TwinCAT controller.
                params.insert("enabled".to_owned(), json!(true));
            }
        })?;
        (Some(connection.id.clone()), written)
    } else {
        let written = choice.apply(
            &choice.writes,
            &json!({
                "protocol": choice.resolved.protocol,
                "action": "add",
                "params": {
                    "enabled": true,
                    "connections": [server(session, choice, new)],
                },
            }),
        )?;
        let place = choice
            .runtime
            .connections
            .iter()
            .filter(|connection| connection.protocol == choice.resolved.protocol)
            .count();
        let item = topology::connection_id(
            choice.runtime.id.as_str(),
            &format!("{}:{place}", choice.resolved.protocol),
        );
        (item.map(ItemId), written)
    };
    Ok(Saved {
        item,
        added,
        removed,
        declared: Some(declared),
        program: written.changes_the_program(),
        stored: written.stored,
        unnoted: written.unnoted,
    })
}

/// The connection to a server that the project does not have yet. The login that the user gave is
/// the one of the program.
fn server(session: &Session, choice: &Choice<'_>, points: Vec<Value>) -> Value {
    let target = &choice.resolved.params;
    let endpoint = twincat::text(target, &["endpoint_url"]).unwrap_or_default();
    let mut server = Map::new();
    server.insert("name".to_owned(), json!(name(choice, endpoint)));
    server.insert("endpoint_url".to_owned(), json!(endpoint));
    for key in ["security_policy", "security_mode"] {
        let value = twincat::text(target, &[key]).unwrap_or("none");
        server.insert(key.to_owned(), json!(value));
    }
    match session.browse().login(endpoint) {
        Some(login) => {
            server.insert("auth".to_owned(), json!("username"));
            server.insert("username".to_owned(), json!(login.username));
            server.insert("password".to_owned(), json!(login.password));
        }
        None => {
            server.insert("auth".to_owned(), json!("anonymous"));
        }
    }
    server.insert("points".to_owned(), Value::Array(points));
    Value::Object(server)
}

/// The server's own name, or its address for one that says none, which no other server has.
fn name(choice: &Choice<'_>, endpoint: &str) -> String {
    let address = endpoint.strip_prefix("opc.tcp://").unwrap_or(endpoint);
    let name = match choice.resolved.name.trim() {
        "" => address,
        name => name,
    };
    let taken: Vec<&str> = choice
        .runtime
        .connections
        .iter()
        .filter(|connection| connection.protocol == choice.resolved.protocol)
        .filter_map(|connection| twincat::text(&connection.params, &["name"]))
        .collect();
    std::iter::once(name.to_owned())
        .chain((2..=taken.len() + 2).map(|number| format!("{name} {number}")))
        .find(|name| !taken.iter().any(|other| other.eq_ignore_ascii_case(name)))
        .unwrap_or_else(|| name.to_owned())
}

/// The type of a variable in the client's file, or `None` for one that truST cannot read.
#[must_use]
pub(crate) fn data_type(node: &BrowsedNode) -> Option<&'static str> {
    Some(match node.data_type.as_deref()? {
        "bool" => "BOOL",
        "sbyte" => "SINT",
        "byte" => "USINT",
        "int16" => "INT",
        "uint16" => "UINT",
        "int32" => "DINT",
        "uint32" => "UDINT",
        "int64" => "LINT",
        "uint64" => "ULINT",
        "float" => "REAL",
        "double" => "LREAL",
        "string" => "STRING",
        _ => return None,
    })
}

/// The name that a variable gets in the program: the one of its group and its own, such as
/// `Boiler/Temperature`, and more of the path where another of `chosen` would get the same.
fn wanted(node: &BrowsedNode, chosen: &[&BrowsedNode]) -> String {
    let end = |node: &BrowsedNode, count: usize| {
        let path: Vec<&str> = node.path.split('/').collect();
        path[path.len().saturating_sub(count)..].join("/")
    };
    let is_alone = |name: &str, count: usize| {
        chosen
            .iter()
            .filter(|other| end(other, count).eq_ignore_ascii_case(name))
            .count()
            <= 1
    };
    (2..=node.path.split('/').count())
        .map(|count| (count, end(node, count)))
        .find(|(count, name)| is_alone(name, *count))
        .map_or_else(|| node.path.clone(), |(_, name)| name)
}
