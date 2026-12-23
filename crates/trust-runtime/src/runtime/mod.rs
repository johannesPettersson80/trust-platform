//! Runtime core modules: the compiled program a computer runs (specification 44 §8.8) and the
//! subsystems around its scan.

#![allow(missing_docs)]

mod ads_subsystem;
mod bound_global;
mod builder;
mod client_link;
pub(crate) mod communication_worker;
mod compiled;
#[cfg(test)]
mod critical_section_tests;
mod enip_message_subsystem;
mod enip_subsystem;
mod hmi_methods;
pub(crate) mod hmi_stale;
mod hmi_subsystem;
#[cfg(test)]
mod identify_cycle_tests;
mod io_subsystem;
mod last_seen;
mod link_subsystem;
pub(crate) mod metadata;
mod metrics_subsystem;
mod opcua_client_subsystem;
#[cfg(unix)]
mod openot_alarm_records;
mod openot_telemetry;
pub mod program_access;
mod s7_blocks;
mod s7_subsystem;
#[cfg(test)]
mod safe_state_publish_tests;
mod socket_subsystem;
mod standstill;
#[cfg(test)]
mod test_fixtures;
pub(crate) mod types;
mod watchdog_subsystem;

#[cfg(test)]
pub(crate) use bound_global::test_support::{Interrupted, NamedGlobals};
pub use bound_global::BoundGlobal;
pub(crate) use bound_global::{write_noted, GlobalPort};
pub use builder::RuntimeBuilder;
pub(crate) use client_link::ClientLink;
pub(crate) use communication_worker::CommunicationWorker;
pub use compiled::flight::FlightSettings;
pub(crate) use compiled::trace::lock as lock_traces;
#[cfg(test)]
pub(crate) use compiled::trace::{ended_trace, record_cycles};
pub use compiled::trace::{new_traces, trace_file_name, utc_file_name, SharedTraces, TraceSlot};
use compiled::UnfitVariable;
pub use compiled::{
    CompiledDebugger, CompiledRuntime, CompiledState, CompiledVariable, NamedVariable, ProgramNames,
};
pub(crate) use hmi_methods::InvocationError;
pub(crate) use last_seen::LastSeen;
#[cfg(test)]
pub(crate) use link_subsystem::LinkReading;
pub(crate) use link_subsystem::LinkState;
pub use metadata::RuntimeMetadata;
pub use program_access::{Access, Located, PathError, ProgramRead, ProgramWrite, View, Walk};
pub use socket_subsystem::{
    diagnose_link, new_traffic, LinkTimes, LinkView, SharedTraffic, TrafficStore,
};
pub(crate) use standstill::Standstill;
#[cfg(test)]
pub(crate) use test_fixtures::{bound_runtime, empty_runtime};
pub use trust_runtime_core::retain::{RestartMode, RetainPolicy};
pub use types::RetainSnapshot;
