//! Embedded browser UI server.

#![allow(missing_docs)]

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read};
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use qrcode::{render::svg, QrCode};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use smol_str::SmolStr;
use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::config::{
    load_system_io_config, IoConfig, IoDriverConfig, RuntimeCloudProfile, RuntimeCloudWanAllowRule,
    RuntimeConfig, WebAuthMode, WebConfig,
};
use crate::control::ControlState;
use crate::debug::dap::format_value;
use crate::discovery::DiscoveryState;
use crate::error::RuntimeError;
use crate::io::IoDriverRegistry;
use crate::runtime_cloud::config_policy::{
    RuntimeCloudConfigAgentState, RuntimeCloudConfigSnapshot, RuntimeCloudConfigWriteError,
};
use crate::runtime_cloud::contracts::{
    evaluate_compatibility, ContractCompatibility, ReasonCode, RUNTIME_CLOUD_API_VERSION,
};
use crate::runtime_cloud::ha::{
    parse_action_ha_request, RuntimeCloudHaCoordinator, RuntimeCloudHaDecision,
    RuntimeCloudHaDispatchGate, RuntimeCloudHaDispatchRecord, RuntimeCloudHaDispatchTicket,
    RuntimeCloudHaRequest,
};
use crate::runtime_cloud::link_policy::{
    RuntimeCloudLinkTransport, RuntimeCloudLinkTransportPreference, RuntimeCloudLinkTransportState,
};
use crate::runtime_cloud::profile_policy::{
    runtime_cloud_apply_profile_policy, runtime_cloud_profile_precondition,
};
use crate::runtime_cloud::projection::{
    presence_record_from_observation, project_runtime_cloud_state, runtime_cloud_peer_appears_live,
    ChannelState, ChannelType, FleetEdge, RuntimeCloudUiState, RuntimePresenceRecord, UiContext,
    UiMode, RUNTIME_CLOUD_STALE_TIMEOUT_NS,
};
use crate::runtime_cloud::rollout_policy::{
    RuntimeCloudRolloutActionResponse, RuntimeCloudRolloutConfigView,
    RuntimeCloudRolloutManagerState, RuntimeCloudRolloutRecord,
};
use crate::runtime_cloud::routing::{
    map_action_to_control_request, preflight_action, RuntimeCloudActionPreflight,
    RuntimeCloudActionRequest, RuntimeCloudPreflightContext, RuntimeCloudTargetStatus,
};
use crate::security::{constant_time_eq, pairing::PairingStore, AccessRole, TlsMaterials};
use crate::setup::SetupOptions;

mod ads_routes;
mod auth_helpers;
mod aux_routes;
mod config_ui_routes;
mod deploy;
mod deploy_audit;
mod deploy_here;
mod hmi_alarms;
mod hmi_command;
mod hmi_deploy;
mod hmi_display;
mod hmi_operate;
mod hmi_program_check;
mod http_post_policy;
pub mod ide;
mod ide_deploy;
mod ide_routes;
mod ide_tasks;
mod models;
mod ops_routes;
mod peer_tls;
mod project_files;
mod request_dispatch;
pub mod pairing {
    pub use crate::security::pairing::*;
}
mod io_config_edit;
mod io_form_save;
mod io_secrets;
mod runtime_cloud_dispatch;
mod runtime_cloud_helpers;
mod runtime_cloud_routes;
mod runtime_cloud_state;
mod runtime_web_origin;
mod server;
mod setup_admission;
mod setup_support;
mod ui_routes;
mod web_helpers;

use ads_routes::{handle_ads_route, AdsRouteContext, AdsRouteOutcome};
use auth_helpers::*;
use aux_routes::{
    handle_aux_route, normalize_proxy_response, proxy_remote_post, AuxRouteContext,
    AuxRouteOutcome, ProxyBasicAuth,
};
use config_ui_routes::{handle_config_ui_route, ConfigUiRouteContext, ConfigUiRouteOutcome};
use deploy::DeployRequest;
use hmi_deploy::{handle_hmi_deploy_route, HmiDeployContext, HmiDeployOutcome};
pub use hmi_display::{drawing_assets, placed_faceplates};
use hmi_display::{handle_hmi_route, HmiRouteContext, HmiRouteOutcome};
pub use hmi_operate::SESSION_COOKIE as HMI_SESSION_COOKIE;
use hmi_operate::{handle_hmi_operate_route, HmiOperateContext, HmiOperateOutcome};
use http_post_policy::{
    api_post_policy_check, json_body_error_response, post_to_runtime, read_json_body,
    read_optional_json_body,
};
use ide::{
    IdeError, IdeRole, IdeSyncRequest, IdeTaskRequest, UnsavedTab, WebIdeFrontendTelemetry,
    WebIdeState,
};
use ide_routes::{handle_ide_route, IdeRouteContext, IdeRouteOutcome};
use ide_tasks::*;
use io_config_edit::{edit_io_config_at_revision, ConfigIoEditRequest, IdeIoEditRequest};
use models::*;
use ops_routes::{handle_ops_route, OpsRouteContext, OpsRouteOutcome};
use runtime_cloud_dispatch::{
    runtime_cloud_denied_results, runtime_cloud_preflight_for_action,
    runtime_cloud_target_control_url, runtime_cloud_target_web_base_url,
    RuntimeCloudPreflightPolicy,
};
use runtime_cloud_helpers::*;
use runtime_cloud_routes::{
    handle_runtime_cloud_route, RuntimeCloudRouteContext, RuntimeCloudRouteOutcome,
};
use runtime_cloud_state::*;
use runtime_web_origin::runtime_web_origin;
pub use server::{start_web_server, start_web_server_with_mode, WebServer};
pub use setup_admission::{browser_setup_admission, browser_setup_body};
use setup_support::*;
use ui_routes::{handle_ui_route, UiRouteOutcome};
use web_helpers::*;

/// The revision that this process's web interface gives the configuration text `text`: the
/// lowercase hexadecimal HMAC-SHA-256 of the text under the key of this run (specification 11,
/// configuration revisions). It names one text while the process runs, and tells nothing of a
/// secret that an answer redacts beside it.
#[must_use]
pub fn configuration_revision(text: &str) -> String {
    text_revision(text)
}

const CYTOSCAPE_JS: &str = include_str!("web/ui/modules/cytoscape.min.js");
const IDE_HTML: &str = include_str!("web/ui/ide.html");
const ADS_SETUP_HTML: &str = include_str!("web/ui/ads_setup.html");
const ADS_SETUP_CSS: &str = include_str!("web/ui/ads_setup.css");
const ADS_SETUP_JS: &str = include_str!("web/ui/ads_setup.js");
const BASE_CSS: &str = include_str!("web/ui/chunks/base-css/base-01.css");
const IDE_TABS_JS: &str = include_str!("web/ui/modules/ide-tabs.js");
const IDE_CSS: &str = concat!(
    include_str!("web/ui/chunks/ide-css/ide-01.css"),
    include_str!("web/ui/chunks/ide-css/ide-02.css"),
    include_str!("web/ui/chunks/ide-css/ide-03.css"),
    include_str!("web/ui/chunks/ide-css/ide-04.css"),
    include_str!("web/ui/chunks/ide-css/ide-05.css"),
    include_str!("web/ui/chunks/ide-css/ide-06.css"),
    include_str!("web/ui/chunks/ide-css/ide-07.css"),
    include_str!("web/ui/chunks/ide-css/ide-08.css"),
    include_str!("web/ui/chunks/ide-css/ide-09.css"),
);
const IDE_JS: &str = include_str!("web/ui/ide.js");
const IDE_SHELL_JS: &str = include_str!("web/ui/modules/ide-shell.js");
const IDE_EDITOR_JS: &str = include_str!("web/ui/modules/ide-editor.js");
const IDE_EDITOR_LANGUAGE_JS: &str = include_str!("web/ui/modules/ide-editor-language.js");
const IDE_EDITOR_RUNTIME_JS: &str = include_str!("web/ui/modules/ide-editor-runtime.js");
const IDE_EDITOR_PANE_JS: &str = include_str!("web/ui/modules/ide-editor-pane.js");
const IDE_WORKSPACE_JS: &str = include_str!("web/ui/modules/ide-workspace.js");
const IDE_WORKSPACE_TREE_JS: &str = include_str!("web/ui/modules/ide-workspace-tree.js");
const IDE_WORKSPACE_FILES_JS: &str = include_str!("web/ui/modules/ide-workspace-files.js");
const IDE_WORKSPACE_BROWSE_JS: &str = include_str!("web/ui/modules/ide-workspace-browse.js");
const IDE_OBSERVABILITY_JS: &str = include_str!("web/ui/modules/ide-observability.js");
const IDE_COMMANDS_JS: &str = include_str!("web/ui/modules/ide-commands.js");
const IDE_HARDWARE_JS: &str = include_str!("web/ui/modules/ide-hardware.js");
const IDE_ONLINE_JS: &str = include_str!("web/ui/modules/ide-online.js");
const IDE_DEBUG_JS: &str = include_str!("web/ui/modules/ide-debug.js");
const IDE_SETTINGS_JS: &str = include_str!("web/ui/modules/ide-settings.js");
const IDE_LOGS_JS: &str = include_str!("web/ui/modules/ide-logs.js");
const IDE_MONACO_BUNDLE_JS: &str = include_str!("web/ui/assets/ide-monaco.20260215.js");
const IDE_MONACO_BUNDLE_CSS: &str = include_str!("web/ui/assets/ide-monaco.20260215.css");
const IDE_LOGO_SVG: &str = include_str!("web/ui/assets/logo.svg");
/// The byte limit of a JSON request body (specification 11 §6.9.7).
const MAX_JSON_REQUEST_BYTES: usize = 1_048_576;
/// The byte limit of `POST /api/deploy`'s body (specification 11 §6.9.7): a program image of up to
/// 64 MiB, the largest container a computer admits (specification 34 PORT-05), as base64, an HMI
/// bundle, whose JSON form `POST /api/hmi/deploy` reads up to 128 MiB, and the sources and
/// configuration.
const MAX_DEPLOY_REQUEST_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebServerMode {
    Runtime,
    StandaloneIde,
}

impl WebServerMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::StandaloneIde => "standalone-ide",
        }
    }
}
