//! What the extension sends with a Devices & Connections request: the panel's
//! session and view, and the facts that only VS Code knows, such as its settings, the stored
//! tokens and the debug session. The extension only collects these facts; the rules that use
//! them are in this crate.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use trust_runtime::config::fleet_manifest::FleetStartFailure;
use trust_runtime::config::workspace_projects::project_owns;

use crate::controller::Transition;

/// One `trust-lsp.devicesView` request.
#[derive(Debug, Clone, Deserialize)]
pub struct ViewRequest {
    /// The panel's session.
    pub session: String,
    /// The request's number; each request of a session has a larger one.
    pub seq: u64,
    /// Which inputs the request reads again.
    #[serde(default)]
    pub gather: GatherMode,
    /// The project chosen in the project list; absent until the user chooses one.
    #[serde(default)]
    pub project: Option<PathBuf>,
    /// The workspace folders, in the order VS Code lists them.
    #[serde(default)]
    pub workspace_folders: Vec<PathBuf>,
    /// What the panel shows.
    #[serde(default)]
    pub view: ViewOptions,
    /// The facts that only VS Code knows.
    #[serde(default)]
    pub host: HostFacts,
}

/// Which inputs a request reads again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GatherMode {
    /// `auto`: every input older than its period.
    #[default]
    Auto,
    /// `now`: every input, as after an action.
    Now,
    /// `none`: no input; the answer comes from what the session holds, as while typing a search.
    #[serde(rename = "none")]
    Cached,
}

/// What the panel shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ViewOptions {
    /// The search text.
    pub search: String,
    /// The protocols that the filter hides.
    pub hidden_protocols: Vec<String>,
    /// The selected item's id.
    pub selected: Option<String>,
    /// The runtime that the add window is about, which a found device is then added to.
    pub adding_to: Option<String>,
    /// Whether this computer looks around by itself: for the runtimes that announce themselves and for what
    /// is on its USB. Only a panel that is shown asks for it.
    pub look_around: bool,
    /// The finds that the user put aside until the next search.
    pub dismissed: Vec<String>,
    /// Whether the options of the search are open.
    pub search_options: bool,
}

/// The facts that only VS Code knows. The extension reads them and sends them unchanged.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct HostFacts {
    /// The extension's `trust-runtime` executable.
    pub runtime_executable: Option<PathBuf>,
    /// The `trust.runtime` settings.
    pub settings: HostSettings,
    /// The stored token of each endpoint, sent as `[{ endpoint, authToken }]`: a trace of the
    /// language server knows a credential by the name of its field (specification 25 §6.4).
    #[serde(deserialize_with = "tokens_by_endpoint")]
    pub tokens: BTreeMap<String, Token>,
    /// The name that the user gave each added endpoint.
    pub endpoint_labels: BTreeMap<String, String>,
    /// The selected run target's id.
    pub run_target: Option<String>,
    /// The control endpoint of the runtime that the window is connected to, with or without a
    /// debugger.
    pub connected: Option<String>,
    /// The control endpoints of the runtimes that a debug session of the window is attached to.
    pub debugged: Vec<String>,
    /// The Structured Text debug session, while one exists: the launch of the simulator, or the
    /// attach to a runtime.
    pub debug_session: Option<DebugSessionFacts>,
    /// The simulator's control endpoint and token, when the extension set them for the debug
    /// session.
    pub simulator: Option<SimulatorFacts>,
    /// The simulator's current I/O values.
    pub io_state: Vec<IoValue>,
    /// What VS Code does to a runtime of this computer at this moment. No answer of the runtime
    /// tells a restart from a stop.
    pub transitions: Vec<HostTransition>,
    /// Whether the compiler is being installed at this moment (specification 44 §4.6).
    pub preparing_compiler: bool,
    /// The user name that signed in last to a computer over SSH.
    pub ssh_user: Option<String>,
    /// The computers that get truST at this moment.
    pub installs: Vec<Installation>,
    /// The runtimes of this computer whose last start failed, which the engine adds.
    #[serde(skip)]
    pub failed_starts: Vec<FailedStart>,
}

/// An installation of truST that has not ended, or that failed: over SSH on a computer, or over USB
/// on a chip.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Installation {
    /// The computer's address, as the action that began it named it; for a chip its own name.
    pub computer: String,
    /// What was asked for, when it is a chip.
    #[serde(default)]
    pub chip: Option<ChipInstall>,
    /// What it does now, in the installer's words.
    #[serde(default)]
    pub step: String,
    /// Why it failed, once it has ended so.
    #[serde(default)]
    pub failure: Option<String>,
}

/// What installing truST on a chip needs. The password of its network is no part of it: the
/// installer asks for it, as it does for the one of a computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChipInstall {
    /// The chip, by its name in the chip files.
    pub chip: String,
    /// Its USB serial port; none when it is the only such chip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    /// What it is called in its network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The Wi-Fi network that it joins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wifi: Option<String>,
    /// A firmware folder in the place of the one that came with truST.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Whether the chip forgets its settings, its token and its pairings.
    #[serde(default)]
    pub reset: bool,
}

/// A runtime of this computer whose last start failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedStart {
    /// The project's folder, which holds the `fleet.toml` of a managed runtime.
    pub project: PathBuf,
    /// The name of the managed runtime; none for the simulator.
    pub managed: Option<String>,
    /// Why it did not start.
    pub failure: FleetStartFailure,
}

/// A start, a stop or a restart that VS Code has begun and that has not ended.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HostTransition {
    /// The name of the managed runtime; absent for the simulator.
    #[serde(default)]
    pub managed: Option<String>,
    /// What happens to it.
    pub step: Transition,
}

/// One stored token as the extension sends it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredToken {
    endpoint: String,
    auth_token: Token,
}

fn tokens_by_endpoint<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Token>, D::Error> {
    Ok(Vec::<StoredToken>::deserialize(deserializer)?
        .into_iter()
        .map(|stored| (stored.endpoint, stored.auth_token))
        .collect())
}

impl HostFacts {
    /// The control endpoint of the runtime that VS Code is connected to: the window's connection,
    /// else the runtime that a debug session is attached to.
    #[must_use]
    pub fn connected_endpoint(&self) -> Option<&str> {
        let attached = || {
            self.debug_session
                .as_ref()
                .filter(|session| session.kind == DebugSessionKind::Attach && !session.starting)
                .and_then(|session| session.endpoint.as_deref())
        };
        self.connected
            .as_deref()
            .or_else(attached)
            .map(str::trim)
            .filter(|endpoint| !endpoint.is_empty())
    }

    /// Whether the simulator runs the program of another project than `project`.
    #[must_use]
    pub fn simulates_another(&self, project: Option<&Path>) -> bool {
        self.simulator
            .as_ref()
            .zip(project)
            .is_some_and(|(simulator, project)| !simulator.runs(project))
    }

    /// The token for `endpoint`: the running simulator's own, which the extension made for this
    /// debug session, else the stored one.
    #[must_use]
    pub fn token(&self, endpoint: &str) -> Option<&Token> {
        self.simulator
            .as_ref()
            .filter(|simulator| simulator.endpoint.trim() == endpoint.trim())
            .and_then(|simulator| simulator.token.as_ref())
            .or_else(|| self.tokens.get(endpoint))
    }

    /// Keeps `token` for `endpoint` when VS Code has none for it.
    pub(crate) fn learn(&mut self, endpoint: &str, token: &Token) {
        self.tokens
            .entry(endpoint.to_owned())
            .or_insert_with(|| token.clone());
    }

    /// The name that the user gave `endpoint`.
    #[must_use]
    pub fn label(&self, endpoint: &str) -> Option<&str> {
        self.endpoint_labels.get(endpoint).map(String::as_str)
    }
}

/// The `trust.runtime` settings that choose the runtimes the panel reaches.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct HostSettings {
    /// `trust.runtime.mode`.
    pub mode: RunMode,
    /// `trust.runtime.controlEndpoint`.
    pub control_endpoint: String,
    /// `trust.runtime.controlEndpointEnabled`.
    pub use_control_endpoint: bool,
    /// `trust.runtime.fleetEndpoints`: the runtimes that the user added by their address.
    pub additional_endpoints: Vec<String>,
    /// `trust.ads.discoveryPorts`.
    pub ads_discovery_ports: Vec<u16>,
}

impl Default for HostSettings {
    fn default() -> Self {
        Self {
            mode: RunMode::Simulate,
            control_endpoint: String::new(),
            use_control_endpoint: true,
            additional_endpoints: Vec::new(),
            ads_discovery_ports: Vec::new(),
        }
    }
}

/// Whether the project runs the simulator or the runtime of its control endpoint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub enum RunMode {
    /// The simulator. Every mode other than `online` means the simulator.
    #[default]
    Simulate,
    /// The runtime at `trust.runtime.controlEndpoint`.
    Online,
}

impl From<String> for RunMode {
    fn from(mode: String) -> Self {
        if mode == "online" {
            Self::Online
        } else {
            Self::Simulate
        }
    }
}

/// The Structured Text debug session.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DebugSessionFacts {
    /// Whether the session launched the simulator or attached to a runtime.
    pub kind: DebugSessionKind,
    /// The control endpoint that the session talks to.
    #[serde(default)]
    pub endpoint: Option<String>,
    /// The session's name.
    #[serde(default)]
    pub label: Option<String>,
    /// Whether the session is still starting.
    #[serde(default)]
    pub starting: bool,
    /// Why the last start failed.
    #[serde(default)]
    pub failure: Option<DebugFailure>,
}

/// How a debug session reached its runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebugSessionKind {
    /// It launched the simulator.
    Launch,
    /// It attached to a running runtime.
    Attach,
}

/// Why a debug session did not start (specification 25 §5.10).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DebugFailure {
    /// `missing_binary`, `port_conflict`, `workspace_permission`, `stale_runtime` or
    /// `failed_spawn`.
    pub kind: String,
    /// The text for the user.
    pub message: String,
}

/// The simulator's control endpoint and token, which the extension sets for the debug session.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SimulatorFacts {
    /// The control endpoint.
    pub endpoint: String,
    /// The token.
    #[serde(default, rename = "authToken")]
    pub token: Option<Token>,
    /// The CONFIGURATION file that it was started from.
    #[serde(default)]
    pub program: Option<PathBuf>,
}

impl SimulatorFacts {
    /// Whether it runs the program of `project`. The window has one simulator, and its workspace may
    /// hold several projects.
    #[must_use]
    pub fn runs(&self, project: &Path) -> bool {
        self.program
            .as_deref()
            .is_none_or(|program| project_owns(project, program))
    }
}

/// One I/O value of the simulator.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct IoValue {
    /// The variable's name.
    pub name: String,
    /// Its I/O address, such as `%IX0.0`.
    pub address: String,
    /// Its value as text.
    pub value: String,
}

/// A control token. Its debug output never shows the secret.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Token(String);

impl Token {
    /// A token with the text `secret`.
    #[must_use]
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// The secret, for the `auth` of a request.
    #[must_use]
    pub fn secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<redacted>")
    }
}

/// One `trust-lsp.devicesAct` request: the action a view offered, the values the
/// user typed, and the facts that only VS Code knows.
#[derive(Debug, Clone, Deserialize)]
pub struct ActRequest {
    /// The panel's session.
    pub session: String,
    /// The action that the view offered.
    pub op: ActOp,
    /// The form values that the user typed, by field.
    #[serde(default)]
    pub values: serde_json::Map<String, serde_json::Value>,
    /// The chosen project, which is also the fleet root of the runtimes this computer manages
    /// (specification 25 §5.11).
    #[serde(default)]
    pub project: Option<PathBuf>,
    /// The facts that only VS Code knows.
    #[serde(default)]
    pub host: HostFacts,
    /// The caller shows no view, in which what comes of the action could follow: it waits for it.
    #[serde(default)]
    pub wait: bool,
}

/// The action of an [`ActRequest`]: the name and the payload that the view chose.
#[derive(Debug, Clone, Deserialize)]
pub struct ActOp {
    /// The action's name, such as `runtime.connect`.
    pub action: String,
    /// Its arguments, chosen by Rust.
    #[serde(default)]
    pub payload: serde_json::Value,
}

/// One `trust-lsp.devicesBrowse` request: open or refresh a browse pane
/// at the origin that owns the target. Unknown keys are refused.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowseRequest {
    /// The panel's session.
    pub session: String,
    /// The request's number; each request of a session has a larger one.
    pub seq: u64,
    /// What the pane browses.
    pub source: BrowseSource,
    /// What the origin is asked for: `symbols`, `nodes` or `channels`.
    #[serde(default = "default_browse_kind")]
    pub kind: String,
    /// The ADS port, when the source names one.
    #[serde(default)]
    pub port: Option<u16>,
    /// The groups of an OPC UA server that the user opened and that were not read with the rest,
    /// each by its node ([`TreeNode::open`](crate::view::types::TreeNode::open)).
    #[serde(default)]
    pub open: Vec<String>,
    /// Whether the user trusts the certificate that the server just showed, which is recorded then.
    #[serde(default)]
    pub trust_server_certificate: bool,
    /// The facts that only VS Code knows.
    #[serde(default)]
    pub host: HostFacts,
}

/// The default `kind` of a browse: symbols, which a connection's own protocol then refines.
fn default_browse_kind() -> String {
    "symbols".to_owned()
}

/// What a browse request browses: a connection of the panel's own
/// view, named by its item ID, or a device a search found, named by its card.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowseSource {
    /// The connection's item ID.
    #[serde(default)]
    pub connection: Option<String>,
    /// The connection's own name.
    #[serde(default)]
    pub connection_name: Option<String>,
    /// The program that owns a device discovered by this scan (specification 25 §2).
    #[serde(default)]
    pub runtime: Option<String>,
    /// The found device's card ID.
    #[serde(default)]
    pub found: Option<String>,
    /// The found device's protocol.
    #[serde(default)]
    pub protocol: Option<String>,
    /// The found device's own target, as the search found it: its address, its ADS net id and its
    /// ports. A browse of a found device runs against this, never the project's runtime (design
    /// §4.3 B8, line 261; specification 25 §5.4).
    #[serde(default)]
    pub target: Option<serde_json::Map<String, serde_json::Value>>,
}

impl BrowseSource {
    /// The connection's item ID, when the source names one.
    #[must_use]
    pub fn connection(&self) -> Option<&str> {
        trimmed(self.connection.as_deref())
    }

    /// The connection's own name, when the source names one.
    #[must_use]
    pub fn connection_name(&self) -> Option<&str> {
        trimmed(self.connection_name.as_deref())
    }

    /// The found device's card ID, when the source names one.
    #[must_use]
    pub fn found(&self) -> Option<&str> {
        trimmed(self.found.as_deref())
    }

    /// The found device's protocol, when the source names one.
    #[must_use]
    pub fn protocol(&self) -> Option<&str> {
        trimmed(self.protocol.as_deref())
    }

    /// The found device's own target, when the source names one.
    #[must_use]
    pub fn target(&self) -> Option<&serde_json::Map<String, serde_json::Value>> {
        self.target.as_ref()
    }
}

/// A trimmed, non-empty string.
fn trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests;
