//! Siemens S7 communication for truST's S7 driver (specification 51 §10), without `std` and
//! without a heap, so that the computer runtime and the chips' firmware send and check the same
//! bytes. truST is the client: it reads and writes a CPU's data blocks, flags, inputs and outputs.
//!
//! - [`tpkt`]: the TPKT header of ISO transport on TCP (RFC 1006).
//! - [`cotp`]: the connection request with its TSAPs, the CPU's confirm or refusal, and the data
//!   packets that carry the S7 PDUs (ISO 8073, class 0).
//! - [`pdu`]: setting up communication, reading and writing variables, and the S7 header's error
//!   class and code.
//! - [`address`]: the addresses of Siemens's tools, such as `DB10.DBD4` and `M10.3`, and the items
//!   of a request.
//! - [`plan`]: how many items one request carries within the PDU size.
//! - [`cause`]: the named causes of `Comm.S7Error`, with what to check, and the words of the error
//!   classes and the item return codes.
//! - [`point`]: the types of a point, and their layout in the CPU, big-endian.
//! - [`text`]: S7's `STRING`.
//!
//! A driver writes a request into its buffer, for example with [`pdu::encode_read`], sends the
//! bytes, joins the data packets of the answer with [`cotp::data`], and hands the PDU to the
//! decoder of the same request, for example [`pdu::decode_read`]. An answer that does not answer
//! the request is refused with an [`Error`] that names what is wrong, and a refusal of the CPU is
//! [`Error::Refused`] with its class and code. Nothing here opens a connection, waits or keeps
//! time: the driver owns its socket, its timeouts and its retries.
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

// The tests of the crate use the standard library, for `to_string` and the text of a failed assertion.
#[cfg(test)]
extern crate std;

pub mod address;
pub mod cause;
pub mod cotp;
mod error;
pub mod pdu;
pub mod plan;
pub mod point;
pub mod text;
pub mod tpkt;

pub use address::{Address, Area, Item, Width};
pub use cause::Cause;
pub use error::Error;
