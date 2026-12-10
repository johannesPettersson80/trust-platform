//! A secret that a `comm.apply` request for an `io.toml` instance keeps as the marker `<redacted>`
//! (specification 11, communication apply mutation): the value stored at the same place in the
//! instance that the request replaces, by the rules of the I/O configuration routes
//! ([`crate::io::kept_secrets`]).

use crate::io::kept_secrets;

use super::{field_error, CommFieldError};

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
