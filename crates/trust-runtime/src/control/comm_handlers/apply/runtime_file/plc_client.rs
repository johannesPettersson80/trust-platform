//! The S7 and the EtherNet/IP client (specification 11, "Communication apply mutation and
//! security"). Their forms hold one PLC, an entry of `connections` in the client's file, so an Add
//! writes one more and turns the client on. A PLC is changed and removed by `one_server`; a
//! request without one is about the whole client: `disable`, `upsert` with `enabled` alone, and the
//! removal of the only PLC, with which the client's file goes too.

use std::path::Path;

use toml::{Table, Value};
use toml_edit::value;

use super::super::super::schema;
use super::publish::publish;
use super::{
    blocked_response, declared, ensure_table, field_error, load_runtime_doc, normalized_params,
    one_server, publish_refusal, reach, saved, sidecar_changes, sidecar_text, validated,
    CommApplyAction, CommApplyRequest, CommApplyResponse, CommFieldError,
};
use crate::bundle_builder::device_variables::change_variables;

pub(super) fn apply(
    project_root: &Path,
    protocol: String,
    request: CommApplyRequest,
) -> CommApplyResponse {
    if let Some(response) = one_server::apply(project_root, &protocol, &request) {
        return response;
    }
    match change(project_root, &protocol, &request) {
        Ok(response) => response,
        Err(errors) => blocked_response(
            protocol,
            String::new(),
            request.action,
            errors,
            None,
            request.instance_id,
        ),
    }
}

fn change(
    project_root: &Path,
    protocol: &str,
    request: &CommApplyRequest,
) -> Result<CommApplyResponse, Vec<CommFieldError>> {
    let one = |error: CommFieldError| vec![error];
    let runtime_path = project_root.join("runtime.toml");
    let mut runtime = match load_runtime_doc(&runtime_path, protocol, request.action) {
        Ok(runtime) => runtime,
        Err(refused) => return Ok(*refused),
    };
    let path = one_server::client_file(project_root, protocol).map_err(one)?;
    let mut params = normalized_params(request)?;
    let enabled = params.remove("enabled").and_then(|value| value.as_bool());
    let adds = !params.is_empty()
        && matches!(
            request.action,
            CommApplyAction::Add | CommApplyAction::Upsert | CommApplyAction::Validate
        );
    let mut added = None;
    let mut text = None;
    if adds {
        let plc = without_defaults(protocol, params);
        let mut plcs = connections(&path);
        let refusal = |plcs: &[Value]| one_server::refusal(protocol, &file_of(plcs));
        // A mistake in a PLC that is there already is that PLC's own.
        let others_are_right = refusal(&plcs).is_none();
        plcs.push(Value::Table(plc.clone()));
        let refused = refusal(&plcs[plcs.len() - 1..])
            .or_else(|| others_are_right.then(|| refusal(&plcs)).flatten());
        if let Some(refused) = refused {
            return Err(one(refused_field(protocol, &plc, refused)));
        }
        added = one_server::name_id(protocol, &plc);
        text = Some(sidecar_text::with_connections(&path, &plcs).map_err(one)?);
    } else if request.action == CommApplyAction::Add {
        return Err(one(field_error("name", "Enter the name of the PLC.")));
    }
    let table = ensure_table(runtime.as_table_mut(), "runtime").map_err(one)?;
    if request.action == CommApplyAction::Remove {
        table.remove(protocol);
    } else {
        let on = request.action != CommApplyAction::Disable && enabled.unwrap_or(true);
        let section = ensure_table(table, protocol).map_err(one)?;
        section.insert("enabled", value(on));
    }
    let runtime = runtime.to_string();
    let stored = std::fs::read_to_string(&path).ok();
    let stored = stored.as_deref();
    let (before, after) = match request.action {
        CommApplyAction::Remove => (stored, None),
        CommApplyAction::Disable => (stored, stored),
        _ if adds => (stored, text.as_deref()),
        // Who turns the client on lets it reach every PLC that it has.
        _ => (None, stored),
    };
    let runtime = reach::for_client(protocol, &runtime, before, after).unwrap_or(runtime);
    crate::config::validate_runtime_toml_text(&runtime)
        .map_err(|error| one(field_error("_", error.to_string())))?;
    let answer = |answer: CommApplyResponse| CommApplyResponse {
        instance_id: added.clone().or_else(|| request.instance_id.clone()),
        ..answer
    };
    if request.dry_run || request.action == CommApplyAction::Validate {
        return Ok(answer(validated(protocol.to_owned(), request, &path)));
    }
    let declarations = declared::of_request(
        project_root,
        protocol,
        request.action,
        &path,
        text.as_deref(),
    );
    let declares = change_variables(&declarations);
    let mut changes = declared::steps(&declarations);
    changes.extend(sidecar_changes(
        request.action,
        &runtime_path,
        &runtime,
        &path,
        text.as_deref(),
    ));
    if let Err(failure) = publish(&changes) {
        return Ok(publish_refusal(
            protocol.to_owned(),
            request.action,
            failure,
        ));
    }
    let saved = saved(
        protocol.to_owned(),
        request,
        &path,
        "Saved. Restart the runtime to use it.",
    );
    Ok(answer(saved.declaring(declares)))
}

/// The PLCs that the client's file holds; none where there is no file yet.
fn connections(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| text.parse::<Table>().ok())
        .and_then(|file| file.get("connections")?.as_array().cloned())
        .unwrap_or_default()
}

fn file_of(plcs: &[Value]) -> String {
    Table::from_iter([("connections".to_owned(), Value::Array(plcs.to_vec()))]).to_string()
}

/// `params` without the values that the client uses anyway, so that the file says what the user
/// chose. What a form asks before `More settings` stays.
fn without_defaults(protocol: &str, mut params: Table) -> Table {
    for (key, default) in schema::advanced_defaults(protocol) {
        if params
            .get(key)
            .is_some_and(|value| serde_json::to_value(value).ok().as_ref() == Some(&default))
        {
            params.remove(key);
        }
    }
    params
}

/// The refusal of a new PLC, at the field of the form that it names. The form knows the PLC, so its
/// name does not stand before the reason.
fn refused_field(protocol: &str, plc: &Table, refused: String) -> CommFieldError {
    let name = plc.get("name").and_then(Value::as_str).unwrap_or_default();
    let reason = [
        format!("connection '{name}': "),
        "connection 1: ".to_owned(),
        "connection #1: ".to_owned(),
    ]
    .iter()
    .find_map(|start| refused.strip_prefix(start.as_str()))
    .unwrap_or(&refused)
    .to_owned();
    let no_points = plc
        .get("points")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty);
    if no_points && reason.starts_with("points: ") {
        return field_error("points", "Add at least one variable.".to_owned());
    }
    let field = if reason.starts_with("point") {
        "points"
    } else {
        let fields = schema::field_ids(protocol);
        reason
            .split(|character: char| !character.is_alphanumeric() && character != '_')
            .find_map(|word| fields.iter().copied().find(|id| *id == word))
            .unwrap_or("_")
    };
    field_error(field, reason)
}

#[cfg(test)]
#[path = "plc_client_tests.rs"]
mod tests;
