//! The texts of the connections and their inspectors (specification 25 §5.4, §5.5, §5.8 and
//! §5.13): protocol names, role words, the summaries of a connection's settings, the server and
//! ADS client views, the connector and live rows, and the actions with their reasons.

use std::path::Path;

use trust_runtime::runtime_core::sockets::history::bytes;

/// Somebody changed the project while a question or a menu stood open; the runtime says it the same
/// way.
pub const CHANGED_SINCE: &str = "This connection changed since it was shown; open it again.";

/// The product name of a protocol, such as `Modbus TCP` or `ADS client`; a protocol without one
/// reads with spaces for its underscores (specification 25 §5.7 and §5.9).
#[must_use]
pub fn protocol_name(protocol: &str) -> String {
    let name = match protocol {
        "modbus_tcp" | "modbus-tcp" => "Modbus TCP",
        "modbus_rtu" => "Modbus RTU",
        "modbus" => "Modbus",
        "ethercat" => "EtherCAT",
        "enip" => "EtherNet/IP",
        "enip_msg" => "EtherNet/IP message",
        "s7" => "Siemens S7",
        "opcua" => "OPC UA server",
        "opcua_client" => "OPC UA client",
        "ads" => "ADS client",
        "ads_server" => "ADS server",
        "mqtt" => "MQTT",
        "mesh" => "Mesh",
        "zenoh" => "Zenoh",
        "openot" => "OpenOT",
        "discovery" => "Discovery",
        "realtime" | "realtime_t0" => "Realtime",
        "runtime_cloud" | "federation" => "Runtime cloud",
        "gpio" => "GPIO",
        "analog" => "Analog I/O",
        "can" => "CAN",
        "counter" => "Counter",
        "pwm" => "PWM",
        "simulated" => "Simulated I/O",
        "loopback" => "Loopback I/O",
        "web" => "Web",
        "service" => "Rust service",
        "tcp" => "TCP client",
        "tcp_server" => "TCP server",
        "udp" => "UDP socket",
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

// ---- role words (specification 25 §5.13) ----

/// The mark and role word of a draft connection.
pub const DRAFT: &str = "DRAFT";
/// The role word of a client.
pub const ROLE_CLIENT: &str = "CLIENT";
/// An ADS server that is on and names no client, so that it answers nobody.
pub const NOBODY_MAY_CONNECT: &str = "Nobody may connect yet";
/// What lets clients in.
pub const NAME_A_CLIENT: &str =
    "It answers only the clients that its settings name. Add one there.";
/// What finds the clients among its settings.
pub const FIND_CLIENTS: &str = "clients";

/// The role word of a server.
pub const ROLE_SERVER: &str = "SERVER";
/// The role word of a fieldbus master.
pub const ROLE_MASTER: &str = "MASTER";
/// The role word of MQTT.
pub const ROLE_PUB_SUB: &str = "PUB/SUB";
/// The role word of a mesh peer.
pub const ROLE_PEER: &str = "PEER";
/// The role word of runtime discovery.
pub const ROLE_ADVERTISE: &str = "ADVERTISE";
/// The role word of the realtime exchange.
pub const ROLE_SAME_HOST: &str = "SAME-HOST";
/// The role word of a federation policy.
pub const ROLE_POLICY: &str = "POLICY";
/// The role word of local I/O.
pub const ROLE_IO: &str = "I/O";
/// The role word of a simulated plant.
#[must_use]
pub fn role_simulation() -> String {
    super::plants::GROUP.to_uppercase()
}

// ---- the inspector (specification 25 §5.4 and §5.13) ----

/// The row of a connection's protocol.
pub const ROW_PROTOCOL: &str = "Protocol";
/// The row of a connection's role.
pub const ROW_ROLE: &str = "Role";
/// The row of the library through which a CODESYS program opened the socket.
pub const ROW_LIBRARY: &str = "Library";
/// The row of the clients that a server serves.
pub const ROW_CLIENTS: &str = "Clients";
/// The row of a socket block's link name, which a `Comm.Link` block takes.
pub const ROW_LINK: &str = "Link";
/// The row of a socket block's latest error, its `LastError`.
pub const ROW_LAST_ERROR: &str = "Last error";
/// The row of the cause of a socket block's latest error, its name in `Comm.SocketError`.
pub const ROW_CAUSE: &str = "Cause";
/// The row of what to check for a socket block's latest error (specification 49 §7).
pub const ROW_CHECK: &str = "What to check";
/// The row of the connections a socket block's link counted (specification 49 §8 item 7).
pub const ROW_CONNECTIONS: &str = "Connections";
/// The row of the failures a socket block's link counted.
pub const ROW_FAILURES: &str = "Failures";
/// The row of the bytes a socket block's connections carried each way.
pub const ROW_BYTES: &str = "Bytes";
/// The row of the datagrams a UDP socket dropped (specification 49 §6 item 2).
pub const ROW_DROPPED: &str = "Dropped";
/// The row of when bytes last went in on a socket block's connections.
pub const ROW_LAST_IN: &str = "Last in";
/// The row of when bytes last went out.
pub const ROW_LAST_OUT: &str = "Last out";

/// The bytes a socket block's connections carried each way, each already in words, as the link's
/// `Detail` gives them (specification 49 §9): `1.2 MB in, 380 kB out`.
#[must_use]
pub fn carried(bytes_in: &str, bytes_out: &str) -> String {
    format!("{bytes_in} in, {bytes_out} out")
}
/// The connector row of the connection's lifecycle (specification 25 §5.5).
pub const ROW_CONNECTION: &str = "Connection";
/// The connector row of the connection's health.
pub const ROW_HEALTH: &str = "Health";
/// The connector row of the discovery confidence, and the server row of its client evidence.
pub const ROW_VERIFICATION: &str = "Verification";
/// The connector row of the point counts.
pub const ROW_SIGNALS: &str = "Signals";
/// The row of the last time something was seen.
pub const ROW_LAST_SEEN: &str = "Last seen";
/// The row of a response time.
pub const ROW_RESPONSE_TIME: &str = "Response time";
/// The row of a single live value.
pub const ROW_VALUE: &str = "Value";
/// The heading of the live rows.
pub const SECTION_LIVE_VALUES: &str = "Live values";

/// The signals of a connector: the good points, and the degraded and unavailable ones together
/// (specification 25 §5.5).
#[must_use]
pub fn signals(good: usize, attention: usize) -> String {
    if attention == 0 {
        format!("{good} good")
    } else {
        format!("{good} good, {attention} need attention")
    }
}

// ---- the summary of the settings (specification 25 §5.2 and §5.4) ----

/// An empty list.
pub const NONE: &str = "None";
/// A secret that is set; its value is never shown.
pub const SECRET_SET: &str = "••• (set)";
/// A secret that is not set.
pub const SECRET_NOT_SET: &str = "—";
/// A switch that is on.
pub const ON: &str = "On";
/// A switch that is off.
pub const OFF: &str = "Off";
/// A point without a name.
pub const UNNAMED: &str = "(unnamed)";
/// `on_error = "fault"`.
pub const ON_ERROR_FAULT: &str = "Stop with a fault";
/// `on_error = "warn"`.
pub const ON_ERROR_WARN: &str = "Go on and warn";
/// `on_error = "ignore"`.
pub const ON_ERROR_IGNORE: &str = "Go on";
/// The noun of an entry of a list of connections without a name.
pub const CONNECTION_NOUN: &str = "connection";
/// The noun of an `EtherCAT` module without a model.
pub const MODULE_NOUN: &str = "module";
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

/// The slot of a module.
#[must_use]
pub fn slot(slot: &str) -> String {
    format!("slot {slot}")
}

/// The channels that a module offers.
#[must_use]
pub fn module_channels(count: u64) -> String {
    if count == 1 {
        "1 channel".to_owned()
    } else {
        format!("{count} channels")
    }
}

/// The selected channels of an `EtherCAT` bus.
#[must_use]
pub fn channels(names: &[String]) -> String {
    format!("{}: {}", counted(names.len(), "channel"), names.join(", "))
}

/// The mock input frames of an `EtherCAT` bus.
#[must_use]
pub fn mock_frames(count: usize) -> String {
    counted(count, "mock frame")
}

/// The globals that a server exposes.
#[must_use]
pub fn globals(names: &[String]) -> String {
    format!("{}: {}", counted(names.len(), "global"), names.join(", "))
}

/// The patterns of an OPC UA server, such as `2 patterns: TankLevel, Main.Speed`.
#[must_use]
pub fn patterns(names: &[String]) -> String {
    format!("{}: {}", counted(names.len(), "pattern"), names.join(", "))
}

/// What an OPC UA server without patterns publishes, at most `max_nodes` nodes; with an unknown
/// limit, `Every variable`.
#[must_use]
pub fn every_variable(max_nodes: &str) -> String {
    if max_nodes.trim().is_empty() {
        "Every variable".to_owned()
    } else {
        format!("Every variable, at most {} nodes", max_nodes.trim())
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
pub const ROW_SERVER_ENDPOINT: &str = "Server endpoint";
/// The row of the clients connected to a server.
pub const ROW_CONNECTED_CLIENTS: &str = "Connected clients";
/// No live evidence of the clients.
pub const NO_LIVE_CLIENT_EVIDENCE: &str = "No live client evidence";
/// No independent client proved the server.
pub const NO_EXTERNAL_CLIENT_VERIFIED: &str = "No external client verified";
/// Only the self-test proved the server.
pub const SELF_TEST_ONLY: &str = "Self-test available; no external client verified";
/// An external client proved the server for production, without its name.
pub const PRODUCTION_VERIFIED: &str = "Production verified by external client";
/// An external client proved the server, without its name.
pub const VERIFIED: &str = "Verified by external client";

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

/// An external client that proved the server for production.
#[must_use]
pub fn production_verified_by(client: &str) -> String {
    format!("Production verified by {client}")
}

/// An external client that proved the server.
#[must_use]
pub fn verified_by(client: &str) -> String {
    format!("Verified by {client}")
}

// ---- a device whose variables the program reads (specification 25 §5.13) ----

pub const ROW_VARIABLES: &str = "Variables";
pub const NO_VARIABLES: &str = "None chosen yet";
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
/// Turning on and off every server of a client, which are on or off together.
#[must_use]
pub fn turn_all(protocol: &str) -> (String, String) {
    let all = match protocol {
        "ads" => "all TwinCAT controllers",
        "s7" => "all Siemens PLCs",
        "enip" => "all EtherNet/IP controllers",
        _ => "all OPC UA servers",
    };
    (format!("Turn on {all}"), format!("Turn off {all}"))
}

// ---- actions and their reasons ----

/// Tests the connection.
pub const TEST: &str = "Test";
/// Test of a connection whose runtime does not answer.
pub const TEST_NEEDS_RUNTIME: &str =
    "Connect the runtime first: it makes the test from where it runs.";
/// Tests the connection of a socket block step by step.
pub const DIAGNOSE: &str = "Diagnose";
/// Why the connection of a socket block cannot be tested or read now.
pub const LINK_NEEDS_RUNTIME: &str =
    "Only a running program opens this connection. Start its runtime first.";
/// The connection went off the canvas while its panel was open.
pub const CONNECTION_NOT_SHOWN: &str = "This connection is not on the canvas any more.";
/// A capture without a place.
pub const CAPTURE_NEEDS_A_FILE: &str = "Choose where to save the traffic.";

/// What a step of the test looked at.
#[must_use]
pub fn step(name: &str) -> &str {
    match name {
        "name" => "Name",
        "list" => "Allowed by the project",
        "route" => "Way through the network",
        "port" => "Port",
        "connection" => "Connection",
        other => other,
    }
}

/// What a step of the test found, and how long it took.
#[must_use]
pub fn step_result(result: &str, milliseconds: u64) -> String {
    format!("{result} ({milliseconds} ms)")
}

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
/// Shows the settings of a connection.
pub const SETTINGS: &str = "Settings";
/// The start of the runtime that a device waits for.
#[must_use]
pub fn start_runtime(runtime: &str) -> String {
    format!("Start {runtime}")
}
/// The action that turns a connection on again.
pub const TURN_ON: &str = "Turn on";
/// Keeps a connection in the project without using it.
pub const TURN_OFF: &str = "Turn off";
/// Takes a connection out of the project.
pub const REMOVE_CONNECTION: &str = "Remove from the project";
/// The answer that removes it.
pub const REMOVE: &str = "Remove";

/// The question before a connection is removed.
#[must_use]
pub fn confirm_remove(name: &str) -> String {
    format!("Remove {name} from the project? Its settings are deleted from the project's files.")
}
