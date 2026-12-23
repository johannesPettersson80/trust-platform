//! Runtime bundle configuration loading.

#![allow(missing_docs)]

use std::path::{Path, PathBuf};

use glob::Pattern;
use indexmap::IndexMap;
use serde::Deserialize;
use smol_str::SmolStr;
use trust_runtime_services::events::{EVENT_STORE_CAPACITY_MAX, EVENT_STORE_CAPACITY_MIN};

use crate::ads::server::{AdsServerClientConfig, AdsServerRuntimeConfig, AdsServerSourcePin};
use crate::error::RuntimeError;
use crate::execution_backend::ExecutionBackendSource;
use crate::historian::{AlertRule, HistorianConfig, RecordingMode};
use crate::io::{IoAddress, IoSafeState, IoSize};
use crate::linux_rt::{LinuxRtConfig, LinuxRtSchedulerPolicy};
use crate::opcua::{
    OpcUaMessageSecurityMode, OpcUaRuntimeConfig, OpcUaSecurityPolicy, OpcUaSecurityProfile,
};
use crate::simulation::SimulationConfig;
use crate::value::Duration;
use crate::value::Value;
use crate::watchdog::{FaultPolicy, HangAction, RetainMode, WatchdogAction, WatchdogPolicy};

mod connections_edit;
/// The runtimes that this computer manages under a fleet root: `fleet.toml`, their control
/// tokens and their status.
pub mod fleet_manifest;
mod identify;
mod io_driver_edit;
mod io_driver_list_edit;
mod io_place_edit;
mod key_edit;
mod key_removal;
mod parser;
mod project_edit;
mod refusal;
mod table_set;
mod when_used;
pub(crate) use project_edit::original_layout;
pub use project_edit::{
    device_settings_schema, edit_project_lists, edit_project_settings, validate_device_settings,
};
pub(crate) mod values;
/// The truST runtime projects of a folder.
pub mod workspace_projects;

use choices::Choice;
pub(crate) use connections_edit::set_connections;
pub use identify::IdentifyOutputConfig;
pub(crate) use io_driver_edit::set_io_driver_params;
pub(crate) use io_driver_list_edit::{
    add_io_driver, push_list_entry, remove_io_driver, remove_list_entry, replace_io_drivers,
    set_driver_enabled, BOTH_DRIVER_FORMS,
};
pub(crate) use io_place_edit::{place_io_values, ValuePlace};
pub use key_edit::{edit_runtime_toml_keys, RuntimeTomlKey, RuntimeTomlValue};
pub use key_removal::remove_runtime_toml_key;
pub(crate) use parser::{connect_entry, listen_entry, ListenValue};
pub use parser::{io_driver_settings_schema, io_toml_schema, runtime_toml_schema, ControlMode};
pub(crate) use refusal::Refused;
pub use refusal::{
    ads_toml_refusal, enip_toml_refusal, io_toml_refusal, opcua_client_toml_refusal,
    runtime_toml_refusal, s7_toml_refusal, simulation_toml_refusal, ConfigRefusal,
};
/// The values of the settings of fixed choices, which the hover of each configuration file lists.
pub use trust_runtime_services::choices;
pub use when_used::read_at_launch;

#[cfg(unix)]
pub const SYSTEM_IO_CONFIG_PATH: &str = "/etc/trust/io.toml";
#[cfg(windows)]
pub const SYSTEM_IO_CONFIG_PATH: &str = r"C:\ProgramData\truST\io.toml";

include!("config/contracts.rs");
include!("config/loaders.rs");

#[cfg(test)]
mod s7_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod identify_tests;

#[cfg(test)]
mod cloud_site_tests;

#[cfg(test)]
mod persistence_tls_tests;

#[cfg(test)]
mod openot_ring_tests;
#[cfg(test)]
mod persistence_ca_tests;
#[cfg(test)]
mod safe_state_tests;
