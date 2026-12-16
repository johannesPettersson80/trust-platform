//! A secret that a `comm.apply` request for an `io.toml` instance keeps as the marker `<redacted>`
//! (specification 11, communication apply mutation): the value stored at the same place in the
//! instance that the request replaces, by the rules of the I/O configuration routes
//! ([`crate::io::kept_secrets`]).

use crate::io::kept_secrets::{self, SECRET_MARKER};

use super::{field_error, is_secret_key, CommFieldError};

/// The refusal of a marker for which the instance that the request replaces stores no value, as in
/// an add.
pub(super) const NOTHING_STORED: &str = "No value is stored here to keep. Enter it.";

/// The refusal of a marker beside a changed authentication destination, such as an MQTT driver's
/// broker or user name.
pub(super) const DESTINATION_CHANGED: &str =
    "The connection's destination or login changed, so its stored value is not kept. Enter it again.";

/// Puts back in `params`, the parameters that the request writes, each secret that comes as the
/// marker, from `stored`, the parameters of the instance that the request replaces
/// ([`kept_secrets::restore`]).
///
/// # Errors
///
/// The field error of the parameter that holds a marker with no stored value; it names no stored
/// value.
pub(super) fn restore_stored_secrets(
    params: &mut toml::Value,
    stored: Option<&toml::Value>,
) -> Result<(), CommFieldError> {
    kept_secrets::restore(params, stored)
        .map(|_| ())
        .map_err(|parameter| field_error(parameter, NOTHING_STORED))
}

/// Checks that `requested`, the parameters of the driver `driver` as the request sent them, with
/// their markers, keep the authentication destination of `stored`, the parameters of the instance
/// that the request replaces, where they keep a stored credential ([`kept_secrets::check`]).
///
/// # Errors
///
/// The field error of the first parameter that keeps a stored value; it names no stored value.
pub(super) fn check_destination(
    driver: &str,
    requested: &toml::Value,
    stored: Option<&toml::Value>,
) -> Result<(), CommFieldError> {
    kept_secrets::check(driver, requested, stored).map_err(|_| {
        let kept = kept_secrets::restore(&mut requested.clone(), stored).unwrap_or_default();
        field_error(
            kept.first().map_or("params", String::as_str),
            DESTINATION_CHANGED,
        )
    })
}

/// Whether `params`, the parameters of a request for an `io.toml` instance, send a secret: a text
/// under a secret key at any depth that is neither blank nor the marker, which bears no secret and
/// keeps the value stored in its place, so that a form that keeps a stored secret passes an
/// untrusted channel (specification 11, communication apply mutation and security).
pub(super) fn sends_secret(params: &serde_json::Value) -> bool {
    match params {
        serde_json::Value::Object(values) => values.iter().any(|(key, value)| {
            is_secret_key(key)
                && value
                    .as_str()
                    .is_some_and(|text| !text.trim().is_empty() && text != SECRET_MARKER)
                || sends_secret(value)
        }),
        serde_json::Value::Array(values) => values.iter().any(sends_secret),
        _ => false,
    }
}
