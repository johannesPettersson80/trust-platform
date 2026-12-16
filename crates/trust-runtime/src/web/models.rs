//! Shared data models for web route handlers.

#![allow(missing_docs)]

use serde::{Deserialize, Serialize};

use crate::runtime_cloud::contracts::ReasonCode;
use crate::runtime_cloud::link_policy::{
    RuntimeCloudLinkTransport, RuntimeCloudLinkTransportPreference,
};
use crate::runtime_cloud::routing::RuntimeCloudActionPreflight;

#[derive(Debug, Deserialize)]
pub(super) struct SetupApplyRequest {
    #[serde(alias = "bundle_path")]
    pub(super) project_path: Option<String>,
    pub(super) resource_name: Option<String>,
    pub(super) cycle_ms: Option<u64>,
    pub(super) driver: Option<String>,
    pub(super) write_system_io: Option<bool>,
    pub(super) overwrite_system_io: Option<bool>,
    pub(super) use_system_io: Option<bool>,
}

/// The body of `POST /api/rollback`; an empty body is the request without a restart.
#[derive(Debug, Default, Deserialize)]
pub(super) struct RollbackRequest {
    pub(super) restart: Option<String>,
    /// The deployment hold that the client holds (specification 34 §11.2, "The deployment hold"). A
    /// `hold` that is not a string, `null` among them, makes the body malformed.
    #[serde(default, deserialize_with = "super::deploy::hold_text")]
    pub(super) hold: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct IoConfigRequest {
    pub(super) driver: Option<String>,
    pub(super) params: Option<serde_json::Value>,
    pub(super) drivers: Option<Vec<IoDriverConfigRequest>>,
    pub(super) safe_state: Option<Vec<IoSafeStateEntry>>,
    pub(super) use_system_io: Option<bool>,
}

/// A save of the I/O configuration through the Web IDE's route: the configuration and the revision
/// of `io.toml` that the caller read (specification 11, I/O configuration routes).
#[derive(Debug, Deserialize)]
pub(super) struct IdeIoConfigWriteRequest {
    /// The revision that the caller read; a request without one is refused, so that a client that
    /// could not read the configuration never saves one over it.
    #[serde(default)]
    pub(super) expected_revision: Option<String>,
    #[serde(flatten)]
    pub(super) config: IoConfigRequest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct IoDriverConfigRequest {
    pub(super) name: String,
    pub(super) params: Option<serde_json::Value>,
    /// Whether the runtime starts the driver; a driver that names none keeps the flag of its
    /// stored driver (specification 11, I/O configuration routes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) enabled: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct IoConfigResponse {
    pub(super) driver: String,
    pub(super) params: serde_json::Value,
    pub(super) drivers: Vec<IoDriverConfigResponse>,
    pub(super) safe_state: Vec<IoSafeStateEntry>,
    pub(super) supported_drivers: Vec<String>,
    pub(super) source: String,
    pub(super) use_system_io: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct IoDriverConfigResponse {
    pub(super) name: String,
    pub(super) params: serde_json::Value,
    /// Whether the runtime starts the driver (`enabled` of its `[[io.drivers]]` entry). A read
    /// gives it for every driver; the runtime-cloud proxy passes on a remote runtime's answer that
    /// gives none without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) enabled: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct IdeSessionRequest {
    pub(super) role: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeProjectOpenRequest {
    pub(super) path: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeProjectCreateRequest {
    pub(super) name: String,
    pub(super) location: String,
    pub(super) template: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeWriteRequest {
    pub(super) path: String,
    /// The version of the file that the caller read, or `null` when it found no file there: the
    /// write then creates the file (specification 11, 6.8.1e). The field is required, so that a
    /// request that forgets the version never creates a file.
    #[serde(deserialize_with = "Option::deserialize")]
    pub(super) expected_version: Option<u64>,
    /// The save's own id, which recognises the save when it is sent again.
    #[serde(default)]
    pub(super) save_id: Option<String>,
    pub(super) content: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeFsCreateRequest {
    pub(super) path: String,
    pub(super) kind: Option<String>,
    pub(super) content: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeFsRenameRequest {
    pub(super) path: String,
    pub(super) new_path: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeFsDeleteRequest {
    pub(super) path: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeDiagnosticsRequest {
    pub(super) path: String,
    pub(super) content: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RuntimeCloudDesiredWriteRequest {
    pub(super) api_version: String,
    pub(super) actor: String,
    pub(super) desired: serde_json::Value,
    pub(super) expected_revision: Option<u64>,
    pub(super) expected_etag: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RuntimeCloudLinkTransportSetRequest {
    pub(super) api_version: String,
    pub(super) actor: String,
    pub(super) source: String,
    pub(super) target: String,
    pub(super) transport: RuntimeCloudLinkTransport,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct RuntimeCloudLinkTransportSetResponse {
    pub(super) ok: bool,
    pub(super) preference: Option<RuntimeCloudLinkTransportPreference>,
    pub(super) denial_code: Option<ReasonCode>,
    pub(super) error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RuntimeCloudRolloutCreateRequest {
    pub(super) api_version: String,
    pub(super) actor: String,
    pub(super) target_runtimes: Vec<String>,
    pub(super) desired_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RuntimeCloudControlProxyRequest {
    pub(super) api_version: String,
    pub(super) actor: String,
    pub(super) target_runtime: String,
    pub(super) control_request: RuntimeCloudControlProxyControlRequest,
}

#[derive(Debug, Deserialize)]
pub(super) struct RuntimeCloudIoConfigProxyRequest {
    pub(super) api_version: String,
    pub(super) actor: String,
    pub(super) target_runtime: String,
    pub(super) driver: Option<String>,
    pub(super) params: Option<serde_json::Value>,
    pub(super) drivers: Option<Vec<IoDriverConfigRequest>>,
    pub(super) safe_state: Option<Vec<IoSafeStateEntry>>,
    pub(super) use_system_io: Option<bool>,
}

impl RuntimeCloudIoConfigProxyRequest {
    pub(super) fn to_io_config_request(&self) -> IoConfigRequest {
        IoConfigRequest {
            driver: self.driver.clone(),
            params: self.params.clone(),
            drivers: self.drivers.clone(),
            safe_state: self.safe_state.clone(),
            use_system_io: self.use_system_io,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct RuntimeCloudControlProxyControlRequest {
    #[serde(rename = "type")]
    pub(super) r#type: String,
    pub(super) params: Option<serde_json::Value>,
    pub(super) request_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeFormatRequest {
    pub(super) path: String,
    pub(super) content: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdePositionRequest {
    pub(super) line: u32,
    pub(super) character: u32,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeHoverRequest {
    pub(super) path: String,
    pub(super) content: Option<String>,
    pub(super) position: IdePositionRequest,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeDocumentHighlightRequest {
    pub(super) path: String,
    pub(super) content: Option<String>,
    pub(super) position: IdePositionRequest,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeCompletionRequest {
    pub(super) path: String,
    pub(super) content: Option<String>,
    pub(super) position: IdePositionRequest,
    pub(super) limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeReferencesRequest {
    pub(super) path: String,
    pub(super) content: Option<String>,
    pub(super) position: IdePositionRequest,
    pub(super) include_declaration: Option<bool>,
}

/// The body of `POST /api/ide/rename`: Rename symbol runs on the saved files, so it carries the
/// open tabs that still hold unsaved changes instead of a text of its own (specification 11,
/// 6.8.1e).
#[derive(Debug, Deserialize)]
pub(super) struct IdeRenameRequest {
    pub(super) path: String,
    pub(super) position: IdePositionRequest,
    pub(super) new_name: String,
    #[serde(default)]
    pub(super) unsaved: Vec<super::ide::UnsavedTab>,
}

#[derive(Debug, Deserialize)]
pub(super) struct IdeFrontendTelemetryRequest {
    pub(super) bootstrap_failures: Option<u64>,
    pub(super) analysis_timeouts: Option<u64>,
    pub(super) autosave_failures: Option<u64>,
}

#[derive(Debug, Clone)]
pub(super) struct IdeTaskJob {
    pub(super) job_id: u64,
    pub(super) kind: String,
    pub(super) status: String,
    pub(super) success: Option<bool>,
    pub(super) output: String,
    pub(super) started_ms: u64,
    pub(super) finished_ms: Option<u64>,
    /// A deployment that the runtime refused for the bindings of its HMI that the new program
    /// breaks, and for nothing else, so that it may run again accepting them (specification 11,
    /// "Unified Web IDE deploy contract").
    pub(super) accept_broken_bindings_offered: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct IdeTaskLocation {
    pub(super) path: String,
    pub(super) line: u32,
    pub(super) column: u32,
    pub(super) message: String,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct IdeTaskSnapshot {
    pub(super) job_id: u64,
    pub(super) kind: String,
    pub(super) status: String,
    pub(super) success: Option<bool>,
    pub(super) output: String,
    pub(super) locations: Vec<IdeTaskLocation>,
    pub(super) started_ms: u64,
    pub(super) finished_ms: Option<u64>,
    pub(super) accept_broken_bindings_offered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct IoSafeStateEntry {
    pub(super) address: String,
    pub(super) value: String,
}

#[derive(Debug, Serialize)]
pub(super) struct SetupDefaultsResponse {
    pub(super) project_path: String,
    pub(super) resource_name: String,
    pub(super) cycle_ms: u64,
    pub(super) driver: String,
    pub(super) supported_drivers: Vec<String>,
    pub(super) use_system_io: bool,
    pub(super) system_io_exists: bool,
    pub(super) write_system_io: bool,
    pub(super) needs_setup: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct RuntimeCloudDispatchTargetResult {
    pub(super) runtime_id: String,
    pub(super) ok: bool,
    pub(super) denial_code: Option<ReasonCode>,
    pub(super) denial_reason: Option<String>,
    pub(super) audit_id: Option<String>,
    pub(super) response: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct RuntimeCloudDispatchResponse {
    pub(super) api_version: String,
    pub(super) request_id: String,
    pub(super) connected_via: String,
    pub(super) acting_on: Vec<String>,
    pub(super) dry_run: bool,
    pub(super) ok: bool,
    pub(super) preflight: RuntimeCloudActionPreflight,
    pub(super) results: Vec<RuntimeCloudDispatchTargetResult>,
}
