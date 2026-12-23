//! The words on the canvas's cards, lines and chips (specification 25 §5.4 and §5.5).

use crate::view::types::Tone;

/// The protocol's short name on the chip of a line: one or two words that name the wire, not the
/// role, which the card at its end already says.
#[must_use]
pub fn chip(protocol: &str) -> String {
    match protocol {
        "opcua" | "opcua_client" => "OPC UA",
        "ads" | "ads_server" => "ADS",
        "s7" => "Siemens S7",
        "enip_msg" => "EtherNet/IP",
        "gpio" => "Pins",
        "analog" => "Analog",
        "simulated" => "Simulated",
        "loopback" => "Loopback",
        "tcp" | "tcp_server" => "TCP",
        "udp" => "UDP",
        "service" => "Service",
        _ => return super::connections::protocol_name(protocol),
    }
    .to_owned()
}

/// What a runtime offers with a server connection, by its full name.
#[must_use]
pub fn service(protocol: &str) -> String {
    match protocol {
        "web" => "Web and HMI",
        "openot" => "OpenOT",
        "tcp_server" => "TCP server",
        _ => return super::connections::protocol_name(protocol),
    }
    .to_owned()
}

/// The same on the runtime's own card, where three of them have to fit side by side.
#[must_use]
pub fn service_chip(protocol: &str) -> String {
    match protocol {
        "web" => "HMI",
        "opcua" => "OPC UA",
        "ads_server" => "ADS",
        "tcp_server" => "TCP",
        "realtime" | "realtime_t0" => "Realtime",
        "runtime_cloud" | "federation" => "Cloud",
        _ => return service(protocol),
    }
    .to_owned()
}

/// What the item is, under its name: a service by what it offers, a device by its protocol.
#[must_use]
pub fn what(protocol: &str) -> String {
    if crate::view::states::is_service(protocol) {
        service(protocol)
    } else {
        chip(protocol)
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
        "analog" => "Analog I/O",
        "pwm" => "PWM outputs",
        "counter" => "Counter inputs",
        "simulated" => "Simulated I/O",
        "loopback" => "Loopback I/O",
        "tcp" => "TCP connection",
        "tcp_server" => "TCP server",
        "udp" => "UDP socket",
        "plant" => super::plants::PLANT,
        _ => return None,
    })
}

/// The name of a card: the name the user gave. A name that the runtime made up from the protocol
/// and the address, which the line and the card's second row show already, is replaced by what
/// the device is.
#[must_use]
pub fn card_name(name: &str, protocol: &str, address: Option<&str>) -> String {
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
            || text.eq_ignore_ascii_case(&super::connections::protocol_name(protocol))
            || text.eq_ignore_ascii_case(plain)
    };
    let without_address = address
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .and_then(|address| name.strip_suffix(address))
        .unwrap_or(name);
    if made_up(without_address) {
        plain.to_owned()
    } else {
        name.to_owned()
    }
}

/// Another runtime of the mesh, of which only the address is known.
pub const MESH_PEER: &str = "truST runtime";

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
