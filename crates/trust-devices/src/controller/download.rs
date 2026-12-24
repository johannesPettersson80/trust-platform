//! What a Download does beside the program (specification 25 §6.1): the devices of the project take
//! the place of those of the runtime, their passwords go along, and what the runtime could not take
//! is named afterwards.

use std::fs;
use std::path::Path;

use serde_json::Value;
use trust_runtime::bundle_builder::io_variables::{file_devices, FileDevice};
use trust_runtime::deployment::clients::ProjectClients;

use crate::actions::write::{has_secret, travels_open};
use crate::in_use::runs_from;
use crate::texts::cards;
use crate::texts::controller as texts;
use crate::topology::{self, connection_instance_id, is_client, Endpoint};
use crate::view::chips;
use crate::view::connections::display_name;

/// The clients of other controllers and servers, in the order in which a message names them.
const CLIENTS: [&str; 4] = ["s7", "enip", "ads", "opcua_client"];

/// The signals without hardware, which nobody sets up.
const NO_HARDWARE: [&str; 2] = ["simulated", "loopback"];

/// What the question of a Download says of the devices.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Devices {
    /// Whether the runtime has devices that were set up there.
    pub set_up: bool,
    /// The devices of the project whose password would go there without encryption, by their names.
    pub open_passwords: Vec<String>,
}

/// Whether `platform`, as a runtime's `status` names it, is a chip: its truST has none of the clients.
#[must_use]
pub fn is_a_chip(platform: &str) -> bool {
    chips::model(platform).is_some()
}

/// Whether the runtime that answers `report` to `fleet.topology` has devices of its own.
#[must_use]
pub fn set_up_there(report: &Value) -> bool {
    topology::devices_in(report)
        .iter()
        .any(|device| !NO_HARDWARE.contains(&device.protocol.trim()))
}

/// The devices of the project in `project` whose password a Download to the runtime at `endpoint` on
/// `platform` would send without encryption.
#[must_use]
pub fn open_passwords(project: &Path, endpoint: &str, platform: &str) -> Vec<String> {
    if !travels_open(endpoint) {
        return Vec::new();
    }
    let chip = is_a_chip(platform);
    let io_toml = fs::read_to_string(project.join("io.toml")).unwrap_or_default();
    let drivers = file_devices(&io_toml);
    topology::devices_of(project)
        .iter()
        .filter(|device| {
            if is_client(device.protocol.trim()) {
                !chip && goes_along(device) && logs_in(device)
            } else {
                driver_of(device, &drivers).is_some_and(has_password)
            }
        })
        .map(called)
        .collect()
}

/// The checksums of the devices that a Download brings from the project in `project` to a runtime on
/// `platform`, by which the project remembers them (specification 25 §5.6).
#[must_use]
pub fn checksums(project: &Path, platform: &str) -> Vec<String> {
    let chip = is_a_chip(platform);
    topology::devices_of(project)
        .iter()
        .filter(|device| !(chip && is_client(device.protocol.trim())))
        .map(Endpoint::checksum)
        .collect()
}

/// What the runtime `name` at `endpoint` on `platform` could not take of `brought`, the clients and the
/// addresses of the project in `project`, and what to do about it. `answered` says whether the runtime
/// named the clients that it took: an older one does not know them.
#[must_use]
pub fn left_behind(
    name: &str,
    project: &Path,
    endpoint: &str,
    platform: &str,
    brought: &ProjectClients,
    answered: bool,
) -> Option<String> {
    let chip = is_a_chip(platform);
    if !chip && (answered || runs_from(project, Some(endpoint))) {
        return None;
    }
    let devices = topology::devices_of(project);
    let of_client = |client: &str| -> Vec<String> {
        let of = |device: &&Endpoint| device.protocol.trim() == client && goes_along(device);
        devices.iter().filter(of).map(called).collect()
    };
    if chip {
        let sentences: Vec<String> = CLIENTS
            .into_iter()
            .map(|client| (client, of_client(client)))
            .filter(|(_, names)| !names.is_empty())
            .map(|(client, names)| texts::not_on_a_chip(client, &names))
            .collect();
        return (!sentences.is_empty()).then(|| sentences.join(" "));
    }
    let names: Vec<String> = CLIENTS.into_iter().flat_map(of_client).collect();
    let addresses = brought
        .sockets
        .as_ref()
        .is_some_and(|lists| !(lists.connect.is_empty() && lists.listen.is_empty()));
    if names.is_empty() {
        addresses.then(|| texts::addresses_not_taken(name))
    } else {
        Some(texts::devices_not_taken(name, &names))
    }
}

/// Whether the client of `device` is turned on in the project, so that a Download brings it.
fn goes_along(device: &Endpoint) -> bool {
    !device.is_off()
}

/// Whether a client logs in to `device` with a password, which its report leaves out.
fn logs_in(device: &Endpoint) -> bool {
    let params = device.params.as_ref();
    params.is_some_and(|params| params["auth"] == "username" || has_secret(params))
}

/// The entry of the project's `io.toml` that `device` is.
fn driver_of<'a>(device: &Endpoint, drivers: &'a [FileDevice]) -> Option<&'a FileDevice> {
    drivers.get(place_of(device)?)
}

/// The place of `device`, an I/O driver, among the drivers of the project's `io.toml`.
pub(super) fn place_of(device: &Endpoint) -> Option<usize> {
    let instance = connection_instance_id(&device.id)?;
    let (_, place) = instance.rsplit_once(':')?;
    place.parse().ok()
}

/// Whether the settings of `driver` hold a password: a login with a user name alone has an empty one.
fn has_password(driver: &FileDevice) -> bool {
    serde_json::to_value(&driver.params).is_ok_and(|params| has_secret(&params))
}

/// What a text about the runtime calls `device`.
pub(super) fn called(device: &Endpoint) -> String {
    let address = device.address.as_deref();
    cards::named_elsewhere(&display_name(device), device.protocol.trim(), address)
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
