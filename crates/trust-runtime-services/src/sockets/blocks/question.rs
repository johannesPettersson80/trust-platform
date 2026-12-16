//! What a diagnosis asks of the device's network between the scans, and what the network answers
//! (specification 49 §8 item 4; specification 34 PORT-05, "A diagnosis of a socket block"). A
//! diagnosis's steps are the portable core's, written once; on a device each of their questions
//! goes to the network in one pass of the control loop, and its answer is taken in a later one, so
//! no scan waits for it.

use alloc::string::String;
use core::net::{Ipv4Addr, SocketAddrV4};

use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::diagnose::Resolution;

/// A question of a diagnosis. The network holds one at a time, and answers it with the
/// [`Answer`] of the same kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// The IPv4 addresses `name` resolves to through the device's name servers, as a block's
    /// attempt resolves it, unless `within_ms` passes first.
    Resolve {
        /// The host name.
        name: String,
        /// How long the diagnosis may wait for the answer, in milliseconds.
        within_ms: u64,
    },
    /// The address of the device that it would send from to reach `to`, found without sending
    /// anything on the network.
    Route(Ipv4Addr),
    /// A test connection to `to`, closed at once, unless `within_ms` passes first.
    Test {
        /// The address and port to connect to.
        to: SocketAddrV4,
        /// How long the diagnosis may wait for the connection, in milliseconds.
        within_ms: u64,
        /// The block's `Timeout` as the program gave it, which the text of a missing answer gives.
        timeout: String,
    },
}

/// The network's answer to a [`Question`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// What the name resolved to.
    Resolved(Resolution),
    /// The address that reaches the destination, or why none does; a device has no operating
    /// system's code to give.
    Routed(Result<Ipv4Addr, Option<i32>>),
    /// That the test connection opened and closed, or the failure an attempt gives for what
    /// happened (§7).
    Tested(Result<(), Failure>),
}
