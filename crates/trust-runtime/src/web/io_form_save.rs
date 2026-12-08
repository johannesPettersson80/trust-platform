//! A save of the I/O configuration as a connection form applies a driver: each driver without its
//! empty optional values, and each enabled driver checked by its own rules, so that a save writes
//! only drivers that the runtime accepts (specification 11, I/O configuration routes).

use toml_edit::{DocumentMut, Item};

use super::RuntimeError;
use crate::config::IoDriverConfig;
use crate::io::{is_empty_optional, strip_empty_optional_values, IoDriverRegistry};

/// Leaves out each driver's empty optional values from `drivers`, then checks each enabled driver.
///
/// # Errors
///
/// The first refusal of a driver's parameters, `<driver>: <key>: <reason>`.
pub(super) fn apply_drivers(drivers: &mut [IoDriverConfig]) -> Result<(), RuntimeError> {
    for driver in drivers.iter_mut() {
        strip_empty_optional_values(&mut driver.params);
    }
    check_drivers(drivers)
}

/// `text`, an `io.toml`, without its drivers' empty optional values, its other text and comments
/// as they were, once each enabled driver's parameters are checked.
///
/// # Errors
///
/// A text that is not an I/O configuration, refused without its source, which may hold
/// credentials; and the first refusal of a driver's parameters.
pub(super) fn apply_text(text: &str) -> Result<String, RuntimeError> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|_| super::io_secrets::invalid_io_config())?;
    if let Some(io) = document.as_table_mut().get_mut("io") {
        if let Some(params) = io
            .as_table_like_mut()
            .and_then(|table| table.get_mut("params"))
        {
            strip_text(params);
        }
        if let Some(drivers) = io
            .as_table_like_mut()
            .and_then(|table| table.get_mut("drivers"))
        {
            let mut index = 0;
            while let Some(driver) = drivers.get_mut(index) {
                if let Some(params) = driver
                    .as_table_like_mut()
                    .and_then(|table| table.get_mut("params"))
                {
                    strip_text(params);
                }
                index += 1;
            }
        }
    }
    let text = document.to_string();
    let config = crate::config::io_config_from_text(&text)
        .map_err(|_| super::io_secrets::invalid_io_config())?;
    check_drivers(&config.drivers)?;
    Ok(text)
}

/// Removes from the parameter table `params` each parameter that a form leaves out, as
/// [`strip_empty_optional_values`] does for a parsed table.
fn strip_text(params: &mut Item) {
    let Some(table) = params.as_table_like_mut() else {
        return;
    };
    let user_name = table.get("username").and_then(Item::as_str);
    let empty: Vec<String> = table
        .iter()
        .filter(|(key, value)| is_empty_optional(key, value.as_str(), user_name))
        .map(|(key, _)| key.to_owned())
        .collect();
    for key in empty {
        table.remove(&key);
    }
}

/// Checks each enabled driver of `drivers` by its own rules, as the runtime's start and
/// `trust-runtime validate` do, without the files that they name.
fn check_drivers(drivers: &[IoDriverConfig]) -> Result<(), RuntimeError> {
    let registry = IoDriverRegistry::default_registry();
    drivers
        .iter()
        .filter(|driver| driver.enabled)
        .try_for_each(|driver| registry.validate_text(driver.name.as_str(), &driver.params))
}

#[cfg(test)]
mod tests;
