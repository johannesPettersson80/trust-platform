use std::sync::mpsc;
use std::time::Duration;

use crate::ads::diagnostics::{AdsStatusOverall, AdsStatusReport};
use crate::config::RuntimeCloudProfile;
use crate::io::{IoDriverHealth, IoDriverStatus};
use crate::scheduler::ResourceCommand;

use super::{ControlResponse, ControlState};

mod apply;
pub(crate) use apply::replace_files;
pub use apply::{
    allow_address, restore_project_client_logins, with_declarations, write_project_files,
};
mod browse_symbols;
mod capabilities_discovery;
mod capabilities_plc;
mod contract;
mod discover;
mod probe;
mod schema;
mod search;

pub(crate) use apply::ads_runtime::{ads_runtime_enabled, ensure_ads_runtime_enabled};
pub(super) use schema::protocol_to_driver;

#[cfg(test)]
#[path = "capability_contract_tests.rs"]
mod capability_contract_tests;

const ADS_STATUS_TIMEOUT: Duration = Duration::from_millis(250);

use capabilities_plc::plc_client_capability;
use contract::{
    action, CommCapabilitiesResponse, CommHealth, CommId, CommNextAction, CommNextActionKind,
    CommPlatform, RuntimeCapabilityStatus, COMM_SCHEMA_VERSION,
};

pub(super) fn handle_comm_capabilities(id: u64, state: &ControlState) -> ControlResponse {
    let mut response = build_capabilities_response(state);
    capabilities_discovery::apply_live_health(&mut response, state);
    match serde_json::to_value(response) {
        Ok(value) => ControlResponse::ok(id, value),
        Err(error) => ControlResponse::error(
            id,
            format!("Communication capabilities serialization failed: {error}"),
        ),
    }
}

pub(super) fn handle_comm_schema(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    schema::handle_comm_schema(id, params, state)
}

pub(super) fn handle_comm_apply(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    apply::handle_comm_apply(id, params, state)
}

pub(super) fn handle_comm_discover(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    discover::handle_comm_discover(id, params, state)
}

pub(super) fn handle_comm_browse_symbols(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    browse_symbols::handle_comm_browse_symbols(id, params, state)
}

pub(super) fn handle_comm_search_start(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    search::handle_comm_search_start(id, params, state)
}

pub(super) fn handle_comm_search_status(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    search::handle_comm_search_status(id, params, state)
}

pub(super) fn handle_comm_search_cancel(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    search::handle_comm_search_cancel(id, params, state)
}

pub(super) fn handle_comm_compare(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    search::handle_comm_compare(id, params, state)
}

pub(super) fn handle_comm_test(
    id: u64,
    params: Option<serde_json::Value>,
    project_root: Option<&std::path::Path>,
) -> ControlResponse {
    probe::handle_comm_test(id, params, project_root)
}

pub(super) fn static_comm_schema_value(
    params: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    schema::static_comm_schema_value(params)
}

pub(super) fn apply_project_value(
    project_root: &std::path::Path,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    apply::apply_project_value(project_root, params)
}

pub(super) fn discover_value(
    params: serde_json::Value,
    state: Option<&ControlState>,
) -> Result<serde_json::Value, String> {
    discover::discover_value(params, state)
}

pub(super) fn browse_symbols_value(
    params: serde_json::Value,
    state: Option<&ControlState>,
    project_root: Option<&std::path::Path>,
) -> Result<serde_json::Value, String> {
    browse_symbols::browse_symbols_value(params, state, project_root)
}

pub(super) fn comm_test_probe_value(
    protocol: &str,
    params: serde_json::Value,
    project_root: Option<&std::path::Path>,
) -> serde_json::Value {
    probe::probe_value(protocol, params, project_root)
}

/// The parameters of a new I/O driver `driver`, a canonical name of the driver registry, in the
/// order of the form's fields, as the communication schema gives a new connection of its protocol.
/// `None` where the schema has no I/O protocol for it.
pub(super) fn io_driver_starting_params(driver: &str) -> Option<Vec<(String, serde_json::Value)>> {
    schema::starting_params(driver)
}

pub(super) fn audit_details_for_comm_request(
    kind: &str,
    params: Option<&serde_json::Value>,
) -> Option<serde_json::Value> {
    if matches!(kind, "comm.apply" | "comm.test") {
        params.map(apply::sanitized_apply_audit_details)
    } else if matches!(
        kind,
        "comm.discover" | "comm.browse_symbols" | "comm.search.start"
    ) {
        params.map(sanitize_readonly_comm_audit_details)
    } else {
        None
    }
}

fn sanitize_readonly_comm_audit_details(params: &serde_json::Value) -> serde_json::Value {
    let mut value = params.clone();
    redact_readonly_secrets(&mut value);
    value
}

fn redact_readonly_secrets(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(object) => {
            object.retain(|key, _| !crate::security::is_secret_param_key(key));
            for child in object.values_mut() {
                redact_readonly_secrets(child);
            }
        }
        serde_json::Value::Array(values) => {
            for child in values {
                redact_readonly_secrets(child);
            }
        }
        _ => {}
    }
}

fn build_capabilities_response(state: &ControlState) -> CommCapabilitiesResponse {
    let settings = state.settings.lock().ok().map(|guard| guard.clone());
    let io_health = state
        .io_health
        .lock()
        .ok()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let ads_status = ads_status_report(state);
    let opcua_client_config = state
        .opcua_client_config
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    let opcua_client_status = opcua_client_status_report(state);
    let clients = super::fleet_handlers::fleet_client_status(state);
    let plcs = clients
        .as_ref()
        .map(|clients| clients.industrial.as_slice());
    let board_io = |id, name| {
        io_driver_capability(
            id,
            name,
            cfg!(target_os = "linux"),
            Some(CommPlatform::Linux),
            &io_health,
        )
    };

    let capabilities = vec![
        ads_client_capability(ads_status.as_ref()),
        ads_server_capability(state),
        opcua_capability(settings.as_ref()),
        opcua_client_capability(opcua_client_config.as_ref(), opcua_client_status.as_ref()),
        io_driver_capability(CommId::ModbusTcp, "modbus-tcp", true, None, &io_health),
        io_driver_capability(CommId::Mqtt, "mqtt", true, None, &io_health),
        openot_capability(),
        discovery_capability(settings.as_ref()),
        mesh_capability(settings.as_ref()),
        realtime_capability(state, settings.as_ref()),
        runtime_cloud_capability(settings.as_ref()),
        io_driver_capability(
            CommId::Ethercat,
            "ethercat",
            cfg!(feature = "ethercat-wire"),
            Some(CommPlatform::Unix),
            &io_health,
        ),
        board_io(CommId::Gpio, "gpio"),
        board_io(CommId::Analog, "analog"),
        board_io(CommId::Pwm, "pwm"),
        board_io(CommId::Counter, "counter"),
        board_io(CommId::Can, "can"),
        io_driver_capability(CommId::Simulated, "simulated", true, None, &io_health),
        io_driver_capability(CommId::Loopback, "loopback", true, None, &io_health),
        plc_client_capability(CommId::S7, "s7", plcs),
        plc_client_capability(CommId::Enip, "enip", plcs),
    ];

    CommCapabilitiesResponse {
        schema_version: COMM_SCHEMA_VERSION,
        capabilities,
    }
}

fn ads_client_capability(status: Option<&AdsStatusReport>) -> RuntimeCapabilityStatus {
    let built = cfg!(feature = "ads-wire");
    if !built {
        return capability(
            CommId::Ads,
            false,
            false,
            false,
            None,
            CommHealth::NotInBuild,
            "This runtime was not built with ADS client support.",
            action(
                CommNextActionKind::GetBuildWithFeature,
                "Get a build with ads-wire",
            ),
        );
    }
    let Some(status) = status else {
        return capability(
            CommId::Ads,
            true,
            false,
            false,
            None,
            CommHealth::Degraded,
            "ADS client status is unavailable from the selected runtime.",
            action(CommNextActionKind::DiagnoseAds, "Diagnose ADS"),
        );
    };
    let configured = !matches!(status.overall, AdsStatusOverall::Disabled);
    let health = match status.overall {
        AdsStatusOverall::Healthy => CommHealth::Connected,
        AdsStatusOverall::Degraded | AdsStatusOverall::NotReady | AdsStatusOverall::Unknown => {
            CommHealth::Degraded
        }
        AdsStatusOverall::Faulted => CommHealth::Error,
        AdsStatusOverall::Disabled => CommHealth::NotConfigured,
    };
    capability(
        CommId::Ads,
        true,
        configured,
        matches!(health, CommHealth::Connected),
        None,
        health,
        status.summary.as_str(),
        action_for_health(health, true),
    )
}

fn ads_server_capability(state: &ControlState) -> RuntimeCapabilityStatus {
    let built = cfg!(feature = "ads-server");
    if !built {
        return capability(
            CommId::AdsServer,
            false,
            false,
            false,
            None,
            CommHealth::NotInBuild,
            "This runtime was not built with ADS server support.",
            action(
                CommNextActionKind::GetBuildWithFeature,
                "Get a build with ads-server",
            ),
        );
    }
    let config = state
        .ads_server_config
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default();
    let configured = config.enabled
        || config.listen.is_some()
        || config.ams_net_id.is_some()
        || !config.expose.is_empty()
        || !config.clients.is_empty();
    if !configured {
        return capability(
            CommId::AdsServer,
            true,
            false,
            false,
            None,
            CommHealth::NotConfigured,
            "ADS server is not configured.",
            action(CommNextActionKind::Setup, "Set up ADS server"),
        );
    }
    #[cfg(feature = "ads-server")]
    let running = state
        .ads_server_runtime
        .lock()
        .ok()
        .is_some_and(|guard| guard.is_some());
    #[cfg(not(feature = "ads-server"))]
    let running = false;
    let health = if running {
        CommHealth::Connected
    } else if config.enabled {
        CommHealth::Error
    } else {
        CommHealth::NotConfigured
    };
    let detail = if running {
        "ADS server is listening and serving configured symbols."
    } else if config.enabled {
        "ADS server is configured but no running listener is reported."
    } else {
        "ADS server has partial config but is disabled."
    };
    capability(
        CommId::AdsServer,
        true,
        configured,
        running,
        None,
        health,
        detail,
        action_for_health(health, true),
    )
}

fn opcua_capability(
    settings: Option<&crate::settings::RuntimeSettings>,
) -> RuntimeCapabilityStatus {
    let built = cfg!(feature = "opcua-wire");
    let configured = settings.is_some_and(|settings| {
        settings.opcua.enabled || !settings.opcua.expose.is_empty() || settings.opcua.username_set
    });
    if !built {
        return capability(
            CommId::Opcua,
            false,
            configured,
            false,
            None,
            CommHealth::NotInBuild,
            "This runtime was not built with OPC UA support.",
            action(
                CommNextActionKind::GetBuildWithFeature,
                "Get a build with opcua-wire",
            ),
        );
    }
    if !configured {
        return capability(
            CommId::Opcua,
            true,
            false,
            false,
            None,
            CommHealth::NotConfigured,
            "OPC UA is not configured.",
            action(CommNextActionKind::Setup, "Set up OPC UA"),
        );
    }
    capability(
        CommId::Opcua,
        true,
        true,
        false,
        None,
        CommHealth::Degraded,
        "OPC UA is configured; dedicated live health is not reported yet.",
        action(CommNextActionKind::Setup, "Review OPC UA setup"),
    )
}

fn opcua_client_capability(
    config: Option<&crate::opcua::OpcUaClientConfig>,
    status: Option<&crate::opcua::OpcUaClientStatusReport>,
) -> RuntimeCapabilityStatus {
    let built = cfg!(feature = "opcua-wire");
    let configured = config.is_some_and(|config| !config.connections.is_empty());
    if !built {
        return capability(
            CommId::OpcuaClient,
            false,
            configured,
            false,
            None,
            CommHealth::NotInBuild,
            "This runtime was not built with OPC UA client support.",
            action(
                CommNextActionKind::GetBuildWithFeature,
                "Get a build with opcua-wire",
            ),
        );
    }
    if !configured {
        return capability(
            CommId::OpcuaClient,
            true,
            false,
            false,
            None,
            CommHealth::NotConfigured,
            "OPC UA client is not configured.",
            action(CommNextActionKind::Setup, "Set up OPC UA client"),
        );
    }
    let Some(status) = status else {
        return capability(
            CommId::OpcuaClient,
            true,
            true,
            false,
            None,
            CommHealth::Degraded,
            "OPC UA client status is unavailable from the selected runtime.",
            action(CommNextActionKind::TestConnection, "Test OPC UA client"),
        );
    };
    if status.connections.is_empty() {
        return capability(
            CommId::OpcuaClient,
            true,
            true,
            false,
            None,
            CommHealth::ConfiguredPolicy,
            "OPC UA client is configured; no live read has completed yet.",
            action(CommNextActionKind::TestConnection, "Test OPC UA client"),
        );
    }
    let any_faulted = status
        .connections
        .iter()
        .any(|connection| connection.state == crate::opcua::OpcUaClientConnectionState::Faulted);
    let all_connected = status.connections.iter().all(|connection| {
        connection.state == crate::opcua::OpcUaClientConnectionState::Connected
            && connection.degraded_points == 0
    });
    let health = if all_connected {
        CommHealth::Connected
    } else if any_faulted {
        CommHealth::Error
    } else {
        CommHealth::Degraded
    };
    capability(
        CommId::OpcuaClient,
        true,
        true,
        all_connected,
        None,
        health,
        if all_connected {
            "OPC UA client reads are live."
        } else if any_faulted {
            "One or more OPC UA client connections are faulted."
        } else {
            "OPC UA client is configured but not fully live yet."
        },
        action_for_health(health, false),
    )
}

fn io_driver_capability(
    id: CommId,
    driver_name: &str,
    built: bool,
    platform: Option<CommPlatform>,
    health: &[IoDriverStatus],
) -> RuntimeCapabilityStatus {
    if !built {
        return capability(
            id,
            false,
            false,
            false,
            platform,
            CommHealth::NotInBuild,
            "This runtime/platform does not include this driver.",
            action(
                CommNextActionKind::GetBuildWithFeature,
                "Get a compatible build",
            ),
        );
    }
    let canonical_driver_name = driver_name.replace('_', "-");
    let matching = health
        .iter()
        .filter(|entry| {
            entry
                .name
                .replace('_', "-")
                .eq_ignore_ascii_case(&canonical_driver_name)
        })
        .collect::<Vec<_>>();
    if matching.is_empty() {
        return capability(
            id,
            true,
            false,
            false,
            platform,
            CommHealth::NotConfigured,
            "No live driver instance is configured for this protocol.",
            action(CommNextActionKind::Setup, "Set up driver"),
        );
    }
    let (comm_health, detail) = if let Some(error) = matching.iter().find_map(|driver| {
        if let IoDriverHealth::Faulted { error } = &driver.health {
            Some(error)
        } else {
            None
        }
    }) {
        (CommHealth::Error, format!("Driver faulted: {error}"))
    } else if let Some(error) = matching.iter().find_map(|driver| {
        if let IoDriverHealth::Degraded { error } = &driver.health {
            Some(error)
        } else {
            None
        }
    }) {
        (CommHealth::Degraded, format!("Driver is degraded: {error}"))
    } else {
        (
            CommHealth::Connected,
            "All driver instances are healthy.".to_string(),
        )
    };
    capability(
        id,
        true,
        true,
        matches!(comm_health, CommHealth::Connected),
        platform,
        comm_health,
        detail,
        action_for_health(comm_health, false),
    )
}

fn openot_capability() -> RuntimeCapabilityStatus {
    let built = cfg!(unix);
    capability(
        CommId::Openot,
        built,
        false,
        false,
        Some(CommPlatform::Unix),
        if built {
            CommHealth::NotConfigured
        } else {
            CommHealth::NotInBuild
        },
        if built {
            "OpenOT telemetry config is not exposed to Communication capabilities yet."
        } else {
            "OpenOT telemetry requires a Unix shared-memory runtime build."
        },
        if built {
            action(CommNextActionKind::Setup, "Set up OpenOT")
        } else {
            action(
                CommNextActionKind::GetBuildWithFeature,
                "Use a Unix runtime",
            )
        },
    )
}

fn discovery_capability(
    settings: Option<&crate::settings::RuntimeSettings>,
) -> RuntimeCapabilityStatus {
    let configured = settings.is_some_and(|settings| settings.discovery.enabled);
    if configured {
        capability(
            CommId::Discovery,
            true,
            true,
            false,
            None,
            CommHealth::Degraded,
            "Runtime discovery is configured; its live health is reported in this entry.",
            action(CommNextActionKind::Setup, "Review discovery setup"),
        )
    } else {
        capability(
            CommId::Discovery,
            true,
            false,
            false,
            None,
            CommHealth::NotConfigured,
            "Runtime discovery is not configured.",
            action(CommNextActionKind::Setup, "Set up discovery"),
        )
    }
}

fn mesh_capability(settings: Option<&crate::settings::RuntimeSettings>) -> RuntimeCapabilityStatus {
    let configured = settings.is_some_and(|settings| {
        settings.mesh.enabled
            || !settings.mesh.connect.is_empty()
            || !settings.mesh.publish.is_empty()
    });
    if configured {
        capability(
            CommId::Mesh,
            true,
            true,
            false,
            None,
            CommHealth::Degraded,
            "Mesh/Zenoh is configured; its live peer health is reported in this entry.",
            action(CommNextActionKind::Setup, "Review mesh setup"),
        )
    } else {
        capability(
            CommId::Mesh,
            true,
            false,
            false,
            None,
            CommHealth::NotConfigured,
            "Mesh/Zenoh is not configured.",
            action(CommNextActionKind::Setup, "Set up mesh"),
        )
    }
}

fn realtime_capability(
    state: &ControlState,
    settings: Option<&crate::settings::RuntimeSettings>,
) -> RuntimeCapabilityStatus {
    let configured = settings.is_some_and(|settings| settings.realtime.enabled);
    if !configured {
        return capability(
            CommId::RealtimeT0,
            true,
            false,
            false,
            Some(CommPlatform::Linux),
            CommHealth::NotConfigured,
            "Realtime T0 is not configured.",
            action(CommNextActionKind::Setup, "Set up realtime"),
        );
    }
    let status = state
        .realtime_status
        .lock()
        .ok()
        .map(|guard| guard.clone())
        .unwrap_or_else(|| crate::linux_rt::LinuxRtRuntimeStatus::from_config(Default::default()));
    let health = if !status.errors.is_empty() {
        CommHealth::Error
    } else if !status.active || !status.warnings.is_empty() {
        CommHealth::Degraded
    } else {
        CommHealth::Connected
    };
    let detail = if !status.errors.is_empty() {
        format!("Realtime has errors: {}", status.errors.join("; "))
    } else if !status.warnings.is_empty() {
        format!("Realtime has warnings: {}", status.warnings.join("; "))
    } else if status.active {
        "Realtime posture is active.".to_string()
    } else {
        "Realtime is configured but not active.".to_string()
    };
    capability(
        CommId::RealtimeT0,
        true,
        true,
        matches!(health, CommHealth::Connected),
        Some(CommPlatform::Linux),
        health,
        detail,
        action_for_health(health, false),
    )
}

fn runtime_cloud_capability(
    settings: Option<&crate::settings::RuntimeSettings>,
) -> RuntimeCapabilityStatus {
    let configured = settings.is_some_and(|settings| {
        !matches!(settings.runtime_cloud.profile, RuntimeCloudProfile::Dev)
            || !settings.runtime_cloud.link_preferences.is_empty()
            || !settings.runtime_cloud.wan_allow_write.is_empty()
    });
    if configured {
        capability(
            CommId::RuntimeCloud,
            true,
            true,
            false,
            None,
            CommHealth::ConfiguredPolicy,
            "Runtime cloud/federation policy is configured; it is not an operational live link.",
            action(CommNextActionKind::Setup, "Review federation policy"),
        )
    } else {
        capability(
            CommId::RuntimeCloud,
            true,
            false,
            false,
            None,
            CommHealth::NotConfigured,
            "Runtime cloud/federation policy is not configured.",
            action(CommNextActionKind::Setup, "Set up federation policy"),
        )
    }
}

fn ads_status_report(state: &ControlState) -> Option<AdsStatusReport> {
    let (tx, rx) = mpsc::channel();
    state
        .resource
        .send_command(ResourceCommand::AdsStatus { respond_to: tx })
        .ok()?;
    rx.recv_timeout(ADS_STATUS_TIMEOUT).ok()
}

fn opcua_client_status_report(
    state: &ControlState,
) -> Option<crate::opcua::OpcUaClientStatusReport> {
    let (tx, rx) = mpsc::channel();
    state
        .resource
        .send_command(ResourceCommand::OpcUaClientStatus { respond_to: tx })
        .ok()?;
    rx.recv_timeout(ADS_STATUS_TIMEOUT).ok()
}

#[allow(clippy::too_many_arguments)]
fn capability(
    id: CommId,
    built: bool,
    configured: bool,
    operational: bool,
    platform: Option<CommPlatform>,
    health: CommHealth,
    detail: impl Into<String>,
    next_action: CommNextAction,
) -> RuntimeCapabilityStatus {
    RuntimeCapabilityStatus {
        id,
        built,
        configured,
        operational,
        platform,
        health,
        detail: detail.into(),
        next_action,
        discovery: None,
        mesh: None,
    }
}

fn action_for_health(health: CommHealth, ads: bool) -> CommNextAction {
    match health {
        CommHealth::Connected => action(CommNextActionKind::None, "Status"),
        CommHealth::NotInBuild => action(
            CommNextActionKind::GetBuildWithFeature,
            "Get a compatible build",
        ),
        CommHealth::Simulate => action(CommNextActionKind::SwitchToOnline, "Switch to online"),
        CommHealth::RuntimeUnreachable => {
            action(CommNextActionKind::OpenRuntimePane, "Open Runtime pane")
        }
        CommHealth::NotConfigured | CommHealth::ConfiguredPolicy => {
            action(CommNextActionKind::Setup, "Set up")
        }
        CommHealth::Degraded | CommHealth::Error if ads => {
            action(CommNextActionKind::DiagnoseAds, "Diagnose ADS")
        }
        CommHealth::Degraded | CommHealth::Error => {
            action(CommNextActionKind::Setup, "Review setup")
        }
    }
}
