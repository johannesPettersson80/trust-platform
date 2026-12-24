//! The words of a chip: truST installed on it (specification 34 TARGET-04), and the settings that it
//! keeps of its own (TARGET-02).

use crate::address::host_and_port;

pub use super::buttons::{
    NETWORK_AND_NAME, REMOVE_FROM_CANVAS as DISMISS, RESTART, SAVE_AND_RESTART, TRY_AGAIN,
};

/// The title of the form.
#[must_use]
pub fn install_on(chip: &str) -> String {
    format!("Install truST on the {chip}")
}
/// What installing does.
pub const PURPOSE: &str = "Connect the chip to this computer with a USB cable. truST replaces the \
    firmware that is on it. Settings that the chip already has from truST stay.";
/// The title of the form that updates the chip that the canvas calls `name`.
#[must_use]
pub fn update(name: &str) -> String {
    format!("Update truST on {name}")
}
/// What updating does.
#[must_use]
pub fn update_purpose(name: &str) -> String {
    format!(
        "Connect {name} to this computer with a USB cable. truST replaces its firmware, and its \
         program stops. Its settings stay. Download your program again afterwards."
    )
}
/// The update of the chip `name`, which no cable connects to this computer.
#[must_use]
pub fn connect_first(name: &str) -> String {
    format!("Connect {name} to this computer with a USB cable that carries data, then try again.")
}
/// The chip on the cable is another one than `name`.
#[must_use]
pub fn another_chip(name: &str) -> String {
    format!("The chip on the USB cable is another one. Connect {name} instead, then try again.")
}
/// The chip on the cable says nothing, so it could be another one than `name`.
#[must_use]
pub fn says_nothing(name: &str) -> String {
    format!(
        "The chip on the USB cable does not say whether it is {name}. Press its RESET button, wait \
         a few seconds, then try again."
    )
}
/// Which of two chips.
pub const PORT: &str = "Which chip";
/// What stands there before the user chose one.
pub const CHOOSE_CHIP: &str = "Choose the chip";
/// The refusal of an installation without that choice.
pub const PORT_MISSING: &str = "Choose which chip gets this truST.";
/// Its help.
pub const PORT_HELP: &str =
    "More than one chip is connected. Unplug the others if you are not sure.";
/// The chip's name.
pub const NAME: &str = "Name";
/// Its example.
pub const NAME_PLACEHOLDER: &str = "filling-line";
/// Its help.
pub const NAME_HELP: &str = "What the chip is called in your network. Letters, digits and hyphens.";
/// The refusal of a name.
pub const NAME_WRONG: &str =
    "Use up to 32 letters, digits and hyphens. A hyphen is neither first nor last.";
/// The Wi-Fi network.
pub const WIFI: &str = "Wi-Fi network";
/// Its help.
pub const WIFI_HELP: &str = "Leave it empty to use the chip over the USB cable only.";
/// The refusal of a network's name.
pub const WIFI_WRONG: &str = "The name of a Wi-Fi network has up to 32 characters.";
/// A password without a network.
pub const WIFI_MISSING: &str = "Type the name of the network that this password is for.";
/// Its password.
pub const WIFI_PASSWORD: &str = "Wi-Fi password";
/// Its help.
pub const WIFI_PASSWORD_HELP: &str = "Leave it empty for an open network.";
/// The refusal of a password.
pub const WIFI_PASSWORD_WRONG: &str = "A Wi-Fi password has 8 to 63 characters.";
/// A chip that starts new.
pub const RESET: &str = "Forget what the chip has stored";
/// Its help.
pub const RESET_HELP: &str =
    "Its name, its networks, its access token, its paired devices and the keys for signed programs. It \
    then takes a program without a signature. The program on it stays, and starts again.";
/// A firmware of one's own.
pub const FOLDER: &str = "Firmware folder";
/// Its help.
pub const FOLDER_HELP: &str = "Leave it empty for the firmware that came with truST.";

/// What a chip is that gets truST.
#[must_use]
pub fn at_port(port: &str) -> String {
    format!("USB, {port}")
}
/// A chip on USB whose port nobody named.
pub const ON_USB: &str = "USB";

// ---- the chip's own settings ----

/// When the chip uses a change.
pub const EFFECT: &str = "The chip uses a saved change after it restarts.";
/// A chip that restarts for the save has it a moment later.
pub const RESTARTS_NOW: &str = "The chip restarts now and uses your changes in a few seconds.";
/// The question before the `chip` at `endpoint`, whose program runs in `runtime`, gets new settings.
#[must_use]
pub fn restart_question(chip: &str, endpoint: &str, runtime: &str) -> String {
    let address = host_and_port(endpoint).unwrap_or_else(|| endpoint.to_owned());
    format!(
        "The {chip} at {address} restarts to use the new settings. The program of {} stops for about 5 \
         seconds and then starts again.",
        super::spoken(runtime)
    )
}
/// What to know before the network that carries the connection changes.
pub const NETWORK_WARNING: &str =
    "You reach the chip over this network. If the new network settings \
    are wrong, only the USB cable reaches it.";
/// The question before it.
#[must_use]
pub fn restart_starts(chip: &str) -> String {
    format!("The {chip} restarts and starts its program.")
}
/// The chip restarts.
#[must_use]
pub fn restarts(chip: &str) -> String {
    format!("The {chip} restarts.")
}
/// The chip has a password for another network only.
#[must_use]
pub fn password_of_another_network(network: &str) -> String {
    format!("Type the password of the network {network}. The chip has only the one of its current network.")
}
/// A new password or token for a chip that is reached over its network.
pub const NEEDS_THE_CABLE: &str =
    "It would travel over the network without encryption. Connect the \
    chip to this computer with a USB cable to change it.";
/// Somebody else changed the settings, the program started or stopped, or another chip answers.
pub const CHANGED_MEANWHILE: &str =
    "The chip changed while you were editing. This is what it says \
    now. Your changes are still here: check them and save again.";
/// Another chip has the address of the one whose settings were edited.
pub const ANOTHER_ANSWERS: &str =
    "Another chip answers here now. Your changes were for the one before, so \
    they were taken back. These are the settings of the chip that answers.";
/// A chip whose token VS Code does not have.
pub const WANTS_TOKEN: &str =
    "The chip asks for its access token. Enter it on the chip's card, then try again.";
/// A runtime that keeps no settings of its own, as one from before the first chip release.
pub const KEEPS_NONE: &str = "This chip runs a truST version that keeps no settings of its own.";
/// A firmware that cannot take back what it does not tell.
pub const CREDENTIALS_AGAIN: &str = "The truST version on this chip cannot keep its passwords while \
    other settings change. Type the Wi-Fi password and the token again, or update truST on the chip.";
