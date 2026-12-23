//! The sentences of an item's panel (specification 25 §5.12): what its state means, what is
//! wrong, why, and what to check.

use std::time::Duration;

use trust_runtime_client::UnknownCertificate;

use crate::view::story::Trouble;
use crate::view::types::RuntimeIcon;

/// What the simulator is, while it is stopped.
pub const SIMULATOR: &str = "Runs your program on this computer. No hardware needed.";
/// The simulator while it runs another project of the workspace.
pub const SIMULATES_ANOTHER: &str = "It runs another project now. Start runs this one instead.";
/// A start that waits for the compiler.
pub const PREPARING_COMPILER: &str =
    "This happens once for each version of truST. Then your program starts.";
/// A runtime that nobody has connected yet.
pub const ANNOUNCED: &str = "It announces itself in the network. Add it to see what it runs.";
/// A runtime that only another runtime has reported.
pub const SEEN_BY_ANOTHER: &str = "Another runtime sees it in the network.";
/// A runtime whose address nobody has given.
pub const NO_ADDRESS: &str = "Nobody has given its address yet.";
/// A runtime that answers without the state of its program.
pub const STATE_NOT_REPORTED: &str = "It answers, and does not say what its program does.";
/// A paused program.
pub const PAUSED: &str = "The program is held. Its outputs keep their values.";
/// A program that waits for its start.
pub const READY: &str = "The program is loaded and waits for Start.";

/// A runtime that waits for its first program.
pub const NO_PROGRAM: &str =
    "It has no program yet. Download puts the program of this project on it.";

/// A runtime that asks for a token.
pub const TOKEN_MISSING: &str = "This runtime asks for its access token";
/// A runtime that refused the token.
pub const TOKEN_REJECTED: &str = "The saved access token does not fit this runtime";
/// Where the token is.
pub const TOKEN_WHERE: &str = "It is the auth_token under [runtime.control] in the runtime's own \
    runtime.toml, or under [device.control] in a chip's device.toml. VS Code keeps what you enter in \
    its secret storage.";
/// A runtime that did not answer in time.
pub const NO_ANSWER: &str = "It did not answer in time";
/// That it is asked again.
pub const ASKED_AGAIN: &str = "It is asked again by itself.";
/// A program that stopped on a fault.
pub const PROGRAM_FAULT: &str = "The program stopped on a fault";
/// The device that stopped the program, and why it failed.
#[must_use]
pub fn stopped_the_program(device: &str, why: Option<&str>) -> String {
    why.map_or_else(
        || format!("{device} failed. The program is set to stop when that happens."),
        |why| format!("{device} failed: {why}. The program is set to stop when that happens."),
    )
}
/// What to `check` about a device that stopped the program, and where that is chosen.
#[must_use]
pub fn and_stops_the_program(check: Option<&str>) -> String {
    const STOPS: &str = "The program stops when this device fails. On error, under Settings, \
        changes that.";
    check.map_or_else(|| STOPS.to_owned(), |check| format!("{check} {STOPS}"))
}
/// What to do without the fault's text.
pub const PROGRAM_FAULT_CHECK: &str = "Its log says which instruction failed.";
/// A runtime that did not start.
pub const NOT_STARTED: &str = "It did not start";
/// A runtime whose port another program holds.
#[must_use]
pub fn port_in_use(port: u16) -> String {
    format!("Port {port} is in use")
}
/// Who may hold it.
pub const PORT_IN_USE_BY: &str = "Another program on this computer uses it, perhaps a runtime of \
    another project. Stop that one, or give this one a free port.";
/// The button that gives the runtime a free port and starts it.
#[must_use]
pub fn use_port(port: u16) -> String {
    format!("Use port {port}")
}
/// The runtime has a free port.
#[must_use]
pub fn uses_port(runtime: &str, port: u16) -> String {
    format!("{runtime} uses port {port} now.")
}
/// Where its web page is, when that port changed too.
#[must_use]
pub fn web_page_at(port: u16) -> String {
    format!("Its web page is at http://127.0.0.1:{port}.")
}
/// The ports that another program held are free again.
pub const PORTS_ARE_FREE: &str = "Its ports are free again.";
/// A program that does not compile.
pub const PROGRAM_ERROR: &str = "Your program has an error";
/// Where the first error is, and what it says.
#[must_use]
pub fn error_at(file: &str, line: u32, error: &str) -> String {
    format!("{file}, line {line}: {error}")
}
/// What to do without a reason.
pub const NOT_STARTED_CHECK: &str = "Its log says why.";
/// The version is the one this tool has.
pub const UP_TO_DATE: &str = "Up to date";
/// A connection that the user turned off.
pub const TURNED_OFF: &str = "It stays in the project and is not used.";
/// A socket block whose `Enable` is FALSE.
pub const SWITCHED_OFF: &str = "The program has switched it off.";
/// A socket that a CODESYS program closed after it worked.
pub const CLOSED: &str = "The program has closed it.";
/// Settings that the runtime has not taken over.
pub const SAVED_NOT_USED: &str = "Saved, but not in use yet";
/// A device that the program reads nothing from and writes nothing to.
pub const NO_VARIABLES: &str = "No variable of your program uses it yet";
/// What to do about it.
pub const ADD_VARIABLES: &str = "The runtime contacts it once a variable has an address, such as \
    %IW0 to read or %QW0 to write. Test tries the connection now.";
/// A device of the runtime's own hardware without inputs and outputs.
pub const NO_CHANNELS: &str = "It has no inputs or outputs yet";
/// What to do about it.
pub const ADD_CHANNELS: &str = "Add them under Settings.";
/// A program that runs devices as they were before the last change.
pub const EARLIER_DEVICES: &str = "The program still uses the devices as they were";
/// A failure without a reason.
pub const NO_REASON: &str = "It does not work, and its runtime gives no reason";
/// The button that shows the device.
pub const SHOW: &str = "Show it";
/// The button that shows every device in trouble.
pub const SHOW_ALL: &str = "Show them";

/// What to check while nothing answers, and when something last did.
#[must_use]
pub fn unreachable_check(silent_for: Option<Duration>) -> String {
    let check = "Check that it is switched on, that its network cable or Wi-Fi works, and that \
         the address is right. It is asked again by itself.";
    silent_for.map_or_else(
        || check.to_owned(),
        |silent| {
            let ago = super::graph::duration(silent.as_secs());
            format!("It last answered {ago} ago. {check}")
        },
    )
}

/// A runtime whose certificate this computer does not trust: seen for the first time, or `changed`.
#[must_use]
pub fn unknown_certificate(changed: bool) -> &'static str {
    if changed {
        "This runtime shows another certificate than before"
    } else {
        "This computer has not met this runtime before"
    }
}

/// What to check before its certificate is trusted.
#[must_use]
pub fn certificate_check(certificate: UnknownCertificate) -> String {
    let shows = if certificate.changed {
        "It was set up again, or another computer answers at its address. It now shows"
    } else {
        "Its connection is encrypted, and it shows"
    };
    format!(
        "{shows} the certificate {}. Trust it if you expect a runtime at this address. No other \
         certificate is accepted from then on.",
        fingerprint(&certificate.sum())
    )
}

/// A certificate's sum in groups of four, which are easy to compare.
#[must_use]
pub fn fingerprint(sum: &str) -> String {
    let digits: Vec<char> = sum.to_uppercase().chars().collect();
    digits
        .chunks(4)
        .map(|group| group.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Nothing answers at an address.
#[must_use]
pub fn nothing_answers(address: Option<&str>) -> String {
    address.map_or_else(
        || "Nothing answers at its address".to_owned(),
        |address| format!("Nothing answers at {address}"),
    )
}

/// The longest cycle beside the last one.
#[must_use]
pub fn longest(time: &str) -> String {
    format!("Longest {time}")
}

/// The faults since the start.
#[must_use]
pub fn faults(count: u64) -> String {
    match count {
        0 => "No faults".to_owned(),
        1 => "1 fault".to_owned(),
        _ => format!("{count} faults"),
    }
}

/// What a role that may not do everything allows.
#[must_use]
pub fn limited_access(role: &str, write: bool) -> String {
    let rights = if write {
        "may write values, not force them"
    } else {
        "may only read values"
    };
    format!("{}: {rights}", super::graph::capitalized(role))
}

/// A tile whose value comes in a moment.
pub const NO_VALUE: &str = "–";

/// How a device of a stopped runtime gets connected.
#[must_use]
pub fn start_it(runtime: &str) -> String {
    format!("Start {} to connect it.", super::spoken(runtime))
}

/// Why a service stays off in the simulator, and what runs it.
pub const NOT_IN_THE_SIMULATOR: &str = "The Simulator does not run it. A runtime does: on this \
computer, on another one or on a device.";
/// The button that adds one here.
pub const ADD_A_RUNTIME: &str = "Add a runtime on this computer";

/// How saved settings come into use.
#[must_use]
pub fn restart_it(runtime: &str) -> String {
    format!("Restart {} to use it.", super::spoken(runtime))
}

/// What follows from settings that the runtime refuses, for the program that is `running` or not.
#[must_use]
pub fn would_not_start(runtime: &str, running: bool) -> String {
    let runtime = super::spoken(runtime);
    if running {
        format!("The running program keeps working, but {runtime} would not start again.")
    } else {
        let mut sentence = format!("{runtime} does not start until this is corrected.");
        if let Some(first) = sentence.get(..1).map(str::to_uppercase) {
            sentence.replace_range(..1, &first);
        }
        sentence
    }
}

/// Where a mistake is that belongs to no single device.
#[must_use]
pub fn mistake_in(file: &str, line: Option<usize>) -> String {
    line.map_or_else(
        || format!("{file} has a mistake"),
        |line| format!("{file} has a mistake in line {line}"),
    )
}

/// The button that opens a file of the project.
#[must_use]
pub fn open_file(file: &str) -> String {
    format!("Open {file}")
}

/// How the changed devices come into use.
#[must_use]
pub fn restart_for_them(runtime: &str) -> String {
    format!(
        "They were changed since it started. Restart {} to use them as they are now.",
        super::spoken(runtime)
    )
}

/// One device that needs attention.
#[must_use]
pub fn needs_attention(name: &str) -> String {
    format!("{name} needs attention")
}

/// Several devices that need attention.
#[must_use]
pub fn need_attention(count: usize) -> String {
    format!("{count} devices need attention")
}

/// The first names of several, and how many more.
#[must_use]
pub fn first_names(names: &[&str]) -> String {
    const SHOWN: usize = 3;
    let first = names[..names.len().min(SHOWN)].join(", ");
    match names.len().saturating_sub(SHOWN) {
        0 => first,
        more => format!("{first} and {more} more"),
    }
}

/// The reason that a runtime reported, without the words that repeat the state and without the
/// number that the operating system gives the error, as a sentence without its full stop.
#[must_use]
pub fn sentence(detail: &str) -> Option<String> {
    let rest = driver_step(detail).unwrap_or_else(|| reason_of(detail));
    let mut letters = rest.chars();
    let first = letters.next()?;
    let word = rest.split_whitespace().next().unwrap_or(rest);
    if word.contains(['/', ':', '.', '_']) {
        // An address or a name is written as it is.
        return Some(rest.to_owned());
    }
    Some(first.to_uppercase().chain(letters).collect())
}

/// The reason itself, without what only says who reports it.
#[must_use]
pub fn reason_of(detail: &str) -> &str {
    let mut rest = detail.trim();
    for prefix in [
        "Driver is degraded:",
        "Driver faulted:",
        "Runtime reported a fault:",
    ] {
        rest = rest.strip_prefix(prefix).unwrap_or(rest).trim();
    }
    let rest = rest.split(" (os error ").next().unwrap_or(rest);
    rest.trim_end_matches('.')
}

/// What a driver's own name for one of its steps means to the user: a request that got no answer in
/// time, or the first contact.
#[must_use]
pub fn driver_step(detail: &str) -> Option<&'static str> {
    let step = reason_of(detail).to_ascii_lowercase();
    Some(match step.as_str() {
        "modbus input refresh pending" | "modbus output handoff pending" => {
            "The device does not answer"
        }
        "mqtt output handoff pending" => "The broker does not take the messages in time",
        "modbus worker initializing" | "mqtt worker initializing" => "Connecting",
        "ethercat discovery pending" => "Looking for the terminals",
        _ => return None,
    })
}

/// What to check when a connection of `protocol` does not work.
#[must_use]
pub fn check(protocol: &str, address: Option<&str>) -> Option<String> {
    let at = address.map_or_else(
        || "its address is right".to_owned(),
        |address| format!("{address} is its address"),
    );
    Some(match protocol {
        "modbus_tcp" | "modbus" => {
            format!("Check that the device is on, that {at}, and that its unit ID is right.")
        }
        "modbus_rtu" => "Check the wiring, that both sides use the same speed and parity, and \
            the unit ID."
            .to_owned(),
        "mqtt" => format!(
            "Check that the broker runs, that {at}, and that it accepts this user and password."
        ),
        "opcua_client" => format!(
            "Check that the server runs, that {at}, and that it trusts this runtime's certificate."
        ),
        "ads" => "Check that the TwinCAT controller is on and has a route to this runtime. Choose \
            variables finds out which of the two it is, and creates the route."
            .to_owned(),
        "s7" => format!(
            "Check that the PLC is on, that {at}, and that its protection settings allow PUT/GET \
             access."
        ),
        "enip" | "enip_msg" => format!("Check that the device is on and that {at}."),
        "ethercat" => "Check the cable to the first device, the power of the terminals, and that \
            the right network adapter is chosen."
            .to_owned(),
        "can" => "Check that the interface is up, that every device uses the same bit rate, and \
            the resistor at both ends of the bus."
            .to_owned(),
        "gpio" | "analog" | "pwm" | "counter" => "Check that this computer has the chip that is \
            set, and that the runtime may use it."
            .to_owned(),
        "mesh" => "Check that the other runtime is on and uses the same mesh token.".to_owned(),
        _ => return None,
    })
}

/// What a runtime is and where it runs, under its name.
#[must_use]
pub fn runtime_kind(icon: RuntimeIcon, place: &str) -> String {
    let what = match icon {
        RuntimeIcon::Simulator => "Simulator",
        RuntimeIcon::Computer | RuntimeIcon::Chip => "truST runtime",
    };
    format!("{what} on {}", super::graph::spoken_computer(place))
}

/// A problem in one line, for the list and the hover card: what happened, and for a failure of the
/// program or its start the reason too.
#[must_use]
pub(crate) fn whole(title: &str, text: Option<&str>, trouble: Option<Trouble>) -> String {
    match (trouble, text) {
        (Some(Trouble::Faulted | Trouble::NotStarted), Some(text)) => format!("{title}: {text}"),
        _ => title.to_owned(),
    }
}

/// How many of a connection's signals are good.
#[must_use]
pub fn good_signals(good: usize, bad: usize) -> String {
    if bad == 0 {
        format!("{good} good")
    } else {
        format!("{good} of {} good", good.saturating_add(bad))
    }
}

/// What the runtime names to check after a failure.
#[must_use]
pub fn what_to_check(check: &str) -> String {
    format!("What to check: {}.", check.trim_end_matches('.'))
}

/// The button that adds the address or port to what the project allows.
pub const ALLOW_IT: &str = "Allow it";

/// The address or port `entry` that the project does not allow yet.
#[must_use]
pub fn not_allowed(list: &str, entry: &str) -> String {
    if list == "connect" {
        format!("{entry} is not allowed yet")
    } else {
        format!("Port {entry} is not open yet")
    }
}

/// Why, and where it is allowed when the project is not `here`.
#[must_use]
pub fn only_what_is_allowed(list: &str, here: bool) -> String {
    let rule = if list == "connect" {
        "A program reaches only the addresses that its project allows."
    } else {
        "A program opens only the ports that its project allows."
    };
    if here {
        rule.to_owned()
    } else {
        format!("{rule} Add it under [runtime.sockets] in the runtime.toml of its project.")
    }
}

/// The address or port was added to what the project allows.
pub const ALLOWED: &str = "Allowed.";

/// The running program uses it by itself.
#[must_use]
pub fn tries_again(runtime: &str) -> String {
    let mut sentence = format!("{} tries it again by itself.", super::spoken(runtime));
    if let Some(first) = sentence.get(..1).map(str::to_uppercase) {
        sentence.replace_range(..1, &first);
    }
    sentence
}

#[cfg(test)]
mod tests {
    use super::sentence;

    /// Specification 11 gives the drivers their names for their own steps, and specification 25 §5.12 the
    /// panel its plain words, whoever hands the step on. Catches `Modbus input refresh pending` on the
    /// card of a device whose cable was pulled.
    #[test]
    fn the_steps_of_a_driver_are_said_in_plain_words() {
        for (step, words) in [
            ("modbus input refresh pending", "The device does not answer"),
            (
                "modbus output handoff pending",
                "The device does not answer",
            ),
            ("modbus worker initializing", "Connecting"),
            (
                "mqtt output handoff pending",
                "The broker does not take the messages in time",
            ),
            ("mqtt worker initializing", "Connecting"),
            ("ethercat discovery pending", "Looking for the terminals"),
        ] {
            for reported in [
                step.to_owned(),
                format!("Driver is degraded: {step}"),
                format!("Driver faulted: {step}."),
            ] {
                assert_eq!(sentence(&reported).as_deref(), Some(words), "{reported}");
            }
        }
    }

    /// Any other reason keeps its words. Catches a reason that is lost with the prefix.
    #[test]
    fn a_reason_keeps_its_words() {
        for (reported, words) in [
            (
                "Driver faulted: the server closed the connection.",
                "The server closed the connection",
            ),
            (
                "Driver is degraded: connection refused (os error 111)",
                "Connection refused",
            ),
            (
                "10.0.0.5:502 does not answer",
                "10.0.0.5:502 does not answer",
            ),
        ] {
            assert_eq!(sentence(reported).as_deref(), Some(words));
        }
        assert_eq!(sentence("Driver faulted: "), None);
    }
}
