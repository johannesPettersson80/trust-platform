//! The texts of the connections and their inspectors (specification 25 §5.4, §5.5, §5.8 and
//! §5.13): protocol names, role words, the summaries of a connection's settings, the server and
//! ADS client views, the connector and live rows, and the actions with their reasons.

use trust_runtime::io::{ethercat_module_kind, EthercatModuleKind};

pub use super::buttons::{
    REMOVE_FROM_PROJECT as REMOVE_CONNECTION, SETTINGS, TEST, TEST as DIAGNOSE, TURN_OFF,
    TURN_OFF_ALL, TURN_ON, TURN_ON_ALL,
};

/// What a fieldbus is that the runtime makes up.
pub const MADE_UP: &str =
    "Simulated, not real hardware. The runtime answers for the terminals itself.";
/// Its network port, as the form offers it.
pub const WITHOUT_HARDWARE: &str = "Without hardware";

/// What the panel of such a bus says beside its state: first that it is none, then what it waits for.
#[must_use]
pub fn made_up(waits: Option<&str>) -> String {
    waits.map_or_else(
        || MADE_UP.to_owned(),
        |waits| format!("{}. {waits}", super::found::SIMULATED),
    )
}

use std::path::Path;

use trust_runtime::runtime_core::sockets::history::bytes;

/// Somebody changed the project while a question or a menu stood open; the runtime says it the same
/// way.
pub const CHANGED_SINCE: &str = "It changed since you opened it. Open it again.";

/// The one name of a kind of connection, such as `Modbus TCP`: on its line, its card, its small button, in
/// the list and in the filter (specification 25 §5.5). A kind without one reads with spaces for its
/// underscores.
#[must_use]
pub fn protocol_name(protocol: &str) -> String {
    let name = match protocol {
        "modbus_tcp" | "modbus-tcp" => "Modbus TCP",
        "modbus_rtu" => "Modbus RTU",
        "modbus" => "Modbus",
        "ethercat" => "EtherCAT",
        "enip" | "enip_msg" => "EtherNet/IP",
        "s7" => "Siemens S7",
        "opcua" => "OPC UA server",
        "opcua_client" => "OPC UA",
        "ads" => "ADS",
        "ads_server" => "ADS server",
        "mqtt" => "MQTT",
        "mesh" => "truST mesh",
        "zenoh" => "Zenoh",
        "openot" => "OpenOT",
        "discovery" => "Discovery",
        "realtime" | "realtime_t0" => "Realtime",
        "runtime_cloud" | "federation" => "Runtime cloud",
        "gpio" => "Pins",
        "analog" => "Analog",
        "can" => "CAN",
        "counter" => "Counter",
        "pwm" => "PWM",
        "simulated" => "Simulated I/O",
        "loopback" => "Loopback I/O",
        "web" => "Web and HMI",
        "service" => "Service",
        "tcp" => "TCP",
        "tcp_server" => "TCP server",
        "udp" => "UDP",
        "plant" => super::plants::PLANT,
        _ => return protocol.replace('_', " "),
    };
    name.to_owned()
}

/// Why an OPC UA server keeps the program out: it does not know truST yet.
pub const TRUST_REFUSED: &str = "The server does not accept truST yet";
/// What lets truST in, a step on the server.
pub const LET_TRUST_IN: &str = "Accept truST's certificate in the server's settings. Most servers \
    list it under rejected certificates, some want it as a file.";
/// Why truST stays away from an OPC UA server: it shows a certificate that nobody trusted.
pub const SERVER_NOT_TRUSTED: &str = "The server is not trusted yet";
/// What accepts the server's certificate.
pub const TRUST_THE_SERVER: &str =
    "Choose variables shows its certificate, and Trust this server accepts it.";
/// The server refuses the user name or the password of the settings.
pub const LOGIN_NOT_TAKEN: &str = "The server does not take the login";
/// What to do about it.
pub const CHECK_THE_LOGIN: &str = "Check the user name and the password in the settings.";
/// The server offers another security than the settings ask for.
pub const SECURITY_NOT_OFFERED: &str = "The server does not offer this security";

// ---- role words (specification 25 §5.13) ----

/// An ADS server that is on and names no client, so that it answers nobody.
pub const NOBODY_MAY_CONNECT: &str = "Nobody may connect yet";
/// What lets clients in.
pub const NAME_A_CLIENT: &str =
    "It answers only the clients that its settings name. Add one there.";
/// What finds the clients among its settings.
pub const FIND_CLIENTS: &str = "clients";

// ---- the inspector (specification 25 §5.4 and §5.13) ----

/// The row of the library through which a CODESYS program opened the socket.
pub const ROW_LIBRARY: &str = "Library";
/// The row of the clients that a server serves.
pub const ROW_CLIENTS: &str = "Clients";
/// The name by which a `Comm.Link` block of the program finds the link.
pub const ROW_LINK: &str = "Name for Comm.Link";
/// How much came in.
pub const ROW_RECEIVED: &str = "Received";
/// How much went out.
pub const ROW_SENT: &str = "Sent";
/// What the runtime says about a failure, word for word, for whoever looks it up.
pub const ROW_LAST_ERROR: &str = "Error message";
/// How many attempts to connect failed.
pub const ROW_FAILURES: &str = "Failed attempts";
/// How many datagrams a UDP socket could not keep.
pub const ROW_DROPPED: &str = "Dropped messages";
/// When bytes came in last.
pub const ROW_LAST_IN: &str = "Last received";
/// When bytes went out last.
pub const ROW_LAST_OUT: &str = "Last sent";

/// The row of a Rust service's last heartbeat.
pub const ROW_HEARTBEAT: &str = "Last heartbeat";

/// The row of the last time something was seen.
pub const ROW_LAST_SEEN: &str = "Last seen";
/// The row of a response time.
pub const ROW_RESPONSE_TIME: &str = "Response time";
/// The row of a single live value.
pub const ROW_VALUE: &str = "Value";
/// The heading of the live rows.
pub const SECTION_LIVE_VALUES: &str = "Live values";

// ---- the summary of the settings (specification 25 §5.2 and §5.4) ----

/// An empty list.
pub const NONE: &str = "None";
/// A secret that is set; its value is never shown.
pub const SECRET_SET: &str = "Set";
/// A secret that is not set.
pub const SECRET_NOT_SET: &str = "Not set";
/// A switch that is on.
pub const ON: &str = "On";
/// A switch that is off.
pub const OFF: &str = "Off";
/// A point without a name.
pub const UNNAMED: &str = "(unnamed)";
/// The noun of an entry of a list of connections without a name.
pub const CONNECTION_NOUN: &str = "connection";
/// The noun of an `EtherCAT` terminal without a model.
pub const TERMINAL_NOUN: &str = "terminal";
/// The noun of an ADS server's allowed client without an AMS Net ID.
pub const CLIENT_NOUN: &str = "client";

/// An entry of a list by its place, such as `connection 2`.
#[must_use]
pub fn numbered(noun: &str, number: usize) -> String {
    format!("{noun} {number}")
}

/// A count with its noun, such as `1 channel` or `2 channels`.
#[must_use]
pub fn counted(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// An `EtherCAT` terminal: what it is, its place on the bus, and its channels where the file has them.
#[must_use]
pub fn terminal(model: &str, place: &str, channels: Option<usize>) -> String {
    let channels = terminal_channels(model, channels).map(|channels| format!(" · {channels}"));
    format!("{model} · place {place}{}", channels.unwrap_or_default())
}

/// Where a terminal is on its bus: what the list has in place of an address.
#[must_use]
pub fn at_place(place: u16) -> String {
    format!("Place {place}")
}

/// How many inputs or outputs a terminal has; nothing for a coupler, which has none.
#[must_use]
pub fn terminal_channels(model: &str, channels: Option<usize>) -> Option<String> {
    let is_coupler = ethercat_module_kind(model) == Some(EthercatModuleKind::Coupler);
    channels
        .filter(|_| !is_coupler)
        .map(|channels| counted(channels, "channel"))
}

/// The pin of a board with the number `number`.
#[must_use]
pub fn pin(number: &str) -> String {
    format!("pin {number}")
}

/// How many of `all` channels of an `EtherCAT` bus the program gets.
#[must_use]
pub fn channels(chosen: usize, all: usize) -> String {
    if chosen == 0 {
        NONE.to_owned()
    } else if chosen == all {
        format!("All {all}")
    } else {
        format!("{chosen} of {all}")
    }
}

/// What a Modbus device reads and writes that names no values: every input, every output.
pub const EVERYTHING: [&str; 2] = ["All inputs of the program", "All outputs of the program"];
/// A direction in which a Modbus device exchanges no value.
pub const NOTHING: &str = "Nothing";

/// The values of a Modbus device, one in a line: what the program calls it, and what it is on the device.
#[must_use]
pub fn values<'a>(values: impl ExactSizeIterator<Item = (&'a str, &'a str)>) -> String {
    one_in_a_line(values.map(|(called, register)| format!("{called}: {register}")))
}

/// The first of `entries`, one in a line, and how many more there are.
#[must_use]
pub fn one_in_a_line(entries: impl ExactSizeIterator<Item = String>) -> String {
    const SHOWN: usize = 12;
    let more = entries.len().saturating_sub(SHOWN);
    let mut lines: Vec<String> = entries.take(SHOWN).collect();
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    lines.join("\n")
}

/// The row of the inputs that another device fills too.
pub const ROW_SAME_INPUTS: &str = "Same inputs";

/// That `others` fill some of a device's inputs too, and whose values the program gets there; `None` is the
/// device itself.
#[must_use]
pub fn same_inputs(others: &[&str], wins: &[Option<&str>]) -> String {
    let fill = if others.len() == 1 { "fills" } else { "fill" };
    let wins: Vec<&str> = wins
        .iter()
        .map(|wins| wins.unwrap_or("this device"))
        .collect();
    format!(
        "{} {fill} some of these inputs too. There the program gets the values of {}.",
        super::listed(others),
        super::listed(&wins)
    )
}

/// The question before the program gets new inputs or outputs (`gains`) while `devices` exchange every one of
/// them, each with whether it exchanges every input and every output; `None` when no device does.
#[must_use]
pub fn goes_to_others_too(devices: &[(String, [bool; 2])], gains: [bool; 2]) -> Option<String> {
    let gets = |whole: &[bool; 2], way: usize| whole[way] && gains[way];
    let names = |which: &dyn Fn(&[bool; 2]) -> bool| -> Vec<&str> {
        let devices = devices.iter().filter(|(_, whole)| which(whole));
        devices.map(|(name, _)| name.as_str()).collect()
    };
    // Who is written to counts more than who is only read, and stands once.
    let written = names(&|whole| gets(whole, 1));
    let read = names(&|whole| gets(whole, 0) && !gets(whole, 1));
    let both = devices
        .iter()
        .filter(|(_, whole)| gets(whole, 1))
        .all(|(_, whole)| gets(whole, 0));
    let mut text = Vec::new();
    if !written.is_empty() {
        let what = if both {
            "inputs and outputs"
        } else {
            "outputs"
        };
        let (exchange, goes_to, writes) = match written.len() {
            1 => ("exchanges", "it", "it"),
            _ => ("exchange", "them", "they"),
        };
        text.push(format!(
            "{} {exchange} all {what} of the program, so the new values go to {goes_to} too. That can write to \
             registers that {writes} did not write to before.",
            super::listed(&written)
        ));
    }
    if !read.is_empty() {
        let (reads, they_are, they_have) = match read.len() {
            1 => ("reads", "it is", "it does not have"),
            _ => ("read", "they are", "they do not have"),
        };
        text.push(format!(
            "{} {reads} all inputs of the program, so {they_are} read for the new values too. That can ask for \
             registers that {they_have}.",
            super::listed(&read)
        ));
    }
    (!text.is_empty()).then(|| text.join(" "))
}

/// The input frames that a bus without hardware gives.
#[must_use]
pub fn mock_frames(count: usize) -> String {
    counted(count, "test frame")
}

/// What a server publishes whose pattern matches every global variable.
pub const EVERY_GLOBAL: &str = "Every global variable";

/// The entries of a list, as far as a row has room for them.
#[must_use]
pub fn listed(entries: &[String]) -> String {
    const SHOWN: usize = 6;
    if entries.is_empty() {
        return NONE.to_owned();
    }
    let shown = entries[..entries.len().min(SHOWN)].join(", ");
    match entries.len().saturating_sub(SHOWN) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// An entry that turns one name into another.
#[must_use]
pub fn becomes(from: &str, to: &str) -> String {
    format!("{from} → {to}")
}

/// What an OPC UA server that names none publishes, at most `max_nodes` variables where the limit is
/// known.
#[must_use]
pub fn every_variable(max_nodes: &str) -> String {
    if max_nodes.trim().is_empty() {
        "Every variable".to_owned()
    } else {
        format!("Every variable, at most {}", max_nodes.trim())
    }
}

/// A Modbus register of a point.
#[must_use]
pub fn register(register: &str) -> String {
    format!("register {register}")
}

/// An index of a point.
#[must_use]
pub fn index(index: &str) -> String {
    format!("index {index}")
}

/// An allowed client of the ADS server that is pinned to a source address.
#[must_use]
pub fn client_from(net_id: &str, source: &str) -> String {
    format!("{net_id} (from {source})")
}

/// An allowed client of the ADS server that is not pinned to a source address.
#[must_use]
pub fn unpinned_client(net_id: &str) -> String {
    format!("{net_id} (unpinned lab client)")
}

// ---- servers (specification 25 §5.8) ----

/// The row of where a server listens.
pub const ROW_SERVER_ENDPOINT: &str = "Address";

/// Where a server is reached that listens in every network of its computer.
#[must_use]
pub fn every_address(port: &str, path: &str) -> String {
    let path = path.trim_end_matches('/');
    if path.is_empty() {
        format!("Every address of its computer, port {port}")
    } else {
        format!("Every address of its computer, port {port}, path {path}")
    }
}

/// An AMS Net ID.
#[must_use]
pub fn ams_net_id(net_id: &str) -> String {
    format!("AMS Net ID {net_id}")
}

/// An ADS port.
#[must_use]
pub fn ads_port(port: &str) -> String {
    format!("ADS port {port}")
}

/// The clients connected to a server.
#[must_use]
pub fn clients_connected(count: u64) -> String {
    if count == 1 {
        "1 client connected".to_owned()
    } else {
        format!("{count} clients connected")
    }
}

// ---- a device whose variables the program reads (specification 25 §5.13) ----

pub const ROW_VARIABLES: &str = "Variables";
/// A variable of a device that the program has lost.
pub const NO_VALUE: &str = "No value";
#[must_use]
pub fn variables(count: usize) -> String {
    counted(count, "variable")
}
pub const MORE: &str = "More";
pub const ROW_SECURITY: &str = "Security";
pub const ENCRYPTED: &str = "Encrypted";
pub const SIGNED: &str = "Signed, not encrypted";
pub const NOT_ENCRYPTED: &str = "Not encrypted";
pub const ROW_LOGIN: &str = "Login";
pub const NO_LOGIN: &str = "None";
/// It signs in with the user name and the password that the project keeps.
pub const WITH_LOGIN: &str = "User name and password";
pub const ROW_ADS_PORT: &str = "Port";
/// The row of an ADS device's AMS Net ID.
pub const ROW_AMS_NET_ID: &str = "AMS Net ID";
/// The row of a PLC's slot in its rack or chassis.
pub const ROW_SLOT: &str = "Slot";
/// The row of the TSAPs that a PLC is reached with instead of its rack and slot.
pub const ROW_TSAPS: &str = "TSAPs";
/// The row of how often the variables of a PLC are read.
pub const ROW_READS_EVERY: &str = "Reads every";

// ---- actions and their reasons ----

/// Test of a connection whose runtime does not answer.
pub const TEST_NEEDS_RUNTIME: &str =
    "The runtime tests it from where it runs, and it does not answer now.";
/// Why the connection of a socket block cannot be tested or read now.
pub const LINK_NEEDS_RUNTIME: &str = "Start the runtime first: its program opens this connection.";
/// The connection went off the canvas while its panel was open.
pub const CONNECTION_NOT_SHOWN: &str = "This connection is not on the canvas any more.";
/// A capture without a place.
pub const CAPTURE_NEEDS_A_FILE: &str = "Choose where to save the traffic.";

/// Where a capture was saved.
#[must_use]
pub fn capture_saved(file: &Path, length: usize) -> String {
    let size = bytes(u64::try_from(length).unwrap_or(u64::MAX));
    format!("Saved {size} to {}. Wireshark opens it.", file.display())
}

/// Why a capture was not saved.
#[must_use]
pub fn capture_not_written(file: &Path, reason: &str) -> String {
    format!("{} could not be written: {reason}", file.display())
}

/// The question before every device of a client is turned off: `protocol`, such as `Siemens S7`, of
/// `runtime`, with the `names` of the devices.
#[must_use]
pub fn turns_off_all(protocol: &str, runtime: &str, names: &[&str]) -> String {
    let which = of_client(protocol, runtime, names);
    format!("This turns off {which}. Their settings stay.")
}

/// The question before every device of a client is turned on.
#[must_use]
pub fn turns_on_all(protocol: &str, runtime: &str, names: &[&str]) -> String {
    format!("This turns on {}.", of_client(protocol, runtime, names))
}

fn of_client(protocol: &str, runtime: &str, names: &[&str]) -> String {
    let (runtime, names) = (super::spoken(runtime), super::listed(names));
    format!("all {protocol} devices of {runtime}: {names}")
}

/// What an OPC UA server of truST gives out while nothing is chosen.
pub const NOTHING_CHOSEN: &str =
    "Nothing is chosen, so whoever may connect reads every variable of the program.";

/// The question before a connection is removed.
#[must_use]
pub fn confirm_remove(name: &str) -> String {
    format!("Remove {name} from the project? Its settings are deleted from the project's files.")
}
