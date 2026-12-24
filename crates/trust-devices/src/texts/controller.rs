//! The words of the sidebar's controller bar (specification 25 §6.1).

use super::listed;
use crate::controller::download::Devices;

pub use super::buttons::{
    COLD_RESTART, DEBUG, DOWNLOAD, END_DEBUG, ONLINE_CHANGE, RESTART, RESUME, START, STOP,
    WARM_RESTART,
};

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
/// The status line's mark while a debug session of the extension is attached.
pub const DEBUGGER_ATTACHED: &str = "Debugger attached";
/// The status line's mark while a debugger holds the program.
pub const BREAKPOINT: &str = "Breakpoint";

/// The status line of a runtime that the window is connected to: `Connected · Running`.
#[must_use]
pub fn connected_line(state: &str) -> String {
    format!("Connected · {state}")
}

/// The status line of a runtime that the window is not connected to.
pub const DISCONNECTED: &str = "Disconnected";
/// The status line's state of a connected runtime that is stopped and has no installed program:
/// `Connected · Empty`.
pub const EMPTY: &str = "Empty";

/// Why the speed of a runtime that the window is not connected to cannot change.
pub const SPEED_CONNECT_FIRST: &str = "Connect first";
/// Why the speed of a connected runtime without a program cannot change.
pub const SPEED_DOWNLOAD_FIRST: &str = "Download first";
/// Why the speed of a connected runtime whose program is stopped cannot change.
pub const SPEED_START_FIRST: &str = "Start first";
/// Why the speed of a runtime whose clock or I/O is real cannot change.
pub const SPEED_REAL_TIME_ONLY: &str = "Real time only";
/// Why the speed of a runtime that reports no usable speed cannot change.
pub const SPEED_UNAVAILABLE: &str = "Speed unavailable";
/// Why the speed of a program that is starting or stopping cannot change.
pub const SPEED_NOT_RUNNING: &str = "Not running";

/// Why the speed of a runtime cannot change for a connection whose role may not set it:
/// `Engineer access required`.
#[must_use]
pub fn speed_role_needed(required: &str) -> String {
    format!("{} access required", super::graph::capitalized(required))
}

/// The speed in words, from the runtime's own words for it, which put the multiplier before the
/// number (`×5`, `×3.2 of ×5`) and are empty at 1×: `5×`, `3.2× of 5×`, or `scale×` without
/// words.
#[must_use]
pub fn speed(runtime_words: &str, scale: u32) -> String {
    let words = runtime_words.trim();
    if words.is_empty() {
        return format!("{scale}×");
    }
    words
        .split(' ')
        .map(|word| {
            word.strip_prefix('×')
                .map_or_else(|| word.to_owned(), |number| format!("{number}×"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The message after a runtime took the speed `scale`.
#[must_use]
pub fn speed_changed(scale: u32) -> String {
    format!("The simulation runs at {scale}×.")
}

/// A control of a runtime that the extension is not connected to.
pub const CONNECT_FIRST: &str = "Connect to the target first.";
/// A control while the runtime's state is not known.
pub const WAIT_FOR_STATE: &str = "Wait until the runtime reports its state.";
/// Start, Restart and Debug of a runtime without an installed program.
pub const NO_PROGRAM_INSTALLED: &str = "No program is installed. Download one first.";
/// Start, Download and Online Change after `program.active` could not be read.
pub const INSTALLED_UNVERIFIED: &str =
    "Cannot verify the installed program. Check the connection and try again.";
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
pub const DEBUG_DISABLED: &str =
    "Debugging is turned off on this runtime. Turn on Allow debugging in its settings.";
/// Debug of a stopped program.
pub const DEBUG_NEEDS_PROGRAM: &str = "Start the program before you debug it.";
/// Download while the program runs.
pub const DOWNLOAD_STOP_FIRST: &str =
    "Stop the program to download, or change it with Online Change.";
/// Online Change of a stopped program.
pub const ONLINE_CHANGE_STOPPED: &str = "The program is stopped. Download installs a program.";
/// The program controls of a runtime whose Stop ends its process.
pub const PROCESS_RUNTIME: &str = "If it stops, nothing can start it again from here.";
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

/// The attention line of a faulted program, with the fault that `status` reports.
#[must_use]
pub fn next_faulted(fault: Option<&str>) -> String {
    match fault {
        Some(fault) => {
            let fault = super::story::reason_of(fault);
            format!("The program faulted: {fault}. Stop it, or restart it.")
        }
        None => "The program faulted. Stop it, or restart it.".to_owned(),
    }
}

/// The confirmation of Stop.
#[must_use]
pub fn confirm_stop(target: &str) -> String {
    format!("Stop the program on {target}? Its outputs take their stop state.")
}

/// The next step of a process that the extension could not start, with the lifecycle's reason.
#[must_use]
pub fn start_failed(reason: &str) -> String {
    format!("Could not start: {reason}")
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

/// The confirmation of a Download: the saved project, built for the target, replaces the installed
/// `program` with its devices, else the `devices` that are set up there, and the program stays
/// stopped (specification 25 §6.1). A target with neither loses nothing, so only files that the
/// build leaves out and passwords that anybody can read on the way are worth a question there.
#[must_use]
pub fn confirm_download(
    target: &str,
    project: &str,
    program: bool,
    devices: &Devices,
    unsaved: usize,
) -> Option<String> {
    let replaces = if program {
        " It replaces the installed program and its devices, and the program stays stopped."
    } else if devices.set_up {
        " It replaces the devices that are set up there."
    } else {
        ""
    };
    let passwords = match &devices.open_passwords[..] {
        [] => String::new(),
        devices => format!(
            " The password of {} goes to {target} without encryption, and whoever can read the \
             network can read it.",
            names(devices)
        ),
    };
    let says = format!("{replaces}{}{passwords}", unsaved_note(unsaved));
    (!says.is_empty()).then(|| format!("Download project {project} to {target}?{says}"))
}

fn names(names: &[String]) -> String {
    listed(&names.iter().map(String::as_str).collect::<Vec<_>>())
}

/// The confirmation of an Online Change: the saved project, built for the target, replaces the
/// running program between two cycles. A faulted program's says that the change also clears the
/// fault and runs the changed program (specification 34 §11.3).
#[must_use]
pub fn confirm_online_change(target: &str, project: &str, faulted: bool, unsaved: usize) -> String {
    let fault = if faulted {
        " The change also clears the fault and runs the changed program."
    } else {
        ""
    };
    format!(
        "Change the running program on {target} to project {project}? The change takes effect \
         between two cycles, without a stop.{fault}{}",
        unsaved_note(unsaved)
    )
}

/// The files with unsaved changes, which a Download or an Online Change leaves out: the saved
/// project is built.
fn unsaved_note(unsaved: usize) -> String {
    match unsaved {
        0 => String::new(),
        1 => " 1 file has unsaved changes; the saved files are built.".to_owned(),
        files => format!(" {files} files have unsaved changes; the saved files are built."),
    }
}

/// A control request that another one is still waiting for.
pub const BUSY: &str = "Another controller request is still running.";
/// A control request to a runtime that another request, from the bar or from Devices &
/// Connections, is still being sent to (specification 25 §6.1).
pub const RUNTIME_BUSY: &str = "Another request to this runtime is still running.";

/// A failed Connect in the bar's message line: the target and the reason.
#[must_use]
pub fn connect_failed(target: &str, reason: &str) -> String {
    format!("Could not connect to {target}: {reason}")
}

/// The step after a failed Connect to a runtime that does not answer, which Devices & Connections
/// starts or diagnoses.
pub const OPEN_DEVICES_STEP: &str = "Open Devices & Connections to start or diagnose this runtime.";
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
        "start" => STARTING,
        "resume" => "The program continues.",
        "stop" => STOPPING,
        "warmRestart" => "Warm restart queued.",
        "coldRestart" => "Cold restart queued.",
        _ => "Done.",
    }
}

/// A control request that the runtime refused, with its reason.
#[must_use]
pub fn refused(error: &str) -> String {
    format!("The runtime refused: {error}")
}

/// Why Debug is not available while the Simulator runs: its process is a debug session.
pub const SIMULATOR_DEBUGS: &str = "The Simulator runs under the debugger.";

/// Where a target on this computer runs, under its name (specification 25 §6.1 item 1).
pub const ON_THIS_COMPUTER: &str = "on this computer";

/// The second line of the project's own runtime: the resource its `status` reports, then where it
/// runs (specification 25 §6.1 item 1), such as `Line3 · on this computer`.
#[must_use]
pub fn resource_at(resource: &str, place: &str) -> String {
    format!("{resource} · {place}")
}

/// Where a chip on the serial port `port` runs, under its name.
#[must_use]
pub fn on_serial_port(port: &str) -> String {
    format!("on serial port {port}")
}

/// A Download or an Online Change of a runtime that did not report its platform.
pub const NO_PLATFORM: &str =
    "The runtime did not report its platform, so no program can be built for it.";
/// A Download or an Online Change without a project folder.
pub const NO_PROJECT: &str = "Open a truST project first.";
/// A Download or an Online Change without the tools that build the project.
pub const NO_RUNTIME: &str = "The trust-runtime executable is unavailable. Set \
     trust.runtime.executablePath, or reinstall the truST extension.";
/// A build whose report names no program for the target.
pub const BUILD_UNREPORTED: &str = "The build did not report a program for this target.";
/// A built program that another build replaced before the transfer read it.
pub const BUILD_REPLACED: &str = "Another build replaced the program meanwhile. Please try again.";
/// A Download whose runtime reports another installed program than the one it accepted.
pub const INSTALLED_ANOTHER: &str =
    "The runtime reports another installed program than the one it \
     accepted. Check the runtime before you start the program.";
/// A Download after which the runtime does not report the program stopped.
pub const NOT_STOPPED_AFTER_DOWNLOAD: &str =
    "The program was installed, but the runtime does not report it stopped.";
/// An Online Change that the runtime applied and holds in memory only: a Start after a Stop runs
/// the installed program (specification 34 §11.3).
pub const CHANGED_ONLINE: &str =
    "The changed program runs. After a Stop, Start runs the program from before the change.";

/// An Online Change that the runtime applied and installed.
pub const CHANGED_ONLINE_INSTALLED: &str = "The changed program runs, and stays after a restart.";

/// An Online Change that the runtime applied but whose program its store refused, for `reason`:
/// the change runs, and a Start after a Stop runs the program installed before it (specification
/// 34 §11.3).
#[must_use]
pub fn changed_online_not_installed(reason: &str) -> String {
    format!(
        "The changed program runs, but the runtime could not keep it: {reason}. After a Stop, Start \
         runs the program from before the change."
    )
}

/// A platform for which truST builds no program.
#[must_use]
pub fn unknown_platform(platform: &str) -> String {
    format!("truST builds no program for the platform {platform}.")
}

/// A build whose `trust-runtime` at `runtime` could not be started.
#[must_use]
pub fn build_not_started(runtime: &str, error: &str) -> String {
    format!(
        "The build could not start {runtime}: {error}. Check the setting \
         trust.runtime.executablePath."
    )
}

/// A build that failed, with its first error.
#[must_use]
pub fn build_failed(error: &str) -> String {
    if error.is_empty() {
        "The build failed.".to_owned()
    } else {
        format!("The build failed: {error}")
    }
}

/// A built program that could not be read.
#[must_use]
pub fn build_unreadable(path: &str, error: &str) -> String {
    format!("The built program {path} could not be read: {error}")
}

/// A Download or an Online Change, named by its control's label, that the link or the runtime
/// refused, with the runtime's own text.
#[must_use]
pub fn transfer_failed(action: &str, error: &str) -> String {
    format!("{action} failed: {error}")
}

/// A Download that the runtime accepted, whose result could not be read back.
#[must_use]
pub fn unverified(error: &str) -> String {
    format!("The runtime accepted the program, but it could not be checked: {error}")
}

/// A Download that the runtime installed.
pub const DOWNLOADED: &str = "Downloaded. Start runs it.";

/// After a transfer or a new device that the project could not write down, for the `reason`: the canvas does
/// not know then that the runtime has this project.
#[must_use]
pub fn not_remembered(reason: &str) -> String {
    format!("The project cannot remember this runtime, so its devices may not show there: {reason}")
}

/// After a Download to a runtime of an older truST, which knows nothing of the devices `names`.
#[must_use]
pub fn devices_not_taken(target: &str, names: &[String]) -> String {
    not_taken(target, &self::names(names))
}

/// After a Download to a runtime of an older truST, which knows nothing of the project's allowed addresses.
#[must_use]
pub fn addresses_not_taken(target: &str) -> String {
    not_taken(target, "the addresses that its program may reach")
}

fn not_taken(target: &str, what: &str) -> String {
    format!(
        "{} runs an older truST, which did not take {what}. Update truST there, then download again.",
        super::subject(target)
    )
}

/// After a Download to a chip, whose truST has no client for the devices `names` of the kind `client`.
#[must_use]
pub fn not_on_a_chip(client: &str, names: &[String]) -> String {
    let kind = match client {
        "s7" => "Siemens S7 PLC",
        "enip" => "Rockwell Logix PLC",
        "ads" => "Beckhoff TwinCAT PLC",
        _ => "OPC UA server",
    };
    format!(
        "This chip reaches no {kind}, so the program runs without {}.",
        self::names(names)
    )
}

/// A Download or an Online Change to the runtime `target` of an older truST, which runs no program that
/// this one builds.
#[must_use]
pub fn older_there(target: &str) -> String {
    format!(
        "{} runs an older truST, which cannot run a program of this version. Update truST there, then try \
         again.",
        super::subject(target)
    )
}

/// A program that needs the part `component` of a runtime, which the one that it goes to does not have, or
/// only in an `earlier` version.
#[must_use]
pub fn part_missing(component: &str, earlier: bool) -> String {
    let device = "Turn that device off, or choose another runtime.";
    let (has, lacks, helps) = match component {
        "gpio" => ("uses the pins of a board", "cannot reach any", device),
        "analog" => ("has analog inputs or outputs", "cannot reach any", device),
        "counter" => ("has counters", "cannot read any", device),
        "pwm" => ("has PWM outputs", "cannot drive any", device),
        "debug" => (
            "allows debugging",
            "was built without it",
            "Turn off Allow debugging in the settings of that runtime.",
        ),
        "traces" => (
            "keeps cycles for a fault",
            "was built without that",
            "Set Cycles kept for a fault to 0 in the settings of that runtime.",
        ),
        other => {
            return if earlier {
                format!(
                    "the program needs a newer {other} than the truST there has. Update truST there, then \
                     try again."
                )
            } else {
                format!(
                    "the program needs {other}, which the truST there does not have. Choose another runtime."
                )
            };
        }
    };
    if earlier {
        return format!(
            "this project {has}, for which the truST there is too old. Update truST there, then try again."
        );
    }
    format!("this project {has}, and the truST there {lacks}. {helps}")
}

/// An Online Change to a program that has the variables of these `devices` no more, or with another type.
#[must_use]
pub fn devices_unfit(devices: &[(String, Vec<String>)]) -> String {
    let named: Vec<String> = devices
        .iter()
        .map(|(device, variables)| format!("{device} ({})", self::names(variables)))
        .collect();
    let one = devices
        .iter()
        .map(|(_, variables)| variables.len())
        .sum::<usize>()
        == 1;
    let (what, it) = if one {
        ("this variable is gone or has", "it")
    } else {
        ("these variables are gone or have", "them")
    };
    format!(
        "the changed program does not fit {} any more: {what} another type. Correct {it}, or stop the \
         program and use Download, which brings the devices of the project along.",
        self::names(&named)
    )
}

/// A restart that started the program again.
pub const RESTARTED: &str = "Restarted with the saved settings.";
/// A restart whose program did not stop.
pub const RESTART_DID_NOT_STOP: &str =
    "The program has not stopped yet, so it was not started again. Start it once it is stopped.";
