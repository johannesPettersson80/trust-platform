//! OPC UA interoperability profile and IEC type mapping helpers.

#![allow(missing_docs)]

use std::path::Path;
use std::sync::Arc;
#[cfg(feature = "opcua-wire")]
use std::sync::Mutex;

use smol_str::SmolStr;

use crate::debug::DebugSnapshot;
use crate::error::RuntimeError;
use crate::value::Value;

#[cfg(feature = "opcua-wire")]
use ::opcua::client::prelude::{AttributeService, ViewService};
#[cfg(feature = "opcua-wire")]
use glob::Pattern;
#[cfg(feature = "opcua-wire")]
use std::collections::HashMap;
#[cfg(feature = "opcua-wire")]
use std::path::PathBuf;
#[cfg(feature = "opcua-wire")]
use std::time::{Duration as StdDuration, Instant};

include!("contracts.rs");
include!("mapping.rs");
include!("wire.rs");
include!("client.rs");
include!("client_cache.rs");
include!("client_bridge.rs");
mod client_cycle_port;
mod client_declarations;
mod client_endpoints;
mod client_samples;
#[cfg(feature = "opcua-wire")]
mod client_session;
mod client_values;
mod expose_check;
pub use client_declarations::{client_declarations, CLIENT_DECLARATIONS};
#[cfg(feature = "opcua-wire")]
pub(crate) use client_endpoints::endpoint_info_from_wire;
pub use client_endpoints::OpcUaClientEndpointInfo;
#[cfg(feature = "opcua-wire")]
use client_session::{build_opcua_client, connect_opcua_client_session, no_connection};
#[cfg(feature = "opcua-wire")]
pub use client_session::{own_client_certificate, OpcUaClientCertificate};
pub use expose_check::{
    expose_unmatched_event_data, names_matching, publishable_names, unmatched_expose_patterns,
    UnmatchedPatternsReport, EXPOSE_UNMATCHED_EVENT, EXPOSE_UNMATCHED_EVENT_ID,
};
include!("client_worker.rs");

#[cfg(test)]
mod lifecycle_cases;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod url_version_tests;
