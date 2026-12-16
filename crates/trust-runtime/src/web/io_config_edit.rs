//! An edit of the I/O configuration in the text of `io.toml`: parameters of one driver set or left
//! out, a driver added or removed, or every driver replaced by one, every other line and comment
//! kept, and saved as the I/O configuration routes save (specification 11, I/O configuration
//! routes). Hardware's canvas saves each of its changes this way, through `POST /api/ide/io/edit`
//! and, in the standalone IDE, `POST /api/config-ui/io/edit`.

use std::path::Path;

use serde::Deserialize;
use smol_str::SmolStr;

use super::{
    io_config_saves, io_config_to_response, io_form_save, io_secrets, project_files,
    redacted_io_config, render_io_toml, same_driver, stored_drivers, text_revision,
    IoConfigResponse, RuntimeError,
};
use crate::io::IoDriverRegistry;

/// An edit through the Web IDE's `POST /api/ide/io/edit`, of the project's own `io.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IdeIoEditRequest {
    /// The revision that the caller read; a request without one is refused.
    #[serde(default)]
    pub(super) expected_revision: Option<String>,
    /// The edit.
    pub(super) edit: IoConfigEdit,
}

/// An edit through the standalone IDE's `POST /api/config-ui/io/edit`, of the `io.toml` of the
/// runtime `runtime_id`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ConfigIoEditRequest {
    /// The runtime whose `io.toml` the edit changes.
    #[serde(default)]
    pub(super) runtime_id: Option<String>,
    /// The revision that the caller read; a request without one is refused.
    #[serde(default)]
    pub(super) expected_revision: Option<String>,
    /// The edit.
    pub(super) edit: IoConfigEdit,
}

/// An edit of `io.toml`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum IoConfigEdit {
    /// Sets or leaves out parameters of one driver.
    Set(DriverParamsEdit),
    /// Adds a driver after the last one.
    Add(NamedDriver),
    /// Removes one driver.
    Remove(DriverAtPlace),
    /// Replaces every driver with one.
    Replace(NamedDriver),
}

/// The drivers of the runtime's own I/O, of which a configuration holds one each: a second would
/// claim the same pins or addresses (specification 11, I/O configuration routes).
const OWN_IO_DRIVERS: [&str; 3] = ["gpio", "simulated", "loopback"];

/// Parameters of one driver, each set to its value, or left out where its value is `null`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DriverParamsEdit {
    /// The driver's place among the drivers that a read lists, the first at 0.
    driver: usize,
    /// The driver's name as the read gave it.
    name: String,
    /// The parameters.
    params: serde_json::Map<String, serde_json::Value>,
}

/// A driver named by the name that the driver registry reads.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NamedDriver {
    name: String,
}

/// The driver at a place among the drivers that a read lists, the first at 0, with its name as the
/// read gave it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DriverAtPlace {
    driver: usize,
    name: String,
}

/// A saved edit: the save's message, the revision of the text that it wrote, and the configuration
/// that a read of that text gives, with its secrets redacted. An add that writes nothing gives
/// those of the text that it read.
#[derive(Debug)]
pub(super) struct IoConfigEdited {
    pub(super) message: String,
    pub(super) revision: String,
    pub(super) config: serde_json::Value,
    /// The place of the driver that an add or a replace wrote, or of the stored driver that an add
    /// names instead.
    pub(super) driver: Option<usize>,
}

/// A driver that an add or a replace writes: its name as the driver registry knows it, and the
/// parameters that the communication schema gives a new connection of its protocol.
struct NewDriver {
    name: SmolStr,
    params: Vec<(String, serde_json::Value)>,
}

impl NewDriver {
    fn named(registry: &IoDriverRegistry, name: &str) -> Result<Self, RuntimeError> {
        let canonical = registry.canonical_name(name).ok_or_else(|| {
            invalid(format!(
                "`{}` is not an I/O driver: io.toml holds the drivers of the runtime's inputs and \
                 outputs, and a server such as OPC UA is set in runtime.toml",
                name.trim()
            ))
        })?;
        let mut params =
            crate::control::io_driver_starting_params_port(&canonical).ok_or_else(|| {
                invalid(format!(
                    "the communication schema gives no values for a new `{canonical}` driver"
                ))
            })?;
        // Written as a save writes a form's driver that replaces none: without the optional values
        // that it leaves empty, such as an MQTT broker's blank client identifier.
        let user_name = params
            .iter()
            .find(|(key, _)| key == "username")
            .and_then(|(_, value)| value.as_str())
            .map(str::to_owned);
        params.retain(|(key, value)| {
            !crate::io::is_empty_optional(key, value.as_str(), user_name.as_deref(), None)
        });
        Ok(Self {
            name: canonical,
            params,
        })
    }

    /// The place among `drivers` of the stored driver of the runtime's own I/O that this one is,
    /// if any.
    fn stored_place(&self, registry: &IoDriverRegistry, drivers: &[String]) -> Option<usize> {
        if !OWN_IO_DRIVERS.contains(&self.name.as_str()) {
            return None;
        }
        drivers
            .iter()
            .position(|driver| same_driver(registry, driver, &self.name))
    }
}

/// Makes `edit` on the `io.toml` in `root` while its text has the revision `expected_revision`.
/// Where `root` has no `io.toml`, the edit starts from the configuration that `read`, the read of
/// the route that the edit comes through, gives.
///
/// # Errors
///
/// `conflict: <current revision>` for a stale revision; the refusal of a driver that is not at its
/// place with its name, of an edit without parameters, of a name that is not an I/O driver, of a
/// kept secret without its stored value or authentication destination, and of a driver whose rules
/// refuse its parameters; and the failure to read or write `io.toml`. Nothing is written then.
pub(super) fn edit_io_config_at_revision(
    root: &Path,
    edit: &IoConfigEdit,
    expected_revision: &str,
    read: impl FnOnce() -> Result<IoConfigResponse, RuntimeError>,
) -> Result<IoConfigEdited, RuntimeError> {
    let _serialized = io_config_saves();
    // A file that a read refuses has no revision, and no edit replaces it.
    let stored = project_files::read_project_text(root, "io.toml")?;
    let current = text_revision(stored.as_deref().unwrap_or_default());
    if expected_revision != current {
        return Err(RuntimeError::ControlError(
            format!("conflict: {current}").into(),
        ));
    }
    if let IoConfigEdit::Set(set) = edit
        && set.params.is_empty()
    {
        return Err(invalid("the edit names no parameter".to_string()));
    }
    // The drivers as the read lists them, and the text that the edit changes: without an io.toml,
    // that of the configuration that the read gives, as a save writes it.
    let (stored, drivers): (String, Vec<String>) = match stored {
        Some(text) => {
            let drivers = parse(&text)?
                .drivers
                .iter()
                .map(|driver| driver.name.to_string())
                .collect();
            (text, drivers)
        }
        None => {
            let config = read()?;
            let drivers = config
                .drivers
                .iter()
                .map(|driver| driver.name.clone())
                .collect();
            let text = render_io_toml(&stored_drivers(Some(&config)), config.safe_state);
            (text, drivers)
        }
    };
    let registry = IoDriverRegistry::default_registry();
    let (applied, driver) = match edit {
        IoConfigEdit::Set(set) => {
            check_driver(&registry, &drivers, set.driver, &set.name)?;
            // A set holds values of a driver as a read gives them, so it is made on the redacted
            // text, and a secret that it keeps is restored, with its authentication destination
            // checked, as a save's is.
            let redacted = io_secrets::redact(&stored)?;
            let edited = crate::config::set_io_driver_params(&redacted, set.driver, &set.params)?;
            let restored = io_secrets::restore(&edited, &stored)?;
            (
                io_form_save::apply_set_text(&restored, &stored, set.driver)?,
                None,
            )
        }
        // An add, a remove and a replace take no value of a stored driver from the caller, and a
        // stored driver may move to another place: they are made on the stored text, so that each
        // driver that stays keeps its own secrets and values as written.
        IoConfigEdit::Add(add) => {
            let new = NewDriver::named(&registry, &add.name)?;
            if let Some(place) = new.stored_place(&registry, &drivers) {
                return Ok(IoConfigEdited {
                    message: format!("io.toml holds the `{}` driver already.", new.name),
                    revision: current,
                    config: redacted_io_config(&io_config_to_response(
                        parse(&stored)?,
                        "project",
                        false,
                    )),
                    driver: Some(place),
                });
            }
            let edited = crate::config::add_io_driver(&stored, &new.name, &new.params)?;
            (checked(edited)?, Some(drivers.len()))
        }
        IoConfigEdit::Remove(removal) => {
            check_driver(&registry, &drivers, removal.driver, &removal.name)?;
            let edited = crate::config::remove_io_driver(&stored, removal.driver)?;
            (checked(edited)?, None)
        }
        IoConfigEdit::Replace(replacement) => {
            let new = NewDriver::named(&registry, &replacement.name)?;
            let edited = crate::config::replace_io_drivers(&stored, &new.name, &new.params)?;
            (checked(edited)?, Some(0))
        }
    };
    project_files::check_written_size("io.toml", &applied)?;
    let config = redacted_io_config(&io_config_to_response(parse(&applied)?, "project", false));
    // Replaced whole, through a synced temporary file renamed over it, as a save replaces it.
    crate::deployment::program_store::write_atomic(&root.join("io.toml"), applied.as_bytes())
        .map_err(|err| {
            RuntimeError::ControlError(format!("failed to write io.toml: {err}").into())
        })?;
    Ok(IoConfigEdited {
        message: "✓ I/O config saved. Restart the runtime to apply.".to_string(),
        revision: text_revision(&applied),
        config,
        driver,
    })
}

fn invalid(message: String) -> RuntimeError {
    RuntimeError::InvalidConfig(message.into())
}

/// `text`, once each of its enabled drivers is checked by its own rules, as a save checks them.
fn checked(text: String) -> Result<String, RuntimeError> {
    io_form_save::check_text(&text)?;
    Ok(text)
}

/// The I/O configuration that `text` holds; a refusal names no part of it, which may hold
/// credentials.
fn parse(text: &str) -> Result<crate::config::IoConfig, RuntimeError> {
    crate::config::io_config_from_text(text).map_err(|_| io_secrets::invalid_io_config())
}

/// Refuses an edit of a driver that is not the one at `place` named `name` among `drivers`, as the
/// driver registry `registry` reads names.
fn check_driver(
    registry: &IoDriverRegistry,
    drivers: &[String],
    place: usize,
    name: &str,
) -> Result<(), RuntimeError> {
    match drivers.get(place) {
        Some(driver) if same_driver(registry, driver, name) => Ok(()),
        Some(driver) => Err(invalid(format!(
            "io.toml's driver {place} is `{driver}`, not `{}`: read the I/O configuration again",
            name.trim()
        ))),
        None => Err(invalid(format!(
            "io.toml has no driver {place}: read the I/O configuration again"
        ))),
    }
}

#[cfg(test)]
mod tests;
