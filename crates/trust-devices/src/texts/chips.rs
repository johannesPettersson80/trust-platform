//! The words of a chip: truST installed on it (specification 34 TARGET-04), and the settings that it
//! keeps of its own (TARGET-02).

/// The title of the form.
#[must_use]
pub fn install_on(chip: &str) -> String {
    format!("Install truST on the {chip}")
}
/// What installing does.
pub const PURPOSE: &str = "Connect the chip to this computer with a USB cable. truST replaces the \
    firmware that is on it. A truST program and settings that it already has stay.";
/// Which of two chips.
pub const PORT: &str = "Which chip";
/// Its help.
pub const PORT_HELP: &str = "More than one chip is connected. Unplug the others if you are not sure.";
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
pub const RESET_HELP: &str = "Its settings, its access token and its pairings. Use it when the token \
    is lost. The program stays.";
/// A firmware of one's own.
pub const FOLDER: &str = "Firmware folder";
/// Its help.
pub const FOLDER_HELP: &str = "Leave it empty for the firmware that came with truST.";

/// What an installation that failed offers.
pub const TRY_AGAIN: &str = "Try again";
/// Takes it off the canvas.
pub const DISMISS: &str = "Remove";
/// What a chip is that gets truST.
#[must_use]
pub fn at_port(port: &str) -> String {
    format!("USB, {port}")
}
/// A chip on USB whose port nobody named.
pub const ON_USB: &str = "USB";

// ---- the chip's own settings ----

/// The button on the chip's runtime.
pub const CHIP_SETTINGS: &str = "Chip settings";
/// When the chip uses a change.
pub const EFFECT: &str = "The chip uses a saved change after it restarts.";
/// The question before a chip with a running program gets new settings.
#[must_use]
pub fn restart_question(chip: &str) -> String {
    format!(
        "The {chip} restarts to use the new settings. Its program stops for about 5 seconds and \
         then starts again."
    )
}
/// What to know before the network that carries the connection changes.
pub const NETWORK_WARNING: &str = "You reach the chip over this network. If the new network settings \
    are wrong, only the USB cable reaches it.";
/// The button that says yes to it.
pub const SAVE_AND_RESTART: &str = "Save and restart";
/// The button that restarts a chip whose program is stopped.
pub const RESTART: &str = "Restart the chip";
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
/// A chip whose token VS Code does not have.
pub const WANTS_TOKEN: &str =
    "The chip asks for its access token. Enter it on the chip's card, then try again.";
/// A runtime that keeps no settings of its own, as one from before the first chip release.
pub const KEEPS_NONE: &str = "This chip runs a truST version that keeps no settings of its own.";
/// A firmware that cannot take back what it does not tell.
pub const CREDENTIALS_AGAIN: &str = "The truST version on this chip cannot keep its passwords while \
    other settings change. Type the Wi-Fi password and the token again, or update truST on the chip.";
