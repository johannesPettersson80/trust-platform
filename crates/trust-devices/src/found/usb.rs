//! The chips, adapters and probes on this computer's USB (specification 11, "USB and serial"; 25 §5.12).
//! Which chip shows a device's USB numbers is in the chip files. A chip shows the same numbers with and
//! without truST, so a card never says which of the two it is.

use trust_chips::ChipFile;
use trust_runtime::search::{connected_usb, UsbIdentity, UsbRole};

use super::thing::text;
use crate::texts::found as texts;
use crate::view::chips;

/// The chips whose boot loader or USB controller shows the numbers of `usb`.
fn chips_of(usb: &UsbIdentity) -> Vec<&'static ChipFile> {
    if !matches!(usb.role, UsbRole::BootLoader | UsbRole::ChipController) {
        return Vec::new();
    }
    chips::all()
        .iter()
        .filter(|chip| {
            let numbers = chip.identity.usb_bootloader;
            numbers.vid == usb.vid && numbers.pid == usb.pid
        })
        .collect()
}

/// The chip that `usb` is, when its numbers belong to one chip alone. A boot loader's do not: other chips
/// of its maker show them too.
pub(super) fn chip(usb: &UsbIdentity) -> Option<&'static ChipFile> {
    match (usb.role, chips_of(usb).as_slice()) {
        (UsbRole::ChipController, [chip]) => Some(*chip),
        _ => None,
    }
}

/// The serial ports of the devices on this computer's USB that can be the chip `name` of the chip
/// files. Nothing is opened.
pub(crate) fn ports_of(name: &str) -> Vec<String> {
    connected_usb()
        .iter()
        .filter(|usb| chips_of(usb).iter().any(|chip| chip.identity.name == name))
        .filter_map(|usb| usb.ports.first().cloned())
        .collect()
}

/// What it is called.
pub(super) fn name(usb: &UsbIdentity) -> String {
    chip(usb)
        .map(|chip| chip.identity.model.clone())
        .or_else(|| text(&usb.model))
        .unwrap_or_else(|| texts::USB_DEVICE.to_owned())
}

/// What it is.
pub(super) fn what(usb: &UsbIdentity) -> String {
    match usb.role {
        UsbRole::BootLoader => texts::WAITS_FOR_FIRMWARE.to_owned(),
        UsbRole::ChipController if installable(usb).is_some() => texts::CHIP_FOR_TRUST.to_owned(),
        UsbRole::ChipController => texts::CHIP.to_owned(),
        UsbRole::TrustRuntime => texts::RUNTIME_ON_A_CHIP.to_owned(),
        UsbRole::DebugProbe => texts::DEBUG_PROBE.to_owned(),
        UsbRole::SerialAdapter | UsbRole::SerialDevice => texts::SERIAL_ADAPTER.to_owned(),
    }
}

/// The chip that truST's firmware can be installed on from here, when it can be one.
pub(super) fn installable(usb: &UsbIdentity) -> Option<&'static ChipFile> {
    chips_of(usb)
        .into_iter()
        .find(|chip| chips::installable(chip))
}

/// What the user should know of it before anything else.
pub(super) fn note(usb: &UsbIdentity) -> Option<String> {
    match usb.role {
        UsbRole::BootLoader | UsbRole::ChipController if installable(usb).is_none() => {
            let models: Vec<&str> = chips::all()
                .iter()
                .filter(|chip| chips::installable(chip))
                .map(|chip| chip.identity.model.as_str())
                .collect();
            Some(texts::no_firmware_for_it(&models))
        }
        UsbRole::DebugProbe => Some(texts::PROBE_NOTE.to_owned()),
        _ => None,
    }
}
