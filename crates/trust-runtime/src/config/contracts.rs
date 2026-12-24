#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub bundle_version: u32,
    pub resource_name: SmolStr,
    pub cycle_interval: Duration,
    /// `resource.max_statements_per_scan`: the statements and loop passes one task activation of a
    /// compiled program runs at most (specification 44 NX-10); 1,000,000 when the project sets
    /// none.
    pub max_statements_per_scan: u32,
    /// Whether `runtime.execution_backend` came from the project; every value it may take runs the
    /// compiled program (specification 44 §15).
    pub execution_backend_source: ExecutionBackendSource,
    /// The configured `[runtime.control] endpoint`; `None` when it is omitted, so the platform
    /// default applies (spec 11, section 6.8.0a).
    pub control_endpoint: Option<SmolStr>,
    pub control_auth_token: Option<SmolStr>,
    pub control_debug_enabled: bool,
    /// `[runtime.control] start_paused`: the runtime starts the program paused, before its first
    /// scan, until `resume` (specification 11 §6.8).
    pub control_start_paused: bool,
    pub control_mode: ControlMode,
    pub log_level: SmolStr,
    /// `runtime.events.capacity`: the newest events the event store keeps. `None` uses the
    /// device's default (1,000 on a computer), so a deployment record can tell that the project
    /// set none (specification 11, the event store).
    pub event_capacity: Option<usize>,
    /// `runtime.trace.flight_recorder`: the cycles `n` of which the flight recorder keeps the last
    /// `n` to `2n`, and the fault's trace when the resource faults (specification 48 RU-59, "The
    /// flight recorder"); 0, as when the project sets none, keeps no flight recorder.
    pub flight_recorder: u64,
    /// `runtime.identify.output`: the output that `identify` blinks (specification 11,
    /// "Identify"). `None` means the runtime has no identify output.
    pub identify_output: Option<IdentifyOutputConfig>,
    pub retain_mode: RetainMode,
    pub retain_path: Option<PathBuf>,
    pub retain_save_interval: Duration,
    pub watchdog: WatchdogPolicy,
    /// What hosted hang supervision does after it records a hung scan thread.
    pub watchdog_hang_action: HangAction,
    pub fault_policy: FaultPolicy,
    pub web: WebConfig,
    pub tls: TlsConfig,
    pub deploy: DeployConfig,
    pub discovery: DiscoveryConfig,
    pub mesh: MeshConfig,
    pub runtime_cloud_profile: RuntimeCloudProfile,
    /// The runtime's site, `None` for the default site (specification 11, "Runtime Cloud sites").
    pub runtime_cloud_site: Option<SmolStr>,
    pub runtime_cloud_wan_allow_write: Vec<RuntimeCloudWanAllowRule>,
    pub runtime_cloud_link_preferences: Vec<RuntimeCloudLinkPreferenceRule>,
    pub realtime: LinuxRtConfig,
    pub openot: OpenOtTelemetryConfig,
    pub observability: HistorianConfig,
    pub ads: AdsRuntimeConfig,
    pub ads_server: AdsServerRuntimeConfig,
    /// `[runtime.enip]`: the EtherNet/IP connections (specification 50 §5 item 1).
    pub enip: EnipRuntimeConfig,
    pub opcua_client: OpcUaClientRuntimeConfig,
    /// `[runtime.s7]`: whether the S7 connections of `s7.toml` run (specification 51 §4).
    pub s7: S7RuntimeConfig,
    pub opcua: OpcUaRuntimeConfig,
    /// `[runtime.sockets]`: what the program's socket blocks may reach (specification 49 §3).
    /// Empty, which allows nothing, when the project lists nothing.
    pub sockets: trust_runtime_core::sockets::SocketAllowList,
    pub tasks: Option<Vec<TaskOverride>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebAuthMode {
    Local,
    Token,
}

impl WebAuthMode {
    fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "local" => Ok(Self::Local),
            "token" => Ok(Self::Token),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.web.auth '{text}'").into(),
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct WebConfig {
    pub enabled: bool,
    pub listen: SmolStr,
    pub auth: WebAuthMode,
    pub tls: bool,
    /// HMI users, session times and write policy (`[runtime.web.hmi]`, specification 39, §12.8).
    pub hmi: crate::hmi::access::config::HmiAccessConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsMode {
    Disabled,
    SelfManaged,
    Provisioned,
}

impl TlsMode {
    fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "disabled" => Ok(Self::Disabled),
            "self-managed" | "self_managed" => Ok(Self::SelfManaged),
            "provisioned" => Ok(Self::Provisioned),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.tls.mode '{text}'").into(),
            )),
        }
    }

    #[must_use]
    pub fn enabled(self) -> bool {
        !matches!(self, Self::Disabled)
    }
}

#[derive(Debug, Clone)]
pub struct TlsConfig {
    pub mode: TlsMode,
    pub cert_path: Option<PathBuf>,
    pub key_path: Option<PathBuf>,
    pub ca_path: Option<PathBuf>,
    pub require_remote: bool,
}

#[derive(Debug, Clone)]
pub struct DeployConfig {
    pub require_signed: bool,
    pub keyring_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct DiscoveryConfig {
    pub enabled: bool,
    pub service_name: SmolStr,
    pub advertise: bool,
    pub interfaces: Vec<SmolStr>,
    pub host_group: Option<SmolStr>,
    /// The Runtime Cloud site that the announcement names, `None` for the default site
    /// (specification 11, "Runtime Cloud sites").
    pub site: Option<SmolStr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshRole {
    Peer,
    Client,
    Router,
}

impl MeshRole {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "peer" => Ok(Self::Peer),
            "client" => Ok(Self::Client),
            "router" => Ok(Self::Router),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.mesh.role '{text}'").into(),
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Peer => "peer",
            Self::Client => "client",
            Self::Router => "router",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MeshConfig {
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
    /// The Runtime Cloud site whose keys the mesh publishes under, `None` for the default site
    /// (specification 11, "Runtime Cloud sites").
    pub site: Option<SmolStr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeCloudProfile {
    Dev,
    Plant,
    Wan,
}

impl RuntimeCloudProfile {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dev" => Ok(Self::Dev),
            "plant" => Ok(Self::Plant),
            "wan" => Ok(Self::Wan),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.cloud.profile '{text}'").into(),
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Plant => "plant",
            Self::Wan => "wan",
        }
    }

    #[must_use]
    pub const fn requires_secure_transport(self) -> bool {
        !matches!(self, Self::Dev)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeCloudWanAllowRule {
    pub action: SmolStr,
    pub target: SmolStr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeCloudPreferredTransport {
    Realtime,
    Zenoh,
    Mesh,
    Mqtt,
    ModbusTcp,
    OpcUa,
    Discovery,
    Web,
}

impl RuntimeCloudPreferredTransport {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "realtime" => Ok(Self::Realtime),
            "zenoh" => Ok(Self::Zenoh),
            "mesh" => Ok(Self::Mesh),
            "mqtt" => Ok(Self::Mqtt),
            "modbus-tcp" | "modbus_tcp" => Ok(Self::ModbusTcp),
            "opcua" => Ok(Self::OpcUa),
            "discovery" => Ok(Self::Discovery),
            "web" => Ok(Self::Web),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.cloud.links.transports[].transport '{text}'").into(),
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Realtime => "realtime",
            Self::Zenoh => "zenoh",
            Self::Mesh => "mesh",
            Self::Mqtt => "mqtt",
            Self::ModbusTcp => "modbus-tcp",
            Self::OpcUa => "opcua",
            Self::Discovery => "discovery",
            Self::Web => "web",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeCloudLinkPreferenceRule {
    pub source: SmolStr,
    pub target: SmolStr,
    pub transport: RuntimeCloudPreferredTransport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenOtTelemetryFenceMode {
    Fenced,
    Unfenced,
}

impl OpenOtTelemetryFenceMode {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "fenced" => Ok(Self::Fenced),
            "unfenced" => Ok(Self::Unfenced),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.openot.fence_mode '{text}'").into(),
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fenced => "fenced",
            Self::Unfenced => "unfenced",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenOtTelemetrySource {
    Heartbeat,
    StFb,
}

impl OpenOtTelemetrySource {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "heartbeat" => Ok(Self::Heartbeat),
            "st-fb" => Ok(Self::StFb),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.openot.source '{text}'").into(),
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Heartbeat => "heartbeat",
            Self::StFb => "st-fb",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtTelemetryConfig {
    pub enabled: bool,
    pub path: PathBuf,
    pub capacity: usize,
    pub fence_mode: OpenOtTelemetryFenceMode,
    pub allow_unfenced_for_proof: bool,
    pub source: OpenOtTelemetrySource,
    /// Back-compat alias for a single ST-FB producer path.
    pub producer_instance: Option<SmolStr>,
    /// Normalized ST-FB producer paths drained in stable order.
    pub producer_instances: Vec<SmolStr>,
    pub persistence: OpenOtPersistenceConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtPersistenceConfig {
    pub enabled: bool,
    pub backend: Option<OpenOtPersistenceBackend>,
    pub batch_size: usize,
    pub flush_interval_ms: u64,
    pub queue_capacity: usize,
    pub shutdown_timeout_ms: u64,
    pub retry_initial_ms: u64,
    pub retry_max_ms: u64,
    pub retry_multiplier: u8,
    pub retry_max_attempts: u32,
    pub sqlite: Option<OpenOtSqlitePersistenceConfig>,
    pub postgresql: Option<OpenOtPostgreSqlPersistenceConfig>,
    pub timescaledb: Option<OpenOtTimescaleDbPersistenceConfig>,
    pub mysql: Option<OpenOtMySqlPersistenceConfig>,
    pub sqlserver: Option<OpenOtSqlServerPersistenceConfig>,
    pub influxdb3: Option<OpenOtInfluxDb3PersistenceConfig>,
}

impl Default for OpenOtPersistenceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            backend: None,
            batch_size: 256,
            flush_interval_ms: 250,
            queue_capacity: 4096,
            shutdown_timeout_ms: 5000,
            retry_initial_ms: 250,
            retry_max_ms: 30000,
            retry_multiplier: 2,
            retry_max_attempts: 20,
            sqlite: None,
            postgresql: None,
            timescaledb: None,
            mysql: None,
            sqlserver: None,
            influxdb3: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenOtPersistenceBackend {
    Sqlite,
    PostgreSql,
    TimescaleDb,
    MySql,
    SqlServer,
    InfluxDb3,
}

impl OpenOtPersistenceBackend {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "sqlite" => Ok(Self::Sqlite),
            "postgresql" => Ok(Self::PostgreSql),
            "timescaledb" => Ok(Self::TimescaleDb),
            "mysql" => Ok(Self::MySql),
            "sqlserver" => Ok(Self::SqlServer),
            "influxdb3" => Ok(Self::InfluxDb3),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.openot.persistence.backend '{text}'").into(),
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::PostgreSql => "postgresql",
            Self::TimescaleDb => "timescaledb",
            Self::MySql => "mysql",
            Self::SqlServer => "sqlserver",
            Self::InfluxDb3 => "influxdb3",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtSqlitePersistenceConfig {
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenOtPersistenceTlsMode {
    Require,
}

impl OpenOtPersistenceTlsMode {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "require" => Ok(Self::Require),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid OpenOT persistence TLS mode '{text}'").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtPostgreSqlPersistenceConfig {
    pub connection_url_env: SmolStr,
    pub schema: SmolStr,
    pub tls: OpenOtPersistenceTlsMode,
    pub ca_cert_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtTimescaleDbPersistenceConfig {
    pub connection_url_env: SmolStr,
    pub schema: SmolStr,
    pub tls: OpenOtPersistenceTlsMode,
    pub ca_cert_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtMySqlPersistenceConfig {
    pub connection_url_env: SmolStr,
    pub database: SmolStr,
    pub tls: OpenOtPersistenceTlsMode,
    pub ca_cert_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtSqlServerPersistenceConfig {
    pub connection_url_env: SmolStr,
    pub schema: SmolStr,
    pub tls: OpenOtSqlServerTlsMode,
    pub ca_cert_path: Option<PathBuf>,
}

/// The encryption of a SQL Server connection, `runtime.openot.persistence.sqlserver.tls`
/// (specification 33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenOtSqlServerTlsMode {
    /// `require`: encrypted TDS 7.4, whose PRELOGIN packets carry the TLS handshake. SQL Server
    /// negotiates TLS 1.2 there.
    Require,
    /// `strict`: TDS 8.0's strict encryption, the TLS handshake before anything else on the
    /// connection, which SQL Server 2022 and later and Azure SQL speak, with TLS 1.3.
    Strict,
}

impl OpenOtSqlServerTlsMode {
    pub fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "require" => Ok(Self::Require),
            "strict" => Ok(Self::Strict),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid SQL Server persistence TLS mode '{text}'").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOtInfluxDb3PersistenceConfig {
    pub host_env: SmolStr,
    pub token_env: SmolStr,
    pub database: SmolStr,
    pub spool_path: PathBuf,
    pub max_bytes: u64,
    pub ca_cert_path: Option<PathBuf>,
}

impl Default for OpenOtTelemetryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            path: PathBuf::new(),
            capacity: 4096,
            fence_mode: OpenOtTelemetryFenceMode::Fenced,
            allow_unfenced_for_proof: false,
            source: OpenOtTelemetrySource::Heartbeat,
            producer_instance: None,
            producer_instances: Vec::new(),
            persistence: OpenOtPersistenceConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdsRuntimeConfig {
    pub enabled: bool,
    pub config_path: PathBuf,
    pub worker_tick_interval: Duration,
}

impl Default for AdsRuntimeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            config_path: PathBuf::from("ads.toml"),
            worker_tick_interval: Duration::from_millis(20),
        }
    }
}

/// `[runtime.enip]` (specification 50 §5 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnipRuntimeConfig {
    pub enabled: bool,
    pub config_path: PathBuf,
}

impl Default for EnipRuntimeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            config_path: PathBuf::from("enip.toml"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcUaClientRuntimeConfig {
    pub enabled: bool,
    pub config_path: PathBuf,
    pub poll_interval: Duration,
}

impl Default for OpcUaClientRuntimeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            config_path: PathBuf::from("opcua_client.toml"),
            poll_interval: Duration::from_millis(250),
        }
    }
}

/// `[runtime.s7]`: the S7 connections (specification 51 §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7RuntimeConfig {
    /// Whether the connections of `config_path` run. Absent: `false`.
    pub enabled: bool,
    /// The file with the connections and points; a relative path is in the project folder.
    pub config_path: PathBuf,
}

impl Default for S7RuntimeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            config_path: PathBuf::from("s7.toml"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct IoConfig {
    pub drivers: Vec<IoDriverConfig>,
    pub safe_state: IoSafeState,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IoDriverConfig {
    pub name: SmolStr,
    pub params: toml::Value,
    pub enabled: bool,
}

impl IoDriverConfig {
    /// A number for the driver's parameters, whatever their order in the file: a running driver
    /// keeps it, so that a changed file is not taken for what runs (specification 11, fleet
    /// topology). It is compared only within one process.
    #[must_use]
    pub(crate) fn settings_number(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        // The tables of a value are sorted by key.
        self.params.to_string().hash(&mut hasher);
        hasher.finish()
    }
}

#[derive(Debug, Clone)]
pub struct RuntimeBundle {
    pub root: PathBuf,
    pub runtime: RuntimeConfig,
    pub io: IoConfig,
    pub ads: Option<crate::ads::AdsClientConfig>,
    pub ads_config_hash: Option<String>,
    /// The connections of `enip.toml`, when `[runtime.enip]` is on (specification 50 §5).
    pub enip: Option<crate::enip::EnipConfig>,
    pub opcua_client: Option<crate::opcua::OpcUaClientConfig>,
    pub opcua_client_config_hash: Option<String>,
    /// The connections of `s7.toml`, when `[runtime.s7]` switches them on (specification 51 §4).
    pub s7: Option<crate::s7::S7Config>,
    pub s7_config_hash: Option<String>,
    pub simulation: Option<SimulationConfig>,
    /// The project's program image, `program.tpi`, which the computer runs (specification 44 §8.8,
    /// NX-15).
    pub image: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct TaskOverride {
    pub name: SmolStr,
    pub interval: Duration,
    pub priority: u8,
    pub programs: Vec<SmolStr>,
    pub single: Option<SmolStr>,
}

impl RuntimeConfig {
    /// The newest events the runtime's event store keeps: `runtime.events.capacity`, or the
    /// computer's default of 1,000 when the project sets none (specification 11, the event store).
    #[must_use]
    pub fn event_store_capacity(&self) -> usize {
        self.event_capacity
            .unwrap_or(trust_runtime_services::events::EVENT_STORE_CAPACITY)
    }
}

#[cfg(test)]
#[path = "contracts/contract_tests.rs"]
mod contract_tests;
