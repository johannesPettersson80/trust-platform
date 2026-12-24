//! The topology merge: identity of hosts, runtimes, endpoints and devices across the project, the
//! runtimes' reports and the finds, as specification 25 §5.6 states it.
//!
//! [`merge()`] is a pure function from one round of [`TopologyInputs`] to one [`Topology`]:
//!
//! 1. the project's own runtime, with the project's configuration overlaid on it;
//! 2. every other configured runtime, or a node drawn for it when it did not answer;
//! 3. the local simulator while nothing reports the project's runtime;
//! 4. the runtimes this computer manages, the computers that the user added, the runtimes that
//!    announce themselves on one of them, and the session's marks.
//!
//! The modules hold the rules: `wire` decodes what runtimes answer, `clients` reads a client as its
//! servers, `identity` gives every node its owner-scoped ID, `merge` unions the snapshots and
//! attaches connector reports, and `synthetic` draws the nodes that no report gives.

mod announced;
mod clients;
mod computers;
mod identity;
mod merge;
mod nearby;
mod partners;
mod pictures;
mod synthetic;
mod wire;

pub use announced::{Announced, AnnouncedRuntime, Heard};
pub(crate) use clients::{declares_variables, is_client, is_device, is_named, lists_variables};
pub(crate) use computers::{stands_at, title as computer_title};
pub(crate) use identity::{
    connection_id, connection_instance_id, encode, renamed, settle, settled_id,
};
pub(crate) use synthetic::PROJECT_RUN_TARGET;
pub(crate) use wire::names_a_board;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use trust_runtime::config::fleet_manifest::PortClash;
use trust_runtime::connectors::{
    ConnectorHealth, ConnectorPointCounts, ConnectorState, DiscoveryConfidence,
};
use trust_runtime::control::offline_fleet_topology_json;
use trust_runtime::fleet_topology::{
    same_params, FleetEndpointChild, FleetExternal, FleetLink, FleetProblem, FleetShared,
};
use trust_runtime::search::project_choices::{self, Computer};
use trust_runtime_client::{AuthFailure, ControlError, TargetProbe, UnknownCertificate};

use crate::texts::graph as texts;

/// The health word of a connection whose settings its runtime refuses.
const REFUSED: &str = "refused";

/// The health of a connection that the files turn off.
const DISABLED: &str = "disabled";
/// The health word of a device that a runtime runs with which gives no picture of itself.
const IN_USE: &str = "in_use";

/// Everything one round of the topology is built from. The panel engine fills it from what it
/// gathered; nothing here reads a file, a socket or a clock.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TopologyInputs {
    /// The chosen project's configured topology, as `offline_fleet_topology_json` of
    /// `trust_runtime::control` builds it on this computer, when the project has a runtime.
    pub project: Option<Value>,
    /// What the project's own runtime target answered: the runtime at the project's control
    /// endpoint, or the simulator while it runs the project.
    pub primary: Option<RuntimeReport>,
    /// What every other configured runtime target answered: the fleet endpoints and the managed
    /// runtimes, in their configured order.
    pub peers: Vec<RuntimeReport>,
    /// The local simulator.
    pub simulator: Simulator,
    /// The runtimes this computer manages (`fleet.toml`), with their status.
    pub managed: Vec<ManagedRuntime>,
    /// The runtimes that have the open project beside its Simulator (specification 25 §5.6), by their control
    /// endpoints, each with the checksums of the devices that came with its last `Download`.
    pub with_the_project: BTreeMap<String, Vec<String>>,
    /// Whether the project's own runtime target runs on another computer or on a chip: it is drawn there also
    /// while it does not say how it is.
    pub primary_elsewhere: bool,
    /// The extension's session: the attached endpoint and the selected run target.
    pub session: Session,
    /// The computers that the user put on the canvas, in their order.
    pub computers: Vec<Computer>,
    /// The runtimes that announce themselves around this computer.
    pub announced: Announced,
    /// The host ID that this computer's runtimes report (`host:` and the sanitized host name,
    /// specification 11). When it is absent, the host of the project's configuration, which is
    /// built on this computer, stands for it, and else the host of the simulator's own report.
    pub this_computer: Option<String>,
}

/// What one runtime target answered this round.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeReport {
    /// The control endpoint the target is reached through, as configured.
    pub endpoint: String,
    /// The target's configured label; empty when it has none.
    pub label: String,
    /// Whether a runtime answered `status` on the endpoint and accepted the token.
    pub probe: TargetProbe,
    /// The `fleet.topology` answer; `None` when it was not requested or has not arrived. Of a
    /// runtime that does not answer now, the one it answered last.
    pub topology: Option<Result<Value, ControlError>>,
    /// The `connectors.status` answer; `None` when it was not requested or has not arrived.
    pub connectors: Option<Result<Value, ControlError>>,
    /// The stable runtime ID that the runtime's `status` or `fleet.topology` answer carries, when
    /// it carries one. No runtime reports one in these answers yet; without it, the endpoint
    /// tells the runtime apart.
    pub stable_id: Option<String>,
}

impl RuntimeReport {
    /// How the operator knows the target: its label, or its endpoint.
    fn source(&self) -> &str {
        let label = self.label.trim();
        if label.is_empty() {
            self.endpoint.trim()
        } else {
            label
        }
    }
}

/// The local simulator, as the extension reports its debug session.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Simulator {
    /// The control endpoint of the running simulator. A report from this endpoint is the
    /// simulator's own.
    pub endpoint: Option<String>,
    /// Whether the simulator is stopped, starting or running.
    pub state: SimulatorState,
    /// The message of the start failure that blocks it, when there is one. A stopped local
    /// control socket is a neutral stopped state, not a failure (specification 25 §5.6).
    pub failure: Option<String>,
    /// Whether the simulator reports I/O values: a field device is connected only then
    /// (specification 25 §5.5).
    pub io_values: bool,
    /// The connections that the catalog lists for the project, drawn on the simulator while
    /// nothing reports the project's runtime.
    pub devices: Vec<ConfiguredDevice>,
    /// Whether the project runs in the simulator (the `simulate` run mode). The project's
    /// configured runtime then stands for the simulator while the simulator does not report it:
    /// it shows the simulator's lifecycle and carries its session and run-target marks.
    pub runs_project: bool,
    /// Whether no project is open and nothing runs: the simulator then has nothing to run, and is
    /// not drawn.
    pub nothing_to_run: bool,
}

/// The lifecycle of the local simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SimulatorState {
    /// Not started: the simulator is never started without the user.
    #[default]
    NotStarted,
    /// Starting after the user asked.
    Starting,
    /// Running, proven by its lifecycle evidence.
    Running,
}

/// A connection that the catalog lists for the project (`comm.schema` instances).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguredDevice {
    /// The configured instance ID.
    pub id: String,
    /// Its display name.
    pub name: String,
    /// Its protocol ID, such as `modbus_tcp`.
    pub protocol: String,
    /// The health that `comm.capabilities` reports for the protocol, when it reports one.
    pub health: Option<String>,
}

/// A runtime that this computer manages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedRuntime {
    /// Its name in `fleet.toml`.
    pub name: String,
    /// Its control endpoint, when it has one.
    pub control_endpoint: Option<String>,
    /// Its lifecycle state.
    pub state: ManagedState,
    /// Its ports that another program holds, while another runtime answers at its endpoint.
    pub ports: Option<PortClash>,
    /// Whether it saves its RETAIN variables, so that they survive a restart.
    pub retains: bool,
    /// The configured topology of its own project, when that is another than the open one.
    pub project: Option<Value>,
}

/// The lifecycle state of a managed runtime (specification 25 §6.5). The gather reads it, and
/// the topology and the view show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedState {
    /// Its control endpoint answers.
    Running,
    /// Nothing accepts a connection at its control endpoint.
    Stopped,
    /// A start has not reached `running` yet.
    Starting,
    /// A stop has not reached `stopped` yet.
    Stopping,
    /// Its status is unknown: `Status unavailable`, never shown as stopped.
    Unavailable,
}

impl ManagedState {
    /// The state that a fleet status names. A missing or unknown one is `Unavailable`.
    #[must_use]
    pub fn from_status(status: Option<&str>) -> Self {
        match status {
            Some("running") => Self::Running,
            Some("stopped") => Self::Stopped,
            Some("starting") => Self::Starting,
            Some("stopping") => Self::Stopping,
            _ => Self::Unavailable,
        }
    }
}

/// The extension's session, as it reports it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Session {
    /// The control endpoint of the runtime the extension is attached to, when it is.
    pub attached_endpoint: Option<String>,
    /// The selected run target: `simulator`, a managed runtime's name, a control endpoint or a
    /// runtime's ID. Absent or blank selects the simulator.
    pub run_target: Option<String>,
}

/// The merged topology that the view projects. Every node appears once under its owner-scoped
/// identity; every link names two nodes that appear.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Topology {
    /// The highest schema version among the reports.
    pub schema_version: u32,
    /// The computers, the project's own first.
    pub hosts: Vec<Host>,
    /// The links between endpoints, runtimes, shared systems and external systems.
    pub links: Vec<FleetLink>,
    /// The systems that several runtimes use, such as an MQTT broker.
    pub shared: Vec<FleetShared>,
    /// The systems outside the fleet that a runtime talks to or sees.
    pub external: Vec<FleetExternal>,
    /// What the runtimes of this picture hear in their networks.
    pub heard: Vec<Heard>,
    /// What the operator must be told about this round's reports.
    pub issues: Vec<TopologyIssue>,
    /// The host that stands for this computer: the one with the ID that this computer's runtimes
    /// report, else the host that the project's configuration was read on, which is not drawn while
    /// the configuration joins its runtime on a board, else the host of the simulator's own report.
    /// `None` when no report gives it; a host drawn for this computer then stands for it.
    pub this_computer: Option<String>,
}

/// A computer: its facts as the first report that names it gives them (see
/// [`FleetHost`](trust_runtime::fleet_topology::FleetHost)), and its runtimes.
#[derive(Debug, Clone, PartialEq)]
pub struct Host {
    /// The host's ID; host IDs are global.
    pub id: String,
    /// The host name, or the configured label of a target that did not answer.
    pub hostname: String,
    /// The board model.
    pub board: Option<String>,
    /// The processor architecture; empty for a drawn host.
    pub arch: String,
    /// The operating system; empty for a drawn host.
    pub os: String,
    /// The host's addresses.
    pub ips: Vec<String>,
    /// The processor temperature in degrees Celsius.
    pub temp_c: Option<f64>,
    /// The time since the host started, in seconds.
    pub uptime_s: Option<u64>,
    /// The one-minute load average.
    pub load: Option<f64>,
    /// Where the facts come from: `self`, `config` or `discovery`.
    pub source: Option<String>,
    /// When the host was last seen, in milliseconds since the Unix epoch.
    pub last_seen_ms: Option<u64>,
    /// Whether a report gives the host or the panel draws it.
    pub origin: HostOrigin,
    /// Whether that report is an earlier one of a runtime that does not answer now.
    pub silent: bool,
    /// The computer that the user put on the canvas, when the host is one.
    pub kept: Option<Computer>,
    /// The containers that run a runtime.
    pub containers: Vec<Container>,
    /// The runtimes outside a container.
    pub runtimes: Vec<Runtime>,
}

/// Whether a report gives a host or the panel draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOrigin {
    /// A runtime or the project's configuration reports it.
    Reported,
    /// This computer, drawn for the local simulator or the managed runtimes while no report
    /// gives it. It is always reachable.
    ThisComputer,
    /// Drawn for a configured runtime target that did not answer.
    Unanswered,
    /// Drawn for a computer that the user put on the canvas and that has no runtime yet.
    Kept,
}

/// A container that runs a runtime (see
/// [`FleetContainer`](trust_runtime::fleet_topology::FleetContainer)).
#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    /// The container's identity, scoped by its host.
    pub id: String,
    /// The container's name.
    pub name: String,
    /// The image it runs.
    pub image: String,
    /// The container's state.
    pub status: String,
    /// The restart policy.
    pub restart_policy: Option<String>,
    /// The processor limit.
    pub cpu_limit: Option<String>,
    /// The memory limit.
    pub mem_limit: Option<String>,
    /// The mounted paths.
    pub mounts: Option<Vec<String>>,
    /// Where the facts come from.
    pub source: Option<String>,
    /// The runtimes in the container.
    pub runtimes: Vec<Runtime>,
}

/// A runtime (see [`FleetRuntime`](trust_runtime::fleet_topology::FleetRuntime)), with how the
/// panel knows and reaches it.
#[derive(Debug, Clone, PartialEq)]
pub struct Runtime {
    /// The runtime's identity, scoped by its host and container.
    pub id: String,
    /// The runtime's name as reported; the view chooses the name it shows.
    pub name: String,
    /// The control endpoint: the one the panel reached it through, or the configured one.
    pub control_endpoint: Option<String>,
    /// The web server's listen address.
    pub web_listen: Option<String>,
    /// `online`, `simulate`, `stopped`, `unknown`, `error` or `managed`.
    pub mode: String,
    /// The cycle interval in milliseconds; 0 when unknown.
    pub cycle_ms: u64,
    /// The share of the cycle interval the last cycle used.
    pub load: Option<f64>,
    /// The runtime's health word.
    pub health: String,
    /// The sentence that explains the health.
    pub detail: String,
    /// The mistakes of its project's files that belong to no single device: it would not start.
    pub problems: Vec<FleetProblem>,
    /// Whether its program still runs a device that its files do not hold any more.
    pub restart_to_apply: bool,
    /// Where the facts come from.
    pub source: Option<String>,
    /// When the runtime was last seen, in milliseconds since the Unix epoch.
    pub last_seen_ms: Option<u64>,
    /// The runtime's connections and services.
    pub endpoints: Vec<Endpoint>,
    /// The connections of its clients as its own files hold them, while its program does not use all
    /// of them yet (specification 11 §6.8.1a). The picture joins them with `endpoints`.
    saved: Vec<Endpoint>,
    /// What tells the runtime apart from another runtime of its host with the same runtime ID:
    /// the stable runtime ID it reports, else the control endpoint the panel reached it through.
    /// `None` for a runtime that no target reached, which its runtime ID identifies.
    pub instance: Option<String>,
    /// How the panel knows the runtime.
    pub origin: RuntimeOrigin,
    /// The runtime ID under which it announces itself in the network, when it does.
    pub announced: Option<String>,
    /// The managed runtime it is, with its lifecycle state, when this computer manages it.
    pub managed: Option<ManagedRuntime>,
    /// Whether the extension holds a session to it.
    pub attached: bool,
    /// Whether it is the selected run target: the simulator for `simulator`, else the runtime
    /// with the selected managed name, control endpoint or ID.
    pub run_target: bool,
}

/// How the panel knows a runtime, which decides how it is reached (specification 25 §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeOrigin {
    /// It answered `fleet.topology` itself, through its control endpoint.
    Answered,
    /// The local simulator answered `fleet.topology` itself.
    Simulator,
    /// Only the project's configuration describes it.
    Configured,
    /// Another runtime saw it through discovery, or it announces itself.
    Discovered,
    /// A configured target where nothing answered.
    Unreachable,
    /// A configured target whose runtime refused the token.
    AuthFailed(AuthFailure),
    /// A configured target whose certificate this computer does not trust yet.
    UnknownCertificate(UnknownCertificate),
    /// The local simulator, drawn while nothing reports the project's runtime.
    SimulatorFallback,
    /// A managed runtime that no report shows.
    Managed,
}

/// One connection or service of a runtime (see
/// [`FleetEndpoint`](trust_runtime::fleet_topology::FleetEndpoint)), with its connector status.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the report"
)]
pub struct Endpoint {
    /// The endpoint's identity, scoped by its runtime.
    pub id: String,
    /// `field`, `service` or `peer`.
    pub kind: String,
    /// The protocol.
    pub protocol: String,
    /// The display name.
    pub name: String,
    /// The address it serves or reaches.
    pub address: Option<String>,
    /// The runtime's role on it.
    pub role: Option<String>,
    /// The endpoint's health word.
    pub health: String,
    /// The sentence that explains the health.
    pub detail: String,
    /// The live evidence.
    pub live: Option<Value>,
    /// The configuration without secrets.
    pub params: Option<Value>,
    /// The configuration that the open project's files hold for it, without secrets, when they
    /// configure it: the `params` of the project's configured endpoint, kept when that endpoint
    /// folds into the live one that it configures, whose `params` the running runtime reported. A
    /// form's writes into the project's files name these (specification 25 §5.9).
    pub project_params: Option<Value>,
    /// The configuration that the files of its runtime hold for it, as that runtime reports them beside
    /// what its program uses (specification 11, "Connections that wait for a restart").
    pub stored_params: Option<Value>,
    /// Whether only the project's files hold it: the runtime that answers has nothing of it yet.
    pub not_there: bool,
    /// Whether the open project's files turn it off, when they configure it.
    pub project_off: Option<bool>,
    /// Whether the files of its runtime turn it off, as that runtime reports them beside what its program
    /// uses.
    pub stored_off: Option<bool>,
    /// Whether its runtime reports a device that is turned off there and that the program still runs.
    pub still_runs: bool,
    /// Why its runtime would not start with what the project's files hold for it, in the words of
    /// the file's reader.
    pub refusal: Option<String>,
    /// The devices on a fieldbus.
    pub children: Vec<FleetEndpointChild>,
    /// Whether its runtime owns the configuration.
    pub owned: bool,
    /// Whether `comm.test` can test it.
    pub supports_test: bool,
    /// Where the facts come from.
    pub source: Option<String>,
    /// The connector status that its runtime reports for it.
    pub connector: Option<ConnectorStatus>,
}

impl Endpoint {
    /// Its settings as the user edits them: what the files of the project hold for it where the project is
    /// on this computer, else what the files of its runtime hold (specification 25 §5.6).
    #[must_use]
    pub fn settings(&self) -> Option<&Value> {
        let saved = self.project_params.as_ref().or(self.stored_params.as_ref());
        saved.or(self.params.as_ref())
    }

    /// Whether the files of its runtime hold other settings for it than the project's files do, or have it
    /// off where those have it on.
    #[must_use]
    pub fn differs_there(&self) -> bool {
        let there = self.stored_params.as_ref().or(self.params.as_ref());
        let off_there = self.stored_off.unwrap_or_else(|| self.is_off());
        self.not_there
            || self.project_off.is_some_and(|off| off != off_there)
            || differ(self.project_params.as_ref(), there)
    }

    /// Whether the program runs it with other settings than the files of its runtime hold, or though they
    /// turned it off.
    #[must_use]
    pub fn runs_with_others(&self) -> bool {
        self.still_runs
            || self.stored_off.is_some_and(|off| off != self.is_off())
            || differ(self.stored_params.as_ref(), self.params.as_ref())
    }

    /// Whether its runtime reports that it is turned off.
    #[must_use]
    pub fn is_off(&self) -> bool {
        self.health.trim().eq_ignore_ascii_case(DISABLED)
    }

    /// What tells it from every other device and from itself with other settings, as the project remembers what
    /// a `Download` brought ([`project_choices::device_checksum`]).
    #[must_use]
    pub fn checksum(&self) -> String {
        project_choices::device_checksum(self.protocol.trim(), self.is_off(), self.params.as_ref())
    }

    /// The device as its switch in the files has it: `Turn off` and `Turn on` count at once, also while the
    /// program still runs it the other way, which its panel says beside it (specification 25 §5.3). The files
    /// of the open project count where it `follows` them, else those of its runtime.
    #[must_use]
    pub fn as_switched(&self, follows: bool) -> Cow<'_, Self> {
        let off = self.project_off.filter(|_| follows).or(self.stored_off);
        if off.is_none_or(|off| off == self.is_off()) {
            return Cow::Borrowed(self);
        }
        let health = match (off, &self.refusal) {
            (Some(true), _) => DISABLED,
            (_, Some(_)) => REFUSED,
            _ => "configured_policy",
        };
        Cow::Owned(Self {
            health: health.to_owned(),
            detail: String::new(),
            live: None,
            connector: None,
            ..self.clone()
        })
    }
}

/// What the files of the project in `folder` hold now for the connection `item`, without its secrets.
pub(crate) fn saved_settings(folder: &Path, item: &str) -> Option<Value> {
    let instance = connection_instance_id(item)?;
    let is_it = |endpoint: &Endpoint| {
        connection_instance_id(&endpoint.id).as_deref() == Some(instance.as_str())
    };
    devices_of(folder).into_iter().find(is_it)?.params
}

/// The devices of the project in `folder`, as its files name them now, those that are turned off too.
pub(crate) fn devices_of(folder: &Path) -> Vec<Endpoint> {
    offline_fleet_topology_json(folder).map_or_else(|_| Vec::new(), |report| devices_in(&report))
}

/// The devices of the runtimes in `report`, an answer to `fleet.topology`.
pub(crate) fn devices_in(report: &Value) -> Vec<Endpoint> {
    let Ok(report) = wire::topology(report, RuntimeOrigin::Configured) else {
        return Vec::new();
    };
    identity::normalize(&report)
        .runtimes()
        .flat_map(|runtime| &runtime.endpoints)
        .filter(|endpoint| is_device(endpoint.protocol.trim()))
        .cloned()
        .collect()
}

fn differ(saved: Option<&Value>, used: Option<&Value>) -> bool {
    saved
        .zip(used)
        .is_some_and(|(saved, used)| !same_params(saved, used))
}

/// The connector status of an endpoint, in the closed vocabularies of specification 11
/// ("Connector status and discovery truth contract").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorStatus {
    /// The connector's ID.
    pub connector_id: String,
    /// The lifecycle state.
    pub state: ConnectorState,
    /// The health.
    pub health: ConnectorHealth,
    /// The discovery confidence.
    pub confidence: DiscoveryConfidence,
    /// The point counts.
    pub point_counts: ConnectorPointCounts,
}

/// Something the operator must be told about a report. Each is an error shown inline while the
/// rest of the topology stays visible (specification 25 §5.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyIssue {
    /// The item it belongs to: the endpoint an invalid connector report claimed, or the runtime
    /// whose report it is; `None` when the topology shows no node for it.
    pub item: Option<String>,
    /// Whether it concerns the project's own runtime rather than another configured runtime.
    pub project: bool,
    /// The sentence shown.
    pub text: String,
}

/// The reports of one round merged, before the panel draws anything no report gives (specification
/// 25 §5.6): the project's own runtime with its configuration, and that merge with every other
/// configured runtime, a runtime that did not answer drawn as the target it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MergedReports {
    /// The project's own runtime and its configuration, merged.
    pub local: Topology,
    /// `local` merged with every other configured runtime, with this round's issues and the host
    /// that stands for this computer.
    pub topology: Topology,
    /// Whether neither the project's own runtime nor its configuration gave a host.
    pub nothing_local: bool,
}

/// Merges the reports of one round (specification 25 §5.6): the project's own runtime and its
/// configuration first, then every other configured runtime, each that did not answer drawn as the
/// target it is. The configuration joins every runtime that has the project, on whatever computer it
/// runs, a board as this computer. The host that stands for this computer is the one with the ID that
/// this computer's runtimes report, else the host that the project's configuration was read on, else the
/// host of the simulator's own report.
#[must_use]
pub fn merge_reports(inputs: &TopologyInputs) -> MergedReports {
    let mut issues = Vec::new();
    let mut this_computer = inputs.this_computer.clone();

    let mut local = Vec::new();
    if let Some(primary) = &inputs.primary {
        local.extend(pictures::of_the_primary(inputs, primary, &mut issues));
    }
    // The simulator beside a run target that answers runs the open project too.
    let (simulators, peers): (Vec<_>, Vec<_>) = inputs
        .peers
        .iter()
        .partition(|peer| pictures::origin(inputs, peer) == RuntimeOrigin::Simulator);
    for simulator in simulators {
        local.extend(merge::answered_snapshot(
            simulator,
            RuntimeOrigin::Simulator,
            true,
            &mut issues,
        ));
    }
    let brought = |endpoint: Option<&str>| inputs.with_the_project.get(endpoint?.trim());
    let mut files = None;
    if let Some(project) = &inputs.project {
        match wire::topology(project, RuntimeOrigin::Configured) {
            Ok(snapshot) => {
                if this_computer.is_none() {
                    this_computer = snapshot.hosts.first().map(|host| host.id.clone());
                }
                let mut described = false;
                for live in &mut local {
                    let own = live.own_runtime_place().map(|(_, _, own)| own);
                    let brought = brought(own.and_then(|own| own.control_endpoint.as_deref()));
                    if let Some(joined) = merge::over_its_files(live, &snapshot, brought) {
                        *live = joined;
                        described = true;
                    }
                }
                if !described {
                    local.push(snapshot.clone());
                }
                files = Some(snapshot);
            }
            Err(error) => issues.push(TopologyIssue {
                item: None,
                project: true,
                text: texts::topology_unavailable(&error.to_string()),
            }),
        }
    }
    let local = merge::merge_snapshots(&local);
    let nothing_local = local.hosts.is_empty();

    let mut snapshots = vec![local.clone()];
    for peer in peers {
        let snapshot = pictures::of_a_peer(inputs, peer, &mut issues);
        let brought = brought(Some(&peer.endpoint));
        let files = files.as_ref().filter(|_| brought.is_some());
        snapshots.extend(snapshot.map(|live| {
            let joined = files.and_then(|files| merge::over_its_files(&live, files, brought));
            joined.unwrap_or(live)
        }));
    }
    snapshots.extend(inputs.managed.iter().filter_map(synthetic::managed_project));
    let mut topology = merge::merge_snapshots(&snapshots);
    synthetic::drop_managed_twins(&mut topology);

    let this_computer = this_computer.or_else(|| {
        topology
            .hosts
            .iter()
            .find(|host| {
                host.all_runtimes()
                    .any(|runtime| runtime.origin == RuntimeOrigin::Simulator)
            })
            .map(|host| host.id.clone())
    });
    topology.issues = issues;
    topology.this_computer = this_computer;
    MergedReports {
        local,
        topology,
        nothing_local,
    }
}

/// Builds the topology of one round (specification 25 §5.6). The project's own runtime and its
/// configuration come first, then every other configured runtime ([`merge_reports`]); the local
/// simulator stands in while neither reports the project's runtime; then the managed runtimes join
/// this computer and the session marks its runtimes.
#[must_use]
pub fn merge(inputs: &TopologyInputs) -> Topology {
    let MergedReports {
        mut topology,
        nothing_local,
        ..
    } = merge_reports(inputs);
    complete(&mut topology, nothing_local, inputs);
    topology
}

/// Draws what no report gives into the merged reports of one round (specification 25 §5.6): the
/// local simulator while neither the project's runtime nor its configuration gives a host
/// (`nothing_local`), the configured runtime standing in for the simulator, the managed runtimes
/// on this computer without their twins, the computers that the user put on the canvas, the runtimes
/// that announce themselves on a computer of the canvas, the lines between two of its runtimes, and the
/// session's marks on every runtime.
pub fn complete(topology: &mut Topology, nothing_local: bool, inputs: &TopologyInputs) {
    let this_computer = topology.this_computer.clone();
    let this_computer = this_computer.as_deref();
    if nothing_local && !inputs.simulator.nothing_to_run {
        synthetic::add_simulator(topology, &inputs.simulator, this_computer);
    }
    synthetic::stand_in_for_simulator(topology, &inputs.simulator);
    synthetic::inject_managed(topology, &inputs.managed, this_computer);
    synthetic::remove_runtime_twins(topology, &inputs.managed);
    computers::place(topology, &inputs.computers);
    synthetic::bring_home(topology, this_computer);
    announced::place(topology, inputs);
    partners::join(topology);
    synthetic::mark_session(topology, &inputs.session, &inputs.simulator);
}

/// Draws the simulator, stopped or as its debug session is, where no runtime of `topology` stands
/// for it: beside a run target that runs the open project (specification 25 §5.1). It names no
/// connections, as the run target shows the project's.
pub(crate) fn add_simulator(topology: &mut Topology, inputs: &TopologyInputs) {
    if inputs.simulator.nothing_to_run {
        return;
    }
    let this_computer = topology.this_computer.clone();
    let simulator = Simulator {
        devices: Vec::new(),
        ..inputs.simulator.clone()
    };
    synthetic::add_simulator(topology, &simulator, this_computer.as_deref());
}

/// What the runtime that gives `report`, a `fleet.topology`, calls its resource; `None` for a report that
/// names none.
pub(crate) fn resource_of(report: &Value) -> Option<String> {
    let picture = wire::topology(report, RuntimeOrigin::Discovered).ok()?;
    let (_, _, own) = picture.own_runtime_place()?;
    Some(identity::raw_runtime_id(&own.id))
}

impl Topology {
    /// Every runtime: on each host, the runtimes outside containers, then those in its
    /// containers.
    pub fn runtimes(&self) -> impl Iterator<Item = &Runtime> {
        self.hosts.iter().flat_map(Host::all_runtimes)
    }

    fn runtimes_mut(&mut self) -> impl Iterator<Item = &mut Runtime> {
        self.hosts.iter_mut().flat_map(|host| {
            host.runtimes.iter_mut().chain(
                host.containers
                    .iter_mut()
                    .flat_map(|container| container.runtimes.iter_mut()),
            )
        })
    }

    /// The runtime that answers a report itself: the first runtime of its first host, outside a
    /// container or in its first container.
    fn own_runtime_mut(&mut self) -> Option<&mut Runtime> {
        let host = self.hosts.first_mut()?;
        if host.runtimes.is_empty() {
            host.containers.first_mut()?.runtimes.first_mut()
        } else {
            host.runtimes.first_mut()
        }
    }

    /// The runtime that answered this report, as [`Self::own_runtime_mut`] finds it, with its host
    /// and the container that it runs in, if any.
    fn own_runtime_place(&self) -> Option<(&Host, Option<&Container>, &Runtime)> {
        let host = self.hosts.first()?;
        if let Some(runtime) = host.runtimes.first() {
            return Some((host, None, runtime));
        }
        let container = host.containers.first()?;
        Some((host, Some(container), container.runtimes.first()?))
    }
}

impl Host {
    /// All the host's runtimes: those outside containers, then those in its containers.
    pub fn all_runtimes(&self) -> impl Iterator<Item = &Runtime> {
        self.runtimes.iter().chain(
            self.containers
                .iter()
                .flat_map(|container| container.runtimes.iter()),
        )
    }

    /// A host that the panel draws, with no reported facts.
    fn drawn(id: &str, hostname: &str, origin: HostOrigin) -> Self {
        Self {
            id: id.to_owned(),
            hostname: hostname.to_owned(),
            board: None,
            arch: String::new(),
            os: String::new(),
            ips: Vec::new(),
            temp_c: None,
            uptime_s: None,
            load: None,
            source: None,
            last_seen_ms: None,
            origin,
            silent: false,
            kept: None,
            containers: Vec::new(),
            runtimes: Vec::new(),
        }
    }
}

impl Runtime {
    /// A runtime that the panel draws: no reported facts, no endpoints and no marks yet.
    fn drawn(id: String, name: String, origin: RuntimeOrigin) -> Self {
        Self {
            id,
            name,
            control_endpoint: None,
            web_listen: None,
            mode: String::new(),
            cycle_ms: 0,
            load: None,
            health: String::new(),
            detail: String::new(),
            problems: Vec::new(),
            restart_to_apply: false,
            source: None,
            last_seen_ms: None,
            endpoints: Vec::new(),
            saved: Vec::new(),
            instance: None,
            origin,
            announced: None,
            managed: None,
            attached: false,
            run_target: false,
        }
    }

    /// Marks what this report has joined from the runtime's own files as what they hold.
    fn settle_saved(&mut self) {
        for endpoint in &mut self.endpoints {
            endpoint.stored_params = endpoint.project_params.take();
            endpoint.stored_off = endpoint.project_off.take();
            endpoint.not_there = false;
        }
    }

    /// The runtime as its own files configure its clients, taken out of its report; `None` while its
    /// program uses all of that.
    fn take_saved(&mut self) -> Option<Self> {
        let endpoints = std::mem::take(&mut self.saved);
        (!endpoints.is_empty()).then(|| Self {
            endpoints,
            instance: self.instance.clone(),
            ..Self::drawn(
                self.id.clone(),
                self.name.clone(),
                RuntimeOrigin::Configured,
            )
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
