use super::*;

include!("runtime/models.rs");
include!("runtime/base.rs");
include!("runtime/identify.rs");
include!("runtime/transport.rs");
include!("runtime/realtime.rs");
include!("runtime/openot.rs");
include!("runtime/observability.rs");
include!("runtime/ads.rs");
include!("runtime/ads_server.rs");
include!("runtime/enip.rs");
include!("runtime/opcua_client.rs");
include!("runtime/s7.rs");
include!("runtime/opcua.rs");
include!("runtime/entry.rs");
include!("runtime/util.rs");

#[cfg(test)]
#[path = "runtime/duration_tests.rs"]
mod duration_tests;

#[cfg(test)]
#[path = "runtime/values_tests.rs"]
mod values_tests;
