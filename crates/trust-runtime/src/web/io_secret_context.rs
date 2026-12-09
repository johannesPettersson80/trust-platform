//! Check destination identity before a redacted edit can reuse stored credentials.

use super::{RuntimeError, SECRET_MARKER};

pub(super) fn check(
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

#[cfg(test)]
mod tests;
