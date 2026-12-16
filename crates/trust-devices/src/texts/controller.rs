//! The words of the sidebar's controller bar (specification 25 §6.1).

/// The state of a runtime that the extension holds no connection to.
pub const NOT_CONNECTED: &str = "Not connected";
/// A connected runtime that is stopped and has no installed program.
pub const NO_PROGRAM: &str = "No program";
/// A stopped program.
pub const STOPPED: &str = "Stopped";
/// A running program.
pub const RUNNING: &str = "Running";
/// A paused program.
pub const PAUSED: &str = "Paused";
/// A program that a debugger holds, at a breakpoint, a step or its pause.
pub const PAUSED_IN_DEBUGGER: &str = "Paused in the debugger";
/// A faulted program.
pub const FAULTED: &str = "Faulted";
/// A program or process that is starting.
pub const STARTING: &str = "Starting…";
/// A program or process that is stopping.
pub const STOPPING: &str = "Stopping…";
/// A target whose state is not known.
pub const STATUS_UNAVAILABLE: &str = "Status unavailable";
/// Added to the state while a debug session of the extension is attached.
pub const DEBUGGING: &str = " · Debugging";

/// Start of a stopped program.
pub const START: &str = "Start";
/// Start's place while the program is paused.
pub const RESUME: &str = "Resume";
/// Stop of the program.
pub const STOP: &str = "Stop";
/// The menu of restarts.
pub const RESTART: &str = "Restart";
/// A warm restart.
pub const WARM_RESTART: &str = "Warm restart";
/// A cold restart.
pub const COLD_RESTART: &str = "Cold restart";
/// The install of the saved project's program.
pub const DOWNLOAD: &str = "Download";
/// The change of the running program.
pub const ONLINE_CHANGE: &str = "Online Change";
/// The attach of a debug session.
pub const DEBUG: &str = "Debug";
/// The end of the debug session.
pub const END_DEBUG: &str = "End Debug";

/// A control of a runtime that the extension is not connected to.
pub const CONNECT_FIRST: &str = "Connect to the target first.";
/// A control while the runtime's state is not known.
pub const WAIT_FOR_STATE: &str = "Wait until the runtime reports its state.";
/// Start, Restart and Debug of a runtime without an installed program.
pub const NO_PROGRAM_INSTALLED: &str = "No program is installed. Download one first.";
/// Start of a running program.
pub const IS_RUNNING: &str = "The program is running.";
/// Stop, Online Change and Debug of a stopped program.
pub const IS_STOPPED: &str = "The program is stopped.";
/// Start of a faulted program.
pub const FAULTED_STOP_FIRST: &str = "The program faulted. Stop it first, or restart it.";
/// A control while the program starts.
pub const IS_STARTING: &str = "The program is starting.";
/// A control while the program stops.
pub const IS_STOPPING: &str = "The program is stopping.";
/// Resume while a debugger holds the program.
pub const HELD_CONTINUE: &str = "The debugger holds the program. Continue it in the debug toolbar.";
/// Start of the Simulator or a managed runtime while its program is paused.
pub const PAUSED_CONTINUE: &str = "The program is paused. Continue it in the debug toolbar.";
/// Online Change while a debug session holds the program.
pub const HELD_ONLINE_CHANGE: &str = "Continue the held scan before an Online Change.";
/// Debug and Resume of a runtime that keeps debugging disabled.
pub const DEBUG_DISABLED: &str = "Debugging is disabled on this runtime.";
/// Debug of a stopped program.
pub const DEBUG_NEEDS_PROGRAM: &str = "Start the program before you debug it.";
/// Download while the program runs.
pub const DOWNLOAD_STOP_FIRST: &str =
    "Stop the program to download, or change it with Online Change.";
/// Online Change of a stopped program.
pub const ONLINE_CHANGE_STOPPED: &str = "The program is stopped. Download installs a program.";
/// The program controls of a runtime whose Stop ends its process.
pub const PROCESS_RUNTIME: &str =
    "This runtime ends its process at Stop, so nothing could start it again.";
/// Download of a target whose every Start runs the newest build.
pub const START_RUNS_SAVED: &str = "Start runs the saved project.";
/// A control of the Simulator or a managed runtime that does not run.
pub const NOT_RUNNING: &str = "Start it first.";
/// The Simulator's Online Change without a saved change.
pub const NO_SAVED_CHANGE: &str = "There is no saved change to apply.";
/// A control of a runtime that did not report the connection's role.
pub const NO_ROLE: &str = "The runtime did not report this connection's role.";

/// What Resume is called in its role reason.
pub const RESUMING_THE_PROGRAM: &str = "Resuming the program";
/// What Restart is called in its role reason.
pub const RESTARTING_THE_PROGRAM: &str = "Restarting the program";
/// What Download is called in its role reason.
pub const INSTALLING_A_PROGRAM: &str = "Installing a program";
/// What Online Change is called in its role reason.
pub const CHANGING_THE_PROGRAM: &str = "Changing the running program";

/// The next step of a runtime that the extension is not connected to.
pub const NEXT_CONNECT: &str = "Connect to see the program's state and control it.";
/// The next step of a runtime without an installed program.
pub const NEXT_NO_PROGRAM: &str = "No program is installed. Download installs the saved project.";

/// The next step of a stopped program whose installed program `program.active` names.
#[must_use]
pub fn next_stopped(sequence: u64, sha256: &str) -> String {
    let short = sha256.get(..12).unwrap_or(sha256);
    format!("Start runs installed program #{sequence} ({short}).")
}

/// The next step of a faulted program, with the fault that `status` reports.
#[must_use]
pub fn next_faulted(fault: Option<&str>) -> String {
    match fault {
        Some(fault) => format!("The program faulted: {fault}. Stop it, or restart it."),
        None => "The program faulted. Stop it, or restart it.".to_owned(),
    }
}

/// The confirmation of Stop.
#[must_use]
pub fn confirm_stop(target: &str) -> String {
    format!("Stop the program on {target}? Its outputs take their stop state.")
}

/// The confirmation of a warm restart.
#[must_use]
pub fn confirm_warm_restart(target: &str) -> String {
    format!(
        "Restart the program on {target} warm? The RETAIN variables keep their values; every \
         other variable takes its initial value."
    )
}

/// The confirmation of a cold restart.
#[must_use]
pub fn confirm_cold_restart(target: &str) -> String {
    format!(
        "Restart the program on {target} cold? Every variable, RETAIN included, takes its \
         initial value."
    )
}

/// A control request that another one is still waiting for.
pub const BUSY: &str = "Another controller request is still running.";
/// A control whose target, runtime or program changed since the bar was drawn.
pub const CHANGED: &str =
    "The target or its program changed since this was shown. Check it and try again.";
/// A control that asks for a confirmation that was not given.
pub const CONFIRM_FIRST: &str = "Confirm this action first.";
/// A control that `controllerAct` does not send: Connect, Disconnect, Debug, the Simulator's and a
/// managed runtime's Start and Stop, Download and Online Change have commands of their own.
pub const OWN_COMMAND: &str = "This control has a command of its own.";
/// A request whose answer did not come: it is never sent again.
pub const NO_ANSWER: &str =
    "The runtime did not answer. Its state is read again; the request is not sent twice.";

/// The outcome of a control request that the runtime accepted.
#[must_use]
pub fn done(control: &str) -> &'static str {
    match control {
        "start" => "The program started.",
        "resume" => "The program continues.",
        "stop" => "The program stopped. The runtime stays connected.",
        "warmRestart" => "The program restarted warm.",
        "coldRestart" => "The program restarted cold.",
        _ => "Done.",
    }
}

/// A control request that the runtime refused, with its reason.
#[must_use]
pub fn refused(error: &str) -> String {
    format!("The runtime refused: {error}")
}
