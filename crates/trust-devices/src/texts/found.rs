//! The words of the shelf: what was found around this computer and is not on the canvas yet
//! (specification 25 §5.2).

pub use super::buttons::{
    ADD, CANCEL, CLOSE, INSTALL_TRUST as INSTALL_ON_IT, NOT_NOW as PUT_ASIDE, OPTIONS,
    SEARCH_AGAIN, SEARCH_FOR_DEVICES as SEARCH, SHOW,
};

use trust_runtime::io::ETHERCAT_MODULES;

/// Its title.
pub const AROUND_THIS_COMPUTER: &str = "Found around this computer";

/// Its title after a search inside `runtime`.
#[must_use]
pub fn found_by(runtime: &str) -> String {
    format!("Found by {}", super::spoken(runtime))
}

/// What it holds: how many things are `new`, and how many the canvas shows already.
#[must_use]
pub fn summary(new: usize, known: usize, running: bool) -> String {
    if running {
        return match new + known {
            0 => "Looking…".to_owned(),
            found => format!("Looking… {found} so far"),
        };
    }
    match (new, known) {
        (new, 0) => format!("{new} new"),
        (0, known) => format!("Nothing new, {known} on the canvas already"),
        (new, known) => format!("{new} new, {known} on the canvas already"),
    }
}

/// What shows after a search that found nothing.
/// `by` is the runtime that searched, unless this computer did.
#[must_use]
pub fn nothing(by: Option<&str>) -> String {
    let place = by.map_or_else(|| "this computer".to_owned(), super::spoken);
    format!(
        "Nothing answered. Is the device switched on, and in the same network as {place}? If you know its \
         address, type it under Options."
    )
}

/// The same when the project looks for some kinds of things only.
pub const NOTHING_OF_THE_CHOSEN: &str =
    "Nothing answered. This project looks only for some kinds of things; Options shows for which.";

// ---- a card ----

/// What `Add` does, for whoever does not see where the card is.
#[must_use]
pub fn add_to(thing: &str, runtime: &str) -> String {
    format!("Add {thing} to {}", super::spoken(runtime))
}

/// The same for a computer or a runtime.
#[must_use]
pub fn add_to_canvas(thing: &str) -> String {
    format!("Add {thing} to the canvas")
}

/// The same for a computer or a chip that gets truST.
#[must_use]
pub fn install_on(thing: &str) -> String {
    format!("Install truST on {thing}")
}

/// The heading of what the canvas shows already.
pub const KNOWN_ALREADY: &str = "On the canvas already";
/// The canvas shows it, by the same name.
pub const ON_THE_CANVAS: &str = "On the canvas";

/// The canvas shows it as `name`.
#[must_use]
pub fn on_the_canvas_as(name: &str) -> String {
    format!("On the canvas as {name}")
}

/// Why something on a USB or serial port cannot be added: the port belongs to the computer of `runtime`,
/// which found it.
#[must_use]
pub fn on_the_computer_of(runtime: &str) -> String {
    format!(
        "It is plugged into the computer of {}. Connect its cable to this computer to use it from here.",
        super::spoken(runtime)
    )
}
/// Why a device cannot be added.
pub const ADD_A_RUNTIME_FIRST: &str = super::forms::ADD_A_RUNTIME_FIRST;
/// Why a computer cannot be added.
pub const OPEN_A_PROJECT: &str = super::computers::NO_PROJECT;

/// What the program can use of a thing that offers several ways, as its menu lists them.
#[must_use]
pub fn way(protocol: &str, unit: Option<u8>) -> String {
    let way = match protocol {
        "opcua_client" => "OPC UA server",
        "mqtt" => "MQTT broker",
        "ads" => "TwinCAT variables",
        "ethercat" => "EtherCAT bus",
        "gpio" => "Pins",
        "modbus_tcp" => {
            return unit.map_or_else(
                || "Modbus TCP".to_owned(),
                |unit| format!("Modbus TCP, unit {unit}"),
            )
        }
        other => return super::connections::protocol_name(other),
    };
    way.to_owned()
}

// ---- what it is ----

/// A truST runtime.
pub const RUNTIME: &str = "truST runtime";
/// A truST runtime on a chip.
pub const RUNTIME_ON_A_CHIP: &str = "truST runtime on a chip";

/// A truST runtime on a computer that has a name.
#[must_use]
pub fn runtime_on(computer: &str) -> String {
    format!("truST runtime on {computer}")
}

/// A computer of which nothing more is known.
pub const COMPUTER: &str = "Computer";
/// A Raspberry Pi.
pub const RASPBERRY_PI: &str = "Raspberry Pi";
/// A computer with Linux.
pub const LINUX_COMPUTER: &str = "Linux computer";
/// A computer with Windows.
pub const WINDOWS_COMPUTER: &str = "Windows computer";

/// A computer with `count` runtimes.
#[must_use]
pub fn with_runtimes(computer: &str, count: usize) -> String {
    format!("{computer} with {count} truST runtimes")
}

/// Which runtimes a computer has.
#[must_use]
pub fn runs(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        names => format!("Runs {}", super::listed(names)),
    }
}

/// A chip.
pub const CHIP: &str = "Chip";
/// A chip that truST has a firmware for.
pub const CHIP_FOR_TRUST: &str = "Chip that can run truST";
/// A chip that only its boot loader answers for.
pub const WAITS_FOR_FIRMWARE: &str = "Chip that waits for its firmware";

/// A USB device without a name.
pub const USB_DEVICE: &str = "USB device";
/// A tool that programs chips.
pub const DEBUG_PROBE: &str = "Debug probe";
/// A serial port on a USB cable.
pub const SERIAL_ADAPTER: &str = "USB serial adapter";
/// A serial port of the computer itself.
pub const SERIAL_PORT: &str = "Serial port";

// ---- how it is connected ----

/// Over the network.
pub const NETWORK: &str = "Network";
/// A board whose USB cable gives this computer a network.
pub const USB_NETWORK: &str = "USB network";
/// On a USB cable.
pub const USB: &str = "USB";
/// On a serial port over USB.
pub const USB_SERIAL: &str = "USB serial";
/// On a serial port of the computer.
pub const SERIAL: &str = "Serial";
/// Over Bluetooth.
pub const BLUETOOTH: &str = "Bluetooth";
/// On a fieldbus.
pub const FIELDBUS: &str = "Fieldbus";
/// On the computer's own board.
pub const BOARD_PINS: &str = "Board";

// ---- what the user should know of it ----

/// Nothing of it is hardware.
pub const SIMULATED: &str = "Simulated, not real hardware";
/// The project leaves it out of its searches.
pub const IGNORED: &str = "This project ignores it";
/// truST has no firmware for the chip; the `models` are those that it has one for.
#[must_use]
pub fn no_firmware_for_it(models: &[&str]) -> String {
    if models.is_empty() {
        return "truST cannot be installed on this chip yet.".to_owned();
    }
    let models = super::listed(models);
    format!("truST cannot be installed on this chip yet. It installs itself on {models}.")
}
/// A `TwinCAT` controller of which no port answered.
pub const SILENT_CONTROLLER: &str = "It does not answer yet. Add it to see why.";
/// What a debug probe is for.
pub const PROBE_NOTE: &str =
    "A tool that programs chips, and no chip itself. Connect the USB port of the chip to this \
     computer.";

/// How many terminals a bus has.
#[must_use]
pub fn terminals(count: usize) -> String {
    if count == 1 {
        "1 terminal".to_owned()
    } else {
        format!("{count} terminals")
    }
}

/// A module of a bus that truST cannot use, by its `model`, and which ones it can.
#[must_use]
pub fn unknown_module(model: &str) -> String {
    format!("{model}. {ETHERCAT_MODULES}")
}

/// The place of a terminal on its bus.
#[must_use]
pub fn terminal_at(place: u16) -> String {
    format!("Terminal {place}")
}

/// The label of an address among a card's facts.
pub const ROW_ADDRESS: &str = "Address";
/// The label of how a thing was found.
pub const ROW_FOUND: &str = "Found by";
