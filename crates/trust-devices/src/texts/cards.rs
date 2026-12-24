//! The words on the canvas's cards, lines and chips (specification 25 §5.4 and §5.5).

use super::connections::protocol_name;
use crate::view::types::Tone;

/// The word on a line: the name of its kind. A line to a server of another runtime names the wire, because the
/// card at its end already says that it is a server.
#[must_use]
pub fn chip(protocol: &str) -> String {
    match protocol {
        "opcua" => "OPC UA".to_owned(),
        "ads_server" => "ADS".to_owned(),
        _ => protocol_name(protocol),
    }
}

/// What the item is, under its name: a device by its protocol, and what stands on the card of the
/// runtime by the words over it there.
#[must_use]
pub fn what(protocol: &str) -> String {
    use crate::view::states;
    if states::is_service(protocol) {
        super::graph::SECTION_SERVICES.to_owned()
    } else if states::is_built_in(protocol) {
        BUILT_IN.to_owned()
    } else {
        protocol_name(protocol)
    }
}

/// What a device is called while its user has given it no name.
#[must_use]
pub(crate) fn unnamed(protocol: &str) -> Option<&'static str> {
    Some(match protocol {
        "modbus_tcp" | "modbus" | "modbus_rtu" => "Modbus device",
        "mqtt" => "MQTT broker",
        "opcua_client" => "OPC UA server",
        "ads" => "TwinCAT PLC",
        "s7" => "Siemens PLC",
        "enip" | "enip_msg" => "EtherNet/IP device",
        "ethercat" => "EtherCAT bus",
        "can" => "CAN bus",
        "gpio" => "Pins",
        "analog" => "Analog",
        "pwm" => "PWM",
        "counter" => "Counter",
        "simulated" => "Simulated I/O",
        "loopback" => "Loopback I/O",
        "tcp" => "TCP connection",
        "tcp_server" => "TCP server",
        "udp" => "UDP socket",
        "plant" => super::plants::PLANT,
        _ => return None,
    })
}

/// What a runtime calls something that its user has not named, where that is not the name of its kind.
fn given_by_the_runtime(protocol: &str) -> Option<&'static str> {
    Some(match protocol {
        "ads" => "ADS client",
        "opcua_client" => "OPC UA client",
        "gpio" => "GPIO",
        "analog" => "Analog I/O",
        "pwm" => "PWM outputs",
        "counter" => "Counters",
        _ => return None,
    })
}

/// The name of a card: the name the user gave. A name that the runtime made up from the protocol
/// and the address, which the line and the card's second row show already, is replaced by what
/// the device is. What a runtime offers to others has only the name of what it is.
#[must_use]
pub fn card_name(name: &str, protocol: &str, address: Option<&str>) -> String {
    if crate::view::states::is_service(protocol) {
        return protocol_name(protocol);
    }
    let name = name.trim();
    let Some(plain) = unnamed(protocol) else {
        return name.to_owned();
    };
    let made_up = |text: &str| {
        let text = text.trim();
        text.is_empty()
            || text.eq_ignore_ascii_case(protocol)
            || text.eq_ignore_ascii_case(&protocol.replace('_', "-"))
            || text.eq_ignore_ascii_case(&protocol.replace('_', " "))
            || text.eq_ignore_ascii_case(&protocol_name(protocol))
            || text.eq_ignore_ascii_case(plain)
            || given_by_the_runtime(protocol).is_some_and(|name| text.eq_ignore_ascii_case(name))
    };
    let without_address = address
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .and_then(|address| name.strip_suffix(address))
        .unwrap_or(name);
    // The second of a kind that has no address has a number.
    let numbered = name
        .rsplit_once(' ')
        .filter(|(rest, number)| made_up(rest) && number.parse::<u8>().is_ok());
    if made_up(without_address) {
        plain.to_owned()
    } else if let Some((_, number)) = numbered {
        format!("{plain} {number}")
    } else {
        name.to_owned()
    }
}

/// What a device is called in a text about another one: a device without a name by what it is and where it
/// is, such as `Modbus device at 192.168.1.50:502`.
#[must_use]
pub fn named_elsewhere(name: &str, protocol: &str, address: Option<&str>) -> String {
    let called = card_name(name, protocol, address);
    let real =
        |address: &&str| !address.is_empty() && *address != super::connections::WITHOUT_HARDWARE;
    match address.map(str::trim).filter(real) {
        Some(address) if unnamed(protocol) == Some(called.as_str()) => {
            format!("{called} at {address}")
        }
        _ => called,
    }
}

/// The sentence under a card's state: only for a device that needs attention, and never a text
/// that repeats its `name`.
#[must_use]
pub fn note(tone: Tone, detail: Option<&str>, name: &str) -> Option<String> {
    let detail = super::story::sentence(detail?).filter(|detail| detail != name.trim())?;
    matches!(tone, Tone::Error | Tone::Warning).then_some(detail)
}

/// What several devices of one protocol say together; `state` is the word that all of them have.
#[must_use]
pub fn summary(devices: usize, connected: usize, problems: usize, state: Option<&str>) -> String {
    let problem = |count: usize| {
        if count == 1 {
            "1 problem".to_owned()
        } else {
            format!("{count} problems")
        }
    };
    match (connected, problems) {
        (0, 0) if state.is_some() => state.unwrap_or_default().to_owned(),
        (0, 0) if devices == 1 => "1 device".to_owned(),
        (0, 0) => format!("{devices} devices"),
        (_, 0) if connected == devices => format!("{connected} connected"),
        (_, 0) => format!("{connected} of {devices} connected"),
        (0, _) => format!("{devices} devices, {}", problem(problems)),
        _ => format!("{connected} connected, {}", problem(problems)),
    }
}

/// The labels of what an answer of the search matched.
pub const STATE: &str = "State";
/// An address that matched.
pub const ADDRESS: &str = "Address";
/// The computer that a runtime runs on.
pub const RUNS_ON: &str = "Runs on";
/// A protocol that matched.
pub const PROTOCOL: &str = "Protocol";
/// The reason for a state.
pub const REASON: &str = "Reason";
/// What a computer is in the answers.
pub const COMPUTER: &str = "Computer";

/// What matched, such as `Baud rate: 19200`.
#[must_use]
pub fn fact(label: &str, value: &str) -> String {
    format!("{label}: {value}")
}

/// Where a connection is, such as `Modbus TCP on Line controller`.
#[must_use]
pub fn at(protocol: &str, runtime: &str) -> String {
    format!("{protocol} on {}", super::spoken(runtime))
}

/// Beside the state of a device that several runtimes use.
pub const EACH_HAS_ITS_SETTINGS: &str =
    "Several runtimes use it. Each has its own settings for it.";

/// The same for a device that several connections of one runtime reach.
pub const EACH_CONNECTION_HAS_ITS_SETTINGS: &str =
    "Several connections lead to it. Each has its own settings.";

/// The heading of those connections.
pub const CONNECTIONS: &str = "Connections";
/// The heading of the runtimes that use a device.
pub const USED_BY: &str = "Used by";
/// The label of the runtime that a device hangs on.
pub const RUNTIME: &str = "Runtime";
/// What stands on the runtime's own card: the signals of the board that it runs on, and the ones that
/// it makes up itself.
pub const BUILT_IN: &str = "Built-in I/O";

/// One of several connections of one runtime to a device.
#[must_use]
pub fn numbered(runtime: &str, number: usize) -> String {
    if number > 1 {
        format!("{runtime} ({number})")
    } else {
        runtime.to_owned()
    }
}

/// The address of one of several devices behind one address, such as those of a gateway.
#[must_use]
pub fn unit_at(address: &str, unit: u64) -> String {
    format!("{address} · unit {unit}")
}
