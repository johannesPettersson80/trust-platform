use schemars::JsonSchema;

use super::*;

mod sockets;
pub(crate) use sockets::{connect_entry, listen_entry, ListenValue};
mod validation;

pub(super) fn parse_runtime_toml_from_text(
    text: &str,
    file_name: &str,
) -> Result<RuntimeConfig, RuntimeError> {
    read_runtime_toml(text).map_err(|refused| file_error(file_name, refused))
}

pub(super) fn parse_io_toml_from_text(
    text: &str,
    file_name: &str,
) -> Result<IoConfig, RuntimeError> {
    read_io_toml(text).map_err(|refused| file_error(file_name, refused))
}

/// `runtime.toml`'s text as the runtime reads it, or how the reading failed.
pub(super) fn read_runtime_toml(text: &str) -> Result<RuntimeConfig, Refused> {
    let raw: RuntimeToml = toml::from_str(text).map_err(Refused::Toml)?;
    raw.into_config().map_err(Refused::Settings)
}

/// `io.toml`'s text as the runtime reads it, or how the reading failed.
pub(super) fn read_io_toml(text: &str) -> Result<IoConfig, Refused> {
    let raw: IoToml = toml::from_str(text).map_err(Refused::Toml)?;
    raw.into_config().map_err(Refused::Settings)
}

/// The error of the file `file_name` whose reading failed as `refused`: TOML's error and a
/// refusal of a setting's value each after the file's name.
fn file_error(file_name: &str, refused: Refused) -> RuntimeError {
    match refused {
        Refused::Toml(err) => RuntimeError::InvalidConfig(format!("{file_name}: {err}").into()),
        Refused::Settings(RuntimeError::InvalidConfig(message)) => {
            RuntimeError::InvalidConfig(format!("{file_name}: {message}").into())
        }
        Refused::Settings(other) => other,
    }
}

/// The JSON Schema of `runtime.toml`: each section and setting that the runtime accepts, with the
/// description that it keeps beside the field that it reads the setting into. The language server's
/// hover reads it (specification 14 §6.6.12).
#[must_use]
pub fn runtime_toml_schema() -> serde_json::Value {
    schemars::schema_for!(RuntimeToml).into()
}

/// The JSON Schema of `io.toml`: each section and setting that the runtime accepts, with the
/// description that it keeps beside the field that it reads the setting into. The settings inside
/// a driver's `params` are the driver's own, which this schema leaves open. The language server's
/// hover reads it (specification 14 §6.6.12).
#[must_use]
pub fn io_toml_schema() -> serde_json::Value {
    schemars::schema_for!(IoToml).into()
}

/// The JSON Schema of the settings in `params` of the I/O driver that `driver` names, by any of
/// its names, as the runtime reads a driver's name (`modbus_tcp` names `modbus-tcp`): each setting
/// that the driver reads, with its description. The language server's hover reads it
/// (specification 14 §6.6.12). `None` for a name of no driver, and for a driver that describes no
/// settings.
#[must_use]
pub fn io_driver_settings_schema(driver: &str) -> Option<serde_json::Value> {
    let canonical = crate::io::IoDriverRegistry::default_registry().canonical_name(driver)?;
    match canonical.as_str() {
        "modbus-tcp" => Some(trust_runtime_services::io_drivers::modbus::settings_schema()),
        "mqtt" => Some(trust_runtime_services::io_drivers::mqtt::settings_schema()),
        "gpio" => Some(crate::io::GpioDriver::settings_schema()),
        "ethercat" => Some(crate::io::EthercatIoDriver::settings_schema()),
        "analog" => Some(trust_runtime_services::io_drivers::analog::settings_schema()),
        "pwm" => Some(trust_runtime_services::io_drivers::pwm::settings_schema()),
        "counter" => Some(trust_runtime_services::io_drivers::counter::settings_schema()),
        "can" => Some(trust_runtime_services::io_drivers::can::settings_schema()),
        _ => None,
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuntimeToml {
    /// Identifies the file format of this `runtime.toml`. It holds only the format version.
    bundle: BundleSection,
    /// The resource this runtime runs: its name and how often it scans.
    resource: ResourceSection,
    /// How this runtime instance executes: control, logging, retain, watchdog and fault policy,
    /// plus the optional web, discovery, mesh, ADS, OPC UA and observability interfaces.
    runtime: RuntimeSection,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct BundleSection {
    /// The format version of this file. Write `1`; any other value is refused.
    version: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ResourceSection {
    /// The name of the resource this runtime runs, not empty. It must match the `RESOURCE` that the
    /// program's `CONFIGURATION` declares, ignoring case. Other runtimes use it to name this
    /// runtime in the mesh and in Runtime Cloud.
    name: String,
    /// How often the main scan runs, in milliseconds. At least 1.
    cycle_interval_ms: u64,
    /// The most statements and loop passes one run of a task may take before the runtime ends the
    /// scan as an infinite loop. 1 to 4294967295. Absent: `1000000`.
    max_statements_per_scan: Option<u64>,
    /// Task entries that the runtime checks but does not apply: the program's tasks, with their
    /// intervals, priorities and programs, come from the `TASK` declarations of its
    /// `CONFIGURATION`. Absent: none.
    tasks: Option<Vec<TaskSection>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TaskSection {
    /// The name of the task. Not empty.
    name: String,
    /// The task's interval, in milliseconds. At least 1.
    interval_ms: u64,
    /// The task's priority, 0 to 255.
    priority: u8,
    /// The program instances of the task. At least one; no entry is empty.
    programs: Vec<String>,
    /// The name of the task's `SINGLE` event input, if it has one.
    single: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuntimeSection {
    /// No longer selects anything: every runtime runs the compiled program, so leave it out. `vm`
    /// and `native` are still accepted so that older projects start; `interpreter` and any other
    /// value are refused.
    execution_backend: Option<String>,
    /// How tools such as `trust-runtime ctl` and the VS Code extension reach this runtime: the
    /// control endpoint, its access token and the debug mode.
    control: ControlSection,
    /// How much the runtime writes to its log.
    log: LogSection,
    /// The event store, where the runtime keeps its newest events. Absent: the default capacity.
    events: Option<EventsSection>,
    /// The flight recorder, which keeps the most recent cycles: a fault then leaves a trace of
    /// what led to it. Absent: no flight recorder.
    trace: Option<TraceSection>,
    /// The output that `trust-runtime identify` blinks. Absent: no identify output.
    identify: Option<IdentifySection>,
    /// How the values of `RETAIN` variables are kept across a restart or a power loss.
    retain: RetainSection,
    /// Supervises the scan time and acts when a scan takes too long or hangs.
    watchdog: WatchdogSection,
    /// What the runtime does when the program faults.
    fault: FaultSection,
    /// The built-in web server: the web interface, the runtime HMI at `/hmi` and the web API.
    /// Absent: the server runs with its defaults, on `0.0.0.0:8080`.
    web: Option<WebSection>,
    /// The certificate set that the web server and the mesh use for TLS. Absent: TLS is off.
    tls: Option<TlsSection>,
    /// Rules for deployments sent to this runtime, such as requiring a signature.
    deploy: Option<DeploySection>,
    /// How this runtime announces itself on the local network with mDNS and finds other runtimes.
    /// Absent: discovery runs with its defaults.
    discovery: Option<DiscoverySection>,
    /// The runtime-to-runtime mesh, built on Zenoh: which values this runtime publishes to its
    /// peers and which it takes from them. Absent: the mesh is off.
    mesh: Option<MeshSection>,
    /// Runtime Cloud policy: the profile, this runtime's site, the rules for writes to other
    /// runtimes and the preferred links between runtimes.
    cloud: Option<RuntimeCloudSection>,
    /// Linux real-time settings. At start the runtime checks the scan thread against them; it locks
    /// memory and pins CPUs itself, but the scheduler policy and priority come from the service
    /// manager. Absent: no real-time checks.
    realtime: Option<RealtimeSection>,
    /// OpenOT telemetry: the runtime publishes records to a shared-memory ring that OpenOT
    /// collectors read, and can store them in a database. Absent: off.
    openot: Option<OpenOtSection>,
    /// The historian: the runtime records variables to a history file, raises alerts and serves
    /// metrics in Prometheus format. Absent: off.
    observability: Option<ObservabilitySection>,
    /// The Beckhoff ADS client: loads the points described in `ads.toml` and talks to the ADS
    /// devices they name. Absent: off.
    ads: Option<AdsSection>,
    /// The Beckhoff ADS server: lets external ADS clients read, and where allowed write, selected
    /// globals of this runtime. Only plain, unencrypted ADS is served. Absent: off.
    ads_server: Option<AdsServerSection>,
    /// The EtherNet/IP client: reads and writes the tags of Logix controllers, as described in
    /// `enip.toml`. Absent: off.
    enip: Option<EnipSection>,
    /// The OPC UA client: reads selected nodes from external OPC UA servers, as described in
    /// `opcua_client.toml`. Absent: off.
    opcua_client: Option<OpcUaClientSection>,
    /// The Siemens S7 driver: reads and writes the points that `s7.toml` describes in S7 CPUs,
    /// over PUT/GET. Absent: off.
    s7: Option<S7Section>,
    /// The OPC UA server: publishes selected variables of this runtime to OPC UA clients.
    /// Absent: off.
    opcua: Option<OpcUaSection>,
    /// What the program's TCP and UDP blocks may reach: the hosts and ports they may connect and
    /// send to, and the local ports they may listen and receive on. Anything else is refused.
    /// Absent: the blocks reach nothing.
    sockets: Option<sockets::SocketsSection>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ControlSection {
    /// Where the runtime listens for control requests: `unix:///absolute/path` on Linux and macOS,
    /// or `tcp://127.0.0.1:port` on a loopback address, for clients on this computer; or
    /// `tls://<address>:<port>` on any address, for clients on other computers, which needs
    /// `[runtime.tls]` with a certificate and a key. A `tcp://` or `tls://` endpoint needs
    /// `auth_token`. Absent: a socket in the project's `.trust-runtime` folder; on Windows, a
    /// loopback port chosen at each start.
    endpoint: Option<String>,
    /// The secret that clients send with control requests. Needed for a `tcp://` or `tls://`
    /// endpoint and for `[runtime.web] auth = "token"`. Absent: no token, except that the default
    /// endpoint on Windows generates one at each start.
    auth_token: Option<String>,
    /// Turns the debug surface on: attach a debugger, pause, resume, step, evaluate, set and force
    /// variables. Absent: `true` when `mode` is `debug`, otherwise `false`.
    debug_enabled: Option<bool>,
    /// The runtime's control mode: for production or for development. Absent: `production`.
    #[schemars(extend("oneOf" = choices::one_of(&values::CONTROL_MODE)))]
    mode: Option<String>,
    /// Starts the program paused: no scan runs until `resume`. Needs `debug_enabled = true` or
    /// `mode = "debug"`, because only `resume` ends the pause. Absent: `false`.
    start_paused: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlMode {
    Production,
    Debug,
}

impl ControlMode {
    fn parse(text: &str) -> Result<Self, RuntimeError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "production" => Ok(Self::Production),
            "debug" => Ok(Self::Debug),
            _ => Err(RuntimeError::InvalidConfig(
                format!("invalid runtime.control.mode '{text}'").into(),
            )),
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct LogSection {
    /// Which messages the runtime writes to its log. The case does not matter.
    #[schemars(extend("oneOf" = choices::one_of(&values::LOG_LEVEL)))]
    level: String,
}

/// `[runtime.events]`: the event store's capacity (specification 11, the event store).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EventsSection {
    /// The newest events the event store keeps; a newer event displaces the oldest. 1 to 1000000.
    /// Absent: `1000`; a chip uses its own default.
    capacity: Option<usize>,
}

/// `[runtime.trace]`: the flight recorder (specification 48 RU-59, "The flight recorder";
/// specification 11 §6.8.1, "Cycle traces").
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TraceSection {
    /// The cycles `n` of which the runtime always keeps the last `n` to `2n`, so that a fault
    /// leaves a trace of what led to it. `0` or absent keeps no flight recorder. When the memory
    /// cannot be reserved, the resource starts without one.
    flight_recorder: Option<u64>,
}

/// `[runtime.identify]`: the output that `identify` blinks (specification 11, "Identify").
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct IdentifySection {
    /// The output that `identify` blinks: an output bit such as `%QX0.7`, or a GPIO line such as
    /// `gpio:17`. The program must not use that output, and a `%QX` bit needs an I/O driver in
    /// `io.toml` that carries it. Absent: no identify output.
    output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RetainSection {
    /// What the runtime keeps across a restart.
    #[schemars(extend("oneOf" = choices::one_of(&values::RETAIN_MODE)))]
    mode: String,
    /// The file that holds the retained values. Needed when `mode` is `file`. A relative path is in
    /// the runtime's files folder, normally the project folder.
    path: Option<String>,
    /// How often the retained values are saved, in milliseconds. At least 1.
    save_interval_ms: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WatchdogSection {
    /// Whether the watchdog supervises the scan time. With `false`, a scan that takes too long or
    /// hangs is not detected.
    enabled: bool,
    /// The longest a scan may run before the watchdog trips, in milliseconds. At least 1.
    timeout_ms: u64,
    /// What the runtime does when the watchdog trips.
    #[schemars(extend("oneOf" = choices::one_of(&values::WATCHDOG_ACTION)))]
    action: String,
    /// What the runtime does when a scan never returns. Ignored unless `enabled = true`. Absent:
    /// `fault`.
    #[schemars(extend("oneOf" = choices::one_of(&values::HANG_ACTION)))]
    hang_action: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FaultSection {
    /// What the runtime does when the program faults. A halted resource stays faulted until a
    /// `restart` command.
    #[schemars(extend("oneOf" = choices::one_of(&values::FAULT_POLICY)))]
    policy: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WebSection {
    /// Whether the web server runs. Absent: `true`.
    enabled: Option<bool>,
    /// The address and port the web server listens on, written `host:port`. Absent: `0.0.0.0:8080`,
    /// every network interface.
    listen: Option<String>,
    /// Who may use the web pages and the API. Absent: `local`.
    #[schemars(extend("oneOf" = choices::one_of(&values::WEB_AUTH)))]
    auth: Option<String>,
    /// Serves HTTPS with the certificate of `[runtime.tls]`, whose `mode` must not be `disabled`.
    /// Must be `true` when the web server is on, `listen` is not a loopback address and
    /// `[runtime.tls] require_remote` is `true`. Absent: `false`.
    tls: Option<bool>,
    /// Users, sessions and the write policy of the runtime HMI at `/hmi`. A command from the
    /// display needs a logged-in user, and a point can be written only where a
    /// `[[runtime.web.hmi.write]]` rule allows it.
    hmi: Option<crate::hmi::access::config::HmiSection>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TlsSection {
    /// Whether the web server and the mesh have a certificate for TLS, and where it comes from.
    /// Anything but `disabled` needs `cert_path` and `key_path`. Absent: `disabled`.
    #[schemars(extend("oneOf" = choices::one_of(&values::TLS_MODE)))]
    mode: Option<String>,
    /// The server certificate, a PEM file. Needed unless `mode` is `disabled`. A relative path is
    /// in the project folder.
    cert_path: Option<String>,
    /// The private key of the certificate, a PEM file. Needed unless `mode` is `disabled`. A
    /// relative path is in the project folder.
    key_path: Option<String>,
    /// The CA bundle of your site, a PEM file. Needed when `mode` is `provisioned`. When this
    /// runtime calls another runtime over HTTPS it trusts only the certificates of this bundle;
    /// without it, it trusts the public roots.
    ca_path: Option<String>,
    /// When `true`, the web server and the mesh must use TLS (`tls = true`) when they are on and
    /// listen on an address that is not a loopback address; otherwise the project is refused.
    /// Absent: `false`.
    require_remote: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DeploySection {
    /// Accepts a deployment only if it carries a valid signature from a key in the keyring, and a
    /// deployment cannot lift this or bring its own keyring. Needs `keyring_path`. Absent: `false`.
    require_signed: Option<bool>,
    /// The file of trusted deployment signing keys. Needed when `require_signed` is `true`. A
    /// relative path is in the project folder.
    keyring_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DiscoverySection {
    /// Whether the runtime announces itself and looks for other runtimes with mDNS. Absent: `true`.
    enabled: Option<bool>,
    /// The first part of the name this runtime announces, which reads
    /// `<service_name>-<resource name>`. Not empty. Absent: `truST`.
    service_name: Option<String>,
    /// Whether the runtime announces itself. With `false` it still looks for other runtimes.
    /// Absent: `true`.
    advertise: Option<bool>,
    /// The network interfaces to announce on and to search, such as `["eth0"]`. An empty list uses
    /// every interface except loopback. Absent: empty.
    interfaces: Option<Vec<String>>,
    /// A label this runtime announces. Runtime Cloud treats runtimes that announce the same label
    /// as running on the same computer. Not empty when set.
    host_group: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MeshSection {
    /// Whether the mesh runs. Absent: `false`.
    enabled: Option<bool>,
    /// The runtime's role in the mesh. Absent: `peer`.
    #[schemars(extend("oneOf" = choices::one_of(&values::MESH_ROLE)))]
    role: Option<String>,
    /// The address and port the mesh listens on, written `host:port`; a `client` does not listen.
    /// Without `auth_token`, any runtime that reaches this address can join.
    /// Absent: `0.0.0.0:5200`.
    listen: Option<String>,
    /// The peers or routers to connect to, each written `host:port`, `tcp://host:port`,
    /// `tls://host:port` or as a Zenoh locator such as `tcp/host:port`. The mesh links only to
    /// these and to runtimes that connect to it. Absent: none.
    connect: Option<Vec<String>>,
    /// Uses the certificate set of `[runtime.tls]` on mesh connections, with no fallback to plain
    /// text. Needs `[runtime.tls] mode` other than `disabled`. Must be `true` when the mesh is on,
    /// `listen` is not a loopback address and `[runtime.tls] require_remote` is `true`. Absent:
    /// `false`.
    tls: Option<bool>,
    /// A shared secret that peers must present to join the mesh; a peer with a missing or different
    /// token cannot join. Absent: every runtime that reaches the listen address can join.
    auth_token: Option<String>,
    /// The values this runtime publishes to its peers, as program variable paths such as
    /// `P1.LampOut`, or a member or array element such as `Main.Tank.Level` or `Main.Levels[2]`.
    /// Absent: none.
    publish: Option<Vec<String>>,
    /// The values this runtime takes from peers: each entry maps `"<peer>:<path>"` to a local
    /// variable path, such as `"PlcB:P1.LampOut" = "P1.RemoteLamp"`. A peer is its resource name,
    /// or `<site>/<resource>` in another site. Absent: none.
    #[schemars(with = "Option<std::collections::BTreeMap<String, String>>")]
    subscribe: Option<IndexMap<String, String>>,
    /// The Zenoh version that you deploy, such as `1.7.2`. The mesh checks at start that major and
    /// minor are `1.7`; the patch is not checked. Absent: `1.7.2`.
    zenohd_version: Option<String>,
    /// The Zenoh plugins deployed with a `router`, each written `name = "version"`. Every version
    /// must be in the `1.7` family, and a `router` needs at least one entry. Absent: none.
    #[schemars(with = "Option<std::collections::BTreeMap<String, String>>")]
    plugin_versions: Option<IndexMap<String, String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuntimeCloudSection {
    /// The security profile of Runtime Cloud. Absent: `dev`.
    #[schemars(extend("oneOf" = choices::one_of(&values::CLOUD_PROFILE)))]
    profile: Option<String>,
    /// The site this runtime belongs to: 1 to 63 letters, digits, `-` and `_`, starting with a
    /// letter or digit. Runtimes of the same site name this runtime by its resource name, others as
    /// `<site>/<resource>`. Absent or `default-site`: the default site.
    site: Option<String>,
    /// Write rules for the `wan` profile: a write to another runtime is denied unless a rule here
    /// allows it.
    wan: Option<RuntimeCloudWanSection>,
    /// Preferred transports between pairs of runtimes.
    links: Option<RuntimeCloudLinksSection>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuntimeCloudWanSection {
    /// The writes that the `wan` profile allows. Each entry names an action and the runtimes it may
    /// go to. Absent: no write is allowed.
    allow_write: Option<Vec<RuntimeCloudWanAllowRuleSection>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuntimeCloudWanAllowRuleSection {
    /// The write action to allow: `cfg_apply` or `cmd_invoke`.
    action: String,
    /// The runtimes the action may go to: a resource name such as `runtime_b`, `<site>/<resource>`
    /// such as `site-b/runtime_b`, or a pattern with `*` at the start or the end, such as
    /// `site-b/*`. `*` alone matches every runtime.
    target: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuntimeCloudLinksSection {
    /// The preferred transport for each pair of runtimes. Absent: none.
    transports: Option<Vec<RuntimeCloudLinkPreferenceRuleSection>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RuntimeCloudLinkPreferenceRuleSection {
    /// The runtime the link starts at, as its resource name or `<site>/<resource>`.
    source: String,
    /// The runtime the link goes to, written like `source`.
    target: String,
    /// The preferred transport.
    #[schemars(extend("oneOf" = choices::one_of(&values::CLOUD_TRANSPORT)))]
    transport: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RealtimeSection {
    /// Turns the Linux real-time checks on at start; needs `scheduler` to be `fifo` or `rr`. Linux
    /// only. Absent: `false`.
    enabled: Option<bool>,
    /// Requires the kernel to report `PREEMPT_RT`; when it does not, the check records an error.
    /// Ignored unless `enabled = true`. Absent: `false`.
    require_preempt_rt_kernel: Option<bool>,
    /// Locks all current and future memory of the runtime into RAM at start, so that it is never
    /// swapped out. Ignored unless `enabled = true`. Absent: `false`.
    lock_memory: Option<bool>,
    /// The Linux scheduler policy the scan thread is expected to run under. The runtime checks it
    /// but does not set it; set it with the service manager or `chrt`. Absent: `other`.
    #[schemars(extend("oneOf" = choices::one_of(&values::SCHEDULER)))]
    scheduler: Option<String>,
    /// The real-time priority the scan thread is expected to have, 0 to 99, and at least 1 with
    /// `fifo` or `rr`. The runtime checks it but does not set it. Absent: `70`.
    priority: Option<u8>,
    /// The CPU numbers that the runtime pins its scan thread to, such as `[2, 3]`, each at most
    /// once. Ignored unless `enabled = true`. Absent: no pinning.
    cpu_affinity: Option<Vec<usize>>,
    /// Refuses to start when the real-time checks find a mismatch; otherwise the runtime starts and
    /// reports the posture as degraded. Ignored unless `enabled = true`. Absent: `false`.
    strict: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpenOtSection {
    /// Whether the runtime publishes OpenOT telemetry to the shared-memory ring, which needs Linux
    /// or macOS. A failed append fails the scan. Absent: `false`.
    enabled: Option<bool>,
    /// The shared-memory file that holds the ring; the runtime creates it at start and OpenOT
    /// collectors open the same file. Needed when `enabled` is `true`. A relative path is in the
    /// project folder.
    path: Option<String>,
    /// The size of the ring, in bytes. 1 to 4294967295, the most that the ring's header records.
    /// Absent: `4096`.
    capacity: Option<usize>,
    /// The fence mode of the telemetry. Absent: `fenced`.
    #[schemars(extend("oneOf" = choices::one_of(&values::OPENOT_FENCE)))]
    fence_mode: Option<String>,
    /// Confirms that `fence_mode = "unfenced"` is meant for a proof run. Absent: `false`.
    allow_unfenced_for_proof: Option<bool>,
    /// Where the telemetry's records come from. Absent: `heartbeat`.
    #[schemars(extend("oneOf" = choices::one_of(&values::OPENOT_SOURCE)))]
    source: Option<String>,
    /// The same as a one-entry `producer_instances`: one ST producer function block instance,
    /// written `Program.Instance` such as `Main.OotProducer`. Needs `source = "st-fb"`. Set only
    /// one of the two keys.
    producer_instance: Option<String>,
    /// The ST producer function block instances to publish from, each written `Program.Instance`
    /// such as `Main.OotProducer`, drained in the order listed into one ring. No duplicates. Needed
    /// when `source` is `st-fb`; refused with `heartbeat`.
    producer_instances: Option<Vec<String>>,
    /// Writes the telemetry records to a database, in the background and off the scan. It writes
    /// when both `[runtime.openot] enabled` and this section's `enabled` are `true`. Only the
    /// table of the chosen `backend` is allowed. Absent: off.
    persistence: Option<OpenOtPersistenceSection>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpenOtPersistenceSection {
    /// Starts the persistence worker. Needs `[runtime.openot] enabled = true`. Absent: `false`.
    enabled: Option<bool>,
    /// The database to write to. The runtime never falls back to another one. Needed when `enabled`
    /// is `true`, with the table of that backend.
    #[schemars(extend("oneOf" = choices::one_of(&values::PERSISTENCE_BACKEND)))]
    backend: Option<String>,
    /// The most records written to the database in one batch. At least 1, and not above
    /// `queue_capacity`. Absent: `256`.
    batch_size: Option<usize>,
    /// The longest the idle worker waits between attempts to write, in milliseconds. At least 1.
    /// Absent: `250`.
    flush_interval_ms: Option<u64>,
    /// The most records the worker takes from the ring at one read; when more are waiting,
    /// persistence reports an error. At least 1, and not below `batch_size`. Absent: `4096`.
    queue_capacity: Option<usize>,
    /// How long the runtime waits for the worker to finish when it stops, in milliseconds.
    /// At least 1. Absent: `5000`.
    shutdown_timeout_ms: Option<u64>,
    /// The wait before the first retry after a temporary failure, in milliseconds. At least 1, and
    /// not above `retry_max_ms`. Absent: `250`.
    retry_initial_ms: Option<u64>,
    /// The longest wait between retries, in milliseconds. At least 1. Absent: `30000`.
    retry_max_ms: Option<u64>,
    /// The factor by which the wait grows after each failed retry, 1 to 16. Absent: `2`.
    retry_multiplier: Option<u8>,
    /// How many temporary failures in a row the worker retries before persistence faults.
    /// At least 1. Absent: `20`.
    retry_max_attempts: Option<u32>,
    /// Settings for `backend = "sqlite"`: a database file on this computer. Allowed only with that
    /// backend, and needed with it when `enabled` is `true`.
    sqlite: Option<OpenOtSqlitePersistenceSection>,
    /// Settings for `backend = "postgresql"`. Allowed only with that backend, and needed with it
    /// when `enabled` is `true`.
    postgresql: Option<OpenOtRemoteSqlPersistenceSection>,
    /// Settings for `backend = "timescaledb"`. The database needs the TimescaleDB extension, and
    /// the runtime creates the OpenOT hypertable. Allowed only with that backend, and needed with
    /// it when `enabled` is `true`.
    timescaledb: Option<OpenOtRemoteSqlPersistenceSection>,
    /// Settings for `backend = "mysql"`, for MySQL and MariaDB. Allowed only with that backend, and
    /// needed with it when `enabled` is `true`.
    mysql: Option<OpenOtMySqlPersistenceSection>,
    /// Settings for `backend = "sqlserver"`. Allowed only with that backend, and needed with it
    /// when `enabled` is `true`.
    sqlserver: Option<OpenOtRemoteSqlPersistenceSection>,
    /// Settings for `backend = "influxdb3"`. The runtime writes to a local SQLite spool first and
    /// delivers to InfluxDB from there, in order. Allowed only with that backend, and needed with
    /// it when `enabled` is `true`.
    influxdb3: Option<OpenOtInfluxDb3PersistenceSection>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpenOtSqlitePersistenceSection {
    /// The SQLite database file. A relative path is in the runtime's files folder, normally the
    /// project folder.
    #[schemars(required)]
    path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpenOtRemoteSqlPersistenceSection {
    /// The name of the environment variable that holds the connection URL, which never goes in this
    /// file.
    #[schemars(required)]
    connection_url_env: Option<String>,
    /// The database schema the runtime uses: letters, digits and `_`, starting with a letter or
    /// `_`.
    #[schemars(required)]
    schema: Option<String>,
    /// How the connection uses TLS, which it must. PostgreSQL and TimescaleDB take only `require`.
    #[schemars(required)]
    #[schemars(extend("oneOf" = choices::one_of(&values::REMOTE_SQL_TLS)))]
    tls: Option<String>,
    /// The CA certificate, a PEM file, that signed the database server's certificate. A relative
    /// path is in the project folder.
    #[schemars(required)]
    ca_cert_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpenOtMySqlPersistenceSection {
    /// The name of the environment variable that holds the connection URL, which never goes in this
    /// file.
    #[schemars(required)]
    connection_url_env: Option<String>,
    /// The MySQL or MariaDB database the runtime uses: letters, digits and `_`, starting with a
    /// letter or `_`.
    #[schemars(required)]
    database: Option<String>,
    /// How the connection uses TLS, which it must.
    #[schemars(required)]
    #[schemars(extend("oneOf" = choices::one_of(&values::MYSQL_TLS)))]
    tls: Option<String>,
    /// The CA certificate, a PEM file, that signed the database server's certificate. A relative
    /// path is in the project folder.
    #[schemars(required)]
    ca_cert_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpenOtInfluxDb3PersistenceSection {
    /// The name of the environment variable that holds the address of the InfluxDB server.
    #[schemars(required)]
    host_env: Option<String>,
    /// The name of the environment variable that holds the access token, which never goes in this
    /// file.
    #[schemars(required)]
    token_env: Option<String>,
    /// The InfluxDB database that receives the records.
    #[schemars(required)]
    database: Option<String>,
    /// The local SQLite file that holds the records until InfluxDB has acknowledged them, which
    /// keeps them through an InfluxDB outage. A relative path is in the runtime's files folder,
    /// normally the project folder.
    #[schemars(required)]
    spool_path: Option<String>,
    /// The size limit of the spool, in bytes, greater than 0. A full spool makes persistence fault,
    /// so leave extra disk space for the write-ahead log.
    #[schemars(required)]
    max_bytes: Option<u64>,
    /// The CA certificate, a PEM file, that signed the InfluxDB server's certificate. A relative
    /// path is in the project folder.
    #[schemars(required)]
    ca_cert_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ObservabilitySection {
    /// Whether the historian runs: it records variables, raises alerts and serves the metrics page.
    /// Absent: `false`.
    enabled: Option<bool>,
    /// How often the historian samples, in milliseconds. At least 1. Absent: `1000`.
    sample_interval_ms: Option<u64>,
    /// Which variables are recorded. Absent: `all`.
    #[schemars(extend("oneOf" = choices::one_of(&values::RECORDING_MODE)))]
    mode: Option<String>,
    /// The variables to record in `allowlist` mode, as glob patterns on the variable's full name,
    /// such as `P1.LampOut` or `P1.*`. Needed when `mode` is `allowlist`. Absent: none.
    include: Option<Vec<String>>,
    /// The file that the historian appends its samples to, one JSON object per line; it reads the
    /// newest back at start. A relative path is in the runtime's files folder, normally the project
    /// folder. Absent: `history/historian.jsonl`.
    history_path: Option<String>,
    /// The newest samples the historian keeps for queries. At least 1. Absent: `20000`.
    max_entries: Option<usize>,
    /// Whether the web server serves the runtime's metrics in Prometheus format at
    /// `prometheus_path`, which it does only when `enabled` is `true` here and the web server is
    /// on. Absent: `true`.
    prometheus_enabled: Option<bool>,
    /// The URL path of the metrics page. Must start with `/`. Absent: `/metrics`.
    prometheus_path: Option<String>,
    /// Alert rules. Each entry watches one recorded variable and raises an alert when it goes above
    /// or below a limit. Absent: no alerts.
    alerts: Option<Vec<AlertSection>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AdsSection {
    /// Loads `ads.toml` and starts the ADS client workers when the runtime starts. Absent: `false`.
    enabled: Option<bool>,
    /// The ADS client file that describes the points. A relative path is in the project folder.
    /// Absent: `ads.toml`.
    config_path: Option<String>,
    /// How often the background ADS worker wakes, in milliseconds; the scan does no socket I/O.
    /// At least 1. Absent: `20`.
    worker_tick_interval_ms: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct S7Section {
    /// Starts the S7 connections described in `config_path` when the runtime starts. Needs that
    /// file. Absent: `false`.
    enabled: Option<bool>,
    /// The S7 file with the CPUs and the points to read and write. A relative path is in the
    /// project folder. Absent: `s7.toml`.
    config_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EnipSection {
    /// Starts the EtherNet/IP connections described in `config_path` when the runtime starts.
    /// Needs that file. Absent: `false`.
    enabled: Option<bool>,
    /// The EtherNet/IP file with the connections and the points to exchange. A relative path is
    /// in the project folder. Absent: `enip.toml`.
    config_path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpcUaClientSection {
    /// Starts the OPC UA client connections described in `config_path` when the runtime starts.
    /// Needs that file. Absent: `false`.
    enabled: Option<bool>,
    /// The OPC UA client file with the connections and the nodes to read. A relative path is in the
    /// project folder. Absent: `opcua_client.toml`.
    config_path: Option<String>,
    /// How often the background worker of each OPC UA client connection wakes, in milliseconds.
    /// At least 10. Absent: `250`.
    poll_interval_ms: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AdsServerSection {
    /// Starts the ADS server so that external ADS clients can connect. Needs `listen` and
    /// `insecure_transport = true`. Absent: `false`.
    enabled: Option<bool>,
    /// The local IP address the server listens on, such as `192.168.77.10`. It must be one concrete
    /// address: `0.0.0.0` and `::` are refused, and so is a public address unless
    /// `unsafe_allow_public_bind` is `true`. Needed when `enabled` is `true`.
    listen: Option<String>,
    /// The ADS port this server answers to, 1 to 65535. The TCP listener always uses the ADS router
    /// port 48898. Absent: `851`.
    ads_port: Option<u16>,
    /// The six-number AMS Net ID of this server, such as `192.168.77.10.1.1`. Absent: the `listen`
    /// address followed by `.1.1`; needed when `listen` is not IPv4.
    ams_net_id: Option<String>,
    /// Confirms that you accept plain, unencrypted ADS, the only kind served. Must be `true` when
    /// `enabled` is `true`. Absent: `false`.
    insecure_transport: Option<bool>,
    /// Lets ADS clients write at all. They can write only the symbols matched by `writable`.
    /// Absent: `false`.
    writes_enabled: Option<bool>,
    /// A prefix for the published symbol names, which then read `<namespace>.global.<name>` instead
    /// of `global.<name>`. Absent: empty.
    symbol_namespace: Option<String>,
    /// Accepts clients that give only an AMS Net ID, with no source address check; for lab or
    /// loopback use. Needed for `allow_clients`. Absent: `false`.
    allow_unpinned_clients: Option<bool>,
    /// Lets `listen` be a public or NAT-suspect address. Plain ADS must not face a public network.
    /// Absent: `false`.
    unsafe_allow_public_bind: Option<bool>,
    /// The most symbols the server publishes. At least 1. Absent: `256`.
    max_symbols: Option<usize>,
    /// The most ADS clients connected at once. At least 1. Absent: `8`.
    max_clients: Option<usize>,
    /// The most notification subscriptions one client may hold. At least 1. Absent: `64`.
    max_subscriptions_per_client: Option<usize>,
    /// The most notification subscriptions all clients may hold together. At least 1.
    /// Absent: `256`.
    max_total_subscriptions: Option<usize>,
    /// The largest AMS/TCP frame the server accepts, in bytes. At least 1. Absent: `65536`.
    max_frame_bytes: Option<usize>,
    /// The most items one sum-up request may hold. At least 1. Absent: `512`.
    max_sumup_items: Option<usize>,
    /// The largest single write the server accepts, in bytes. At least 1. Absent: `8192`.
    max_write_bytes: Option<usize>,
    /// The longest `STRING` the server publishes, in characters: a global declared longer is not
    /// published. At least 1. Absent: `4096`.
    max_string_bytes: Option<usize>,
    /// How long the server waits for data on a client's socket, in milliseconds. At least 1.
    /// Absent: `5000`.
    read_timeout_ms: Option<u64>,
    /// How long a client may stay idle before the server drops it, in milliseconds. At least 1.
    /// Absent: `60000`.
    idle_timeout_ms: Option<u64>,
    /// The shortest notification cycle the server accepts, in milliseconds. At least 1.
    /// Absent: `50`.
    min_notification_cycle_ms: Option<u64>,
    /// The runtime globals to publish, as glob patterns on the symbol name or the global's name,
    /// such as `global.TankLevel` or `Tank*`. An empty list publishes nothing. Absent: none.
    expose: Option<Vec<String>>,
    /// The published symbols that ADS clients may write, as glob patterns, each covered by
    /// `expose`. Needs `writes_enabled = true`. Absent: none.
    writable: Option<Vec<String>>,
    /// AMS Net IDs of clients accepted without a source address check, such as `127.0.0.1.1.100`;
    /// for lab use. Needs `allow_unpinned_clients = true`. Absent: none.
    allow_clients: Option<Vec<String>>,
    /// The ADS clients that may connect. Each entry gives the client's AMS Net ID and the source
    /// address or network it must come from. With no entry, no client may connect.
    clients: Option<Vec<AdsServerClientSection>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AdsServerClientSection {
    /// The AMS Net ID the client uses: six numbers, such as `192.168.77.20.1.1`.
    ams_net_id: String,
    /// The one IP address the client must connect from. Set `source_ip` or `source_cidr`, not both;
    /// one of them is needed unless `allow_unpinned_clients` is `true`.
    source_ip: Option<String>,
    /// The network the client must connect from, in CIDR form such as `192.168.77.0/24`. Set
    /// `source_ip` or `source_cidr`, not both.
    source_cidr: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AlertSection {
    /// The name of the alert. Not empty.
    name: String,
    /// The variable to watch, by the full name the historian records it under, such as
    /// `P1.Pressure`. It must be a recorded variable, so with `mode = "allowlist"` it must also
    /// match `include`. Not empty.
    variable: String,
    /// Raises the alert when the value goes above this number. Set `above`, `below` or both.
    above: Option<f64>,
    /// Raises the alert when the value goes below this number. Set `above`, `below` or both.
    below: Option<f64>,
    /// How many samples in a row must breach the limit before the alert is raised. At least 1.
    /// Absent: `1`.
    debounce_samples: Option<u32>,
    /// What runs when the alert is raised or cleared: `log` writes a warning to the runtime log, an
    /// `http://` or `https://` address gets a POST with the event as JSON, and anything else is a
    /// file path, placed like `history_path`, that receives one JSON line per event. Absent: no
    /// hook runs.
    hook: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpcUaSection {
    /// Starts the OPC UA server. Needs `allow_anonymous = true` or a `username` and `password`.
    /// Absent: `false`.
    enabled: Option<bool>,
    /// The address and port the server listens on, written `host:port`. Not empty.
    /// Absent: `0.0.0.0:4840`.
    listen: Option<String>,
    /// The path of the endpoint URL. Must start with `/`. Absent: `/`.
    endpoint_path: Option<String>,
    /// The namespace URI of the published variables. Not empty. Absent: `urn:trust:runtime`.
    namespace_uri: Option<String>,
    /// How often the server publishes new values, in milliseconds. At least 1. Absent: `250`.
    publish_interval_ms: Option<u64>,
    /// The most variables the server publishes. At least 1. Absent: `128`.
    max_nodes: Option<usize>,
    /// The variables to publish, as glob patterns: a global by its name, such as `TankLevel`, or a
    /// program's variable as `Instance.Variable`, such as `App.Speed`. Absent or empty: every
    /// variable, up to `max_nodes`, globals first.
    expose: Option<Vec<String>>,
    /// The OPC UA security policy. The case, `-` and `_` do not matter. Absent: `basic256sha256`.
    #[schemars(extend("oneOf" = choices::one_of(&values::OPCUA_SECURITY_POLICY)))]
    security_policy: Option<String>,
    /// The message security mode. The case, `-` and `_` do not matter. Absent: `sign_and_encrypt`.
    #[schemars(extend("oneOf" = choices::one_of(&values::OPCUA_SECURITY_MODE)))]
    security_mode: Option<String>,
    /// Lets clients connect without a user name and password. Absent: `false`.
    allow_anonymous: Option<bool>,
    /// The user name that clients log in with. Set it together with `password`. Absent: none.
    username: Option<String>,
    /// The password for `username`, stored in this file as written. Set it together with
    /// `username`. Absent: none.
    password: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct IoToml {
    /// The project's I/O: the drivers that connect the program's inputs and outputs to devices,
    /// and the safe values of outputs.
    io: IoSection,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct IoSection {
    /// The project's one driver, in the single-driver form, by its name or another name of it. The
    /// case does not matter. Not together with `drivers`. Absent: the drivers come from `drivers`.
    #[schemars(extend("oneOf" = choices::one_of(&values::IO_DRIVER)))]
    driver: Option<String>,
    /// The settings of `driver`, as a table. Which settings it takes depends on the driver. Only
    /// with `driver`. Absent: an empty table.
    #[schemars(with = "Option<serde_json::Map<String, serde_json::Value>>")]
    params: Option<toml::Value>,
    /// The project's drivers, in the multi-driver form: one entry for each, with its `name`, its
    /// `params` and, optionally, `enabled`. Not together with `driver` or `params`. Absent: the
    /// driver comes from `driver`.
    drivers: Option<Vec<IoDriverSection>>,
    /// The outputs that the runtime drives to a safe value when it halts the resource: when the
    /// watchdog halts it, and when a fault halts it under the fault policy `safe_halt`. Each entry
    /// gives an output's `address` and its `value`. Absent: none.
    safe_state: Option<Vec<IoSafeEntry>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = describe_driver_alias)]
struct IoDriverSection {
    /// The driver's name, or another name of it. The case does not matter. Must not be empty. Also
    /// written `driver`.
    #[serde(alias = "driver")]
    #[schemars(extend("oneOf" = choices::one_of(&values::IO_DRIVER_NAME)))]
    name: String,
    /// The driver's settings, as a table. Which settings it takes depends on the driver. Absent:
    /// an empty table.
    #[schemars(with = "Option<serde_json::Map<String, serde_json::Value>>")]
    params: Option<toml::Value>,
    /// Whether the runtime starts the driver. With `false` the entry stays in the file, but the
    /// runtime does not start the driver, and neither its start nor `trust-runtime validate`
    /// checks the driver's settings. Absent: `true`.
    enabled: Option<bool>,
}

/// Describes `driver`, the other name that an entry's `name` is read by, which the schema of the
/// entry otherwise leaves out.
fn describe_driver_alias(schema: &mut schemars::Schema) {
    let Some(properties) = schema
        .get_mut("properties")
        .and_then(serde_json::Value::as_object_mut)
    else {
        return;
    };
    let Some(mut alias) = properties.get("name").cloned() else {
        return;
    };
    alias["description"] = "The driver's name, written as `driver`, which the runtime reads as \
                            `name`. An entry gives one of the two."
        .into();
    properties.insert("driver".to_owned(), alias);
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct IoSafeEntry {
    /// The address of the output, such as `%QX0.0` for a bit or `%QW2` for a word.
    address: String,
    /// The output's safe value, as text: `TRUE` or `FALSE` (or `1` or `0`) for a bit; for a byte,
    /// word, double word or long word, a whole number that fits it, such as `0` to `255` for a
    /// byte, in decimal or in hexadecimal after `0x`.
    value: String,
}

#[cfg(test)]
mod schema_tests;
