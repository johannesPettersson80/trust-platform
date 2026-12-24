//! One list of devices over several searches (specification 11, "Devices"). A thing that more than one
//! search found stands in it once, with everything that was found on it. Pure.

use super::merge::Devices;
use super::model::{DeviceKey, FoundDevice, ProtocolFind};

/// The devices of several searches of one origin as one list, in the order in which they were first
/// found: devices that share an address, an AMS Net ID, a USB serial number, a truST runtime ID or their
/// place on this computer are one device.
#[must_use]
pub fn joined<'d>(devices: impl IntoIterator<Item = &'d FoundDevice>) -> Vec<FoundDevice> {
    let mut all = Devices::default();
    for device in devices {
        for find in &device.finds {
            all.add(find.clone().keyed(key(find), keys(device, find)));
        }
    }
    all.snapshot(None).0
}

/// What tells one result of a protocol from another: its own key, or its identity when it was read from
/// a runtime's answer, which carries no key.
fn key(find: &ProtocolFind) -> String {
    if find.key.is_empty() {
        serde_json::to_string(&find.identity).unwrap_or_default()
    } else {
        find.key.clone()
    }
}

/// Everything that names the device of a result: the result's own keys and those of its device.
fn keys(device: &FoundDevice, find: &ProtocolFind) -> Vec<DeviceKey> {
    let mut keys = find.keys.clone();
    keys.extend(device.addresses.iter().cloned().map(DeviceKey::Address));
    keys.extend(device.ams_net_ids.iter().cloned().map(DeviceKey::AmsNetId));
    keys.extend(device.usb_serials.iter().cloned().map(DeviceKey::UsbSerial));
    keys.extend(device.runtime_ids.iter().cloned().map(DeviceKey::RuntimeId));
    if keys.is_empty() {
        let id = device.id.strip_prefix("dev:").unwrap_or(&device.id);
        keys.push(DeviceKey::Local(id.to_owned()));
    }
    keys
}

#[cfg(test)]
#[path = "join_tests.rs"]
mod tests;
