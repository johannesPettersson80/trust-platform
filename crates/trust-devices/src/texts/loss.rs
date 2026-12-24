//! What happened to a connection, in the same plain words for every protocol (specification 25
//! §5.5): what the other side did, and what to check. A runtime names the cause of some
//! connections; of the others it gives the words of its driver or of its operating system.

/// How the other side of a connection got lost, or was never found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loss {
    /// Nothing in the network has its name.
    UnknownName,
    /// The address exists, and nothing listens on the port.
    Refused,
    /// It says nothing.
    NoAnswer,
    /// No way leads to its network.
    NoWay,
    /// It hung up.
    Closed,
    /// It, or something in between, broke the connection off.
    BrokenOff,
}

/// The signs of each loss in the words of a driver, a library or an operating system. The number
/// that an operating system gives an error is the same in every language: those of Linux, macOS
/// and Windows stand beside each other.
const SIGNS: [(Loss, &[&str]); 6] = [
    (
        Loss::UnknownName,
        &[
            "failed to lookup address",
            "name or service not known",
            "nodename nor servname",
            "no such host",
            "cannot resolve",
        ],
    ),
    (
        Loss::Refused,
        &[
            "connection refused",
            "badconnectionrejected",
            "(os error 111)",
            "(os error 61)",
            "(os error 10061)",
        ],
    ),
    (
        Loss::NoWay,
        &[
            "no route to host",
            "network is unreachable",
            "host is unreachable",
            "(os error 101)",
            "(os error 113)",
            "(os error 51)",
            "(os error 65)",
            "(os error 10051)",
            "(os error 10065)",
        ],
    ),
    (
        Loss::NoAnswer,
        &[
            "modbus input refresh pending",
            "modbus output handoff pending",
            "no response within",
            "no answer",
            "not answer",
            "timed out",
            "timeout",
            "(os error 110)",
            "(os error 60)",
            "(os error 10060)",
            "has no notification of its subscription",
            // The OPC UA client of 0.48.0 and before gave no other reason for any failure.
            "badnotconnected",
        ],
    ),
    (
        Loss::Closed,
        &[
            "closed the connection",
            "badconnectionclosed",
            "badsecurechannelclosed",
            "badsessionclosed",
            "badserverhalted",
            "badshutdown",
        ],
    ),
    (
        Loss::BrokenOff,
        &[
            "badcommunicationerror",
            "reset by peer",
            "broken pipe",
            "the connection to the server was lost",
            "(os error 104)",
            "(os error 32)",
            "(os error 54)",
            "(os error 10053)",
            "(os error 10054)",
        ],
    ),
];

/// A connection that was cut, without a word from either side.
const BROKE_OFF: &str = "The connection broke off";

impl Loss {
    /// The loss that a runtime's `cause` names (specifications 49 §7, 50 §7 and 51 §7). None for a
    /// cause of another kind, such as a tag that the controller does not have.
    #[must_use]
    pub fn of_cause(cause: &str) -> Option<Self> {
        Some(match cause {
            "CannotResolve" => Self::UnknownName,
            "Refused" => Self::Refused,
            "NoAnswer" | "NoReply" | "PeerSilent" => Self::NoAnswer,
            "Unreachable" => Self::NoWay,
            "ClosedByPeer" => Self::Closed,
            "ConnectionLost" => Self::BrokenOff,
            _ => return None,
        })
    }

    /// The loss that `reason`, the words of a driver or an operating system, tells of. None for any
    /// other reason, such as a wrong password.
    #[must_use]
    pub fn of_words(reason: &str) -> Option<Self> {
        let reason = reason.to_ascii_lowercase();
        SIGNS
            .iter()
            .find(|(_, signs)| signs.iter().any(|sign| reason.contains(sign)))
            .map(|(loss, _)| *loss)
    }

    /// What happened: the title of a device's problem.
    #[must_use]
    pub fn title(self, protocol: &str) -> String {
        let device = other_side(protocol);
        match self {
            Self::UnknownName => "Nothing in the network has this name".to_owned(),
            Self::Refused => format!("{device} refuses the connection"),
            Self::NoAnswer => format!("{device} does not answer"),
            Self::NoWay => format!("{device} cannot be reached"),
            Self::Closed => format!("{device} closed the connection"),
            Self::BrokenOff => BROKE_OFF.to_owned(),
        }
    }

    /// What to check then, at the device's `address`.
    #[must_use]
    pub fn what_helps(self, protocol: &str, address: Option<&str>) -> String {
        let hung_up = matches!(self, Self::NoAnswer | Self::Closed | Self::BrokenOff);
        if hung_up && protocol == "ads" {
            // A controller without a route to this runtime does any of the three.
            if let Some(check) = super::story::check(protocol, address) {
                return check;
            }
        }
        match self {
            Self::UnknownName => {
                "Check how the name is spelled, or enter the IP address instead.".to_owned()
            }
            Self::Refused => format!(
                "The address exists, but nothing listens on {} there. Check that {}.",
                port(address).map_or_else(|| "that port".to_owned(), |port| format!("port {port}")),
                serves(protocol)
            ),
            Self::NoAnswer => {
                let at = address.map_or_else(
                    || "its address is right".to_owned(),
                    |address| format!("{address} is its address"),
                );
                let last = if protocol.starts_with("modbus") {
                    "that its unit ID is right"
                } else {
                    "that no firewall is in between"
                };
                format!("Check that it is on, that {at}, and {last}.")
            }
            Self::NoWay => "Check the cable or the Wi-Fi, and that its address belongs to the \
                network of the runtime."
                .to_owned(),
            Self::Closed => match protocol {
                "mqtt" => "It may have restarted, or another client uses the same client ID.",
                "tcp" => {
                    "It may have restarted, refused a request, or ended a connection that was quiet."
                }
                _ => "It may have restarted, or it serves no more connections at once.",
            }
            .to_owned(),
            Self::BrokenOff => {
                "Check the cable, the switches in between, and that the device stays on.".to_owned()
            }
        }
    }
}

/// The title of a lost device with its `name` in place of what it is: `Filling pump does not answer`, or
/// `The connection to Filling pump broke off`. None for any other sentence.
#[must_use]
pub fn of_device(title: &str, name: &str) -> Option<String> {
    const SUBJECTS: [&str; 6] = [
        "The PLC",
        "The controller",
        "The server",
        "The broker",
        "The other side",
        "The device",
    ];
    if title == BROKE_OFF {
        return Some(format!("The connection to {name} broke off"));
    }
    let said = SUBJECTS
        .iter()
        .find_map(|subject| title.strip_prefix(subject))?;
    Some(format!("{name}{said}"))
}

/// The port at the end of `address`, which can be a URL with a path behind it.
fn port(address: Option<&str>) -> Option<&str> {
    let (_, rest) = address?.rsplit_once(':')?;
    let port = rest.split('/').next()?;
    let digits = !port.is_empty() && port.bytes().all(|digit| digit.is_ascii_digit());
    digits.then_some(port)
}

/// What the other side of a connection is, at the start of a sentence.
fn other_side(protocol: &str) -> &'static str {
    match protocol {
        "s7" => "The PLC",
        "ads" | "enip" | "enip_msg" => "The controller",
        "opcua_client" => "The server",
        "mqtt" => "The broker",
        "tcp" | "tcp_server" | "udp" => "The other side",
        _ => "The device",
    }
}

/// What is right when something listens at the address.
fn serves(protocol: &str) -> &'static str {
    match protocol {
        "s7" => "the address is that of the PLC and its Ethernet port is switched on",
        "ads" => "the address is right and TwinCAT runs there",
        "enip" | "enip_msg" => "the address is that of the controller or its Ethernet module",
        "opcua_client" => "the address is right and an OPC UA server runs there",
        "mqtt" => "the address is right and a broker runs there",
        "modbus_tcp" | "modbus" => "the address is right and the device serves Modbus TCP",
        _ => "the address and the port are right",
    }
}

#[cfg(test)]
mod tests {
    use trust_runtime::runtime_core::sockets::cause::Cause;

    use super::{of_device, Loss};

    /// The words that the drivers of a computer hand on, those of each operating system, and the
    /// losses that they mean. Catches a device whose cable was pulled and whose card says "Warning",
    /// because only one system's words are known.
    #[test]
    fn the_words_of_drivers_and_systems_tell_the_loss() {
        for (words, loss) in [
            (
                "Driver is degraded: modbus input refresh pending",
                Loss::NoAnswer,
            ),
            (
                "modbus tcp 10.0.0.9:502: no response within 500 ms",
                Loss::NoAnswer,
            ),
            (
                "modbus tcp connect 10.0.0.9:502: Connection refused (os error 111)",
                Loss::Refused,
            ),
            (
                "modbus tcp connect 10.0.0.9:502: Connection refused (os error 61)",
                Loss::Refused,
            ),
            (
                "modbus tcp connect 10.0.0.9:502: Es konnte keine Verbindung hergestellt werden, \
                 da der Zielcomputer die Verbindung verweigerte. (os error 10061)",
                Loss::Refused,
            ),
            (
                "modbus tcp connect 10.0.0.9:502: No route to host (os error 113)",
                Loss::NoWay,
            ),
            (
                "modbus tcp 10.0.0.9:502: the server closed the connection",
                Loss::Closed,
            ),
            (
                "modbus tcp 10.0.0.9:502: Connection reset by peer (os error 104)",
                Loss::BrokenOff,
            ),
            (
                "mqtt reconnect backoff active (Connection refused (os error 111))",
                Loss::Refused,
            ),
            ("the broker closed the connection", Loss::Closed),
            (
                "The server closed the connection: BadConnectionClosed",
                Loss::Closed,
            ),
            (
                "failed to lookup address information: Name or service not known",
                Loss::UnknownName,
            ),
            (
                "control error 'no connection to the OPC UA server: Connection refused (os error 111)'",
                Loss::Refused,
            ),
            (
                "control error 'OPC UA status: BadNotConnected'",
                Loss::NoAnswer,
            ),
            (
                "OPC UA client connection 'Boiler house' has no notification of its subscription, a value or the \
                 heartbeat, within 3000 ms.",
                Loss::NoAnswer,
            ),
            (
                "control error 'OPC UA status: BadServerHalted'",
                Loss::Closed,
            ),
        ] {
            assert_eq!(Loss::of_words(words), Some(loss), "{words}");
        }
    }

    /// A device that answers is not lost, whatever it answers. Catches "No connection" on a broker
    /// that refuses the password, or on a PLC that lacks a data block.
    #[test]
    fn an_answer_is_no_loss() {
        for words in [
            "mqtt connect failed: the broker refused the connection: bad user name or password \
             (return code 4)",
            "10.0.0.5:502 unit 1, exception 02 illegal data address",
            "incoming queue overflow: 3 messages dropped",
            "",
        ] {
            assert_eq!(Loss::of_words(words), None, "{words}");
        }
        for cause in ["AccessDenied", "TagNotFound", "NotAllowed", "None", ""] {
            assert_eq!(Loss::of_cause(cause), None, "{cause}");
        }
    }

    /// The causes are those that a runtime reports. Catches a name that no runtime uses.
    #[test]
    fn the_causes_have_the_names_of_the_runtime() {
        for (cause, loss) in [
            (Cause::CannotResolve, Loss::UnknownName),
            (Cause::Refused, Loss::Refused),
            (Cause::NoAnswer, Loss::NoAnswer),
            (Cause::PeerSilent, Loss::NoAnswer),
            (Cause::Unreachable, Loss::NoWay),
            (Cause::ClosedByPeer, Loss::Closed),
            (Cause::ConnectionLost, Loss::BrokenOff),
        ] {
            assert_eq!(Loss::of_cause(cause.name()), Some(loss), "{}", cause.name());
        }
    }

    /// The program says in one sentence which device stopped it. Catches `Filling pump failed: The connection
    /// broke off.`, as the walk of 24 December 2026 showed it.
    #[test]
    fn a_device_that_got_lost_is_named_in_a_sentence() {
        for (loss, said) in [
            (Loss::Refused, "Filling pump refuses the connection"),
            (Loss::NoAnswer, "Filling pump does not answer"),
            (Loss::NoWay, "Filling pump cannot be reached"),
            (Loss::Closed, "Filling pump closed the connection"),
            (Loss::BrokenOff, "The connection to Filling pump broke off"),
        ] {
            for protocol in ["modbus_tcp", "s7", "ads", "opcua_client", "mqtt", "tcp"] {
                let named = of_device(&loss.title(protocol), "Filling pump");
                assert_eq!(named.as_deref(), Some(said), "{protocol}");
            }
        }
        assert_eq!(of_device("The login is refused", "Filling pump"), None);
    }

    /// One event reads the same on every device, and what helps names the port and the address of
    /// this one. Catches the words of one protocol on the card of another.
    #[test]
    fn every_protocol_says_the_same_event_alike() {
        assert_eq!(Loss::Closed.title("s7"), "The PLC closed the connection");
        assert_eq!(
            Loss::Closed.title("opcua_client"),
            "The server closed the connection"
        );
        assert_eq!(
            Loss::NoAnswer.title("modbus_tcp"),
            "The device does not answer"
        );
        assert_eq!(
            Loss::Refused.title("mqtt"),
            "The broker refuses the connection"
        );
        assert_eq!(
            Loss::Refused.what_helps("opcua_client", Some("opc.tcp://10.0.0.5:4840/boiler")),
            "The address exists, but nothing listens on port 4840 there. Check that the address is \
             right and an OPC UA server runs there."
        );
        assert_eq!(
            Loss::NoAnswer.what_helps("modbus_tcp", Some("10.0.0.9:502")),
            "Check that it is on, that 10.0.0.9:502 is its address, and that its unit ID is right."
        );
        // A controller that hangs up has no route to this runtime, more often than not.
        assert!(Loss::Closed.what_helps("ads", None).contains("route"));
    }
}
