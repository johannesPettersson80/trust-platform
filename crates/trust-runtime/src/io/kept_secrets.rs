//! A secret that a request keeps as the marker `<redacted>` (specification 11, I/O configuration
//! routes and communication apply mutation). Every projection of a configuration that a client can
//! read gives a stored secret as the marker, so a client that saves what it read sends the marker
//! back: the save keeps the value stored at the same place, while the request keeps the stored
//! authentication destination. `comm.apply` keeps secrets by [`restore`] and [`check`]; the I/O
//! configuration routes check the destination by [`check`] and put the stored values back in their
//! own forms of the configuration, its JSON and its text.

use crate::error::RuntimeError;

/// The marker that stands for a stored secret in what a client reads, and that keeps it in what a
/// client saves.
pub(crate) const SECRET_MARKER: &str = "<redacted>";

/// Checks that `requested`, the parameters of the driver `driver` that a request saves, keep the
/// authentication destination of `stored`, the parameters that they replace, where they keep a
/// stored credential as the marker; a request that keeps none passes.
///
/// # Errors
///
/// A generic refusal, which names no stored value, where the destination changed or where no
/// parameters are stored.
pub(crate) fn check(
    driver: &str,
    requested: &toml::Value,
    stored: Option<&toml::Value>,
) -> Result<(), RuntimeError> {
    if !keeps_stored_credential(requested, stored) {
        return Ok(());
    }
    let denied = || {
        RuntimeError::InvalidConfig(
        "stored I/O credentials require unchanged authentication context; enter replacement credentials".into(),
    )
    };
    let stored = stored.ok_or_else(denied)?;
    let same = match driver.trim().to_ascii_lowercase().as_str() {
        "mqtt" | "mqtt-tcp" => crate::io::MqttIoDriver::same_credential_context(
            &as_written(requested, stored),
            &as_written(stored, stored),
        )
        .map_err(|_| denied())?,
        _ => {
            let mut projection = stored.clone();
            redact(&mut projection);
            requested == &projection
        }
    };
    if same {
        Ok(())
    } else {
        Err(denied())
    }
}

/// The parameters `params` as a save writes them over the stored driver's parameters `stored`:
/// without a form's empty optional values (specification 11, I/O configuration routes). A form
/// sends an empty field that the stored file never held, and an older save may have stored one, so
/// neither changes the authentication context.
fn as_written(params: &toml::Value, stored: &toml::Value) -> toml::Value {
    let mut written = params.clone();
    crate::io::strip_empty_optional_values(&mut written, Some(stored));
    written
}

/// Whether `value` keeps a credential of `stored`: a secret-valued parameter that comes back as
/// the marker, where the value stored at the same place is not the empty string. A marker that
/// stands for an empty stored secret keeps no credential, so it needs no unchanged context
/// (specification 11, I/O configuration routes); one with nothing stored is refused where it is
/// restored.
fn keeps_stored_credential(value: &toml::Value, stored: Option<&toml::Value>) -> bool {
    match value {
        toml::Value::Table(table) => table.iter().any(|(key, child)| {
            let kept = stored.and_then(|stored| stored.get(key));
            if crate::security::is_secret_param_key(key) && child.as_str() == Some(SECRET_MARKER) {
                kept.and_then(toml::Value::as_str) != Some("")
            } else {
                keeps_stored_credential(child, kept)
            }
        }),
        toml::Value::Array(values) => values.iter().enumerate().any(|(index, child)| {
            keeps_stored_credential(child, stored.and_then(|stored| stored.get(index)))
        }),
        _ => false,
    }
}

fn redact(value: &mut toml::Value) {
    match value {
        toml::Value::Table(table) => {
            for (key, child) in table {
                if crate::security::is_secret_param_key(key) {
                    *child = toml::Value::String(SECRET_MARKER.to_owned());
                } else {
                    redact(child);
                }
            }
        }
        toml::Value::Array(values) => values.iter_mut().for_each(redact),
        _ => {}
    }
}

/// Puts back in `params`, for each secret-valued parameter that comes as the marker, the value that
/// `stored`, the parameters that `params` replace, holds at the same place, at any depth, as the
/// I/O configuration routes put it back. A stored secret that is itself the marker, or empty, is put
/// back as it is.
///
/// Returns the parameters of `params`' table whose values held a marker.
///
/// # Errors
///
/// The first parameter of `params`' table whose value holds a marker for which `stored` holds no
/// value.
pub(crate) fn restore(
    params: &mut toml::Value,
    stored: Option<&toml::Value>,
) -> Result<Vec<String>, String> {
    let mut kept = Vec::new();
    if let toml::Value::Table(table) = params {
        for (key, value) in table.iter_mut() {
            let stored = stored.and_then(|stored| stored.get(key));
            if restore_entry(key, value, stored).ok_or_else(|| key.clone())? {
                kept.push(key.clone());
            }
        }
    }
    Ok(kept)
}

/// [`restore`] of the parameter `key` whose value is `value`, from `stored`, the value at the same
/// place: whether a marker was put back, or `None` where a marker has no stored value.
fn restore_entry(key: &str, value: &mut toml::Value, stored: Option<&toml::Value>) -> Option<bool> {
    if crate::security::is_secret_param_key(key) && value.as_str() == Some(SECRET_MARKER) {
        *value = stored?.clone();
        return Some(true);
    }
    restore_value(value, stored)
}

/// [`restore`] of each parameter within `value`, from `stored`, the value at the same place.
fn restore_value(value: &mut toml::Value, stored: Option<&toml::Value>) -> Option<bool> {
    let mut found = false;
    match value {
        toml::Value::Table(table) => {
            for (key, child) in table.iter_mut() {
                found |= restore_entry(key, child, stored.and_then(|stored| stored.get(key)))?;
            }
        }
        toml::Value::Array(values) => {
            for (index, child) in values.iter_mut().enumerate() {
                found |= restore_value(child, stored.and_then(|stored| stored.get(index)))?;
            }
        }
        _ => {}
    }
    Some(found)
}

#[cfg(test)]
mod tests;
