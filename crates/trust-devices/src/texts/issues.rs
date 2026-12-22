//! The texts of the issues list and its button, the banner, the summary strip and the protocol
//! filter (specification 25 §5.5, §5.10 and §5.11).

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
pub const NO_ISSUES: &str = "No issues";
/// The group of the issues that belong to no item of the canvas.
pub const GENERAL: &str = "General";
/// The word of an issue whose severity is a warning (`Fault` comes from the graph's texts).
pub const WARNING: &str = "Warning";
/// The word of an issue whose severity is information.
pub const INFO: &str = "Info";
/// Zooms to the item of an issue.
pub const SHOW: &str = "Show";
/// Starts the simulator again after a failed start.
pub const RETRY: &str = "Retry";

/// The issues button: the number of faults and warnings.
#[must_use]
pub fn issue_count(count: usize) -> String {
    counted(count, "issue")
}

/// The start of the simulator failed.
pub const SIMULATOR_FAILED: &str = "The simulator did not start";

// ---- the summary strip (specification 25 §5.11) ----

/// How many of the runtimes run, such as `2 of 3 runtimes running`.
#[must_use]
pub fn summary(runtimes: usize, running: usize) -> String {
    match (runtimes, running) {
        (0, _) => "No runtime yet".to_owned(),
        (1, 0) => "Runtime stopped".to_owned(),
        (1, _) => "1 runtime running".to_owned(),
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

// ---- the protocol filter (specification 25 §5.5) ----

/// The filter hides no protocol.
pub const ALL_PROTOCOLS_VISIBLE: &str = "All protocols are visible.";
/// The filter hides nothing that needs attention.
pub const NO_HIDDEN_PROBLEMS: &str = "No hidden warnings or faults.";
/// The graph has no connection to filter.
pub const NO_CONNECTIONS: &str = "No connections.";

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

/// The hidden errors and warnings.
#[must_use]
pub fn hidden_errors_and_warnings(errors: usize, warnings: usize) -> String {
    format!(
        "{} · {}",
        counted(errors, "error"),
        counted(warnings, "warning")
    )
}
