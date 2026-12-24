use std::path::{Component, Path, PathBuf};

use serde_json::json;

use super::{
    ads_client_links, ads_client_params, ads_server_params, endpoint_from_driver_config,
    endpoint_id, fleet_link, host_name, local_host, mesh_params, opcua_client_links,
    opcua_client_params, runtime_cloud_configured, topology_external, topology_shared,
    FleetEndpoint, FleetRuntime, FleetTopology, CONFIGURED_PROJECT_RUNTIME_NOT_RUNNING_DETAIL,
    CONFIGURED_RUNTIME_TOML_NOT_RUNNING_DETAIL, FLEET_TOPOLOGY_SCHEMA_VERSION,
    OFFLINE_CONFIGURED_DRIVER_DETAILS,
};
use crate::config::{IoDriverConfig, RuntimeConfig};
use crate::control::endpoint::project_control_endpoint_text;
use crate::fleet_topology::FleetProblem;
use crate::settings::RuntimeSettings;

#[path = "offline/readable.rs"]
mod readable;

pub(super) use readable::REFUSED;

#[cfg(test)]
#[path = "offline/contract_tests.rs"]
mod contract_tests;

/// What a connection of a client says that is turned off.
const CLIENT_TURNED_OFF: &str = "Turned off in runtime.toml.";

pub(super) fn build_project_fleet_topology(project_root: &Path) -> Result<FleetTopology, String> {
    let mut problems = Vec::new();
    let runtime = readable::runtime(project_root, &mut problems)?;
    let checked_drivers = readable::io_drivers(project_root, &mut problems);
    let ads = of_client(runtime.ads.enabled, &mut problems, |problems| {
        readable::ads(project_root, &runtime.ads.config_path, problems)
    });
    let opcua = of_client(runtime.opcua_client.enabled, &mut problems, |problems| {
        readable::opcua(project_root, &runtime.opcua_client.config_path, problems)
    });
    let ads_client_config = Some(&ads.config);
    let opcua_client_config = Some(&opcua.config);
    let io_drivers: Vec<IoDriverConfig> = checked_drivers
        .iter()
        .map(|(driver, _)| driver.clone())
        .collect();
    let settings = RuntimeSettings::from_runtime_config(&runtime, false, 1);
    let runtime_id = runtime.resource_name.to_string();

    let mut endpoints = checked_drivers
        .into_iter()
        .enumerate()
        .map(|(index, (_, refusal))| {
            let mut endpoint = endpoint_from_driver_config(
                &runtime_id,
                &io_drivers,
                index,
                None,
                None,
                0,
                OFFLINE_CONFIGURED_DRIVER_DETAILS,
            );
            refuse(&mut endpoint, refusal);
            endpoint
        })
        .collect::<Vec<_>>();
    endpoints.extend(offline_service_endpoints(
        &runtime_id,
        &settings,
        &runtime,
        &ads,
        &opcua,
    ));
    add_industrial_endpoints(project_root, &runtime, &mut endpoints, &mut problems);

    let mut host = local_host(host_name().as_str(), &settings);
    host.source = Some("config".to_string());
    host.last_seen_ms = None;
    host.temp_c = None;
    host.uptime_s = None;
    host.load = None;
    host.runtimes.push(FleetRuntime {
        runtime_id: runtime_id.clone(),
        name: runtime.resource_name.to_string(),
        control_endpoint: project_control_endpoint_text(
            project_root,
            runtime.control_endpoint.as_deref(),
        ),
        web_listen: settings
            .web
            .enabled
            .then(|| settings.web.listen.to_string()),
        mode: "stopped".to_string(),
        cycle_ms: settings.cycle_interval.as_millis() as u64,
        load: None,
        health: "configured_policy".to_string(),
        detail: CONFIGURED_PROJECT_RUNTIME_NOT_RUNNING_DETAIL.to_string(),
        problems,
        restart_to_apply: false,
        endpoints,
        saved: Vec::new(),
        source: Some("config".to_string()),
        last_seen_ms: None,
    });

    let mut links = offline_topology_links(
        &runtime_id,
        &settings,
        io_drivers.as_slice(),
        ads_client_config,
        opcua_client_config,
    );
    links.sort_by(|left, right| left.id.cmp(&right.id));
    links.dedup_by(|left, right| left.id == right.id);
    let off = [
        ("ads", runtime.ads.enabled),
        ("opcua_client", runtime.opcua_client.enabled),
    ];
    for link in &mut links {
        if off.contains(&(link.protocol.as_str(), false)) {
            "disabled".clone_into(&mut link.status);
        }
    }

    Ok(FleetTopology {
        schema_version: FLEET_TOPOLOGY_SCHEMA_VERSION,
        hosts: vec![host],
        links,
        shared: topology_shared(&runtime_id, io_drivers.as_slice()),
        external: topology_external(
            &runtime_id,
            &settings,
            io_drivers.as_slice(),
            ads_client_config,
            opcua_client_config,
            &[],
        ),
        discovered: Vec::new(),
    })
}

/// What `read` finds of a client: with the mistakes of its file while the runtime reads it, and
/// without them for a client that is turned off. Its connections keep their place in the picture,
/// so that they can be turned on again (specification 11 §6.8.1a).
fn of_client<T>(
    enabled: bool,
    problems: &mut Vec<FleetProblem>,
    read: impl FnOnce(&mut Vec<FleetProblem>) -> T,
) -> T {
    if enabled {
        read(problems)
    } else {
        read(&mut Vec::new())
    }
}

/// Marks a connection that the runtime refuses, with the reason (specification 11 §6.8.1a).
fn refuse(endpoint: &mut FleetEndpoint, refusal: Option<String>) {
    if let Some(refusal) = refusal {
        endpoint.health = readable::REFUSED.to_owned();
        endpoint.detail = refusal;
    }
}

/// Marks a connection whose client is turned off.
fn turned_off(endpoint: &mut FleetEndpoint) {
    "disabled".clone_into(&mut endpoint.health);
    CLIENT_TURNED_OFF.clone_into(&mut endpoint.detail);
}

/// The connections of the S7 and EtherNet/IP clients.
fn add_industrial_endpoints(
    project: &Path,
    runtime: &RuntimeConfig,
    endpoints: &mut Vec<FleetEndpoint>,
    problems: &mut Vec<FleetProblem>,
) {
    for (protocol, enabled, path, port) in [
        (
            "s7",
            runtime.s7.enabled,
            &runtime.s7.config_path,
            crate::s7::DEFAULT_PORT,
        ),
        (
            "enip",
            runtime.enip.enabled,
            &runtime.enip.config_path,
            crate::enip::DEFAULT_PORT,
        ),
    ] {
        let entries = of_client(enabled, problems, |problems| {
            readable::industrial(project, path, protocol, problems)
        });
        for (index, entry) in entries.into_iter().enumerate() {
            let port = entry
                .table
                .get("port")
                .and_then(toml::Value::as_integer)
                .and_then(|port| u16::try_from(port).ok())
                .unwrap_or(port);
            let mut endpoint = super::industrial::configured(
                &runtime.resource_name,
                protocol,
                &entry.name(&format!("connection {}", index + 1)),
                entry.text("host"),
                port,
                super::industrial::settings(protocol, &entry.table),
            );
            if enabled {
                refuse(&mut endpoint, entry.refusal);
            } else {
                turned_off(&mut endpoint);
            }
            endpoints.push(endpoint);
        }
    }
}

fn project_sidecar_path(
    project_root: &Path,
    configured_path: &Path,
    label: &str,
) -> Result<PathBuf, String> {
    if !configured_path.is_relative()
        || configured_path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(format!(
            "{label} config path must be relative to and confined within the project"
        ));
    }
    let path = project_root.join(configured_path);
    if path.exists() {
        let project = project_root
            .canonicalize()
            .map_err(|error| format!("failed to resolve project root: {error}"))?;
        let resolved = path
            .canonicalize()
            .map_err(|error| format!("failed to resolve {label} config path: {error}"))?;
        if !resolved.starts_with(&project) {
            return Err(format!(
                "{label} config path must remain confined within the project"
            ));
        }
    }
    Ok(path)
}

fn offline_service_endpoints(
    runtime_id: &str,
    settings: &RuntimeSettings,
    runtime: &RuntimeConfig,
    ads: &readable::Client<crate::ads::AdsClientConfig>,
    opcua: &readable::Client<crate::opcua::OpcUaClientConfig>,
) -> Vec<FleetEndpoint> {
    let mut endpoints = Vec::new();
    if settings.web.enabled {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "web"),
            kind: "service".to_string(),
            protocol: "web".to_string(),
            name: "Web / IDE".to_string(),
            address: Some(settings.web.listen.to_string()),
            role: Some("server".to_string()),
            health: "configured_policy".to_string(),
            detail: CONFIGURED_RUNTIME_TOML_NOT_RUNNING_DETAIL.to_string(),
            live: None,
            params: Some(json!({
                "enabled": settings.web.enabled,
                "listen": settings.web.listen.to_string(),
                "auth": settings.web.auth.to_string(),
                "tls": settings.web.tls,
            })),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    if settings.opcua.enabled || !settings.opcua.expose.is_empty() {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "opcua"),
            kind: "service".to_string(),
            protocol: "opcua".to_string(),
            name: "OPC UA server".to_string(),
            address: Some(settings.opcua.listen.to_string()),
            role: Some("server".to_string()),
            health: if settings.opcua.enabled {
                "configured_policy"
            } else {
                "not_configured"
            }
            .to_string(),
            detail: CONFIGURED_RUNTIME_TOML_NOT_RUNNING_DETAIL.to_string(),
            live: None,
            params: Some(json!({
                "enabled": settings.opcua.enabled,
                "listen": settings.opcua.listen.to_string(),
                "endpoint_path": settings.opcua.endpoint_path.to_string(),
                "namespace_uri": settings.opcua.namespace_uri.to_string(),
                "publish_interval_ms": settings.opcua.publish_interval_ms,
                "max_nodes": settings.opcua.max_nodes,
                "expose": settings.opcua.expose.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "security_policy": settings.opcua.security_policy.to_string(),
                "security_mode": settings.opcua.security_mode.to_string(),
                "allow_anonymous": settings.opcua.allow_anonymous,
                "username_set": settings.opcua.username_set,
            })),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    if settings.discovery.enabled {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "discovery"),
            kind: "peer".to_string(),
            protocol: "discovery".to_string(),
            name: "Runtime discovery".to_string(),
            address: Some(settings.discovery.service_name.to_string()),
            role: Some(if settings.discovery.advertise {
                "advertise_browse".to_string()
            } else {
                "browse".to_string()
            }),
            health: "configured_policy".to_string(),
            detail: CONFIGURED_RUNTIME_TOML_NOT_RUNNING_DETAIL.to_string(),
            live: None,
            params: Some(json!({
                "enabled": settings.discovery.enabled,
                "service_name": settings.discovery.service_name.to_string(),
                "advertise": settings.discovery.advertise,
                "interfaces": settings.discovery.interfaces.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "host_group": settings.discovery.host_group.as_ref().map(ToString::to_string),
            })),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    if settings.mesh.enabled || !settings.mesh.connect.is_empty() {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "mesh"),
            kind: "peer".to_string(),
            protocol: "mesh".to_string(),
            name: "Mesh / Zenoh".to_string(),
            address: Some(settings.mesh.listen.to_string()),
            role: Some(settings.mesh.role.as_str().to_string()),
            health: "configured_policy".to_string(),
            detail: CONFIGURED_RUNTIME_TOML_NOT_RUNNING_DETAIL.to_string(),
            live: None,
            params: Some(mesh_params(&settings.mesh)),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    if runtime.openot.enabled {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "openot"),
            kind: "service".to_string(),
            protocol: "openot".to_string(),
            name: "OpenOT".to_string(),
            address: Some(runtime.openot.path.display().to_string()),
            role: Some("evidence".to_string()),
            health: "configured_policy".to_string(),
            detail:
                "OpenOT evidence output is configured; no evidence is published until a runtime reports one."
                    .to_string(),
            live: None,
            params: Some(json!({
                "enabled": runtime.openot.enabled,
                "path": runtime.openot.path.display().to_string(),
                "capacity": runtime.openot.capacity,
                "fence_mode": runtime.openot.fence_mode.as_str(),
                "allow_unfenced_for_proof": runtime.openot.allow_unfenced_for_proof,
                "source": runtime.openot.source.as_str(),
                "producer_instances": runtime.openot.producer_instances.iter().map(ToString::to_string).collect::<Vec<_>>(),
            })),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    if runtime_cloud_configured(settings) {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "runtime_cloud"),
            kind: "peer".to_string(),
            protocol: "runtime_cloud".to_string(),
            name: "Runtime cloud / federation".to_string(),
            address: None,
            role: Some("policy".to_string()),
            health: "configured_policy".to_string(),
            detail: "Federation policy is configured; it is not a live transport by itself."
                .to_string(),
            live: None,
            params: Some(json!({
                "profile": settings.runtime_cloud.profile.as_str(),
                "wan_allow_write": settings.runtime_cloud.wan_allow_write.iter().map(|rule| {
                    json!({
                        "action": rule.action.to_string(),
                        "target": rule.target.to_string(),
                    })
                }).collect::<Vec<_>>(),
                "link_preferences": settings.runtime_cloud.link_preferences.iter().map(|rule| {
                    json!({
                        "source": rule.source.to_string(),
                        "target": rule.target.to_string(),
                        "transport": rule.transport.as_str(),
                    })
                }).collect::<Vec<_>>(),
            })),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    if settings.realtime.enabled {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "realtime_t0"),
            kind: "peer".to_string(),
            protocol: "realtime_t0".to_string(),
            name: "Realtime T0".to_string(),
            address: None,
            role: Some("same_host".to_string()),
            health: "configured_policy".to_string(),
            detail: CONFIGURED_RUNTIME_TOML_NOT_RUNNING_DETAIL.to_string(),
            live: None,
            params: Some(json!({
                "enabled": settings.realtime.enabled,
                "require_preempt_rt_kernel": settings.realtime.require_preempt_rt_kernel,
                "lock_memory": settings.realtime.lock_memory,
                "scheduler": settings.realtime.scheduler.as_str(),
                "priority": settings.realtime.priority,
                "cpu_affinity": settings.realtime.cpu_affinity.clone(),
                "strict": settings.realtime.strict,
            })),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    if !ads.is_empty(ads.config.connections.len()) {
        let config = &ads.config;
        let mut endpoint = FleetEndpoint {
            id: endpoint_id(runtime_id, "ads"),
            kind: "peer".to_string(),
            protocol: "ads".to_string(),
            name: "ADS client".to_string(),
            address: super::ads_client_local_net_id(config),
            role: Some("client".to_string()),
            health: "configured_policy".to_string(),
            detail: "Configured in ADS project config; runtime is not running.".to_string(),
            live: None,
            params: Some(ads_client_params(&settings.ads_client, config)),
            children: Vec::new(),
            owned: true,
            supports_test: true,
            source: Some("config".to_string()),
        };
        ads.refuse(&mut endpoint);
        if !runtime.ads.enabled {
            turned_off(&mut endpoint);
        }
        endpoints.push(endpoint);
    }
    if !opcua.is_empty(opcua.config.connections.len()) {
        let config = &opcua.config;
        let mut endpoint = FleetEndpoint {
            id: endpoint_id(runtime_id, "opcua_client"),
            kind: "peer".to_string(),
            protocol: "opcua_client".to_string(),
            name: "OPC UA client".to_string(),
            address: config
                .connections
                .first()
                .map(|connection| connection.endpoint_url.clone()),
            role: Some("client".to_string()),
            health: "configured_policy".to_string(),
            detail: "Configured in OPC UA client project config; runtime is not running."
                .to_string(),
            live: None,
            params: Some(opcua_client_params(&settings.opcua_client, config)),
            children: Vec::new(),
            owned: true,
            supports_test: true,
            source: Some("config".to_string()),
        };
        opcua.refuse(&mut endpoint);
        if !runtime.opcua_client.enabled {
            turned_off(&mut endpoint);
        }
        endpoints.push(endpoint);
    }
    if runtime.ads_server.enabled || !runtime.ads_server.expose.is_empty() {
        endpoints.push(FleetEndpoint {
            id: endpoint_id(runtime_id, "ads_server"),
            kind: "service".to_string(),
            protocol: "ads_server".to_string(),
            name: "ADS server".to_string(),
            address: runtime.ads_server.listen.as_ref().map(ToString::to_string),
            role: Some("server".to_string()),
            health: if runtime.ads_server.enabled {
                "configured_policy"
            } else {
                "not_configured"
            }
            .to_string(),
            detail: CONFIGURED_RUNTIME_TOML_NOT_RUNNING_DETAIL.to_string(),
            live: None,
            params: Some(ads_server_params(&runtime.ads_server)),
            children: Vec::new(),
            owned: true,
            supports_test: false,
            source: Some("config".to_string()),
        });
    }
    endpoints
}

fn offline_topology_links(
    runtime_id: &str,
    settings: &RuntimeSettings,
    io_drivers: &[IoDriverConfig],
    ads_client_config: Option<&crate::ads::AdsClientConfig>,
    opcua_client_config: Option<&crate::opcua::OpcUaClientConfig>,
) -> Vec<super::FleetLink> {
    let mesh_links = settings
        .mesh
        .connect
        .iter()
        .enumerate()
        .map(|(index, target)| {
            fleet_link(
                endpoint_id(runtime_id, "mesh"),
                format!("external:mesh:{index}"),
                "mesh",
                "peer",
                "outbound",
                false,
                "configured_policy".to_string(),
                settings.mesh.tls,
                Some(target.to_string()),
            )
        });
    let cloud_links = settings
        .runtime_cloud
        .link_preferences
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let from = if rule.source.is_empty() {
                runtime_id.to_string()
            } else {
                rule.source.to_string()
            };
            let to = if rule.target.is_empty() {
                format!("external:runtime_cloud:{index}")
            } else {
                rule.target.to_string()
            };
            fleet_link(
                from,
                to,
                rule.transport.as_str(),
                "peer",
                "policy",
                matches!(
                    rule.transport,
                    crate::config::RuntimeCloudPreferredTransport::Realtime
                ),
                "configured_policy".to_string(),
                !matches!(
                    rule.transport,
                    crate::config::RuntimeCloudPreferredTransport::ModbusTcp
                        | crate::config::RuntimeCloudPreferredTransport::Mqtt
                ),
                Some("runtime.cloud link preference".to_string()),
            )
        });
    mesh_links
        .chain(cloud_links)
        .chain(super::mqtt_links(runtime_id, io_drivers, &[]))
        .chain(super::driver_target_links(runtime_id, io_drivers, &[]))
        .chain(ads_client_links(runtime_id, ads_client_config, None))
        .chain(opcua_client_links(runtime_id, opcua_client_config, None))
        .collect()
}
