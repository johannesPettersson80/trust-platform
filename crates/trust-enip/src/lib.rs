//! The EtherNet/IP protocol of truST's Logix driver (specification 50 §2), without `std` and
//! without a heap, so that the computer runtime and the chips' firmware send and check the same
//! bytes. truST is the client; the crate also reads requests and builds replies as a controller
//! does, which the tests' simulated controller uses.
//!
//! - [`encap`]: the encapsulation header and the commands `RegisterSession`, `UnRegisterSession`,
//!   `SendRRData` and `ListIdentity` (CIP Networks Library, Volume 2, chapter 2).
//! - [`cip`]: the Message Router's requests and replies, `Unconnected_Send` through the backplane
//!   to a slot, and `Multiple_Service_Packet` (Volume 1, chapters 2 and 3, Appendix A).
//! - [`path`]: a tag's name as the segments of its path, and a path's segments as a controller
//!   reads them (Volume 1, Appendix C).
//! - [`logix`]: the Logix tag services and the data types (Rockwell Automation 1756-PM020).
//! - [`identity`]: the Identity object's attributes, which `ListIdentity` and `Get_Attribute_All`
//!   carry (Volume 1, chapter 5).
//! - [`status`]: the encapsulation's, the general and the extended statuses in words (Volume 1,
//!   Appendix B).
//! - [`cause`]: the causes of a failure that the program, the events and the diagnosis name, and
//!   which cause a reply's status is (specification 50 §7).
//!
//! Every function writes into a [`Writer`] over the caller's buffer, or reads from a [`Reader`]
//! over the bytes that came. A frame that does not fit is refused before a byte goes out, and a
//! reply that does not read is refused with an [`Error`] that names what is wrong. Nothing here
//! opens a connection, waits or keeps time.
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod cause;
pub mod cip;
pub mod encap;
mod error;
pub mod identity;
pub mod logix;
pub mod path;
pub mod status;
mod wire;

pub use error::Error;
pub use wire::{Reader, Writer};
