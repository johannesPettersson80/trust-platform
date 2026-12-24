//! The words of the computers on the canvas and of its free places (specification 25 §5.2).

pub use super::buttons::{
    ADD, ADD_RUNTIME, CLOSE, INSTALL_TRUST, REMOVE_FROM_CANVAS as REMOVE, SAVE, SETTINGS,
    UPDATE_TRUST,
};

/// The state of a computer that the user put on the canvas and that has no runtime yet.
pub const NO_RUNTIME_YET: &str = "No runtime yet";
/// What the user does with the empty place in its frame.
pub const ADD_ONE: &str = "Add one to run a program here.";
/// What such a computer needs, in its panel.
pub const NO_RUNTIME_ABOUT: &str =
    "Nothing here runs your program yet. Add a runtime: truST installs itself there when it has \
    to.";
/// Why a chip gets no second runtime (specification 34 ARCH-15 has several on every host; its firmware
/// does not run them yet).
pub const CHIP_RUNS_ONE: &str =
    "A chip runs one runtime for now. Choose a computer for another one, or connect a second chip.";
/// Why a runtime that only announces itself, or that only another one speaks of, gets no device.
pub const ADD_THE_RUNTIME_FIRST: &str = "Add this runtime first. Then it can get devices.";
/// Why a computer gets no runtime at this moment.
pub const BEING_INSTALLED: &str = "truST is being installed here. Wait until that is done.";
/// A second runtime on a computer that truST cannot install itself on.
pub const NO_SECOND_FROM_HERE: &str = "This computer gets no other runtime from here";
/// The state of a computer that gets truST at this moment.
pub const INSTALLING: &str = "Installing truST";
/// The state of a computer without a runtime on which the installation failed.
pub const NOT_INSTALLED: &str = "Not installed";
/// The title of the reason.
pub const INSTALL_FAILED: &str = "truST was not installed";

/// The question before the truST of another computer is updated: a program belongs to the release that
/// built it (specification 34 TARGET-11).
#[must_use]
pub fn update_question(computer: &str) -> String {
    format!(
        "Update truST on {}? Every program that runs there stops. Download each one again afterwards: \
         a program of the older truST does not start on the new one. RETAIN variables keep their values.",
        super::graph::spoken_computer(computer)
    )
}
/// The question before a computer with runtimes goes.
#[must_use]
pub fn remove_question(computer: &str, runtimes: usize) -> String {
    let what = match runtimes {
        1 => "its runtime".to_owned(),
        count => format!("its {count} runtimes"),
    };
    format!("Take {computer} and {what} off the canvas? Nothing changes on the computer itself.")
}
/// A computer that was taken off the canvas.
#[must_use]
pub fn removed(computer: &str) -> String {
    format!("{computer} is off the canvas.")
}
/// The address belongs to a computer that is there already.
#[must_use]
pub fn shown_already(computer: &str) -> String {
    format!("{computer} is on the canvas already.")
}

// ---- how this computer reaches it ----

/// What carries the control connection, in the computer's panel.
pub const ROW_REACHED_OVER: &str = "Connection";
/// Encrypted, through a port of this computer that leads there.
pub const FORWARDED_TLS: &str = "Encrypted, over a forwarded port";
/// Through a port of this computer that leads there.
pub const FORWARDED_TCP: &str = "Not encrypted, over a forwarded port";
/// A chip's own USB port, or an adapter.
pub const USB_SERIAL: &str = "USB cable";
/// A connection over TLS.
pub const TLS: &str = "Encrypted";
/// A connection that anybody on the way can read.
pub const TCP: &str = "Not encrypted";

// ---- the free places ----

/// The word beside the plus of a runtime without a device.
pub const DEVICE: &str = "Add device";
/// What the plus on the card of `runtime` does.
#[must_use]
pub fn connect_a_device(runtime: &str) -> String {
    format!("Add a device to {}", super::spoken(runtime))
}

// ---- the form of a computer ----

/// The computer's address.
pub const ADDRESS: &str = "Address";
/// Its example.
pub const ADDRESS_PLACEHOLDER: &str = "192.168.1.30";
/// Its help.
pub const ADDRESS_HELP: &str = "Its IP address or its name, such as raspberrypi.local.";
/// The computer's name.
pub const NAME: &str = "Name";
/// Its example.
pub const NAME_PLACEHOLDER: &str = "Filling line";
/// Its help.
pub const NAME_HELP: &str = "What the canvas calls it.";
/// Somebody took the computer off the canvas meanwhile.
pub const NOT_ON_THE_CANVAS: &str = "This computer is not on the canvas any more.";
/// An address of the computer that the user sits at.
pub const THAT_IS_THIS_COMPUTER: &str = "That is this computer. It is on the canvas already.";
/// What the form of a computer changes.
pub const COMPUTER_PURPOSE: &str = "Where truST reaches it, and what the canvas calls it.";
/// A computer cannot be kept without a project.
pub const NO_PROJECT: &str = "Open a project first. It remembers the computers on its canvas.";

// ---- the form that installs truST ----

/// What installing does.
#[must_use]
pub fn install_purpose(computer: &str) -> String {
    format!(
        "Signs in to {computer} over SSH, installs truST and starts a runtime there. \
         You are asked for the password."
    )
}
/// The user who signs in.
pub const USER: &str = "User name";
/// Its example.
pub const USER_PLACEHOLDER: &str = "pi";
/// Its help.
pub const USER_HELP: &str =
    "The user you sign in with on that computer. It must be allowed to use sudo.";
/// The refusal of a user name.
pub const USER_WRONG: &str = "Enter the user name that you sign in with on that computer.";
/// The runtime's name.
pub const RUNTIME_NAME: &str = "Name of the runtime";
/// What the name may hold.
pub const RUNTIME_NAME_HELP: &str = "Letters, digits and _. It starts with a letter.";
/// The refusal of a runtime's name.
pub const RUNTIME_NAME_WRONG: &str =
    "Use up to 32 letters, digits and _. The first one is a letter.";
