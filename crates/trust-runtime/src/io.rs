//! Direct I/O mapping and images.

#![allow(missing_docs)]

use smol_str::SmolStr;

mod modbus;
pub use modbus::ModbusTcpDriver;
mod mqtt;
pub(crate) use mqtt::MqttPoints;
pub use mqtt::{params_in_project, MqttIoDriver};
mod mqtt_tag_mapping;
pub(crate) use mqtt_tag_mapping::unfit_mqtt_tags;
pub use mqtt_tag_mapping::{
    resolve_compiled_mqtt_tag_mappings, takes_tag_mappings, MqttTagLink, MqttTags, TagStorage,
};
mod ethercat;
pub use ethercat::{
    configured_ethercat_modules, discover_ethercat_modules, ethercat_module_kind,
    EthercatDiscoveryInfo, EthercatIoDriver, EthercatModuleInfo, EthercatModuleKind,
    ETHERCAT_MODULES,
};
pub(crate) use ethercat::{ethercat_terminals, EthercatTerminal};
// The drivers that every runtime shares (specification 11 §6.5) run on Linux; elsewhere the
// registry refuses them when they start.
#[cfg(target_os = "linux")]
mod analog;
#[cfg(target_os = "linux")]
mod can;
#[cfg(target_os = "linux")]
mod counter;
pub(crate) mod declared_inputs;
#[cfg(all(test, target_os = "linux"))]
mod fake_sysfs;
mod form_values;
mod gpio;
mod identify;
mod input_overlap;
pub(crate) mod kept_secrets;
mod link_names;
pub mod live_rows;
mod loopback;
mod param_keys;
#[cfg(target_os = "linux")]
mod pwm;
mod registry;
pub(crate) mod sampled;
pub(crate) use form_values::{is_empty_optional, strip_empty_optional_values};
pub use gpio::{discover_gpio_lines, GpioDriver, GpioIdentifyLine, GpioLine, GpioLineInfo};
pub(crate) use identify::IdleOutput;
pub use identify::{
    check_identify_output, check_identify_replacement, check_runtime_identify_output,
    host_identify, safe_outputs_hold_bit, safe_state_holds_bit, HostIdentify, HostIdentifyOutput,
    IdentifyHandle, ImageBit,
};
pub use input_overlap::{input_overlaps, InputOverlap, INPUT_OVERLAP_EVENT};
pub use link_names::{io_link_name, link_protocol};
pub use loopback::LoopbackIoDriver;
pub(crate) use registry::params_text;
pub use registry::{driver_on_a_chip, driver_runs_on, params_toml, IoDriverRegistry};
pub use trust_runtime_services::simulation::is_nonphysical_driver;

use crate::error::RuntimeError;
use crate::memory::IoArea;
use crate::memory::VariableStorage;
use crate::value::Value;
use crate::value::ValueRef;
use trust_hir::TypeId;

include!("io/driver.rs");
include!("io/addressing.rs");
include!("io/coercion.rs");
include!("io/provenance.rs");
include!("io/interface.rs");

#[cfg(test)]
#[path = "io/provenance_contract_tests.rs"]
mod provenance_contract_tests;
