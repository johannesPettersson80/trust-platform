//! One gather turned into the inputs of the topology merge, and into the facts that the view reads
//! beside the topology: the run mode, the project target's answer, and each runtime's `status`
//! answer by its control endpoint. Nothing here reads a file, a socket or a clock.
//!
//! - The project's own runtime is the target that serves the panel's live data
//!   (`Gathered::live_primary`); the other configured targets and the managed runtimes are its
//!   peers, in their configured order. A run target that is lost keeps its last picture. One that
//!   never answered is drawn at its address, and one on this computer from the project's
//!   configuration unless a simulator runs the project beside it.
//! - A target without an answer before the gather's deadline reads `No answer` this round, never
//!   unreachable or stopped (specification 25 §5.1 and §6.5).
//! - The simulator's state comes from the debug session. A start failure that only says the
//!   local simulator or runtime is stopped is the neutral stopped state, not a failure, and its
//!   socket path is never shown (specification 25 §5.6).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use trust_runtime::config::fleet_manifest::{runtime_project_path, FleetStartFailure};
use trust_runtime_client::TargetProbe;

use crate::address;
use crate::controller::Installed;
use crate::found::{Around, ThisComputer};
use crate::gather::{Gathered, LiveData, Reach, TargetReport};
use crate::ownership;
use crate::request::{
    DebugFailure, DebugSessionKind, HostFacts, HostTransition, Installation, RunMode,
};
use crate::targets::TargetOrigin;
use crate::texts::graph as texts;
use crate::topology::{
    self, ConfiguredDevice, ManagedRuntime, ManagedState, RuntimeReport, Session, Simulator,
    SimulatorState, TopologyInputs, TopologyIssue,
};
use crate::view::chips;
use crate::view::status::RuntimeStatus;

/// What one view is projected from.
#[derive(Debug, Clone)]
pub(crate) struct Inputs {
    /// The inputs of the topology merge.
    pub(crate) topology: TopologyInputs,
    /// What the view reads beside the topology.
    pub(crate) facts: Facts,
    /// What the operator must be told about the project's own files.
    pub(crate) issues: Vec<TopologyIssue>,
}

/// What the view reads beside the topology.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    /// Whether the project runs in the simulator or at its control endpoint.
    pub(crate) mode: RunMode,
    /// The simulator's lifecycle, with whether a start failure blocks it.
    pub(crate) simulator: SimulatorState,
    /// Whether the simulator runs the program of another project of the workspace.
    pub(crate) simulates_another: bool,
    /// The message of the simulator's failed start, which the banner and the issues list show; none
    /// when its last start did not fail.
    pub(crate) simulator_failure: Option<String>,
    /// The speed words of the simulator's latest status read (`simulation_speed_text`,
    /// specification 35 B9.2): `×10` or `×7 of ×10`, and empty at 1× and before a read. The
    /// simulator's Mode row names them while it runs.
    pub(crate) simulator_speed_text: String,
    /// In online mode, the target of the project's control endpoint and how it answered.
    pub(crate) project_target: Option<ProjectTarget>,
    /// An answering target has its own live card beside the project on disk.
    pub(crate) separate_project: bool,
    /// Each runtime's `status` answer, by the control endpoint it answered on.
    pub(crate) statuses: BTreeMap<String, RuntimeStatus>,
    /// The control endpoints of the runtimes that the user added by their address.
    pub(crate) added_endpoints: Vec<String>,
    /// The computers that get truST at this moment.
    pub(crate) installs: Vec<Installation>,
    /// The control endpoints whose first answer has not arrived in time, so nothing is known of them.
    pub(crate) late: BTreeSet<String>,
    /// How long ago each target that does not answer now last answered, by its control endpoint.
    pub(crate) silent_for: BTreeMap<String, Duration>,
    /// The names that the user gave, by control endpoint.
    pub(crate) labels: BTreeMap<String, String>,
    /// What this computer is, as the tools read it themselves.
    pub(crate) this_computer: ThisComputer,
    /// The chips among the runtimes, by control endpoint, each with its name in the chip files where that is
    /// known.
    pub(crate) chips: BTreeMap<String, Option<String>>,
    /// The open project's folder.
    pub(crate) project_folder: Option<PathBuf>,
    /// The control endpoints of the runtimes that have the open project, whatever the run target is
    /// ([`crate::ownership`]).
    pub(crate) with_the_project: BTreeSet<String>,
    /// The project folder of each managed runtime, by its name.
    pub(crate) managed_folders: BTreeMap<String, PathBuf>,
    /// The source that shows what each managed runtime runs, by its name.
    pub(crate) managed_sources: BTreeMap<String, PathBuf>,
    /// The control endpoints that a debug session of the window is attached to.
    pub(crate) debugged: Vec<String>,
    /// The truST version of these tools, which a runtime's version is compared with
    /// (specification 34 TARGET-05).
    pub(crate) tool_version: &'static str,
    /// What VS Code does to a runtime of this computer at this moment.
    pub(crate) transitions: Vec<HostTransition>,
    /// Whether the compiler is being installed at this moment, which every start waits for.
    pub(crate) preparing_compiler: bool,
    /// Why the last start of a runtime of the project failed, by the name of the managed runtime, or
    /// by none for the simulator.
    pub(crate) failed_starts: BTreeMap<Option<String>, FleetStartFailure>,
    /// The place of each runtime among all of them, by its identity.
    pub(crate) places: BTreeMap<String, usize>,
}

/// The truST version of these tools. The tests pin it to their fixtures' release, so that their
/// views do not change with each release.
#[cfg(not(test))]
pub(crate) const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(test)]
pub(crate) const TOOL_VERSION: &str = "0.24.75";

/// The target of the project's control endpoint.
#[derive(Debug, Clone)]
pub(crate) struct ProjectTarget {
    /// Its control endpoint; empty when none is set.
    pub(crate) endpoint: String,
    /// How it answered.
    pub(crate) reach: Reach,
}

/// Reads one gather and the extension's facts. `this_computer` is the host ID that this
/// computer's runtimes report, when the caller knows it; without it, the host of the project's
/// configuration and else the simulator's own report stand for this computer
/// (`topology::merge`).
#[allow(
    clippy::too_many_lines,
    reason = "one reading of the gather, fact after fact; nothing of it is used before the end"
)]
pub(crate) fn read(
    gathered: &Gathered,
    host: &HostFacts,
    this_computer: Option<&str>,
    around: &Around,
) -> Inputs {
    let mut issues = Vec::new();
    let project = match &gathered.project.topology {
        Some(Ok(topology)) => Some(topology.clone()),
        Some(Err(error)) => {
            issues.push(project_issue(texts::topology_unavailable(error)));
            None
        }
        None => None,
    };
    if let Err(error) = &gathered.project.managed {
        issues.push(project_issue(texts::managed_runtimes_unavailable(error)));
    }
    let computers = gathered.project.computers.clone().unwrap_or_else(|error| {
        issues.push(project_issue(texts::computers_unavailable(&error)));
        Vec::new()
    });
    for error in gathered
        .plants
        .saved
        .values()
        .filter_map(|plants| plants.as_ref().err())
    {
        issues.push(project_issue(crate::texts::plants::unreadable(error)));
    }
    let live = gathered.live_primary();
    let simulator = simulator(gathered, host, live);
    let of = |origin: TargetOrigin| {
        gathered
            .targets
            .iter()
            .find(|report| report.target.origin == origin)
    };
    let run_target = of(TargetOrigin::Project);
    let statuses = statuses(gathered);
    let chips: BTreeMap<_, _> = gathered
        .targets
        .iter()
        .filter_map(|report| chip(report, &statuses, around))
        .collect();
    // One on another computer or on a chip stands there, whether or not it says how it is.
    let is_elsewhere = |report: &TargetReport| {
        let endpoint = report.target.endpoint.trim();
        report.target.enabled
            && !endpoint.is_empty()
            && (!address::on_this_computer(endpoint) || chips.contains_key(endpoint))
    };
    // The run target that answers, or that keeps its last picture, comes first.
    let lost = run_target.filter(|report| {
        !report.reach.answered() && (report.live.topology.is_some() || is_elsewhere(report))
    });
    let primary = lost.or(live);
    let is_primary =
        |report: &TargetReport| primary.is_some_and(|primary| std::ptr::eq(primary, report));
    // A run target that never answered stands beside a simulator that runs the project; without
    // one, the project's configuration stands for it.
    let unseen = run_target.filter(|report| {
        !report.reach.answered() && lost.is_none() && (live.is_some() || project.is_none())
    });
    let beside =
        of(TargetOrigin::Simulator).filter(|report| report.reach.answered() && !is_primary(report));
    let with_the_project = ownership::with_the_project(gathered, &statuses);
    let topology = TopologyInputs {
        project,
        primary: primary.and_then(runtime_report),
        peers: beside
            .into_iter()
            .chain(unseen)
            .chain(
                gathered
                    .targets
                    .iter()
                    .filter(|report| match report.target.origin {
                        TargetOrigin::Managed | TargetOrigin::Configured => true,
                        // Nobody asked for it to be there: it is while it runs.
                        TargetOrigin::Own => report.reach.answered(),
                        TargetOrigin::Project | TargetOrigin::Simulator => false,
                    }),
            )
            .filter_map(runtime_report)
            .collect(),
        managed: gathered
            .targets
            .iter()
            .filter_map(|report| managed_runtime(gathered, report))
            .collect(),
        session: Session {
            attached_endpoint: host.connected_endpoint().map(str::to_owned),
            run_target: match host.run_target.as_deref() {
                Some(topology::PROJECT_RUN_TARGET) => {
                    let own = of(TargetOrigin::Project).or_else(|| of(TargetOrigin::Own));
                    own.map(|report| report.target.endpoint.clone())
                }
                _ => host.run_target.clone(),
            },
        },
        this_computer: this_computer.map(str::to_owned),
        with_the_project: with_the_project.clone(),
        primary_elsewhere: primary.is_some_and(is_elsewhere),
        simulator,
        computers,
        announced: around.announced(&statuses),
    };
    let facts = Facts {
        mode: host.settings.mode,
        simulator: topology.simulator.state,
        simulates_another: host.simulates_another(gathered.project.chosen.as_deref()),
        simulator_failure: topology.simulator.failure.clone(),
        simulator_speed_text: of(TargetOrigin::Simulator)
            .and_then(|report| match &report.reach {
                Reach::Probe(TargetProbe::Reachable(status)) => {
                    status.get("simulation_speed_text")?.as_str()
                }
                _ => None,
            })
            .unwrap_or_default()
            .to_owned(),
        transitions: host.transitions.clone(),
        preparing_compiler: host.preparing_compiler,
        failed_starts: host
            .failed_starts
            .iter()
            .filter(|failed| Some(&failed.project) == gathered.project.chosen.as_ref())
            .map(|failed| (failed.managed.clone(), failed.failure.clone()))
            .collect(),
        separate_project: false,
        project_target: gathered
            .targets
            .iter()
            .find(|report| report.target.origin == TargetOrigin::Project)
            .map(|report| ProjectTarget {
                endpoint: report.target.endpoint.clone(),
                reach: report.reach.clone(),
            }),
        statuses,
        added_endpoints: host.settings.additional_endpoints.clone(),
        installs: host.installs.clone(),
        late: gathered
            .targets
            .iter()
            .filter(|report| {
                matches!(report.reach, Reach::Unanswered) && report.live.topology.is_none()
            })
            .map(|report| report.target.endpoint.trim().to_owned())
            .collect(),
        silent_for: gathered
            .targets
            .iter()
            .filter_map(|report| {
                Some((
                    report.target.endpoint.trim().to_owned(),
                    report.live.silent_for?,
                ))
            })
            .collect(),
        labels: gathered
            .targets
            .iter()
            .filter_map(|report| {
                Some((
                    report.target.endpoint.trim().to_owned(),
                    report.target.label.clone()?,
                ))
            })
            .collect(),
        this_computer: around.this_computer.clone(),
        chips,
        project_folder: gathered.project.chosen.clone(),
        with_the_project: with_the_project.into_keys().collect(),
        managed_folders: gathered
            .targets
            .iter()
            .filter_map(|report| report.target.managed.as_ref())
            .map(|managed| {
                (
                    managed.runtime.name.clone(),
                    runtime_project_path(&managed.fleet_root, &managed.runtime.path),
                )
            })
            .collect(),
        managed_sources: gathered.project.managed_sources.clone(),
        debugged: host.debugged.clone(),
        tool_version: TOOL_VERSION,
        places: BTreeMap::new(),
    };
    Inputs {
        topology,
        facts,
        issues,
    }
}

/// The chip that the target of `report` is, by its control endpoint (specification 25 §5.12): what it says
/// that it runs on, else what it said last, else what is plugged in at its port. Only a chip answers over a
/// USB cable, so one there that nothing tells is a chip without a name.
fn chip(
    report: &TargetReport,
    statuses: &BTreeMap<String, RuntimeStatus>,
    around: &Around,
) -> Option<(String, Option<String>)> {
    let endpoint = report.target.endpoint.trim();
    let says = statuses.get(endpoint).map(|status| &status.platform);
    let platform = says.unwrap_or(&report.live.platform).as_deref();
    let known = platform.filter(|platform| chips::model(platform).is_some());
    let port = endpoint.strip_prefix("serial://");
    let name = known
        .map(|name| name.trim().to_owned())
        .or_else(|| around.chip_at(port?));
    (name.is_some() || port.is_some()).then(|| (endpoint.to_owned(), name))
}

fn project_issue(text: String) -> TopologyIssue {
    TopologyIssue {
        item: None,
        project: true,
        text,
    }
}

/// What a target answered, as the topology merge reads it. A target without an answer this round
/// gives none, and so does a managed runtime that does not run: the managed runtimes are drawn
/// from their status.
fn runtime_report(report: &TargetReport) -> Option<RuntimeReport> {
    let probe = match &report.reach {
        Reach::Probe(probe) => probe.clone(),
        Reach::Managed(status) if status.state == ManagedState::Running => TargetProbe::Reachable(
            status
                .report
                .as_ref()
                .and_then(|report| report.control_status.clone())
                .unwrap_or_else(|| json!({})),
        ),
        Reach::Managed(_) => return None,
        // The project's own list draws a managed runtime, whatever it answers.
        Reach::Unanswered if report.target.managed.is_some() && report.live.topology.is_none() => {
            return None;
        }
        // One that showed itself before and says nothing now is lost, whether its network refuses
        // the question or swallows it: its card reads the same in both, and keeps its picture.
        // One that never did is on the canvas too, as [`Facts::late`].
        Reach::Unanswered => TargetProbe::Unreachable,
    };
    let LiveData {
        topology,
        connectors,
        ..
    } = &report.live;
    let managed = report.target.managed.as_ref();
    let name = managed.map(|managed| managed.runtime.name.clone());
    Some(RuntimeReport {
        endpoint: report.target.endpoint.clone(),
        label: name
            .or_else(|| report.target.label.clone())
            .unwrap_or_default(),
        probe,
        topology: topology.clone(),
        connectors: connectors.clone(),
        stable_id: None,
    })
}

fn managed_runtime(gathered: &Gathered, report: &TargetReport) -> Option<ManagedRuntime> {
    let managed = report.target.managed.as_ref()?;
    let endpoint = report.target.endpoint.trim();
    Some(ManagedRuntime {
        name: managed.runtime.name.clone(),
        control_endpoint: (!endpoint.is_empty()).then(|| endpoint.to_owned()),
        state: report.managed_state().unwrap_or(ManagedState::Unavailable),
        ports: match &report.reach {
            Reach::Managed(status) => status.ports,
            Reach::Probe(_) | Reach::Unanswered => None,
        },
        retains: matches!(&report.reach, Reach::Managed(status) if status.retains),
        project: gathered
            .project
            .managed_topologies
            .get(&managed.runtime.name)
            .cloned(),
    })
}

/// The local simulator, from the debug session: starting while its launch starts, running while
/// it runs this project without a failure, else not started. The connections it draws while nothing reports
/// the project's runtime come from the catalog of the runtime that serves the live data.
fn simulator(gathered: &Gathered, host: &HostFacts, primary: Option<&TargetReport>) -> Simulator {
    let another = host.simulates_another(gathered.project.chosen.as_deref());
    let launch = host
        .debug_session
        .as_ref()
        .filter(|session| session.kind == DebugSessionKind::Launch && !another);
    let failure = launch
        .and_then(|session| session.failure.as_ref())
        .filter(|failure| !is_neutral_stop(failure))
        .map(|failure| failure.message.clone());
    let state = match launch {
        Some(session) if session.starting => SimulatorState::Starting,
        Some(session) if session.failure.is_none() => SimulatorState::Running,
        _ => SimulatorState::NotStarted,
    };
    let devices = primary
        .and_then(|report| match &report.live.schema {
            Some(Ok(schema)) => Some(configured_devices(
                schema,
                report
                    .live
                    .capabilities
                    .as_ref()
                    .and_then(|reply| reply.as_ref().ok()),
            )),
            _ => None,
        })
        .unwrap_or_default();
    Simulator {
        endpoint: gathered
            .targets
            .iter()
            .find(|report| report.target.origin == TargetOrigin::Simulator)
            .map(|report| report.target.endpoint.clone()),
        state,
        failure,
        io_values: !host.io_state.is_empty() && !another,
        devices,
        runs_project: host.settings.mode == RunMode::Simulate,
        nothing_to_run: gathered.project.chosen.is_none() && launch.is_none(),
    }
}

/// Whether a start failure only says that the local simulator or runtime is stopped: a stale
/// runtime whose message says so, or says that a runtime at a local socket is not reachable.
/// That is the neutral stopped state, not a failure (specification 25 §5.6).
pub(crate) fn is_neutral_stop(failure: &DebugFailure) -> bool {
    if failure.kind != "stale_runtime" {
        return false;
    }
    let text = failure.message.to_ascii_lowercase();
    [
        "local runtime is stopped",
        "local simulator is stopped",
        "simulator is stopped",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
        || ((text.contains("runtime not reachable") || text.contains("runtime is not reachable"))
            && text.contains("unix://"))
}

/// The connections of a `comm.schema` answer's configured instances, each with the health that
/// `comm.capabilities` reports for its protocol.
pub(crate) fn configured_devices(
    schema: &Value,
    capabilities: Option<&Value>,
) -> Vec<ConfiguredDevice> {
    let health = |protocol: &str| {
        capabilities
            .and_then(|answer| answer.get("capabilities"))
            .and_then(Value::as_array)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.get("id").and_then(Value::as_str) == Some(protocol))
            })
            .and_then(|entry| entry.get("health"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let text = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    schema
        .get("protocols")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|protocol| {
            let id = text(protocol, "id");
            protocol
                .get("instances")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(move |instance| (id.clone(), instance))
        })
        .map(|(protocol, instance)| ConfiguredDevice {
            id: text(instance, "id"),
            name: text(instance, "display_name"),
            health: health(&protocol),
            protocol,
        })
        .collect()
}

/// Each runtime's `status` answer, by the control endpoint it answered on: the probe's answer,
/// or the one a managed runtime's status read carries.
fn statuses(gathered: &Gathered) -> BTreeMap<String, RuntimeStatus> {
    gathered
        .targets
        .iter()
        .filter_map(|report| {
            let status = match &report.reach {
                Reach::Probe(TargetProbe::Reachable(status)) => Some(status),
                Reach::Managed(managed) => managed
                    .report
                    .as_ref()
                    .and_then(|report| report.control_status.as_ref()),
                Reach::Probe(_) | Reach::Unanswered => None,
            }?;
            let mut status = RuntimeStatus::read(status);
            if let Some(program) = &report.live.program {
                status.installed = Installed::from_lookup(program);
            }
            Some((report.target.endpoint.trim().to_owned(), status))
        })
        .collect()
}
