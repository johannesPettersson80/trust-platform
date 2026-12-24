//! The values of the I/O device that a request writes: their places in the process image and the variables
//! of the program that they are (specification 11, "Values by name").

use std::path::Path;

use toml::Value;

use super::{field_error, CommFieldError, LoadedIoConfig};
use crate::bundle_builder::io_variables::{place, with_any_place, Placed};
use crate::config::IoDriverConfig;
use crate::io::ethercat_terminals;

/// `driver` as its rules check it: a value whose place is still to be chosen has any free one.
pub(super) fn to_check(driver: &IoDriverConfig) -> IoDriverConfig {
    let mut driver = driver.clone();
    if driver.name.eq_ignore_ascii_case("modbus-tcp") {
        driver.params = with_any_place(&driver.params);
    }
    driver
}

/// Chooses every channel of the terminals of `driver`, a new EtherCAT bus that names none.
pub(super) fn choose_every_channel(driver: &mut IoDriverConfig) {
    let is_chosen = driver.params.get("selected_channels").is_some();
    if is_chosen || !driver.name.eq_ignore_ascii_case("ethercat") {
        return;
    }
    let Ok(terminals) = ethercat_terminals(&driver.params) else {
        return;
    };
    let channels: Vec<Value> = terminals
        .iter()
        .flat_map(|terminal| (0..terminal.channels).map(move |channel| (terminal.slot, channel)))
        .map(|(slot, channel)| Value::String(format!("ethercat.slot{slot}.channel{channel}")))
        .collect();
    if let Some(params) = driver
        .params
        .as_table_mut()
        .filter(|_| !channels.is_empty())
    {
        params.insert("selected_channels".to_owned(), Value::Array(channels));
    }
}

/// `text`, the new `io.toml`, with a place for every value, and the declarations that follow it. The
/// request writes the driver at `written`, whose refusals name its parameters.
pub(super) fn placed(
    project_root: &Path,
    loaded: &LoadedIoConfig,
    text: &str,
    written: Option<usize>,
) -> Result<Placed, Vec<CommFieldError>> {
    place(project_root, loaded.source.as_deref(), text).map_err(|refused| {
        refused
            .into_iter()
            .map(|refusal| {
                let is_written = Some(refusal.driver) == written;
                field_error(if is_written { &refusal.key } else { "_" }, refusal.message)
            })
            .collect()
    })
}
