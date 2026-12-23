//! The texts of an item's settings (specification 25 §5.9): what uses them, and when.

pub use super::buttons::{SETTINGS, UNDO};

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
    let runtime = super::spoken(runtime);
    format!("The project of {runtime} is not on this computer. Open its project to change its settings.")
}

/// A stopped runtime reads its project when it starts.
#[must_use]
pub fn at_start(runtime: &str) -> String {
    format!(
        "{} uses a saved change the next time it starts.",
        super::subject(runtime)
    )
}

/// A program that runs keeps its settings until it starts again.
#[must_use]
pub fn after_restart(runtime: &str) -> String {
    format!(
        "{} keeps running with its current settings until you restart it.",
        super::subject(runtime)
    )
}

/// A run target that runs a copy of the project gets the change with the next download.
#[must_use]
pub fn after_download(runtime: &str) -> String {
    format!(
        "{} gets a saved change with the next download.",
        super::subject(runtime)
    )
}

/// Why `Download` waits: a running program takes only an online change, which is the program alone.
pub const STOP_TO_DOWNLOAD: &str = "Stop the program first. Online Change would not bring it.";

/// What truST opens once, when it starts itself, at a runtime that VS Code did not start.
#[must_use]
pub fn after_launch(runtime: &str) -> String {
    format!(
        "{} uses it when truST starts again on its computer. {START_IT_THERE}",
        super::subject(runtime)
    )
}

/// What belongs to the computer of a run target that runs a copy of the project.
#[must_use]
pub fn stays_there(runtime: &str) -> String {
    format!(
        "This belongs to the computer of {}, so a download does not bring it. {CHANGE_IT_THERE}",
        super::spoken(runtime)
    )
}

/// The part of a change, under these headings, that waits for truST itself.
#[must_use]
pub fn part_after_launch(headings: &[&str]) -> String {
    format!(
        "What you changed {} is used when truST starts again on its computer. {START_IT_THERE}",
        under(headings)
    )
}

/// The part of a change, under these headings, that belongs to the computer of the runtime.
#[must_use]
pub fn part_stays_there(headings: &[&str]) -> String {
    format!(
        "What you changed {} belongs to its computer, so a download does not bring it. {CHANGE_IT_THERE}",
        under(headings)
    )
}

const START_IT_THERE: &str = "Restart that computer, or the program trust-runtime there.";
const CHANGE_IT_THERE: &str = "Change it there too, in its file runtime.toml.";

/// `under Web and HMI and under Discovery`: a heading can hold an "and" itself.
fn under(headings: &[&str]) -> String {
    let each: Vec<String> = headings
        .iter()
        .map(|heading| format!("under {heading}"))
        .collect();
    super::listed(&each.iter().map(String::as_str).collect::<Vec<_>>())
}
