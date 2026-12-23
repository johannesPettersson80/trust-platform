//! The texts of an item's settings (specification 25 §5.9): what uses them, and when.

/// The button that shows an item's settings.
pub const SETTINGS: &str = "Settings";
/// The settings of the project itself.
pub const PROJECT: &str = "Project";
/// When a change of the project's own settings is used.
pub const PROJECT_EFFECT: &str = "truST uses a saved change at once.";
/// Without a project there is nothing to set.
pub const NO_PROJECT: &str = "Open a project folder to see its settings.";
/// The item went away since the last view.
pub const NOT_SHOWN: &str = "This item is no longer on the canvas.";
/// An item that no file of the project describes.
pub const NO_SETTINGS: &str = "The program itself sets this up, so there is nothing to set here.";

/// The button that takes the last saved change back.
pub const UNDO: &str = "Undo";
/// The change was taken back.
pub const UNDONE: &str = "Your last change is undone.";
/// `Undo` when there is nothing to take back.
pub const NOTHING_TO_UNDO: &str = "There is no change to undo.";
/// `Undo` of a change after which another was saved.
pub const NOT_THE_LAST: &str =
    "You saved another change after this one. Only the last change can be undone.";
/// `Undo` after somebody else changed the file.
pub const CHANGED_SINCE: &str =
    "The file changed after your save, so there is nothing left to undo.";

/// A runtime whose project is on another computer.
#[must_use]
pub fn project_elsewhere(runtime: &str) -> String {
    format!("The project of {runtime} is not on this computer. Open its project to change its settings.")
}

/// A stopped runtime reads its project when it starts.
#[must_use]
pub fn at_start(runtime: &str) -> String {
    format!(
        "{} uses a saved change the next time it starts.",
        super::spoken_first(runtime)
    )
}

/// A program that runs keeps its settings until it starts again.
#[must_use]
pub fn after_restart(runtime: &str) -> String {
    format!(
        "{} keeps running with its current settings until you restart it.",
        super::spoken_first(runtime)
    )
}

/// A run target that runs a copy of the project gets the change with the next download.
#[must_use]
pub fn after_download(runtime: &str) -> String {
    format!(
        "{} gets a saved change with the next download.",
        super::spoken_first(runtime)
    )
}
