//! The sentences of an item's panel (specification 25 §5.12): what its state means, what is
//! wrong, why, and what to check.

pub use super::buttons::{
    ADD_RUNTIME as ADD_A_RUNTIME, ALLOW as ALLOW_IT, OPEN_FILE, SHOW, SHOW_ALL, USE_FREE_PORT,
};

use std::time::Duration;

use trust_runtime_client::UnknownCertificate;

use crate::view::story::Trouble;

/// What the simulator is (specification 25 §5.2), with a project that has real devices or without.
#[must_use]
pub const fn simulator(reaches_devices: bool) -> &'static str {
    if reaches_devices {
        "For trying out your program on this computer. It really reads the devices of the project and \
         writes to them, and ends when VS Code closes."
    } else {
        "For trying out your program on this computer. It needs no hardware, and ends when VS Code closes."
    }
}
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
/// A program that a debugger holds, which nothing but the debugger lets go on.
pub const HELD: &str =
    "A debugger holds the program, and its outputs keep their values. Continue in the \
                        debugger lets it go on.";
/// A program that waits for its start.
pub const READY: &str = "The program is loaded and waits for Start.";

/// A runtime that waits for its first program.
pub const NO_PROGRAM: &str =
    "It has no program yet. Download puts the program of this project on it.";

/// A runtime that asks for a token.
pub const TOKEN_MISSING: &str = "This runtime asks for its access token";
/// A runtime that refused the token.
pub const TOKEN_REJECTED: &str = "The saved access token does not fit this runtime";
/// What the token is and where it stands.
pub const TOKEN_WHERE: &str =
    "An access token is the password of a runtime. It stands on the device that the runtime runs on: \
    in runtime.toml, as auth_token. VS Code keeps it safe on this computer.";
/// The same for a chip, and what to do when it is lost.
pub const TOKEN_OF_A_CHIP: &str =
    "An access token is the password of a runtime. It stands on the chip, in its device.toml. VS Code \
    keeps it safe on this computer. When it is lost, connect the chip with a USB cable and install truST \
    again, with Forget what the chip has stored under More settings.";
/// The same for a chip on a USB cable of this computer.
pub const TOKEN_OF_A_CHIP_HERE: &str =
    "An access token is the password of a runtime. It stands on the chip, in its device.toml. VS Code \
    keeps it safe on this computer. When it is lost, install truST again. The chip then forgets what it has \
    stored, its token too.";
/// A runtime that did not answer in time.
pub const NO_ANSWER: &str = "It did not answer in time";
/// That it is asked again.
pub const ASKED_AGAIN: &str = "It is asked again by itself.";
/// A program that stopped on a fault.
pub const PROGRAM_FAULT: &str = "The program stopped on a fault";
/// The device that stopped the program, and why it failed: `Filling pump does not answer.` for one that
/// got lost, else the words of its problem.
#[must_use]
pub fn stopped_the_program(device: &str, why: Option<&str>) -> String {
    const STOPS: &str = "The program is set to stop when that happens.";
    match why {
        Some(why) => match super::loss::of_device(why, device) {
            Some(lost) => format!("{lost}. {STOPS}"),
            None => format!("{device} failed: {why}. {STOPS}"),
        },
        None => format!("{device} failed. {STOPS}"),
    }
}
/// What to `check` about a device that stopped the program, and that this can be chosen.
#[must_use]
pub fn and_stops_the_program(check: Option<&str>) -> String {
    const STOPS: &str = "The program stops when this device fails. Its settings can change that.";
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
pub const PORT_IN_USE_BY: &str =
    "Another program on this computer uses it, perhaps a runtime of another project. Stop that \
    one, or let this one take a free port.";
/// The port that a runtime takes from now on.
#[must_use]
pub fn uses_port(runtime: &str, port: u16) -> String {
    format!("{} uses port {port} now.", super::subject(runtime))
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
/// A device whose `Comm.Link` has `Enable` FALSE, and a socket block that has it.
pub const SWITCHED_OFF: &str = "The program has switched it off.";
/// A socket that a CODESYS program closed after it worked.
pub const CLOSED: &str = "The program has closed it.";
/// Settings that the runtime has not taken over.
pub const SAVED_NOT_USED: &str = "Saved, not in use yet";
/// A device that the program reads nothing from and writes nothing to.
pub const NO_VARIABLES: &str = "Your program does not use it yet";
/// What to do about it.
pub const ADD_VARIABLES: &str =
    "It is contacted as soon as a variable has one of its addresses: %IW0 to read, %QW0 to write. \
    Test tries the connection now.";
/// A device whose variables have names, and none of them is used yet.
pub const NONE_CHOSEN: &str = "No variables chosen yet";
/// What to do about it.
pub const CHOOSE_THEM: &str = "Choose the ones that your program uses.";
/// That nobody has to connect a lost device again.
pub const TRIES_AGAIN: &str = "truST tries again by itself.";
/// A device of the runtime's own hardware without inputs and outputs.
pub const NO_CHANNELS: &str = "It has no inputs or outputs yet";
/// What to do about it.
pub const ADD_CHANNELS: &str = "Add them under Settings.";
/// A program that runs devices as they were before the last change.
pub const EARLIER_DEVICES: &str = "Your changes are saved, not in use yet";
/// A failure without a reason.
pub const NO_REASON: &str = "It does not work, and it gives no reason";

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

/// What a device of the stopped `runtime` waits for.
#[must_use]
pub fn start_it(runtime: &str) -> String {
    format!(
        "{} is stopped. It connects when the runtime starts.",
        super::subject(runtime)
    )
}

/// The same for the built-in I/O of the stopped `runtime`, which connects to nothing.
#[must_use]
pub fn works_while_it_runs(runtime: &str) -> String {
    format!(
        "{} is stopped. Its inputs and outputs work while it runs.",
        super::subject(runtime)
    )
}

/// What is known of a device with which the program of `runtime` runs, when that runtime gives no picture of
/// itself.
#[must_use]
pub fn does_not_say(runtime: &str) -> String {
    format!(
        "{} runs with it, and does not say whether it answers.",
        super::subject(runtime)
    )
}

/// Why a service stays off in the simulator, and what runs it.
pub const NOT_IN_THE_SIMULATOR: &str =
    "The Simulator leaves it out. A truST runtime on a device or on this computer runs it.";

/// What follows from a setting that the runtime refuses.
#[must_use]
pub fn would_not_start(runtime: &str, running: bool) -> String {
    let runtime = super::subject(runtime);
    if running {
        format!("{runtime} runs on with the earlier settings. It cannot start again until this is corrected.")
    } else {
        format!("{runtime} cannot start until this is corrected.")
    }
}

/// Where a mistake is that belongs to no single device.
#[must_use]
pub fn mistake_in(file: &str, line: Option<usize>, missing: bool) -> String {
    match line {
        _ if missing => format!("{file} is missing"),
        Some(line) => format!("{file} has a mistake in line {line}"),
        None => format!("{file} has a mistake"),
    }
}

/// What puts the saved devices of `runtime` into use.
#[must_use]
pub fn restart_for_them(runtime: &str) -> String {
    format!("{} uses them after a restart.", super::subject(runtime))
}

/// One device that needs attention.
#[must_use]
pub fn needs_attention(name: &str) -> String {
    format!("{name} needs attention")
}

/// Several things that need attention.
#[must_use]
pub fn need_attention(count: usize) -> String {
    format!("{count} things need attention")
}

/// On the card of a runtime: the state of its connection `name` to another runtime, and how many `more` of
/// them need attention.
#[must_use]
pub fn partner_lost(name: &str, state: &str, more: usize) -> String {
    match more {
        0 => format!("{name}: {state}"),
        more => format!("{name}: {state}, and {more} more"),
    }
}

/// The first ones of several, each on a line with its reason, and how many more.
#[must_use]
pub fn each_with_reason(troubled: &[(String, Option<&str>)]) -> String {
    const SHOWN: usize = 4;
    // The line that would count one more has room for that one itself.
    let shown = if troubled.len() == SHOWN + 1 {
        SHOWN + 1
    } else {
        SHOWN
    };
    let mut lines: Vec<String> = troubled
        .iter()
        .take(shown)
        .map(|(name, reason)| match reason {
            Some(reason) => format!("{name}: {reason}"),
            None => name.clone(),
        })
        .collect();
    let more = troubled.len().saturating_sub(shown);
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    lines.join("\n")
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
    let could_not_start = (rest.strip_prefix("control error '"))
        .and_then(|rest| rest.strip_suffix('\''))
        .and_then(|rest| rest.strip_prefix("no installed program:"));
    let rest = could_not_start.unwrap_or(rest).trim();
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

/// The terminal that dropped out of an `EtherCAT` bus, as its driver names it in `detail` (`EL1008@1 does not
/// answer`): what happened, and what to do. A terminal that comes back has to be set up again, which the
/// next start does.
#[must_use]
pub fn terminal_left(detail: &str) -> Option<(String, String)> {
    let (before, after) = detail.rsplit_once('@')?;
    let name = before.rsplit(['\'', ':']).next()?.trim();
    let (place, what) = after.split_once(' ')?;
    let place: u16 = place.parse().ok()?;
    let happened = if what.starts_with("does not answer") {
        "does not answer"
    } else if what.starts_with("is in the state") {
        "exchanges no values any more"
    } else {
        return None;
    };
    let check = format!(
        "It is at place {place} of the bus. Check that it has power and that it sits firmly beside the \
         one before it. Then restart the runtime."
    );
    (!name.is_empty()).then(|| (format!("{name} {happened}"), check))
}

/// An `EtherCAT` bus whose driver found other terminals than the ones of the project, which are `expected`
/// (`ethercat discovered [EK1100@0, EL1008@1] …; config expects …`): what is wrong, and what to do.
#[must_use]
pub fn other_terminals(detail: &str, expected: &[&str]) -> Option<(String, String)> {
    let (found, _) = detail.split_once("; config expects ")?;
    let (_, listed) = found.split_once("discovered [")?;
    let (listed, _) = listed.split_once(']')?;
    let there: Vec<&str> = listed
        .split(", ")
        .filter_map(|terminal| Some(terminal.rsplit_once('@')?.0))
        .collect();
    let mut told = if there.is_empty() {
        "The bus has no terminals".to_owned()
    } else {
        format!("The bus has {}", super::listed(&there))
    };
    if !expected.is_empty() {
        told.push_str(", and the project expects ");
        told.push_str(&super::listed(expected));
    }
    let title = "The terminals are not the ones of the project".to_owned();
    let check = format!(
        "{told}. Correct them in Settings, or connect the ones of the project. Then restart the runtime."
    );
    Some((title, check))
}

/// Where to go on with a problem that a device itself reports.
pub const ASK_ITS_MANUAL: &str = "The device reports this itself. Its manual says what to do.";

/// Whether `detail`, what a runtime says about a device of `protocol`, is the device's own answer: a
/// Modbus device names what it refuses by an exception.
#[must_use]
pub fn reported_by_the_device(protocol: &str, detail: &str) -> bool {
    matches!(protocol, "modbus_tcp" | "modbus" | "modbus_rtu") && detail.contains(", exception ")
}

/// What a server of the runtime, or its mesh, that could not start says (specification 25 §5.8): that it
/// does not run, and then why with what helps. `None` when `detail` does not say so.
#[must_use]
pub fn does_not_run(detail: &str) -> Option<(String, String)> {
    const DOES_NOT_RUN: &str = " does not run";
    let (what, why) = detail.trim().split_once(DOES_NOT_RUN)?;
    let why = why.trim_matches([':', '.', ' ']);
    let helps = if why.to_ascii_lowercase().contains("in use") {
        "Another program uses its port. Choose another one in Settings, then restart the runtime."
            .to_owned()
    } else {
        let settings = "Check its settings, then restart the runtime.";
        sentence(why).map_or_else(|| settings.to_owned(), |why| format!("{why}. {settings}"))
    };
    Some((format!("{what}{DOES_NOT_RUN}"), helps))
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
        "mesh" => "Check that the other runtime is on and uses the same shared secret.".to_owned(),
        _ => return None,
    })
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

/// How many of a connection's variables have a good value: a device's are received, and those of the
/// runtime's own server are published.
#[must_use]
pub fn good_signals(good: usize, bad: usize, own_server: bool) -> String {
    let done = if own_server { "published" } else { "received" };
    format!("{good} of {} {done}", good.saturating_add(bad))
}

/// What the runtime names to check after a failure.
#[must_use]
pub fn what_to_check(check: &str) -> String {
    format!("What to check: {}.", check.trim_end_matches('.'))
}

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
    format!(
        "{} connects by itself with its next try.",
        super::subject(runtime)
    )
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
            (
                "Runtime reported a fault: control error 'no installed program: the installed application uses the \
                 loopback driver, which the C6 does not carry out'",
                "The installed application uses the loopback driver, which the C6 does not carry out",
            ),
            (
                "control error 'the scan did not end'",
                "Control error 'the scan did not end'",
            ),
        ] {
            assert_eq!(sentence(reported).as_deref(), Some(words));
        }
        assert_eq!(sentence("Driver faulted: "), None);
    }
}
