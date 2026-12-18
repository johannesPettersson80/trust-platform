//! The causes of a failed exchange, as the program, the events and the diagnosis name them, with
//! what to check (specification 50 §7), and which cause a reply's status is (§7 item 3).

use core::fmt;

use crate::cip::Reply;
use crate::status::{self, general, logix};

/// Why a message, a connection or a point failed: the values of `Comm.EnipError` (specification
/// 50 §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cause {
    /// No failure.
    None,
    /// `[runtime.sockets] connect` does not allow the host and port.
    NotAllowed,
    /// The host's name does not resolve.
    CannotResolve,
    /// The host refused the TCP connection.
    Refused,
    /// The host did not answer the TCP connection within the time-out.
    NoAnswer,
    /// No route to the host's network.
    Unreachable,
    /// The connection ended or was reset.
    ConnectionLost,
    /// No reply came within the time-out.
    NoReply,
    /// The device refused the session.
    SessionRefused,
    /// The routing module could not reach the slot.
    RouteFailed,
    /// No such tag in the controller.
    TagNotFound,
    /// The tag's type is not the variable's or the write's.
    TypeMismatch,
    /// The tag has fewer elements than asked for.
    OutOfRange,
    /// The controller refused access to the tag.
    AccessDenied,
    /// `Data` is too small.
    NoRoom,
    /// The tag's name breaks the rules.
    BadTag,
    /// An input of the block is not usable.
    BadInput,
    /// Another CIP status.
    CipError,
    /// A reply that is not EtherNet/IP.
    BadReply,
    /// `Data` is out of reach.
    NoBuffer,
    /// Another failure of the operating system.
    Other,
}

impl Cause {
    /// Every cause, in the order of their values.
    pub const ALL: [Self; 21] = [
        Self::None,
        Self::NotAllowed,
        Self::CannotResolve,
        Self::Refused,
        Self::NoAnswer,
        Self::Unreachable,
        Self::ConnectionLost,
        Self::NoReply,
        Self::SessionRefused,
        Self::RouteFailed,
        Self::TagNotFound,
        Self::TypeMismatch,
        Self::OutOfRange,
        Self::AccessDenied,
        Self::NoRoom,
        Self::BadTag,
        Self::BadInput,
        Self::CipError,
        Self::BadReply,
        Self::NoBuffer,
        Self::Other,
    ];

    /// The value in `Comm.EnipError`.
    #[must_use]
    pub const fn value(self) -> i64 {
        match self {
            Self::None => 0,
            Self::NotAllowed => 1,
            Self::CannotResolve => 2,
            Self::Refused => 3,
            Self::NoAnswer => 4,
            Self::Unreachable => 5,
            Self::ConnectionLost => 6,
            Self::NoReply => 7,
            Self::SessionRefused => 8,
            Self::RouteFailed => 9,
            Self::TagNotFound => 10,
            Self::TypeMismatch => 11,
            Self::OutOfRange => 12,
            Self::AccessDenied => 13,
            Self::NoRoom => 14,
            Self::BadTag => 15,
            Self::BadInput => 16,
            Self::CipError => 17,
            Self::BadReply => 18,
            Self::NoBuffer => 19,
            Self::Other => 20,
        }
    }

    /// The name in `Comm.EnipError`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::NotAllowed => "NotAllowed",
            Self::CannotResolve => "CannotResolve",
            Self::Refused => "Refused",
            Self::NoAnswer => "NoAnswer",
            Self::Unreachable => "Unreachable",
            Self::ConnectionLost => "ConnectionLost",
            Self::NoReply => "NoReply",
            Self::SessionRefused => "SessionRefused",
            Self::RouteFailed => "RouteFailed",
            Self::TagNotFound => "TagNotFound",
            Self::TypeMismatch => "TypeMismatch",
            Self::OutOfRange => "OutOfRange",
            Self::AccessDenied => "AccessDenied",
            Self::NoRoom => "NoRoom",
            Self::BadTag => "BadTag",
            Self::BadInput => "BadInput",
            Self::CipError => "CipError",
            Self::BadReply => "BadReply",
            Self::NoBuffer => "NoBuffer",
            Self::Other => "Other",
        }
    }

    /// What to check, as the table of specification 50 §7 gives it; empty for `None`.
    #[must_use]
    pub const fn check(self) -> &'static str {
        match self {
            Self::None => "",
            Self::NotAllowed => "the entry to add to runtime.toml, which the text names",
            Self::CannotResolve => "the name's spelling; the DNS servers of the computer",
            Self::Refused => {
                "whether the address is the controller's or its Ethernet module's, and the port: \
                 a Logix controller serves EtherNet/IP on 44818"
            }
            Self::NoAnswer => {
                "whether the controller is on and the address right; a firewall that drops the \
                 connection"
            }
            Self::Unreachable => {
                "the computer's network: the cable, the address and network mask, the gateway"
            }
            Self::ConnectionLost => {
                "the controller or a device between ended the connection: the module's limit of \
                 connections, a restarted module, a firewall's idle timeout"
            }
            Self::NoReply => "the controller's load, the network's; a longer Timeout or timeout_ms",
            Self::SessionRefused => {
                "whether the device speaks EtherNet/IP explicit messages; its limit of sessions"
            }
            Self::RouteFailed => {
                "Slot, the controller's slot in the chassis, 0 on a CompactLogix; whether Host is \
                 the Ethernet module of the controller's chassis"
            }
            Self::TagNotFound => {
                "the tag's name as the controller has it, a program's tag as \
                 Program:<program>.<tag>; its External Access, which must not be None"
            }
            Self::TypeMismatch => "the type of the variable",
            Self::OutOfRange => "Elements, or the array's size; the index in the tag's name",
            Self::AccessDenied => {
                "the tag's External Access: Read/Write for a write; a constant or a safety tag is \
                 not written"
            }
            Self::NoRoom => "the size of Data, or Elements",
            Self::BadTag => "the tag's name",
            Self::BadInput => "the block's inputs",
            Self::CipError => "the status's meaning, which the text names",
            Self::BadReply => {
                "whether the device at that address is a Logix controller or its module"
            }
            Self::NoBuffer => "pass a variable that keeps its value between the scans",
            Self::Other => "the operating system's reason, which the text gives",
        }
    }

    /// The cause a reply's general status `status` with the extended status `ext` is (§7 item
    /// 3); `None` for a success and a partial transfer, which are no failure.
    #[must_use]
    pub const fn of_status(status: u8, ext: u16) -> Self {
        match (status, ext) {
            (general::SUCCESS | general::PARTIAL_TRANSFER, _) => Self::None,
            (general::CONNECTION_FAILURE, _) => Self::RouteFailed,
            (general::PATH_SEGMENT_ERROR | general::PATH_DESTINATION_UNKNOWN, _) => {
                Self::TagNotFound
            }
            (general::GENERAL_ERROR, logix::TYPE_MISMATCH) => Self::TypeMismatch,
            (general::GENERAL_ERROR, logix::OFFSET_BEYOND_END | logix::ELEMENTS_BEYOND_END) => {
                Self::OutOfRange
            }
            (general::PRIVILEGE_VIOLATION, _) => Self::AccessDenied,
            _ => Self::CipError,
        }
    }

    /// The cause of `reply` (§7 item 3). A reply whose service is `0xD2` answers `Unconnected_Send`
    /// or `Read Tag Fragmented`, which have the same code, so a status of the routing module and
    /// one of the controller are told apart by the status alone.
    #[must_use]
    pub fn of_reply(reply: &Reply<'_>) -> Self {
        Self::of_status(reply.status, reply.ext_status())
    }
}

/// A general status, with its extended status when the reply has one, in words and as numbers:
/// `connection failure, link address not valid (16#01, 16#0312)` (specification 50 §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words {
    /// The general status.
    pub general: u8,
    /// The first word of the extended status; none when the reply has no extended status.
    pub ext: Option<u16>,
}

impl Words {
    /// The statuses of `reply`.
    #[must_use]
    pub fn of(reply: &Reply<'_>) -> Self {
        Self {
            general: reply.status,
            ext: (reply.ext.len() >= 2).then(|| reply.ext_status()),
        }
    }
}

impl fmt::Display for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match status::general(self.general) {
            Some(name) => f.write_str(name)?,
            None => write!(f, "status 16#{:02X}", self.general)?,
        }
        if let Some(ext) = self.ext {
            if let Some(name) = status::extended(self.general, ext) {
                write!(f, ", {name}")?;
            }
            write!(f, " (16#{:02X}, 16#{ext:04X})", self.general)
        } else {
            write!(f, " (16#{:02X})", self.general)
        }
    }
}
