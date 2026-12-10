//! The login that `runtime.toml` stores for the OPC UA server, which a request for the server keeps
//! where it does not give it (specification 11, communication apply mutation). The fleet topology
//! gives of a stored login only that it is set, so a form that shows the server never holds it
//! (checklist G570: a Save of the server's form deleted its stored login, or was refused until the
//! login was typed again).

use toml_edit::{DocumentMut, Item};

use super::{field_error, CommFieldError};

/// The request's parameter that keeps no stored login; it is no setting of the server.
const REMOVE_LOGIN: &str = "remove_login";

/// The values of the server's login, each of which a request keeps where it does not give it.
const LOGIN: [&str; 2] = ["username", "password"];

/// Puts in `params`, the parameters of the OPC UA server that a request writes, each value of the
/// login that `doc`, the stored `runtime.toml`, holds for the server where `params` leave it out or
/// blank, unless `params` set `remove_login`, which this takes out of `params`.
///
/// # Errors
///
/// The field error of a `remove_login` that is no boolean.
pub(super) fn keep_stored_login(
    params: &mut toml::map::Map<String, toml::Value>,
    doc: &DocumentMut,
) -> Result<(), CommFieldError> {
    let remove = match params.remove(REMOVE_LOGIN) {
        None => false,
        Some(toml::Value::Boolean(remove)) => remove,
        Some(_) => {
            return Err(field_error(
                REMOVE_LOGIN,
                "Choose whether to remove the saved login.",
            ));
        }
    };
    if remove {
        return Ok(());
    }
    let stored = doc
        .get("runtime")
        .and_then(Item::as_table_like)
        .and_then(|runtime| runtime.get("opcua"))
        .and_then(Item::as_table_like);
    for key in LOGIN {
        let given = params
            .get(key)
            .is_some_and(|value| value.as_str().is_none_or(|text| !text.trim().is_empty()));
        if given {
            continue;
        }
        if let Some(value) = stored
            .and_then(|section| section.get(key))
            .and_then(Item::as_str)
        {
            params.insert(key.to_owned(), toml::Value::String(value.to_owned()));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "kept_login_tests.rs"]
mod tests;
