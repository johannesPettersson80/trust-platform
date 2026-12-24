//! Shared truST runtime services (specification 34, ARCH-11 and ARCH-14): the runtime components
//! above the engine that every target runs, built without an operating system.
//!
//! [`protocol`] holds the control connection's request and response envelope, [`access`] its
//! access rights and [`dispatch`] the request pipeline. [`capabilities`] renders the device
//! descriptor and last reset of the `capabilities` operation. [`status`], [`events`], [`metrics`]
//! and [`resource`] answer the status, event and resource operations and hold the supervisor's
//! decisions. [`live_values`] holds the queues of pending writes and active forces that a control
//! surface applies at the next cycle boundary. [`ports`] names what a platform supplies.
//! [`runner`] is the single-thread resource loop of a device without an operating system, and
//! [`link`] the framing and reply handling of its control link over a byte stream.
//! [`transfer`] carries a request or reply longer than the frame in parts (PORT-05). [`cycle_step`]
//! answers `cycle.step`, the stepped scans of a stopped program, and [`clock`] `clock.set`, the
//! time a device without a battery-held clock takes from the computer that talks to it.
//! [`installation`] checks the `TRSTA001` and `TRSTA002` containers a chip holds its installed
//! program in before any payload is exposed. [`loading`] installs a program into the two slots of
//! the program store and selects the installed one after a reset, and [`project_clients`] is what an
//! install brings of its project beside the program. [`identify`] makes a runtime show where it is
//! by blinking one output. Transports, threads, files, clocks and host state
//! stay in the platform that composes these services.

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(clippy::module_name_repetitions)]

extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod access;
pub mod capabilities;
pub mod chip;
pub mod choices;
pub mod clock;
pub mod cycle_step;
pub mod debug;
pub mod device_settings;
pub mod dispatch;
pub mod events;
pub mod firmware;
pub mod flash_record;
pub mod identify;
pub mod installation;
pub mod io_drivers;
pub mod link;
pub mod live_values;
pub mod loading;
pub mod method_call;
pub mod metrics;
pub mod ports;
pub mod project_clients;
pub mod protocol;
pub mod resource;
pub mod runner;
pub mod service_heartbeat;
pub mod settings;
pub mod simulation;
pub mod simulator_advance;
pub mod simulator_replay;
pub mod sockets;
pub mod status;
pub mod trace;
pub mod transfer;
pub mod variables;
pub mod variables_write;

#[cfg(test)]
mod tests;
