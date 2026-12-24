//! A request about one server or PLC of a client (specification 11, "Communication apply mutation and
//! security"): `instance_id` is `<protocol>:<n>`, where `n` is the server's place among the
//! connections of the client's file, or `<protocol>:<name>` for a PLC of the S7 and the EtherNet/IP
//! client, which the fleet topology names as their links are named. Each server is a device of its own to the user, so one is
//! changed or removed while the others, the mistakes in them included, stay as they are written.

use std::path::Path;

use serde_json::Value as Json;
use toml::{Table, Value};

use super::super::{parse_instance_id, CONNECTION_CHANGED};
use super::publish::{publish, Change};
use super::{
    blocked_response, client_connections, declared, field_error, inspector, json_to_toml,
    path_policy, publish_refusal, reach, saved, sidecar_text, validated, CommApplyAction,
    CommApplyRequest, CommApplyResponse, CommFieldError,
};
use crate::bundle_builder::device_variables::change_variables;
use crate::config::{
    ads_toml_refusal, enip_toml_refusal, opcua_client_toml_refusal, s7_toml_refusal,
};
use crate::fleet_topology::same_params;

/// What a request about one server does. `None` for a request about the whole client: one that
/// names no server or gives `connections`, and the removal of the client's only server.
pub(super) fn apply(
    project_root: &Path,
    protocol: &str,
    request: &CommApplyRequest,
) -> Option<CommApplyResponse> {
    let instance_id = request.instance_id.as_deref()?;
    let one = matches!(
        request.action,
        CommApplyAction::Edit | CommApplyAction::Remove
    ) && request.params.get("connections").is_none();
    if !one {
        return None;
    }
    let changed = match Entry::of(protocol, instance_id) {
        Some(entry) => change(project_root, protocol, request, &entry),
        // An ID that names none of the client's connections does not stand for all of them.
        None if default_file(protocol).is_empty() => return None,
        None => Err(field_error(
            "instance_id",
            no_connection(protocol, instance_id),
        )),
    };
    match changed {
        Ok(response) => response,
        Err(error) => Some(blocked_response(
            protocol.to_owned(),
            String::new(),
            request.action,
            vec![error],
            None,
            request.instance_id.clone(),
        )),
    }
}

/// The refusal of an ID that names no connection of the client `protocol`.
fn no_connection(protocol: &str, instance_id: &str) -> String {
    let form = if named(protocol) {
        format!("{protocol}:<name>")
    } else {
        format!("{protocol}:0 for the first one")
    };
    format!("{instance_id:?} names no connection. Use {form}.")
}

fn change(
    project_root: &Path,
    protocol: &str,
    request: &CommApplyRequest,
    entry: &Entry,
) -> Result<Option<CommApplyResponse>, CommFieldError> {
    let changed = || field_error("instance_id", CONNECTION_CHANGED);
    let path = client_file(project_root, protocol)?;
    let stored = std::fs::read_to_string(&path).map_err(|_| changed())?;
    let mut servers: Vec<Value> = stored
        .parse::<Table>()
        .ok()
        .and_then(|file| file.get("connections")?.as_array().cloned())
        .ok_or_else(changed)?;
    let place = entry.place(&servers).ok_or_else(changed)?;
    let server = servers
        .get_mut(place)
        .and_then(Value::as_table_mut)
        .filter(|server| is_shown(server, request.expected_params.as_ref()))
        .ok_or_else(changed)?;
    if request.action == CommApplyAction::Remove {
        if servers.len() == 1 {
            return Ok(None);
        }
        servers.remove(place);
    } else {
        edit(server, request)?;
        let alone = Table::from_iter([(
            "connections".to_owned(),
            Value::Array(vec![Value::Table(server.clone())]),
        )]);
        if let Some(refused) = refusal(protocol, &alone.to_string()) {
            return Err(field_error("_", refused));
        }
    }
    let text = sidecar_text::with_connections(&path, &servers)?;
    // A mistake in another server's entry was there before and stays that entry's own.
    if refusal(protocol, &stored).is_none()
        && let Some(refused) = refusal(protocol, &text)
    {
        return Err(field_error("_", refused));
    }
    let instance_id = servers
        .get(place)
        .filter(|_| request.action == CommApplyAction::Edit)
        .map_or_else(
            || request.instance_id.clone(),
            |server| entry.instance_id(protocol, server),
        );
    let answer = |answer: CommApplyResponse| CommApplyResponse {
        instance_id: instance_id.clone(),
        ..answer
    };
    if request.dry_run {
        return Ok(Some(answer(validated(protocol.to_owned(), request, &path))));
    }
    let declarations = declared::of_client(project_root, protocol, Some(&text));
    let declares = change_variables(&declarations);
    let mut changes = declared::steps(&declarations);
    changes.push(Change::Write {
        path: &path,
        text: &text,
    });
    let runtime_path = project_root.join("runtime.toml");
    let runtime = std::fs::read_to_string(&runtime_path)
        .ok()
        .and_then(|runtime| {
            let on = (request.params.get(SWITCH) == Some(&Json::Bool(true)))
                .then(|| inspector::turned_on(&runtime, protocol))
                .flatten();
            let reaches = on.as_deref().unwrap_or(&runtime);
            // Who turns the client on lets it reach every server that it has.
            let before = on.is_none().then_some(stored.as_str());
            reach::for_client(protocol, reaches, before, Some(&text)).or(on)
        });
    if let Some(runtime) = &runtime {
        changes.push(Change::Write {
            path: &runtime_path,
            text: runtime,
        });
    }
    if let Err(failure) = publish(&changes) {
        return Ok(Some(publish_refusal(
            protocol.to_owned(),
            request.action,
            failure,
        )));
    }
    let saved = saved(
        protocol.to_owned(),
        request,
        &path,
        "Saved. Restart the runtime to use it.",
    );
    Ok(Some(answer(saved.declaring(declares))))
}

/// What names an entry of a client's file.
enum Entry {
    Place(usize),
    Name(String),
}

impl Entry {
    /// The entry of the client `protocol` that `instance_id` names; `None` for another protocol's.
    fn of(protocol: &str, instance_id: &str) -> Option<Self> {
        if named(protocol) {
            let (client, name) = instance_id.split_once(':')?;
            return (client == protocol).then(|| Self::Name(name.to_owned()));
        }
        let (client, place) = parse_instance_id(Some(instance_id))?;
        (client == protocol).then_some(Self::Place(place))
    }

    fn place(&self, servers: &[Value]) -> Option<usize> {
        match self {
            Self::Place(place) => Some(*place),
            Self::Name(name) => servers
                .iter()
                .position(|server| server.get("name").and_then(Value::as_str) == Some(name)),
        }
    }

    /// What names the entry `server` from now on: a new name names it anew.
    fn instance_id(&self, protocol: &str, server: &Value) -> Option<String> {
        match self {
            Self::Place(place) => Some(format!("{protocol}:{place}")),
            Self::Name(_) => name_id(protocol, server.as_table()?),
        }
    }
}

/// Whether the entries of the client `protocol` are named instead of numbered.
fn named(protocol: &str) -> bool {
    matches!(protocol, "s7" | "enip")
}

/// The `instance_id` of the PLC `entry` of a client that names its entries.
pub(super) fn name_id(protocol: &str, entry: &Table) -> Option<String> {
    Some(format!("{protocol}:{}", entry.get("name")?.as_str()?))
}

/// The file that holds the servers of the client `protocol`.
pub(super) fn client_file(
    project_root: &Path,
    protocol: &str,
) -> Result<std::path::PathBuf, CommFieldError> {
    let named = std::fs::read_to_string(project_root.join("runtime.toml"))
        .ok()
        .and_then(|text| text.parse::<Table>().ok())
        .and_then(|runtime| {
            let path = runtime
                .get("runtime")?
                .get(protocol)?
                .get("config_path")?
                .as_str()?;
            Some(path.to_owned())
        });
    path_policy::project_sidecar_path(
        project_root,
        named.as_deref().unwrap_or(default_file(protocol)),
    )
    .map_err(|message| field_error("config_path", message))
}

/// The file of the client `protocol` where `runtime.toml` names none.
pub(super) fn default_file(protocol: &str) -> &'static str {
    declared::CLIENTS
        .iter()
        .find(|(client, _)| *client == protocol)
        .map_or("", |(_, file)| file)
}

/// Whether `server` is the one that the caller showed: it still has the name and the address that
/// the caller names.
fn is_shown(server: &Table, shown: Option<&Json>) -> bool {
    let named = |key: &str| Some(shown?.get(key)?.as_str()?.trim());
    let port = |port: Option<i64>| port.unwrap_or(851);
    ["name", "endpoint_url", "host", "target_net_id"]
        .into_iter()
        .all(|key| {
            named(key).is_none_or(|shown| {
                server
                    .get(key)
                    .and_then(Value::as_str)
                    .is_some_and(|stored| stored.trim() == shown)
            })
        })
        && shown
            .and_then(|shown| shown.get("ams_port"))
            .is_none_or(|shown| {
                port(shown.as_i64()) == port(server.get("ams_port").and_then(Value::as_integer))
            })
}

/// The client's own switch, which stands in `runtime.toml` and turns all its servers on.
const SWITCH: &str = "enabled";

/// Gives `server` each setting of the request that is another than the one that was shown.
fn edit(server: &mut Table, request: &CommApplyRequest) -> Result<(), CommFieldError> {
    let sent = request
        .params
        .as_object()
        .ok_or_else(|| field_error("_", "Expected the settings of the server."))?;
    let shown = request.expected_params.as_ref().and_then(Json::as_object);
    let shown = |key: &str| shown.and_then(|shown| shown.get(key));
    let stored = server.clone();
    for (key, value) in sent {
        if key == SWITCH || shown(key).is_some_and(|shown| same_params(shown, value)) {
            continue;
        }
        if key == "points" {
            let points = points(server, shown(key), value);
            server.insert(key.clone(), Value::Array(points));
        } else if value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()) {
            server.remove(key);
        } else {
            server.insert(key.clone(), json_to_toml(value));
        }
    }
    if !client_connections::keeps_login(server, &stored, sent.contains_key("password")) {
        return Err(field_error("password", LOGIN_CHANGED));
    }
    client_connections::drop_derived(server);
    Ok(())
}

/// The refusal of a server that changed while its password is the one that was saved for it before.
const LOGIN_CHANGED: &str =
    "The server, its security or its user name changed, so the saved password is not used. Enter it again.";

/// The points of `server` as the request gives them: one that is as it was shown stays as it is
/// written.
fn points(server: &Table, shown: Option<&Json>, given: &Json) -> Vec<Value> {
    let list = |points: Option<&Json>| points.and_then(Json::as_array).cloned().unwrap_or_default();
    let shown = list(shown);
    let stored = server.get("points").and_then(Value::as_array);
    list(Some(given))
        .iter()
        .map(|point| {
            let untouched = shown.iter().any(|shown| same_params(shown, point));
            stored
                .into_iter()
                .flatten()
                .find(|stored| {
                    untouched && stored.get("var").and_then(Value::as_str) == point["var"].as_str()
                })
                .cloned()
                .unwrap_or_else(|| {
                    let mut point = point.clone();
                    if let Some(point) = point.as_object_mut() {
                        point.retain(|_, value| !value.is_null());
                    }
                    json_to_toml(&point)
                })
        })
        .collect()
}

/// Why the reader of the client `protocol` refuses `text`.
pub(super) fn refusal(protocol: &str, text: &str) -> Option<String> {
    let refused = match protocol {
        "ads" => ads_toml_refusal(text),
        "s7" => s7_toml_refusal(text),
        "enip" => enip_toml_refusal(text),
        _ => opcua_client_toml_refusal(text),
    };
    refused.map(|refused| refused.message)
}

#[cfg(test)]
#[path = "one_server_tests.rs"]
mod tests;
