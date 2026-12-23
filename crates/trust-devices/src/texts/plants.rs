//! The words of the simulated plants (specification 47): what a plant is, how it is, and the
//! window that sets it up.

/// What a plant is called.
pub const PLANT: &str = "Simulated plant";
/// Its group in the add window.
pub const GROUP: &str = "Simulation";
/// Its badge there.
pub const BADGE: &str = "PLANT";
/// What the add window says of it.
pub const PURPOSE: &str =
    "A tank, a heater or a drive that your program controls without any hardware.";
/// Opens the setup window.
pub const SETTINGS: &str = "Configure plant";
/// Saves the plant of the setup window.
pub const SAVE: &str = "Save";
/// Opens the plant in Control Studio.
pub const CONTROL_STUDIO: &str = "Open in Control Studio";
/// Reads the plant from the project again, after somebody else changed it.
pub const LOAD_SAVED: &str = "Load the saved values";

/// The panel does not show the runtime any more.
pub const NOT_SHOWN: &str = "This runtime is not on the canvas any more.";
/// The panel does not show the plant any more.
pub const PLANT_NOT_SHOWN: &str = "This simulated plant is not in the project any more.";
/// Why a runtime gets no plant.
pub const PROJECT_ELSEWHERE: &str =
    "A simulated plant belongs to a project, and this runtime's project is not on this computer.";
/// Why the setup window does not open a plant.
pub const NOT_EDITABLE: &str =
    "This plant uses settings that this window cannot show. Edit it in simulation.toml.";
/// Why Control Studio does not open.
pub const SAVE_FIRST: &str = "Control Studio opens a plant that is saved in the project.";
/// The setup window sent no plant.
pub const NOTHING_TO_SAVE: &str = "There is nothing to save.";
/// The project's file changed while the window was open.
pub const CHANGED_SINCE: &str = "The saved plant changed since you opened this window";

/// What the plant is after a save.
#[must_use]
pub fn saved(name: &str) -> String {
    format!("{name} is saved")
}

/// What became of a plant that was removed.
#[must_use]
pub fn removed(name: &str) -> String {
    format!("{name} is removed")
}

/// The question before a plant is removed.
#[must_use]
pub fn confirm_remove(name: &str) -> String {
    format!("Remove {name} from the project? Its settings go with it.")
}

/// The issue of plants that cannot be read.
#[must_use]
pub fn unreadable(reason: &str) -> String {
    format!("The simulated plants of this project could not be read: {reason}")
}

/// The rows of a plant's panel.
pub const ROW_MODEL: &str = "Model";
/// The addresses that the plant takes its commands from.
pub const ROW_COMMAND: &str = "Takes its command from";
/// The addresses that it writes its measurements to.
pub const ROW_FEEDBACK: &str = "Writes its measurement to";
/// Every state after the first.
pub const ROW_ALSO: &str = "Also";
/// Its identity in the project.
pub const ROW_ID: &str = "ID";
/// Its settings and its state of the file, for the comparison with another tool.
pub const ROW_SAVED: &str = "Saved settings";
/// The state of the file that the runtime started with.
pub const ROW_RUNNING: &str = "Running settings";
/// The runtime reports no state of the file.
pub const NONE_REPORTED: &str = "None reported";

/// An address with its value now.
#[must_use]
pub fn with_value(address: &str, value: Option<f64>) -> String {
    value.map_or_else(
        || address.to_owned(),
        |value| format!("{address} = {}", number(value)),
    )
}

/// A value as a person reads it: at most four digits behind the point, and none that say nothing.
#[must_use]
pub fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// The states of a plant (specification 47 §5.2).
pub const RUNNING: &str = "Running";
/// It runs and has not calculated a value yet.
pub const WAITING: &str = "Waiting for samples";
/// Its calculation failed.
pub const FAULTED: &str = "Faulted";
/// The runtime runs it as it was before the last change.
pub const RESTART_REQUIRED: &str = "Restart required";
/// It does not run with the program.
pub const DISABLED: &str = "Disabled";
/// It is saved, and nothing runs it.
pub const CONFIGURED: &str = "Configured";
/// The runtime does not say how it is.
pub const UNAVAILABLE: &str = "Status unavailable";

/// What a state means, in one sentence. `runtime` is the runtime inside a sentence.
#[must_use]
pub fn about(state: &str, runtime: &str) -> Option<String> {
    Some(match state {
        RUNNING => {
            "It takes the program's command and gives back what a sensor would measure.".to_owned()
        }
        WAITING => "It runs, and its first values are on their way.".to_owned(),
        CONFIGURED => format!("It runs as soon as {runtime} runs the program."),
        DISABLED => "It does not run with the program. Turn it on in its settings.".to_owned(),
        UNAVAILABLE => format!("{} does not say how the plant is.", super::capital(runtime)),
        _ => return None,
    })
}

/// The problem of a plant whose calculation failed.
pub const FAULT: &str = "The plant's calculation failed";
/// What helps then.
pub const FAULT_CHECK: &str = "Check its settings, then start the program again.";
/// The problem of a plant that changed since the runtime started.
pub const OLD_SETTINGS: &str = "The saved settings are not in use yet";
/// What helps then.
#[must_use]
pub fn restart(runtime: &str) -> String {
    format!("Restart {runtime} to use them.")
}
