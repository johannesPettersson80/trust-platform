//! The words of the shelf: what was found around this computer and is not on the canvas yet
//! (specification 25 §5.2).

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
pub const NOTHING: &str = "Nothing answered. Is the device switched on, and in the same network as this computer? If you know its address, type it under Options.";

/// The same when the project looks for some kinds of things only.
pub const NOTHING_OF_THE_CHOSEN: &str =
    "Nothing answered. This project looks only for some kinds of things; Options shows for which.";

/// Ends the search.
pub const CANCEL: &str = super::forms::CANCEL;
/// Starts the first search.
pub const SEARCH: &str = "Search for devices";
/// Repeats the last search.
pub const SEARCH_AGAIN: &str = "Search again";
/// Opens what can be chosen about searching.
pub const OPTIONS: &str = "Options";
/// Closes the shelf.
pub const CLOSE: &str = "Close";
/// Takes one card off the shelf until the next search.
pub const PUT_ASIDE: &str = "Not now";

// ---- a card ----

/// Puts it on the canvas.
pub const ADD: &str = "Add";
/// Moves the canvas to it.
pub const SHOW: &str = "Show";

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
pub const ADD_A_RUNTIME_FIRST: &str = "Add a runtime first. Its program is what uses the device.";
/// Why a computer cannot be added.
pub const OPEN_A_PROJECT: &str = super::computers::NO_PROJECT;
/// The chip on this port has truST already.
pub const IT_RUNS_TRUST: &str = "It runs truST already";
/// The chip on this port gets truST.
pub const INSTALL_ON_IT: &str = "Install truST on it";

/// How the program uses it, in the menu of a thing that offers several ways.
#[must_use]
pub fn use_it(protocol: &str, unit: Option<u8>) -> String {
    let way = match protocol {
        "opcua_client" => "Use its OPC UA server",
        "mqtt" => "Use its MQTT broker",
        "ads" => "Use its TwinCAT variables",
        "ethercat" => "Use its EtherCAT bus",
        "gpio" => "Use its pins",
        "modbus_tcp" => {
            return unit.map_or_else(
                || "Use it over Modbus".to_owned(),
                |unit| format!("Use unit {unit} over Modbus"),
            )
        }
        other => return format!("Use it over {}", super::cards::chip(other)),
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
        [name] => format!("Runs {name}"),
        [first @ .., last] => format!("Runs {} and {last}", first.join(", ")),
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
/// truST has no firmware for the chip that can be installed from here.
pub const NO_FIRMWARE_FOR_IT: &str = "truST cannot be installed on this chip from here yet.";
/// A `TwinCAT` controller of which no port answered.
pub const SILENT_CONTROLLER: &str = "None of its ports answers yet. Add it to see why.";
/// What a debug probe is for.
pub const PROBE_NOTE: &str = "It programs the chip behind it. truST cannot use it yet.";

/// How many terminals a bus has.
#[must_use]
pub fn terminals(count: usize) -> String {
    if count == 1 {
        "1 terminal".to_owned()
    } else {
        format!("{count} terminals")
    }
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
