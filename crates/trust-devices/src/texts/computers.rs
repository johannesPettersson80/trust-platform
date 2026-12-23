//! The words of the computers on the canvas and of its free places (specification 25 §5.2).

/// The state of a computer that the user put on the canvas and that has no runtime yet.
pub const NO_RUNTIME_YET: &str = "No runtime yet";
/// What such a computer needs.
pub const NO_RUNTIME_ABOUT: &str =
    "Nothing here runs your program yet. Install truST, or connect a runtime that it already has.";
/// The state of a computer that gets truST at this moment.
pub const INSTALLING: &str = "Installing truST";
/// The state of a computer without a runtime on which the installation failed.
pub const NOT_INSTALLED: &str = "Not installed";
/// The title of the reason.
pub const INSTALL_FAILED: &str = "truST was not installed";

/// Installs truST on the computer.
pub const INSTALL_TRUST: &str = "Install truST";
/// Updates truST on a computer or a chip whose truST is older.
pub const UPDATE_TRUST: &str = "Update truST";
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
/// Changes the computer's address or name.
pub const EDIT: &str = "Edit";
/// Takes the computer off the canvas.
pub const REMOVE: &str = "Remove";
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
pub const ROW_REACHED_OVER: &str = "Reached over";
/// Encrypted, through a port of this computer that leads there.
pub const FORWARDED_TLS: &str = "TLS, forwarded port";
/// Through a port of this computer that leads there.
pub const FORWARDED_TCP: &str = "TCP, forwarded port";
/// A chip's own USB port, or an adapter.
pub const USB_SERIAL: &str = "USB serial";
/// Some of the computer's runtimes answer.
#[must_use]
pub fn some_answer(answering: usize, all: usize) -> String {
    format!("{answering} of {all} answer")
}

// ---- the free places ----

/// The word under the plus where a device goes.
pub const DEVICE: &str = "Device";
/// The word under the plus where a runtime goes.
pub const RUNTIME: &str = "Runtime";
/// The word under the plus where a computer or a chip goes.
pub const COMPUTER_OR_CHIP: &str = "Computer or chip";
/// The free place after the last computer.
pub const ADD_COMPUTER: &str = "Add a computer or a chip";
/// The free place on this computer.
pub const ADD_RUNTIME_HERE: &str = "Add a runtime on this computer";
/// The free place under the devices of `runtime`.
#[must_use]
pub fn connect_a_device(runtime: &str) -> String {
    format!("Connect a device to {}", super::spoken(runtime))
}
/// The free place on another computer.
#[must_use]
pub fn add_runtime(computer: &str) -> String {
    format!(
        "Add a runtime on {}",
        super::graph::spoken_computer(computer)
    )
}
/// The switch that shows the free places.
pub const EDIT_CANVAS: &str = "Edit";
/// The switch that hides them again.
pub const DONE: &str = "Done";
/// What the switch does.
pub const EDIT_CANVAS_HELP: &str = "Show where you can add something";

// ---- the form of a computer ----

/// What putting a computer on the canvas does.
pub const COMPUTER_PURPOSE: &str =
    "Puts the computer on the canvas. Then you install truST on it, \
    or connect a runtime that it already has.";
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
/// The button that puts it on the canvas.
pub const ADD: &str = "Add";
/// The button that keeps its new address or name.
pub const SAVE: &str = "Save";
/// An address of the computer that the user sits at.
pub const THAT_IS_THIS_COMPUTER: &str = "That is this computer. It is on the canvas already.";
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
pub const USER_WRONG: &str = "Type the user name that you sign in with on that computer.";
/// The runtime's name.
pub const RUNTIME_NAME: &str = "Name of the runtime";
/// What the name may hold.
pub const RUNTIME_NAME_HELP: &str = "Letters, digits and _. It starts with a letter.";
/// The refusal of a runtime's name.
pub const RUNTIME_NAME_WRONG: &str =
    "Use up to 32 letters, digits and _. The first one is a letter.";
