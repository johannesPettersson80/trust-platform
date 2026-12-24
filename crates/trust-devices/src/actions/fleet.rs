//! The fleet commands of `trust-runtime`, which start, stop, list and scaffold the runtimes that
//! this computer manages (specification 25 §5.1 and §6.5). A failure says what the tool itself
//! said, never only that it failed.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

/// Scaffolds the project of a new managed runtime. The production form runs `trust-runtime`; a test
/// replaces it, so that no process is started.
pub trait Fleet {
    /// `trust-runtime fleet runtime add --fleet-root <root> --name <name> --template <t> --json`.
    ///
    /// # Errors
    ///
    /// The command cannot be run, or it does not answer with JSON.
    fn add(
        &self,
        executable: &Path,
        fleet_root: &Path,
        name: &str,
        template: &str,
    ) -> Result<Value, String>;
}

/// The [`Fleet`] that runs the `trust-runtime` executable from the host facts.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemFleet;

impl Fleet for SystemFleet {
    fn add(
        &self,
        executable: &Path,
        fleet_root: &Path,
        name: &str,
        template: &str,
    ) -> Result<Value, String> {
        json_answer(
            executable,
            fleet_root,
            "add",
            name,
            &["--template", template],
        )
    }
}

/// What `trust-runtime fleet runtime` does with a managed runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FleetStep {
    /// Starts it: every variable gets its initial value.
    Start,
    /// Starts it after a restart stopped it: with the RETAIN values that it saved.
    StartAgain,
    /// Stops it.
    Stop,
}

/// Starts or stops the managed runtime `name` with `trust-runtime fleet runtime start|stop`, and
/// gives the tool's answer: the state it reached and its message.
///
/// # Errors
///
/// The command cannot be run, or it ended without an answer; the text is what the tool wrote to
/// its standard error, else how it ended.
pub fn fleet_lifecycle(
    executable: &Path,
    fleet_root: &Path,
    step: FleetStep,
    name: &str,
) -> Result<Value, String> {
    let (verb, more): (_, &[&str]) = match step {
        FleetStep::Start => ("start", &[]),
        FleetStep::StartAgain => ("start", &["--restart", "warm"]),
        FleetStep::Stop => ("stop", &[]),
    };
    json_answer(executable, fleet_root, verb, name, more)
}

/// The last `lines` lines of the log of the managed runtime `name`, as
/// `trust-runtime fleet runtime logs` prints them.
///
/// # Errors
///
/// The command cannot be run, or it ended with an error and without a log.
pub fn fleet_logs(
    executable: &Path,
    fleet_root: &Path,
    name: &str,
    lines: u32,
) -> Result<String, String> {
    let lines = lines.to_string();
    let output = output(
        executable,
        fleet_root,
        "logs",
        name,
        &["--lines", lines.as_str()],
    )?;
    let log = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() || !log.trim().is_empty() {
        Ok(log)
    } else {
        Err(reason(executable, &output))
    }
}

/// Runs `trust-runtime fleet runtime <verb> … --json` and parses its answer, which it prints also
/// when the lifecycle did not reach its state.
fn json_answer(
    executable: &Path,
    fleet_root: &Path,
    verb: &str,
    name: &str,
    more: &[&str],
) -> Result<Value, String> {
    let more: Vec<&str> = more.iter().copied().chain(["--json"]).collect();
    let output = output(executable, fleet_root, verb, name, &more)?;
    serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim())
        .map_err(|_| reason(executable, &output))
}

fn output(
    executable: &Path,
    fleet_root: &Path,
    verb: &str,
    name: &str,
    more: &[&str],
) -> Result<Output, String> {
    Command::new(executable)
        .args(["fleet", "runtime", verb, "--fleet-root"])
        .arg(fleet_root)
        .args(["--name", name])
        .args(more)
        .current_dir(fleet_root)
        .output()
        .map_err(|error| not_run(executable, &error.to_string()))
}

/// Why the tool gave no answer: the last line of its standard error, else how it ended.
fn reason(executable: &Path, output: &Output) -> String {
    said(&String::from_utf8_lossy(&output.stderr))
        .unwrap_or_else(|| not_run(executable, &output.status.to_string()))
}

/// The last line of what a tool wrote to its standard error, without its `Error:` prefix: a tool
/// ends with the error that stopped it.
fn said(stderr: &str) -> Option<String> {
    stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| {
            line.strip_prefix("Error:")
                .unwrap_or(line)
                .trim()
                .to_owned()
        })
}

/// A tool that could not be run, or that ended without a word.
fn not_run(executable: &Path, reason: &str) -> String {
    format!("{} did not work: {reason}", executable.display())
}
