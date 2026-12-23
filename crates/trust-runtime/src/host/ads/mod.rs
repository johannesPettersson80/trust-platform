//! Beckhoff ADS client integration contracts.

#![allow(missing_docs)]

use crate::error::RuntimeError;

pub mod client;
pub mod contracts;
mod descriptors;
pub mod diagnostics;
pub mod generate;
mod identity;
pub mod mock;
pub mod onboarding;
pub mod server;
pub mod transport;
pub mod validate;
mod values;

#[cfg(feature = "ads-wire")]
pub mod backend_ads_rs;
#[cfg(feature = "ads-wire")]
mod backend_host;
#[cfg(feature = "ads-wire")]
mod backend_windows;

#[cfg(test)]
mod tests;

pub use backend_ads_rs::{AdsRsTimeouts, AdsRsTransport};
#[cfg(feature = "ads-wire")]
pub use backend_host::{HostAdsBackendKind, HostAdsClient};
pub use client::{
    resolve_compiled_bindings, AdsBinding, AdsBridgeError, AdsConnectionBridge, AdsConnectionState,
    AdsConnectionWorker, AdsLiveValue, AdsWorkerThread,
};
pub(crate) use contracts::read_ads_toml;
pub use contracts::{
    ads_toml_schema, parse_ads_toml, validate_ads_config_local_identity, AdsClientConfig,
    AdsConnectionConfig, AdsPointConfig,
};
pub use generate::{generate_ads_interface, AdsGeneratedInterface, AdsInterfaceError};
#[cfg(feature = "ads-wire")]
pub use identity::canonicalize_ams_net_id;
pub use mock::MockAdsTransport;
pub use transport::{
    AdsDeviceState, AdsHandleRequest, AdsIndexRead, AdsIndexReadError, AdsNotificationMode,
    AdsNotificationSample, AdsPointAddress, AdsReadResult, AdsResolvedHandle, AdsSubscribeRequest,
    AdsSubscription, AdsTransport, AdsTransportError, AdsWriteRequest,
};
pub use validate::{
    validate_ads_interface_offline, AdsOfflineValidationReport, AdsValidationError,
};
