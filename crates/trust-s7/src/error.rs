//! Why a request could not be written or an answer does not answer it (specification 51 §7,
//! `BadAnswer`), and the CPU's refusals, which name their cause (§7 items 1 and 2).

use core::fmt;

/// Why the crate refused to write a request or to read an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The buffer holds fewer bytes than the packet needs.
    BufferTooSmall {
        /// The bytes the packet needs.
        needed: usize,
    },
    /// A request with no item or with more than [`crate::plan::MAX_ITEMS`].
    ItemCount(usize),
    /// An item that S7 cannot carry: a length of 0 bytes, a bit beyond 7, or an address beyond the
    /// three bytes of an item's address.
    BadItem,
    /// A packet that does not start with TPKT's version 3 and reserved byte.
    NotTpkt,
    /// A TPKT length below 7 bytes, or other than the bytes given.
    PacketLength(usize),
    /// A COTP packet of another kind than the one expected, by its code.
    UnexpectedTpdu(u8),
    /// A COTP header whose length runs past its packet.
    TruncatedCotp,
    /// The CPU answered the connection request with a disconnect request (§10 item 2).
    ConnectionRefused,
    /// A PDU that does not start with S7's protocol identifier `32`, by the byte it starts with.
    NotS7(u8),
    /// An S7 header whose lengths run past its PDU.
    TruncatedS7,
    /// A PDU of another type than an answer, by its type.
    UnexpectedType(u8),
    /// An answer to another request number.
    WrongReference {
        /// The request's number.
        expected: u16,
        /// The answer's.
        got: u16,
    },
    /// An answer of another function than the request's.
    WrongFunction {
        /// The request's function.
        expected: u8,
        /// The answer's.
        got: u8,
    },
    /// An answer with another number of items than the request.
    WrongItemCount {
        /// The request's items.
        expected: usize,
        /// The answer's.
        got: usize,
    },
    /// An item of the answer whose data runs past the answer, by the item's index.
    TruncatedItem(usize),
    /// An item whose data has a transport size that S7 does not define, by the size's code.
    UnknownTransportSize(u8),
    /// An item that the CPU answered with another number of bytes than the request asked.
    WrongDataLength {
        /// The item's index.
        item: usize,
        /// The bytes the request asked.
        expected: usize,
        /// The bytes the answer holds.
        got: usize,
    },
    /// A PDU size that the CPU answered: larger than the size asked, or below 64 (§10 item 5).
    PduSize {
        /// The size the request asked for.
        asked: u16,
        /// The size the CPU answered.
        answered: u16,
    },
    /// The CPU refused the request as a whole, with the S7 header's error class and code (§7
    /// item 1).
    Refused {
        /// The error class.
        class: u8,
        /// The error code.
        code: u8,
    },
}

impl core::error::Error for Error {}

impl fmt::Display for Error {
    /// The words that `BadAnswer`'s text gives after `gave no S7 answer:` (§7), and those of the
    /// other refusals.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::BufferTooSmall { needed } => write!(f, "the packet needs {needed} bytes"),
            Self::ItemCount(count) => write!(f, "a request carries 1 to 20 items, not {count}"),
            Self::BadItem => f.write_str("an item S7 cannot carry"),
            Self::NotTpkt => f.write_str("the packet does not start with TPKT version 3"),
            Self::PacketLength(length) => write!(f, "a packet of {length} bytes"),
            Self::UnexpectedTpdu(code) => write!(f, "an ISO packet of type 0x{code:02X}"),
            Self::TruncatedCotp => f.write_str("the ISO header runs past its packet"),
            Self::ConnectionRefused => f.write_str("the CPU refused the ISO connection"),
            Self::NotS7(byte) => write!(f, "the PDU starts with 0x{byte:02X}, not 0x32"),
            Self::TruncatedS7 => f.write_str("the S7 header's lengths run past the PDU"),
            Self::UnexpectedType(kind) => write!(f, "a PDU of type 0x{kind:02X}, not an answer"),
            Self::WrongReference { expected, got } => {
                write!(f, "it answers request {got}, not {expected}")
            }
            Self::WrongFunction { expected, got } => {
                write!(f, "it answers function 0x{got:02X}, not 0x{expected:02X}")
            }
            Self::WrongItemCount { expected, got } => {
                write!(f, "it answers {got} items, not {expected}")
            }
            Self::TruncatedItem(item) => write!(f, "item {item} runs past the answer"),
            Self::UnknownTransportSize(size) => write!(f, "a transport size 0x{size:02X}"),
            Self::WrongDataLength {
                item,
                expected,
                got,
            } => write!(f, "item {item} holds {got} bytes, not {expected}"),
            Self::PduSize { asked, answered } => {
                write!(f, "a PDU size of {answered} bytes, asked {asked}")
            }
            Self::Refused { class, code } => {
                write!(f, "error class 0x{class:02X}, code 0x{code:02X}")
            }
        }
    }
}
