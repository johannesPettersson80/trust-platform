//! Runtime settings snapshot and updates.

#![allow(missing_docs)]

use indexmap::IndexMap;
use smol_str::SmolStr;
use trust_runtime_services::events::EVENT_STORE_CAPACITY;

use crate::config::{
    AdsRuntimeConfig, MeshRole, OpcUaClientRuntimeConfig, RuntimeCloudLinkPreferenceRule,
    RuntimeCloudProfile, RuntimeCloudWanAllowRule, RuntimeConfig, WebAuthMode,
};
use crate::execution_backend::ExecutionBackendSource;
use crate::linux_rt::LinuxRtConfig;
use crate::value::Duration;
use crate::watchdog::{FaultPolicy, HangAction, RetainMode, WatchdogPolicy};

#[derive(Debug, Clone)]
pub struct RuntimeSettings {
    /// `resource.name` of the project whose program the last start loaded; none without a project.
    pub resource_name: Option<SmolStr>,
    pub cycle_interval: Duration,
    pub execution_backend_source: ExecutionBackendSource,
    pub log_level: SmolStr,
    /// The newest events the event store keeps (`runtime.events.capacity`, specification 11).
    pub event_capacity: usize,
    pub watchdog: WatchdogPolicy,
    /// `runtime.watchdog.hang_action`. Applied when the resource starts, so a change needs a restart.
    pub watchdog_hang_action: HangAction,
    pub fault_policy: FaultPolicy,
    pub retain_mode: RetainMode,
    pub retain_save_interval: Option<Duration>,
    pub web: WebSettings,
    pub discovery: DiscoverySettings,
    pub mesh: MeshSettings,
    pub runtime_cloud: RuntimeCloudSettings,
    pub realtime: LinuxRtConfig,
    pub opcua: OpcUaSettings,
    /// The ADS client's section of `runtime.toml`, `[runtime.ads]`, which the fleet topology gives
    /// beside the client's connections (specification 11, fleet endpoint parameters). A running
    /// runtime keeps the one that it started with, as for its other services (specification 34,
    /// STATE-08).
    pub ads_client: AdsRuntimeConfig,
    /// The OPC UA client's section of `runtime.toml`, `[runtime.opcua_client]`, as `ads_client`.
    pub opcua_client: OpcUaClientRuntimeConfig,
    pub simulation: SimulationSettings,
    /// What the program's socket blocks may reach: `[runtime.sockets]`, or the lists a
    /// `config.set` gave since (specification 49 §3 item 5).
    pub sockets: trust_runtime_core::sockets::SocketAllowList,
    /// Whether the runtime published its endpoint file (spec 11, section 6.8.0a).
    pub control_endpoint_file: EndpointFileState,
    /// The address the web listener bound, once it is bound: with a configured port 0, the port
    /// the operating system chose (spec 11, fleet topology). `web.listen` keeps the configured one.
    pub web_bound_address: Option<SmolStr>,
    /// The URL at which the bound web listener serves the web interface, recorded when it binds:
    /// the bound address with the scheme of the listener's TLS (spec 11, `config.get`'s `web.url`).
    /// A `config.set` of the `web.*` keys takes effect at a restart, so it does not change this.
    pub web_url: Option<SmolStr>,
}

impl RuntimeSettings {
    pub fn new(
        cycle_interval: Duration,
        base: BaseSettings,
        web: WebSettings,
        discovery: DiscoverySettings,
        mesh: MeshSettings,
        simulation: SimulationSettings,
    ) -> Self {
        Self {
            resource_name: None,
            cycle_interval,
            execution_backend_source: ExecutionBackendSource::Default,
            log_level: base.log_level,
            event_capacity: EVENT_STORE_CAPACITY,
            watchdog: base.watchdog,
            watchdog_hang_action: HangAction::default(),
            fault_policy: base.fault_policy,
            retain_mode: base.retain_mode,
            retain_save_interval: base.retain_save_interval,
            web,
            discovery,
            mesh,
            runtime_cloud: RuntimeCloudSettings::default(),
            realtime: LinuxRtConfig::default(),
            opcua: OpcUaSettings::default(),
            ads_client: AdsRuntimeConfig::default(),
            opcua_client: OpcUaClientRuntimeConfig::default(),
            simulation,
            sockets: trust_runtime_core::sockets::SocketAllowList::default(),
            control_endpoint_file: EndpointFileState::default(),
            web_bound_address: None,
            web_url: None,
        }
    }

    /// Build the runtime settings snapshot used by status/control surfaces from parsed config.
    #[must_use]
    pub fn from_runtime_config(
        config: &RuntimeConfig,
        simulation_enabled: bool,
        time_scale: u32,
    ) -> Self {
        let mut settings = Self::new(
            config.cycle_interval,
            BaseSettings {
                log_level: config.log_level.clone(),
                watchdog: config.watchdog,
                fault_policy: config.fault_policy,
                retain_mode: config.retain_mode,
                retain_save_interval: Some(config.retain_save_interval),
            },
            WebSettings {
                enabled: config.web.enabled,
                listen: config.web.listen.clone(),
                auth: SmolStr::new(match config.web.auth {
                    WebAuthMode::Local => "local",
                    WebAuthMode::Token => "token",
                }),
                tls: config.web.tls,
            },
            DiscoverySettings {
                enabled: config.discovery.enabled,
                service_name: config.discovery.service_name.clone(),
                advertise: config.discovery.advertise,
                interfaces: config.discovery.interfaces.clone(),
                host_group: config.discovery.host_group.clone(),
            },
            MeshSettings {
                enabled: config.mesh.enabled,
                role: config.mesh.role,
                listen: config.mesh.listen.clone(),
                connect: config.mesh.connect.clone(),
                tls: config.mesh.tls,
                auth_token: config.mesh.auth_token.clone(),
                publish: config.mesh.publish.clone(),
                subscribe: config.mesh.subscribe.clone(),
                zenohd_version: config.mesh.zenohd_version.clone(),
                plugin_versions: config.mesh.plugin_versions.clone(),
            },
            SimulationSettings {
                enabled: simulation_enabled,
                time_scale,
                mode_label: SmolStr::new(if simulation_enabled {
                    "simulation"
                } else {
                    "production"
                }),
                warning: SmolStr::new(""),
            },
        );
        settings.resource_name = Some(config.resource_name.clone());
        settings.execution_backend_source = config.execution_backend_source;
        settings.watchdog_hang_action = config.watchdog_hang_action;
        settings.event_capacity = config.event_store_capacity();
        settings.opcua = OpcUaSettings {
            enabled: config.opcua.enabled,
            listen: config.opcua.listen.clone(),
            endpoint_path: config.opcua.endpoint_path.clone(),
            namespace_uri: config.opcua.namespace_uri.clone(),
            publish_interval_ms: config.opcua.publish_interval_ms,
            max_nodes: config.opcua.max_nodes,
            expose: config.opcua.expose.clone(),
            security_policy: SmolStr::new(config.opcua.security.policy.as_config_value()),
            security_mode: SmolStr::new(config.opcua.security.mode.as_config_value()),
            allow_anonymous: config.opcua.security.allow_anonymous,
            username_set: config.opcua.username.is_some(),
        };
        settings.ads_client = config.ads.clone();
        settings.opcua_client = config.opcua_client.clone();
        settings.runtime_cloud.profile = config.runtime_cloud_profile;
        settings.runtime_cloud.site = config.runtime_cloud_site.clone();
        settings.runtime_cloud.wan_allow_write = config.runtime_cloud_wan_allow_write.clone();
        settings.runtime_cloud.link_preferences = config.runtime_cloud_link_preferences.clone();
        settings.realtime = config.realtime.clone();
        settings
    }
}

#[derive(Debug, Clone)]
pub struct BaseSettings {
    pub log_level: SmolStr,
    pub watchdog: WatchdogPolicy,
    pub fault_policy: FaultPolicy,
    pub retain_mode: RetainMode,
    pub retain_save_interval: Option<Duration>,
}

#[derive(Debug, Clone)]
pub struct WebSettings {
    pub enabled: bool,
    pub listen: SmolStr,
    pub auth: SmolStr,
    pub tls: bool,
}

#[derive(Debug, Clone)]
pub struct DiscoverySettings {
    pub enabled: bool,
    pub service_name: SmolStr,
    pub advertise: bool,
    pub interfaces: Vec<SmolStr>,
    pub host_group: Option<SmolStr>,
}

#[derive(Debug, Clone)]
pub struct MeshSettings {
    pub enabled: bool,
    pub role: MeshRole,
    pub listen: SmolStr,
    pub connect: Vec<SmolStr>,
    pub tls: bool,
    pub auth_token: Option<SmolStr>,
    pub publish: Vec<SmolStr>,
    pub subscribe: IndexMap<SmolStr, SmolStr>,
    pub zenohd_version: SmolStr,
    pub plugin_versions: IndexMap<SmolStr, SmolStr>,
}

#[derive(Debug, Clone)]
pub struct RuntimeCloudSettings {
    pub profile: RuntimeCloudProfile,
    /// The runtime's site, `None` for the default site (specification 11, "Runtime Cloud sites").
    pub site: Option<SmolStr>,
    pub wan_allow_write: Vec<RuntimeCloudWanAllowRule>,
    pub link_preferences: Vec<RuntimeCloudLinkPreferenceRule>,
}

impl Default for RuntimeCloudSettings {
    fn default() -> Self {
        Self {
            profile: RuntimeCloudProfile::Dev,
            site: None,
            wan_allow_write: Vec::new(),
            link_preferences: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct OpcUaSettings {
    pub enabled: bool,
    pub listen: SmolStr,
    pub endpoint_path: SmolStr,
    pub namespace_uri: SmolStr,
    pub publish_interval_ms: u64,
    pub max_nodes: usize,
    pub expose: Vec<SmolStr>,
    pub security_policy: SmolStr,
    pub security_mode: SmolStr,
    pub allow_anonymous: bool,
    pub username_set: bool,
}

impl Default for OpcUaSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            listen: SmolStr::new("0.0.0.0:4840"),
            endpoint_path: SmolStr::new("/"),
            namespace_uri: SmolStr::new("urn:trust:runtime"),
            publish_interval_ms: 250,
            max_nodes: 128,
            expose: Vec::new(),
            security_policy: SmolStr::new("basic256sha256"),
            security_mode: SmolStr::new("sign_and_encrypt"),
            allow_anonymous: false,
            username_set: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SimulationSettings {
    pub enabled: bool,
    pub time_scale: u32,
    pub mode_label: SmolStr,
    pub warning: SmolStr,
}

/// What became of the runtime's endpoint file (spec 11, section 6.8.0a). A runtime that cannot
/// write the file keeps running, and its status says why the file is unavailable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum EndpointFileState {
    /// The runtime runs without a project folder, so it publishes no endpoint file.
    #[default]
    NotUsed,
    /// The runtime wrote the endpoint file after it bound its control endpoint.
    Published,
    /// The endpoint file could not be written; the text says why.
    Unavailable(SmolStr),
}

impl EndpointFileState {
    /// The state as status reports it: `not_used`, `published` or `unavailable`.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotUsed => "not_used",
            Self::Published => "published",
            Self::Unavailable(_) => "unavailable",
        }
    }

    /// Why the endpoint file is unavailable, when it is.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Unavailable(reason) => Some(reason.as_str()),
            Self::NotUsed | Self::Published => None,
        }
    }
}
