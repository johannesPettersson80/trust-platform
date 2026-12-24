use super::*;

use crate::bundle_builder::io_variables::DevicePlaces;

pub(super) struct FleetRuntimeInputs<'a> {
    pub(super) state: &'a ControlState,
    pub(super) settings: &'a RuntimeSettings,
    /// Whether the web listener is bound, read before `settings` was copied
    /// (`build_fleet_topology`).
    pub(super) web_listener_bound: bool,
    pub(super) io_health: &'a [IoDriverStatus],
    pub(super) io_drivers: &'a [IoDriverConfig],
    pub(super) io_snapshot: Option<&'a IoSnapshot>,
    pub(super) io_snapshot_seen_ms: u64,
    pub(super) realtime: Option<&'a LinuxRtRuntimeStatus>,
    pub(super) mesh_evidence: Option<&'a crate::mesh::MeshTopologyEvidence>,
    pub(super) discovery_entries: &'a [DiscoveryEntry],
    pub(super) ads_client_config: Option<&'a AdsClientConfig>,
    pub(super) ads_status: Option<&'a AdsStatusReport>,
    pub(super) opcua_client_config: Option<&'a OpcUaClientConfig>,
    pub(super) opcua_client_status: Option<&'a OpcUaClientStatusReport>,
    pub(super) industrial: &'a [crate::runtime::ClientLink],
}

pub(super) fn runtime_node(runtime_id: &str, inputs: &FleetRuntimeInputs<'_>) -> FleetRuntime {
    let mut endpoints = io_endpoints(
        runtime_id,
        inputs.io_health,
        inputs.io_drivers,
        inputs.io_snapshot,
        inputs.io_snapshot_seen_ms,
    );
    endpoints.extend(service_endpoints(runtime_id, inputs));
    endpoints.extend(service_client_endpoints(runtime_id, inputs.state));
    endpoints.extend(socket_link_endpoints(runtime_id, &inputs.state.traffic));
    endpoints.extend(industrial::live(runtime_id, inputs.industrial));
    let (saved, unsaved) =
        saved_clients(inputs.state.project_root.as_deref(), runtime_id, &endpoints);

    let metrics = inputs
        .state
        .metrics
        .lock()
        .ok()
        .map(|guard| guard.snapshot())
        .unwrap_or_default();
    let load = if inputs.settings.cycle_interval.as_millis() > 0
        && metrics.cycle.last_ms.is_finite()
    {
        Some((metrics.cycle.last_ms / inputs.settings.cycle_interval.as_millis() as f64).min(1.0))
    } else {
        None
    };
    let health = runtime_health(inputs.state, inputs.settings, endpoints.as_slice());

    FleetRuntime {
        runtime_id: runtime_id.to_string(),
        name: inputs.state.resource_name.to_string(),
        control_endpoint: None,
        web_listen: inputs
            .settings
            .web
            .enabled
            .then(|| inputs.settings.web.listen.to_string()),
        mode: if inputs.settings.simulation.enabled {
            "simulate".to_string()
        } else {
            "online".to_string()
        },
        cycle_ms: inputs.settings.cycle_interval.as_millis() as u64,
        load,
        health,
        detail: runtime_detail(inputs.state),
        problems: Vec::new(),
        restart_to_apply: unsaved || runs_an_unsaved_driver(inputs.io_health, inputs.io_drivers),
        endpoints,
        saved,
        source: Some("self".to_string()),
        last_seen_ms: Some(now_ms()),
    }
}

pub(super) fn runtime_health(
    state: &ControlState,
    settings: &RuntimeSettings,
    endpoints: &[FleetEndpoint],
) -> String {
    if state.resource.last_error().is_some() {
        return "error".to_string();
    }
    if endpoints.iter().any(|endpoint| endpoint.health == "error") {
        return "error".to_string();
    }
    if endpoints
        .iter()
        .any(|endpoint| endpoint.health == "degraded" || endpoint.health == "runtime_unreachable")
    {
        return "degraded".to_string();
    }
    if settings.simulation.enabled {
        return "simulate".to_string();
    }
    "connected".to_string()
}

pub(super) fn runtime_detail(state: &ControlState) -> String {
    if let Some(error) = state.resource.last_error() {
        return format!("Runtime reported a fault: {error}");
    }
    "Runtime answered fleet.topology from its control channel.".to_string()
}

pub(super) fn io_endpoints(
    runtime_id: &str,
    io_health: &[IoDriverStatus],
    io_drivers: &[IoDriverConfig],
    io_snapshot: Option<&IoSnapshot>,
    io_snapshot_seen_ms: u64,
) -> Vec<FleetEndpoint> {
    if !io_drivers.is_empty() {
        return running_drivers(io_health, io_drivers)
            .into_iter()
            .zip(waiting_for_their_end(io_health, io_drivers))
            .enumerate()
            .map(|(index, (health, in_use))| {
                let mut endpoint = endpoint_from_driver_config(
                    runtime_id,
                    io_drivers,
                    index,
                    health,
                    io_snapshot,
                    io_snapshot_seen_ms,
                    LIVE_CONFIGURED_DRIVER_DETAILS,
                );
                if in_use {
                    endpoint.live = Some(json!({ "in_use": true }));
                }
                endpoint
            })
            .collect();
    }

    io_health
        .iter()
        .enumerate()
        .map(|(index, driver)| {
            endpoint_from_driver_health(runtime_id, index, driver, io_snapshot, io_snapshot_seen_ms)
        })
        .collect()
}

pub(super) fn endpoint_from_driver_config(
    runtime_id: &str,
    drivers: &[IoDriverConfig],
    index: usize,
    health: Option<&IoDriverStatus>,
    io_snapshot: Option<&IoSnapshot>,
    io_snapshot_seen_ms: u64,
    configured_details: ConfiguredDriverDetails<'_>,
) -> FleetEndpoint {
    let driver = &drivers[index];
    let protocol = protocol_from_driver_name(driver.name.as_str());
    let earlier = earlier_of_its_kind(drivers, index);
    let (health_value, detail) = if driver.enabled {
        health.map(driver_health).unwrap_or_else(|| {
            (
                "configured_policy".to_string(),
                configured_details.missing_health.to_string(),
            )
        })
    } else {
        (
            "disabled".to_string(),
            "Disabled in io.toml; it will not run until enabled again.".to_string(),
        )
    };
    FleetEndpoint {
        id: endpoint_instance_id(runtime_id, protocol.as_str(), index),
        kind: "field".to_string(),
        protocol: protocol.clone(),
        name: driver_display_name(protocol.as_str(), earlier, &driver.params),
        address: driver_endpoint_address(&driver.params),
        role: Some(driver_role(protocol.as_str()).to_string()),
        live: driver_live(
            &health_value,
            io_snapshot,
            io_snapshot_seen_ms,
            driver.name.as_str(),
            &driver.params,
        ),
        health: health_value,
        detail,
        params: Some(redacted_toml_params(&driver.params)),
        children: ethercat_endpoint_children(
            protocol.as_str(),
            &driver.params,
            configured_details.ethercat_child,
        ),
        owned: true,
        supports_test: driver.enabled && matches!(protocol.as_str(), "modbus_tcp" | "mqtt"),
        source: Some("self".to_string()),
    }
}

pub(super) fn endpoint_from_driver_health(
    runtime_id: &str,
    index: usize,
    driver: &IoDriverStatus,
    io_snapshot: Option<&IoSnapshot>,
    io_snapshot_seen_ms: u64,
) -> FleetEndpoint {
    let protocol = protocol_from_driver_name(driver.name.as_str());
    let role = driver_role(protocol.as_str()).to_string();
    let supports_test = matches!(protocol.as_str(), "modbus_tcp" | "mqtt");
    let (health, detail) = driver_health(driver);
    FleetEndpoint {
        id: endpoint_instance_id(runtime_id, protocol.as_str(), index),
        kind: "field".to_string(),
        protocol,
        name: driver.name.to_string(),
        address: None,
        role: Some(role),
        live: driver_live(
            &health,
            io_snapshot,
            io_snapshot_seen_ms,
            driver.name.as_str(),
            &toml::Value::Table(toml::Table::new()),
        ),
        health,
        detail,
        params: None,
        children: Vec::new(),
        owned: true,
        supports_test,
        source: Some("self".to_string()),
    }
}

/// The program's inputs and outputs that the driver `name` with `params` exchanges, as evidence of it:
/// only a driver that works fills them, so that a device which nobody asked, or which does not answer,
/// was not just seen.
fn driver_live(
    health: &str,
    io_snapshot: Option<&IoSnapshot>,
    io_snapshot_seen_ms: u64,
    name: &str,
    params: &toml::Value,
) -> Option<serde_json::Value> {
    if health != "connected" {
        return None;
    }
    let places = DevicePlaces::of(name, params);
    io_snapshot_live(io_snapshot, io_snapshot_seen_ms, &places)
}

pub(super) fn driver_health(driver: &IoDriverStatus) -> (String, String) {
    if driver.switched_off {
        return (
            "switched_off".to_string(),
            "The program switched its link off.".to_string(),
        );
    }
    match &driver.health {
        IoDriverHealth::Ok if driver.idle => (
            "idle".to_string(),
            "The program has no inputs or outputs for it, so it was not asked.".to_string(),
        ),
        IoDriverHealth::Ok => ("connected".to_string(), "Driver is healthy.".to_string()),
        IoDriverHealth::Degraded { error } => (
            "degraded".to_string(),
            format!("Driver is degraded: {error}"),
        ),
        IoDriverHealth::Faulted { error } => {
            ("error".to_string(), format!("Driver faulted: {error}"))
        }
    }
}
