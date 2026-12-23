//! The texts of the issues list and its button, the banner, the summary strip and the protocol
//! filter (specification 25 §5.10 and §5.14).

pub use super::buttons::{SHOW, TRY_AGAIN as RETRY};

/// A count with its noun, such as `1 runtime` or `2 runtimes`.
fn counted(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

// ---- the issues list (specification 25 §5.11) ----

/// The issues button without an issue.
pub const NO_ISSUES: &str = "No problems";
/// The group of the issues that belong to no item of the canvas.
pub const GENERAL: &str = "General";
/// The word of an issue whose severity is a warning (`Fault` comes from the graph's texts).
pub const WARNING: &str = "Warning";
/// The word of an issue whose severity is information.
pub const INFO: &str = "Info";

/// How many problems there are.
#[must_use]
pub fn issue_count(count: usize) -> String {
    counted(count, "problem")
}

/// The start of the simulator failed.
pub const SIMULATOR_FAILED: &str = "The Simulator did not start";

// ---- the summary strip (specification 25 §5.11) ----

/// How many of the runtimes run, and that one starts at this moment.
#[must_use]
pub fn summary(runtimes: usize, running: usize, starting: usize) -> String {
    match (runtimes, running) {
        (0, _) => "No runtime yet".to_owned(),
        (1, 0) if starting > 0 => "Runtime starting".to_owned(),
        (1, 0) => "Runtime stopped".to_owned(),
        (1, _) => "1 runtime running".to_owned(),
        (_, 0) if starting > 0 => format!("{runtimes} runtimes, {starting} starting"),
        (_, 0) => format!("{runtimes} runtimes, none running"),
        _ if running == runtimes => format!("{running} runtimes running"),
        _ => format!("{running} of {runtimes} runtimes running"),
    }
}

/// The faults of the issues list.
#[must_use]
pub fn faults(count: u32) -> String {
    counted(usize::try_from(count).unwrap_or(usize::MAX), "fault")
}

/// The warnings of the issues list.
#[must_use]
pub fn warnings(count: u32) -> String {
    counted(usize::try_from(count).unwrap_or(usize::MAX), "warning")
}

// ---- the protocol filter (specification 25 §5.14) ----

/// The filter hides no protocol.
pub const NOTHING_HIDDEN: &str = "Nothing is hidden.";
/// The filter hides nothing that needs attention.
pub const NO_HIDDEN_PROBLEMS: &str = "Nothing that is hidden has a problem.";
/// The graph has no connection to filter.
pub const NO_CONNECTIONS: &str = "There is no device or connection yet.";

/// The connections that the filter hides.
#[must_use]
pub fn connections_hidden(count: usize) -> String {
    format!("{} hidden.", counted(count, "connection"))
}

/// The hidden items that need attention.
#[must_use]
pub fn hidden_need_attention(count: usize) -> String {
    if count == 1 {
        "1 hidden item needs attention.".to_owned()
    } else {
        format!("{count} hidden items need attention.")
    }
}
