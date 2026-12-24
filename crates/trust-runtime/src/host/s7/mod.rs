//! Siemens S7 communication, PUT/GET over ISO-on-TCP (specification 51): the `s7.toml` file, each
//! connection's worker thread, and the cyclic exchange of its points with the program's globals.
//! The protocol's bytes are the crate `trust-s7`'s; this module owns the connections, their threads
//! and their time.
#![allow(missing_docs)]

mod binding;
mod blocks;
mod bridge;
mod config;
mod exchange;
mod failure;
#[cfg(test)]
pub(crate) mod fake;
mod history;
mod session;
mod shared;
mod status;
mod values;
mod worker;

pub use config::{
    parse_s7_toml, Access, Route, S7Config, S7ConfigError, S7Connection, S7Point, SHORTEST_RETRY_MS,
};
pub use history::Counts;
pub use shared::{LinkKind, Quality};
pub use status::{S7LinkStatus, S7PointStatus};

pub(crate) use binding::resolve as resolve_bindings;
pub(crate) use blocks::{Order, Outcome};
pub(crate) use bridge::{Binding, Bridge};
pub(crate) use failure::Failure;
pub(crate) use session::{keep_alive, peek_idle};
pub(crate) use shared::Shared;
pub(crate) use worker::{respawn, spawn, AllowList};
