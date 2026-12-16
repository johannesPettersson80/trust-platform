//! The causes of `Comm.S7Error` (specification 51 §7): their values and names, what to check for
//! each, and the causes and words of the S7 header's error classes and the items' return codes
//! (§7 items 1 and 2). These are the same on every runtime (§11 item 3).

/// Why a request, a point or a connection failed: `Comm.S7Error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cause {
    /// No error.
    None,
    /// `[runtime.sockets] connect` does not allow the connection's host and port.
    NotAllowed,
    /// The host name does not resolve.
    CannotResolve,
    /// Nothing listens on the port.
    Refused,
    /// No answer to the connection attempt or to a request in time.
    NoAnswer,
    /// No route to the host, or its network is unreachable.
    Unreachable,
    /// The CPU closed the connection.
    ClosedByPeer,
    /// The CPU or a device between reset the connection.
    ConnectionLost,
    /// The CPU answered no keep-alive probe.
    PeerSilent,
    /// The CPU refused the ISO connection: the rack, the slot or the TSAPs.
    ConnectionRejected,
    /// The CPU refused the request with error 0x8104: PUT/GET communication not permitted.
    NotPermitted,
    /// Item error 0x05: the address is beyond the area, or the data block is optimized.
    AddressOutOfRange,
    /// Item error 0x03: the CPU does not allow the access.
    AccessDenied,
    /// Item error 0x0A: the data block or the area does not exist.
    NoSuchObject,
    /// Item error 0x06: the data type is not supported.
    TypeNotSupported,
    /// Item error 0x07: the data type is inconsistent.
    TypeInconsistent,
    /// Item error 0x01: a hardware fault.
    HardwareFault,
    /// Another refusal of the CPU, by its class and code.
    Rejected,
    /// The device answered with no S7 answer.
    BadAnswer,
    /// A block names no connection of `s7.toml`.
    UnknownConnection,
    /// A block's `Address` is no S7 address.
    BadAddress,
    /// A block's `Length` is 0, larger than `Data`, or past the area's end.
    BadLength,
    /// A block's `Data` is out of reach.
    NoBuffer,
    /// The block's connection is not open.
    NotConnected,
    /// Another error of the operating system.
    Other,
}

impl Cause {
    /// Every cause, in the order of its value.
    pub const ALL: [Self; 25] = [
        Self::None,
        Self::NotAllowed,
        Self::CannotResolve,
        Self::Refused,
        Self::NoAnswer,
        Self::Unreachable,
        Self::ClosedByPeer,
        Self::ConnectionLost,
        Self::PeerSilent,
        Self::ConnectionRejected,
        Self::NotPermitted,
        Self::AddressOutOfRange,
        Self::AccessDenied,
        Self::NoSuchObject,
        Self::TypeNotSupported,
        Self::TypeInconsistent,
        Self::HardwareFault,
        Self::Rejected,
        Self::BadAnswer,
        Self::UnknownConnection,
        Self::BadAddress,
        Self::BadLength,
        Self::NoBuffer,
        Self::NotConnected,
        Self::Other,
    ];

    /// Its value in `Comm.S7Error`.
    #[must_use]
    pub const fn value(self) -> i64 {
        self as i64
    }

    /// Its name in `Comm.S7Error`, the `error` member of an event.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::NotAllowed => "NotAllowed",
            Self::CannotResolve => "CannotResolve",
            Self::Refused => "Refused",
            Self::NoAnswer => "NoAnswer",
            Self::Unreachable => "Unreachable",
            Self::ClosedByPeer => "ClosedByPeer",
            Self::ConnectionLost => "ConnectionLost",
            Self::PeerSilent => "PeerSilent",
            Self::ConnectionRejected => "ConnectionRejected",
            Self::NotPermitted => "NotPermitted",
            Self::AddressOutOfRange => "AddressOutOfRange",
            Self::AccessDenied => "AccessDenied",
            Self::NoSuchObject => "NoSuchObject",
            Self::TypeNotSupported => "TypeNotSupported",
            Self::TypeInconsistent => "TypeInconsistent",
            Self::HardwareFault => "HardwareFault",
            Self::Rejected => "Rejected",
            Self::BadAnswer => "BadAnswer",
            Self::UnknownConnection => "UnknownConnection",
            Self::BadAddress => "BadAddress",
            Self::BadLength => "BadLength",
            Self::NoBuffer => "NoBuffer",
            Self::NotConnected => "NotConnected",
            Self::Other => "Other",
        }
    }

    /// What to check, §7's last column without its code marks.
    #[must_use]
    pub const fn check(self) -> &'static str {
        match self {
            Self::None => "",
            Self::NotAllowed => "the entry to add to runtime.toml, which the text names",
            Self::CannotResolve => "the name's spelling; the DNS servers of the computer",
            Self::Refused => {
                "nothing listens on port 102 of that host: whether the address is the CPU's, and \
                 whether its Ethernet interface is switched on"
            }
            Self::NoAnswer => {
                "whether the CPU is on and the address right; a firewall; for a request, a CPU in \
                 STOP still answers, so the network or a CPU at its limit"
            }
            Self::Unreachable => {
                "the computer's network: the cable, the address and network mask, the gateway"
            }
            Self::ClosedByPeer => {
                "the CPU closed the connection: it restarted, or it had no free connection; the \
                 CPU's diagnostic buffer"
            }
            Self::ConnectionLost => "the CPU or a device between reset the connection",
            Self::PeerSilent => "the cable, a switch or the CPU went down",
            Self::ConnectionRejected => {
                "the rack and slot: rack 0, slot 1 for an S7-1200 or S7-1500, slot 2 for an \
                 S7-300; for TSAPs, those the device's configuration gives; whether the CPU has a \
                 free connection"
            }
            Self::NotPermitted => {
                "on an S7-1200 or S7-1500, in the CPU's properties under Protection & Security, \
                 Connection mechanisms: \"Permit access with PUT/GET communication from remote \
                 partner\", then download the hardware configuration"
            }
            Self::AddressOutOfRange => {
                "the end of the data block or area: whether the data block is long enough; on an \
                 S7-1200 or S7-1500, a data block with \"Optimized block access\", which must be \
                 switched off in the data block's properties so that it has absolute addresses"
            }
            Self::AccessDenied => "the CPU's protection level; a write-protected data block",
            Self::NoSuchObject => {
                "whether the CPU has the data block; for inputs and outputs, whether the module \
                 is there"
            }
            Self::TypeNotSupported => "the address's area: the CPU does not serve it this way",
            Self::TypeInconsistent => "the length of the data for that address",
            Self::HardwareFault => "the module that holds the area",
            Self::Rejected => "the CPU's diagnostic buffer; the class and code",
            Self::BadAnswer => "whether the device on that port is an S7 CPU; the traffic",
            Self::UnknownConnection => {
                "the block's Connection, or the connection to add to s7.toml"
            }
            Self::BadAddress => "the block's Address",
            Self::BadLength => "Length, or the size of Data",
            Self::NoBuffer => {
                "pass a variable that keeps its value between the scans: one of a program, of a \
                 function block instance or of a global list"
            }
            Self::NotConnected => "the link s7:<connection> and its latest error",
            Self::Other => "the operating system's reason, which the text gives",
        }
    }

    /// The cause of an item's return code `code` (§7 item 2); none for success, `0xFF`.
    #[must_use]
    pub const fn of_item(code: u8) -> Option<Self> {
        Some(match code {
            0xFF => return None,
            0x01 => Self::HardwareFault,
            0x03 => Self::AccessDenied,
            0x05 => Self::AddressOutOfRange,
            0x06 => Self::TypeNotSupported,
            0x07 => Self::TypeInconsistent,
            0x0A => Self::NoSuchObject,
            _ => Self::Rejected,
        })
    }

    /// The cause of the S7 header's error class `class` and code `code` (§7 item 1).
    #[must_use]
    pub const fn of_refusal(class: u8, code: u8) -> Self {
        match (class, code) {
            (0x81, 0x04) => Self::NotPermitted,
            (0x87, 0x01) => Self::AddressOutOfRange,
            (0x87, 0x03) => Self::AccessDenied,
            (0xD2, 0x09) => Self::NoSuchObject,
            _ => Self::Rejected,
        }
    }
}

/// The words of an item's return code `code` in a text (§7): `address out of range` for `0x05`;
/// none for a code §7 item 2 does not name.
#[must_use]
pub const fn item_words(code: u8) -> Option<&'static str> {
    Some(match code {
        0x01 => "hardware fault",
        0x03 => "access not allowed",
        0x05 => "address out of range",
        0x06 => "data type not supported",
        0x07 => "data type inconsistent",
        0x0A => "object does not exist",
        _ => return None,
    })
}

/// The words of the S7 header's error class `class` (§7 item 1).
#[must_use]
pub const fn class_words(class: u8) -> &'static str {
    match class {
        0x81 => "application relationship",
        0x82 => "object definition",
        0x83 => "no resources available",
        0x84 => "service processing",
        0x85 => "supplies",
        0x87 => "access",
        _ => "an unknown error class",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of `Comm.S7Error` in §7's table, 0 to 24 in order, and causes 1 to 8 with the
    /// values of `Comm.SocketError`'s same causes. A value out of place would make a program's
    /// `ErrorID` read another cause than the runtime meant.
    #[test]
    fn each_cause_has_its_tables_value_and_name() {
        for (value, cause) in (0..).zip(Cause::ALL) {
            assert_eq!(cause.value(), value, "{}", cause.name());
        }
        let socket_causes = [
            (Cause::NotAllowed, 1),
            (Cause::CannotResolve, 2),
            (Cause::Refused, 3),
            (Cause::NoAnswer, 4),
            (Cause::Unreachable, 5),
            (Cause::ClosedByPeer, 6),
            (Cause::ConnectionLost, 7),
            (Cause::PeerSilent, 8),
        ];
        for (cause, value) in socket_causes {
            assert_eq!(cause.value(), value);
        }
        assert_eq!(Cause::Other.value(), 24);
        assert_eq!(Cause::NotPermitted.name(), "NotPermitted");
        assert!(Cause::ALL[1..]
            .iter()
            .all(|cause| !cause.check().is_empty()));
        assert_eq!(Cause::None.check(), "");
    }

    /// §7 item 2's return codes, and any other code as `Rejected`; success is no cause. Mapping
    /// 0x05 to anything but `AddressOutOfRange` would hide the optimized data block.
    #[test]
    fn each_item_code_names_its_cause() {
        assert_eq!(Cause::of_item(0xFF), None);
        assert_eq!(Cause::of_item(0x01), Some(Cause::HardwareFault));
        assert_eq!(Cause::of_item(0x03), Some(Cause::AccessDenied));
        assert_eq!(Cause::of_item(0x05), Some(Cause::AddressOutOfRange));
        assert_eq!(Cause::of_item(0x06), Some(Cause::TypeNotSupported));
        assert_eq!(Cause::of_item(0x07), Some(Cause::TypeInconsistent));
        assert_eq!(Cause::of_item(0x0A), Some(Cause::NoSuchObject));
        assert_eq!(Cause::of_item(0x00), Some(Cause::Rejected));
        assert_eq!(Cause::of_item(0x0B), Some(Cause::Rejected));
        assert_eq!(item_words(0x05), Some("address out of range"));
        assert_eq!(item_words(0x0A), Some("object does not exist"));
        assert_eq!(item_words(0x0B), None);
    }

    /// §7 item 1's classes and codes: 0x8104 is `NotPermitted`, the S7-1200's and S7-1500's
    /// refusal without PUT/GET permission; 0x8701, 0x8703 and 0xD209 name their items' causes;
    /// another code of class 0x81, such as 0x8100, is `Rejected`.
    #[test]
    fn each_header_error_names_its_cause() {
        assert_eq!(Cause::of_refusal(0x81, 0x04), Cause::NotPermitted);
        assert_eq!(Cause::of_refusal(0x87, 0x01), Cause::AddressOutOfRange);
        assert_eq!(Cause::of_refusal(0x87, 0x03), Cause::AccessDenied);
        assert_eq!(Cause::of_refusal(0xD2, 0x09), Cause::NoSuchObject);
        assert_eq!(Cause::of_refusal(0x81, 0x00), Cause::Rejected);
        assert_eq!(Cause::of_refusal(0x85, 0x00), Cause::Rejected);
        assert_eq!(class_words(0x83), "no resources available");
        assert_eq!(class_words(0x85), "supplies");
        assert_eq!(class_words(0x99), "an unknown error class");
    }
}
