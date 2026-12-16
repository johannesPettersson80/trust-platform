//! The EtherNet/IP driver of truST (specification 50): the cyclic exchange of the points in
//! `enip.toml` with a Logix controller's tags, and the message block `Comm.EnipMessage`. The
//! protocol itself is the `trust-enip` crate's; this module is the computer's side of it: the
//! sessions on TCP, the worker of each connection, the thread of each message block, and how the
//! program's globals and blocks meet them.

mod bridge;
mod config;
mod cyclic;
mod failure;
#[cfg(test)]
pub(crate) mod fake;
mod layout;
mod message;
mod record;
mod session;
mod tags;
#[cfg(test)]
mod tests;
mod worker;

use std::io;
use std::sync::Arc;

pub use bridge::{resolve, Binding, Bridge, Link, Standing};
pub use config::{parse_enip_toml, Access, EnipConfig, EnipConnection, EnipPoint};
pub use failure::Failure;
pub use message::{BlockState, Done, Machine, Message, Outcome, Service, Snapshot, IDLE};
pub use session::Allow;
pub use worker::Worker;

/// Starts the exchange of `connection`, whose points `bindings` bind to the program's globals: the
/// scan's side and the worker, which connects at once (§5 item 4).
///
/// # Errors
///
/// The operating system's refusal to start the worker's thread.
pub fn start(connection: EnipConnection, bindings: Vec<Binding>) -> io::Result<(Bridge, Worker)> {
    let layouts = bindings
        .iter()
        .map(|binding| binding.layout().clone())
        .collect();
    let shared = Arc::new(cyclic::Shared::new(connection, layouts));
    let bridge = Bridge::new(Arc::clone(&shared), bindings);
    let worker = Worker::spawn(shared)?;
    Ok((bridge, worker))
}
