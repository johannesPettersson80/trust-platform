//! A save of the I/O configuration as a connection form applies a driver: each driver without its
//! empty optional values, and each enabled driver checked by its own rules, so that a save writes
//! only drivers that the runtime accepts (specification 11, I/O configuration routes).

use toml_edit::{DocumentMut, Item};

use super::RuntimeError;
use crate::config::IoDriverConfig;
use crate::io::{is_empty_optional, strip_empty_optional_values, IoDriverRegistry};

/// Leaves out each driver's empty optional values from `drivers`, where `stored` holds the drivers
/// of the stored configuration, then checks each enabled driver.
///
/// # Errors
///
/// The first refusal of a driver's parameters, which names the driver.
pub(super) fn apply_drivers(
    drivers: &mut [IoDriverConfig],
    stored: &[IoDriverConfig],
) -> Result<(), RuntimeError> {
    for (index, driver) in drivers.iter_mut().enumerate() {
        let replaced = replaced_params(stored, index, &driver.name);
        strip_empty_optional_values(&mut driver.params, replaced);
    }
    check_drivers(drivers)
}

/// The parameters of the driver of `stored` that a save's driver named `name` at `index` replaces:
/// the stored driver at the same place with the same name, as for a redacted secret
/// (specification 11, I/O configuration routes).
fn replaced_params<'a>(
    stored: &'a [IoDriverConfig],
    index: usize,
    name: &str,
) -> Option<&'a toml::Value> {
    stored
        .get(index)
        .filter(|driver| driver.name == name)
        .map(|driver| &driver.params)
}

/// `text`, an `io.toml` that replaces the text `stored`, without its drivers' empty optional
/// values, its other text and comments as they were, once each enabled driver's parameters are
/// checked.
///
/// # Errors
///
/// A text that is not an I/O configuration, refused without its source, which may hold
/// credentials; and the first refusal of a driver's parameters.
pub(super) fn apply_text(text: &str, stored: &str) -> Result<String, RuntimeError> {
    strip_and_check(text, stored, None)
}

/// `text`, an `io.toml` in which a `set` changed the driver at `place` of the text `stored`,
/// without that driver's empty optional values, every other driver, text and comment as they were,
/// once each enabled driver's parameters are checked: a `set` changes one driver, and the others
/// stay as written, their empty optional values among them (specification 11, I/O configuration
/// routes).
///
/// # Errors
///
/// As [`apply_text`].
pub(super) fn apply_set_text(
    text: &str,
    stored: &str,
    place: usize,
) -> Result<String, RuntimeError> {
    strip_and_check(text, stored, Some(place))
}

/// `text` without the empty optional values of its drivers, or of the driver at `only` alone,
/// once each enabled driver's parameters are checked.
fn strip_and_check(text: &str, stored: &str, only: Option<usize>) -> Result<String, RuntimeError> {
    let stripped = |index: usize| only.is_none_or(|place| place == index);
    let mut document: DocumentMut = text
        .parse()
        .map_err(|_| super::io_secrets::invalid_io_config())?;
    // A stored text that is not an I/O configuration replaces no driver.
    let stored = crate::config::io_config_from_text(stored)
        .map(|config| config.drivers)
        .unwrap_or_default();
    if let Some(io) = document.as_table_mut().get_mut("io") {
        let single = io
            .get("driver")
            .and_then(Item::as_str)
            .unwrap_or_default()
            .to_owned();
        if let Some(params) = io
            .as_table_like_mut()
            .and_then(|table| table.get_mut("params"))
            .filter(|_| stripped(0))
        {
            strip_text(params, replaced_params(&stored, 0, &single));
        }
        if let Some(drivers) = io
            .as_table_like_mut()
            .and_then(|table| table.get_mut("drivers"))
        {
            let mut index = 0;
            while let Some(driver) = drivers.get_mut(index) {
                let name = driver
                    .get("name")
                    .and_then(Item::as_str)
                    .unwrap_or_default()
                    .to_owned();
                if let Some(params) = driver
                    .as_table_like_mut()
                    .and_then(|table| table.get_mut("params"))
                    .filter(|_| stripped(index))
                {
                    strip_text(params, replaced_params(&stored, index, &name));
                }
                index += 1;
            }
        }
    }
    let applied = crate::config::with_line_ends_of(text, document.to_string());
    check_text(&applied)?;
    Ok(applied)
}

/// Checks `text`, an `io.toml`, as a save checks it: each enabled driver by its own rules.
///
/// # Errors
///
/// A text that is not an I/O configuration, refused without its source, which may hold
/// credentials; and the first refusal of a driver's parameters.
pub(super) fn check_text(text: &str) -> Result<(), RuntimeError> {
    let config = crate::config::io_config_from_text(text)
        .map_err(|_| super::io_secrets::invalid_io_config())?;
    check_drivers(&config.drivers)
}

/// Removes from the parameter table `params` each parameter that a form leaves out, where the
/// driver that it replaces has the parameters `stored`, as [`strip_empty_optional_values`] does
/// for a parsed table.
fn strip_text(params: &mut Item, stored: Option<&toml::Value>) {
    let Some(table) = params.as_table_like_mut() else {
        return;
    };
    let user_name = table.get("username").and_then(Item::as_str);
    let stored_value = |key: &str| stored.and_then(|stored| stored.get(key)?.as_str());
    let empty: Vec<String> = table
        .iter()
        .filter(|(key, value)| is_empty_optional(key, value.as_str(), user_name, stored_value(key)))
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
