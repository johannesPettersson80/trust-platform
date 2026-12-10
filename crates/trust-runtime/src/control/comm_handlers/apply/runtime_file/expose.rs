//! `comm.apply` `expose`: adds globals to a server's lists in the section that `runtime.toml`
//! stores for it, and keeps every other stored key of the section, the server's login and
//! `enabled` among them (specification 11, "Communication apply mutation and security";
//! checklist G567: Expose wrote the whole section from the fleet topology's projection, which
//! carries no login).

use std::path::Path;

use toml_edit::{Array, DocumentMut, Item, Value as EditValue};

use super::{
    blocked_response, field_error, load_runtime_doc, runtime_section, write_checked,
    CommApplyRequest, CommApplyResponse, CommFieldError,
};

/// The lists of globals that an `expose` of `protocol` adds to; none for a protocol that is no
/// server of globals.
fn lists(protocol: &str) -> &'static [&'static str] {
    match protocol {
        "opcua" => &["expose"],
        "ads_server" => &["expose", "writable"],
        _ => &[],
    }
}

/// Whether `protocol` is a server whose lists of globals an `expose` adds to.
pub(in crate::control::comm_handlers::apply) fn exposes_globals(protocol: &str) -> bool {
    !lists(protocol).is_empty()
}

/// The refusal of an `expose` of a protocol that is no server of globals.
pub(in crate::control::comm_handlers::apply) fn not_a_server() -> CommFieldError {
    field_error(
        "action",
        "Only the OPC UA server and the ADS server expose globals.",
    )
}

/// The `expose` of `request` into the `runtime.toml` at `runtime_path`: the names added to the
/// server's section as the file stores it ([`add_names`]), then checked as the runtime loads the
/// file and written. A missing `runtime.toml` stores no server, so the template that stands in for
/// it when another action writes a section is never exposed into.
pub(super) fn apply(
    runtime_path: &Path,
    protocol: String,
    request: &CommApplyRequest,
) -> CommApplyResponse {
    let refused = |protocol: String, field_errors: Vec<CommFieldError>| {
        blocked_response(
            protocol,
            String::new(),
            request.action,
            field_errors,
            Some(runtime_path.display().to_string()),
            None,
        )
    };
    if matches!(runtime_path.try_exists(), Ok(false)) {
        let refusal = not_configured(&protocol);
        return refused(protocol, vec![refusal]);
    }
    let mut doc = match load_runtime_doc(runtime_path, &protocol, request.action) {
        Ok(doc) => doc,
        Err(response) => return *response,
    };
    if let Err(field_errors) = add_names(&mut doc, &protocol, &request.params) {
        return refused(protocol, field_errors);
    }
    write_checked(doc, runtime_path, protocol, request)
}

/// Adds the globals that `params` names to the lists of the section that `doc` stores for the
/// server `protocol`: each name that a list does not hold yet, after the names that it holds.
/// Nothing else of the section changes. A stored section that is no table, or a stored list that
/// is no list, stays as stored, for the check of `runtime.toml` to refuse.
///
/// # Errors
///
/// The field errors of `params` that are no object, name no global, give a parameter that is none
/// of the server's lists or a value that is no list of names, and of a `runtime.toml` without the
/// server's section. The caller then writes nothing.
fn add_names(
    doc: &mut DocumentMut,
    protocol: &str,
    params: &serde_json::Value,
) -> Result<(), Vec<CommFieldError>> {
    let names = requested_names(protocol, params)?;
    let section = runtime_section(protocol).ok_or_else(|| vec![not_a_server()])?;
    let stored = doc.get("runtime").and_then(|runtime| runtime.get(section));
    if stored.is_none_or(Item::is_none) {
        return Err(vec![not_configured(protocol)]);
    }
    let Some(stored) = doc
        .get_mut("runtime")
        .and_then(|runtime| runtime.get_mut(section))
        .and_then(Item::as_table_like_mut)
    else {
        return Ok(());
    };
    for (list, list_names) in names {
        if list_names.is_empty() {
            continue;
        }
        let item = stored
            .entry(list)
            .or_insert(Item::Value(EditValue::Array(Array::new())));
        let Some(stored_names) = item.as_array_mut() else {
            continue;
        };
        for name in list_names {
            if !stored_names
                .iter()
                .any(|stored_name| stored_name.as_str().map(str::trim) == Some(name.as_str()))
            {
                stored_names.push(name);
            }
        }
    }
    Ok(())
}

const NOT_A_LIST: &str = "Give the globals as a list of names.";

/// The names that `params` asks an `expose` of `protocol` to add, per list.
fn requested_names(
    protocol: &str,
    params: &serde_json::Value,
) -> Result<Vec<(&'static str, Vec<String>)>, Vec<CommFieldError>> {
    let lists = lists(protocol);
    if lists.is_empty() {
        return Err(vec![not_a_server()]);
    }
    let none = serde_json::Map::new();
    let params = match params {
        serde_json::Value::Null => &none,
        serde_json::Value::Object(params) => params,
        _ => return Err(vec![field_error("params", "Parameters must be an object.")]),
    };
    let mut errors: Vec<CommFieldError> = params
        .keys()
        .filter(|key| !lists.contains(&key.as_str()))
        .map(|key| {
            field_error(
                key.as_str(),
                "Expose adds only to this server's lists of globals.",
            )
        })
        .collect();
    let mut names = Vec::new();
    for list in lists {
        let Some(value) = params.get(*list) else {
            continue;
        };
        match list_of_names(value) {
            Some(list_names) => names.push((*list, list_names)),
            None => errors.push(field_error(*list, NOT_A_LIST)),
        }
    }
    let chosen = names
        .iter()
        .any(|(list, list_names)| *list == "expose" && !list_names.is_empty());
    if !chosen && !errors.iter().any(|error| error.field == "expose") {
        errors.push(field_error(
            "expose",
            "Choose at least one global to expose.",
        ));
    }
    if errors.is_empty() {
        Ok(names)
    } else {
        Err(errors)
    }
}

/// `value`'s names without their surrounding blanks, or `None` when it is no list of non-blank
/// strings.
fn list_of_names(value: &serde_json::Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

/// The refusal of an `expose` for a `runtime.toml` without the server's section.
fn not_configured(protocol: &str) -> CommFieldError {
    field_error(
        "protocol",
        if protocol == "ads_server" {
            "The ADS server is not configured in runtime.toml. Add it first."
        } else {
            "The OPC UA server is not configured in runtime.toml. Add it first."
        },
    )
}

#[cfg(test)]
#[path = "expose_tests.rs"]
mod tests;
