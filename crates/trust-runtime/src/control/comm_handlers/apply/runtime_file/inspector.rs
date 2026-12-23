//! A form carries a projection of a runtime service. The ordinary protocol
//! reader still validates the full submission. Only changed fields belong in
//! the project, in their original section and layout (specification 25 §5.9).
use super::{field_error, runtime_section, CommApplyAction, CommApplyRequest, CommFieldError};
use crate::fleet_topology::same_params;
use serde_json::{json, Value};
use toml_edit::{value, DocumentMut, Item};

/// Bring a changed ADS client back to the file's representation. A status
/// summary cannot supply local_net_id, insecure_transport or an absent
/// symbol/address. Apply the keys the user changed over the stored record.
pub(super) fn ads_connections(
    request: &CommApplyRequest,
    params: &mut toml::Table,
    path: &std::path::Path,
) -> Result<(), CommFieldError> {
    let Some(shown) = request
        .expected_params
        .as_ref()
        .and_then(|v| v.get("connections"))
        .and_then(Value::as_array)
    else {
        return Ok(());
    };
    let Some(sent) = params
        .get_mut("connections")
        .and_then(toml::Value::as_array_mut)
    else {
        return Ok(());
    };
    let changed = || {
        field_error(
            "connections",
            "The ADS settings changed. Reopen this connection.",
        )
    };
    let source = std::fs::read_to_string(path).map_err(|_| changed())?;
    let stored = source.parse::<toml::Table>().map_err(|_| changed())?;
    let stored = stored
        .get("connections")
        .and_then(toml::Value::as_array)
        .ok_or_else(changed)?;
    if shown.len() != stored.len() {
        return Err(changed());
    }
    for (index, entry) in sent.iter_mut().enumerate() {
        let current = entry.as_table_mut().ok_or_else(changed)?;
        let name = current.get("name").and_then(toml::Value::as_str);
        let position = shown
            .iter()
            .position(|v| v["name"].as_str() == name)
            .unwrap_or(index);
        let old = shown.get(position).ok_or_else(changed)?;
        let mut saved = stored
            .get(position)
            .and_then(toml::Value::as_table)
            .cloned()
            .ok_or_else(changed)?;
        if saved.get("name").and_then(toml::Value::as_str) != old["name"].as_str() {
            return Err(changed());
        }
        for (key, value) in current.iter() {
            if key == "local_net_id_set"
                || key == "points"
                || old.get(key).is_some_and(|v| same_params(v, &json!(value)))
            {
                continue;
            }
            saved.insert(key.to_owned(), value.clone());
        }
        let points = request.params["connections"]
            .get(index)
            .and_then(|item| item.get("points"));
        if let Some(points) = points.filter(|list| !same_params(list, &old["points"])) {
            let mut list = points.as_array().cloned().ok_or_else(changed)?;
            for point in &mut list {
                point
                    .as_object_mut()
                    .ok_or_else(changed)?
                    .retain(|_, v| !v.is_null());
            }
            saved.insert(
                "points".to_owned(),
                super::json_to_toml(&Value::Array(list)),
            );
        }
        *current = saved;
    }
    Ok(())
}

pub(super) fn untouched_connections(request: &CommApplyRequest) -> bool {
    request.action == CommApplyAction::Upsert
        && request.expected_params.as_ref().is_some_and(|shown| {
            shown.get("connections").is_some()
                && same_params(&shown["connections"], &request.params["connections"])
                && shown["config_path"] == request.params["config_path"]
        })
}

/// The text of `runtime.toml` with the service `protocol` turned on; `None` when it is not there, or on
/// already.
pub(super) fn turned_on(runtime: &str, protocol: &str) -> Option<String> {
    let mut doc: DocumentMut = runtime.parse().ok()?;
    let text = turn_on(&mut doc, protocol).then(|| doc.to_string())?;
    (text != runtime).then_some(text)
}

/// Turns on the service `protocol` that `runtime.toml` holds already, and leaves its other settings as
/// they are written. Answers whether it holds it.
fn turn_on(doc: &mut DocumentMut, protocol: &str) -> bool {
    let section = runtime_section(protocol).unwrap_or(protocol);
    let service = doc
        .get_mut("runtime")
        .and_then(|runtime| runtime.get_mut(section))
        .and_then(Item::as_table_like_mut);
    let Some(service) = service else {
        return false;
    };
    match service.get_mut("enabled").and_then(Item::as_value_mut) {
        Some(enabled) => {
            let layout = enabled.decor().clone();
            *enabled = true.into();
            *enabled.decor_mut() = layout;
        }
        None => {
            service.insert("enabled", value(true));
        }
    }
    true
}

pub(super) fn patch(
    doc: &mut DocumentMut,
    protocol: &str,
    request: &CommApplyRequest,
    params: &toml::Table,
    normal: impl FnOnce(&mut DocumentMut) -> Result<(), CommFieldError>,
) -> Result<(), CommFieldError> {
    if request.params == json!({ "enabled": true }) && turn_on(doc, protocol) {
        return Ok(());
    }
    let Some(shown) = request
        .expected_params
        .as_ref()
        .and_then(Value::as_object)
        .filter(|_| {
            matches!(
                request.action,
                CommApplyAction::Upsert | CommApplyAction::Edit
            )
        })
    else {
        return normal(doc);
    };
    let section = runtime_section(protocol).unwrap_or(protocol);
    let source = doc.to_string();
    let mut draft = json!(source
        .parse::<toml::Table>()
        .map_err(|_| field_error("_", "Check runtime.toml."))?);
    let target = &mut draft["runtime"][section];
    if !target.is_object() {
        return Err(field_error(
            "_",
            "This service changed. Reopen its settings.",
        ));
    }
    let Some(sent) = request.params.as_object() else {
        return Err(field_error("_", "Expected settings."));
    };
    for (key, value) in sent {
        if key == "connections" || shown.get(key).is_some_and(|v| same_params(v, value)) {
            continue;
        }
        let (table, name) = match (protocol, key.as_str()) {
            ("opcua", "remove_login") => {
                if value == true
                    && let Some(server) = target.as_object_mut()
                {
                    server.remove("username");
                    server.remove("password");
                }
                continue;
            }
            ("runtime_cloud", "wan_allow_write") => (&mut target["wan"], "allow_write"),
            ("runtime_cloud", "link_transports") => (&mut target["links"], "transports"),
            _ => (&mut *target, key.as_str()),
        };
        if let Some(checked) = params.get(key) {
            table[name] = json!(checked);
        } else if let Some(fields) = table.as_object_mut() {
            fields.remove(name);
        }
    }
    let updated = draft
        .as_object()
        .ok_or_else(|| field_error("_", "Expected runtime settings."))?;
    let text =
        crate::config::edit_project_settings(&source, updated).map_err(|e| field_error("_", e))?;
    *doc = text
        .parse()
        .map_err(|_| field_error("_", "Check the proposed runtime settings."))?;
    Ok(())
}
