//! Why a frame is not written, or why a frame that came is not taken.

use core::fmt;

use crate::path::TagError;

/// Why a frame is refused before anything is sent, or why one that came does not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The buffer is shorter than the frame to be written into it.
    BufferTooSmall {
        /// The bytes the frame needs.
        needed: usize,
        /// The buffer's length.
        available: usize,
    },
    /// A frame that came ends before `what`.
    Truncated {
        /// The field that is missing.
        what: &'static str,
    },
    /// A frame's header gives another length than the bytes that follow it.
    Length {
        /// The length the header gives.
        declared: usize,
        /// The bytes that follow the header.
        actual: usize,
    },
    /// A reply to another command than the request's.
    Command {
        /// The request's command.
        expected: u16,
        /// The reply's.
        actual: u16,
    },
    /// The encapsulation's status of a reply is not 0 (Volume 2, §2-3).
    Encapsulation {
        /// The status, which [`crate::status::encapsulation`] names.
        status: u32,
    },
    /// A reply that names another session than the request's, or a registration that gives no
    /// session.
    Session {
        /// The session the request had, 0 for a registration.
        expected: u32,
        /// The reply's.
        actual: u32,
    },
    /// A reply to another CIP service than the request's.
    Service {
        /// The service the reply answers, with bit 7 set.
        expected: u8,
        /// The reply's.
        actual: u8,
    },
    /// A frame's contents do not read: `what` names the part.
    Malformed {
        /// The part that does not read.
        what: &'static str,
    },
    /// Something to be written is larger than its field takes.
    TooLarge {
        /// What is too large.
        what: &'static str,
        /// Its size, in bytes.
        size: usize,
        /// The largest the field takes.
        max: usize,
    },
    /// A tag's name breaks the rules of specification 50 §4 item 1.
    Tag(TagError),
}

impl From<TagError> for Error {
    fn from(error: TagError) -> Self {
        Self::Tag(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferTooSmall { needed, available } => {
                write!(
                    f,
                    "the frame needs {needed} bytes, the buffer holds {available}"
                )
            }
            Self::Truncated { what } => write!(f, "the frame ends before {what}"),
            Self::Length { declared, actual } => write!(
                f,
                "the header gives {declared} bytes of data, {actual} follow it"
            ),
            Self::Command { expected, actual } => write!(
                f,
                "the reply is to command 16#{actual:04X}, the request was 16#{expected:04X}"
            ),
            Self::Encapsulation { status } => match crate::status::encapsulation(*status) {
                Some(name) => write!(f, "{name} (16#{status:04X})"),
                None => write!(f, "encapsulation status 16#{status:04X}"),
            },
            Self::Session { expected, actual } => write!(
                f,
                "the reply names session 16#{actual:08X}, the request 16#{expected:08X}"
            ),
            Self::Service { expected, actual } => write!(
                f,
                "the reply is service 16#{actual:02X}, the request expects 16#{expected:02X}"
            ),
            Self::Malformed { what } => write!(f, "{what} does not read"),
            Self::TooLarge { what, size, max } => {
                write!(f, "{what} has {size} bytes, at most {max} fit")
            }
            Self::Tag(error) => write!(f, "{error}"),
        }
    }
}
