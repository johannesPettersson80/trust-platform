//! Nodes that the panel draws without a report of their own (specification 25 §5.6): a
//! configured runtime that did not answer, the local simulator while nothing reports the
//! project's runtime, and the managed runtimes; and the session's marks on every runtime.

use std::collections::BTreeSet;

use trust_runtime_client::{AuthFailure, TargetProbe};

use super::{
    encode, identity, wire, ConfiguredDevice, Endpoint, Host, HostOrigin, ManagedRuntime,
    ManagedState, Runtime, RuntimeOrigin, RuntimeReport, Session, Simulator, SimulatorState,
    Topology,
};
use crate::address;
use crate::texts::graph as texts;

/// The host drawn for this computer while no report gives it.
const THIS_COMPUTER_HOST: &str = "host:this-computer";
/// The host drawn for the managed runtimes while nothing gives this computer's host ID.
const MANAGED_HOST: &str = "host:managed-local";
/// The ID of the simulator drawn while nothing reports the project's runtime.
const SIMULATOR_FALLBACK_ID: &str = "runtime:local";
/// The run target that selects the simulator.
const SIMULATOR_RUN_TARGET: &str = "simulator";
/// What `Select` calls the project's own runtime, wherever it listens (specification 25 §5.1).
pub(crate) const PROJECT_RUN_TARGET: &str = "project";

/// The host identity that the view draws for a configured endpoint while no report gives it
/// (specification 25 §5.6).
fn configured_host(endpoint: &str) -> String {
    format!("fleet:{endpoint}")
}

/// The identity of the runtime that the view draws on that host: the runtime reached through a
/// configured fleet endpoint, before any report gives its own. `Select` carries it to focus that
/// runtime (specification 25 §5.6).
#[must_use]
fn configured_runtime_id(endpoint: &str) -> String {
    let host = configured_host(endpoint);
    let raw = format!("{host}:runtime");
    encode(&[Some("runtime"), Some(&host), None, Some(&raw)])
}

/// The health of a connection whose runtime does not answer.
const RUNTIME_UNREACHABLE: &str = "runtime_unreachable";

/// The word, the sentence and the origin of a target that did not answer; `None` for one that
/// answered and for one without an endpoint.
fn silence(probe: &TargetProbe) -> Option<(&'static str, &'static str, RuntimeOrigin)> {
    match probe {
        TargetProbe::Unreachable => Some((
            "unknown",
            texts::UNREACHABLE_PEER_DETAIL,
            RuntimeOrigin::Unreachable,
        )),
        TargetProbe::AuthFailed(failure) => Some((
            "error",
            auth_failure_detail(*failure),
            RuntimeOrigin::AuthFailed(*failure),
        )),
        TargetProbe::UnknownCertificate(certificate) => Some((
            "unknown",
            texts::UNREACHABLE_PEER_DETAIL,
            RuntimeOrigin::UnknownCertificate(*certificate),
        )),
        TargetProbe::MissingEndpoint | TargetProbe::Reachable(_) => None,
    }
}

/// The picture that a target which does not answer now gave when it last answered: the same
/// runtime with the same connections on the same computer, none of them claiming to work
/// (specification 25 §5.6). `None` for a target that never answered.
pub(super) fn last_picture(report: &RuntimeReport) -> Option<Topology> {
    let (state, detail, origin) = silence(&report.probe)?;
    let last = report.topology.as_ref()?.as_ref().ok()?;
    let mut snapshot = wire::topology(last, RuntimeOrigin::Discovered).ok()?;
    for host in &mut snapshot.hosts {
        host.silent = true;
    }
    // What it heard then says nothing about now.
    snapshot.heard.clear();
    let own = snapshot.own_runtime_mut()?;
    own.origin = origin;
    own.control_endpoint = Some(report.endpoint.clone());
    own.instance = Some(
        report
            .stable_id
            .clone()
            .filter(|stable_id| !stable_id.trim().is_empty())
            .unwrap_or_else(|| report.endpoint.clone()),
    );
    state.clone_into(&mut own.health);
    detail.clone_into(&mut own.detail);
    hide_states(&mut snapshot);
    Some(identity::normalize(&snapshot))
}

/// Takes back what the connections of the one runtime in `snapshot` claim, because it does not answer:
/// nobody knows how they are now.
fn hide_states(snapshot: &mut Topology) {
    let Some(own) = snapshot.own_runtime_mut() else {
        return;
    };
    let owned: BTreeSet<String> = own
        .endpoints
        .iter_mut()
        .filter(|endpoint| !endpoint.is_off())
        .map(|endpoint| {
            RUNTIME_UNREACHABLE.clone_into(&mut endpoint.health);
            endpoint.detail.clear();
            endpoint.live = None;
            for child in &mut endpoint.children {
                RUNTIME_UNREACHABLE.clone_into(&mut child.health);
            }
            endpoint.id.clone()
        })
        .collect();
    for link in &mut snapshot.links {
        if owned.contains(&link.from) || owned.contains(&link.to) {
            RUNTIME_UNREACHABLE.clone_into(&mut link.status);
        }
    }
}

/// What the project of a managed runtime configures, under the identity that the runtime has when
/// it answers, so that the two are one (specification 25 §5.6).
pub(super) fn managed_project(local: &ManagedRuntime) -> Option<Topology> {
    let endpoint = local
        .control_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|endpoint| !endpoint.is_empty())?;
    let mut snapshot = wire::topology(local.project.as_ref()?, RuntimeOrigin::Managed).ok()?;
    let own = snapshot.own_runtime_mut()?;
    own.control_endpoint = Some(endpoint.to_owned());
    own.instance = Some(endpoint.to_owned());
    local.name.clone_into(&mut own.name);
    // One whose port another program holds is known not to run.
    if local.state == ManagedState::Unavailable && local.ports.is_none() {
        hide_states(&mut snapshot);
    }
    Some(identity::normalize(&snapshot))
}

/// Keeps the runtime that answers of two that have one control endpoint: the project of a managed
/// runtime whose resource got another name since its start describes the next start.
pub(super) fn drop_managed_twins(topology: &mut Topology) {
    let live: BTreeSet<String> = topology
        .runtimes()
        .filter(|runtime| {
            matches!(
                runtime.origin,
                RuntimeOrigin::Answered | RuntimeOrigin::Simulator
            )
        })
        .filter_map(|runtime| runtime.control_endpoint.clone())
        .collect();
    let mut dropped = BTreeSet::new();
    for host in &mut topology.hosts {
        host.runtimes.retain(|runtime| {
            let twin = runtime.origin == RuntimeOrigin::Managed
                && runtime
                    .control_endpoint
                    .as_ref()
                    .is_some_and(|endpoint| live.contains(endpoint));
            if twin {
                dropped.extend(runtime.endpoints.iter().map(|endpoint| endpoint.id.clone()));
            }
            !twin
        });
    }
    topology
        .links
        .retain(|link| !dropped.contains(&link.from) && !dropped.contains(&link.to));
}

/// A runtime that answers but gives no picture of itself that can be read, as one whose plant is too
/// large for one answer: it is there and can be used, so it is drawn by the name that its status gives,
/// on the computer at its address. What it is connected to is not known. `None` without an address.
pub(super) fn answered_peer(report: &RuntimeReport) -> Option<Topology> {
    let TargetProbe::Reachable(status) = &report.probe else {
        return None;
    };
    let resource = status.get("resource").and_then(serde_json::Value::as_str);
    let name = [report.label.as_str(), resource.unwrap_or_default()]
        .map(str::trim)
        .into_iter()
        .find(|name| !name.is_empty())
        .unwrap_or(texts::KIND_RUNTIME)
        .to_owned();
    drawn_at_its_address(
        report,
        Runtime::drawn(String::new(), name, RuntimeOrigin::Answered),
    )
}

/// The node of a configured runtime target that did not answer: `unknown` while nothing answers
/// (it may be stopped or only unreachable, so it is never green and never `stopped`), an error
/// naming the missing or rejected token after a refusal. It keeps the target's endpoint for the
/// inspector's actions. One that answered before keeps its last picture. `None` for a target
/// without an endpoint and for one that answered.
pub(super) fn unanswered_peer(report: &RuntimeReport) -> Option<Topology> {
    let (state, detail, origin) = silence(&report.probe)?;
    if let Some(picture) = last_picture(report) {
        return Some(picture);
    }
    let label = report.label.trim();
    let name = if label.is_empty() {
        texts::KIND_RUNTIME
    } else {
        label
    };
    drawn_at_its_address(
        report,
        Runtime {
            mode: state.to_owned(),
            health: state.to_owned(),
            detail: detail.to_owned(),
            ..Runtime::drawn(String::new(), name.to_owned(), origin)
        },
    )
}

/// `runtime` alone on the computer at the address of its target; `None` without an address.
fn drawn_at_its_address(report: &RuntimeReport, runtime: Runtime) -> Option<Topology> {
    let endpoint = report.endpoint.trim();
    if endpoint.is_empty() {
        return None;
    }
    let label = Some(report.label.trim()).filter(|label| !label.is_empty());
    let runtime = Runtime {
        id: configured_runtime_id(endpoint),
        control_endpoint: Some(endpoint.to_owned()),
        ..runtime
    };
    let host = Host {
        runtimes: vec![runtime],
        ..Host::drawn(
            &configured_host(endpoint),
            &silent_computer(endpoint, label),
            HostOrigin::Unanswered,
        )
    };
    Some(Topology {
        schema_version: 3,
        hosts: vec![host],
        ..Topology::default()
    })
}

/// What a computer is called of which only a runtime's `endpoint` is known: by its address, as when it
/// answers. A port of this computer can be forwarded from anywhere, and a serial port says nothing of
/// what is behind it, so these take the runtime's `label`, else the port.
fn silent_computer(endpoint: &str, label: Option<&str>) -> String {
    let host = address::endpoint_host(endpoint)
        .filter(|host| !address::is_loopback(host) && !endpoint.starts_with("serial://"));
    match (host, label) {
        (Some(host), _) => texts::computer_at(&host),
        (None, Some(label)) => label.to_owned(),
        (None, None) => address::host_and_port(endpoint).unwrap_or_default(),
    }
}

/// Brings the runtimes at a local socket to this computer: they can be nowhere else, whether they answer
/// or not.
pub(super) fn bring_home(topology: &mut Topology, this_computer: Option<&str>) {
    let mut runtimes = Vec::new();
    topology.hosts.retain_mut(|host| {
        let home = host.origin == HostOrigin::Unanswered
            && host.kept.is_none()
            && host.all_runtimes().all(|runtime| {
                let endpoint = runtime.control_endpoint.as_deref();
                endpoint.is_some_and(address::is_local_socket)
            });
        if home {
            runtimes.append(&mut host.runtimes);
        }
        !home
    });
    if !runtimes.is_empty() {
        home(topology, this_computer).runtimes.extend(runtimes);
    }
}

fn auth_failure_detail(failure: AuthFailure) -> &'static str {
    match failure {
        AuthFailure::Missing => texts::AUTH_MISSING_DETAIL,
        AuthFailure::Rejected => texts::AUTH_REJECTED_DETAIL,
    }
}

/// Draws the local simulator, on this computer, while nothing reports the project's runtime. It
/// is never started by being drawn: it is stopped until the user starts it, an error after a
/// failed start, and connected only while it runs. It holds the project's local I/O
/// connections, each connected only with live evidence.
pub(super) fn add_simulator(
    topology: &mut Topology,
    simulator: &Simulator,
    this_computer: Option<&str>,
) {
    let (health, detail) = simulator_health(simulator);
    let runtime = Runtime {
        mode: "simulate".to_owned(),
        health: health.to_owned(),
        detail: detail.to_owned(),
        endpoints: simulator
            .devices
            .iter()
            .filter_map(|device| local_connection(device, simulator))
            .collect(),
        ..Runtime::drawn(
            SIMULATOR_FALLBACK_ID.to_owned(),
            texts::SIMULATOR.to_owned(),
            RuntimeOrigin::SimulatorFallback,
        )
    };
    let index = this_computer_host(topology, this_computer).unwrap_or_else(|| {
        let host = Host::drawn(
            THIS_COMPUTER_HOST,
            texts::THIS_COMPUTER,
            HostOrigin::ThisComputer,
        );
        topology.hosts.insert(0, host);
        0
    });
    topology.hosts[index].runtimes.insert(0, runtime);
}

/// The simulator's health and detail: an error after a failed start, connected while it runs,
/// pending while it starts, and stopped until the user starts it.
fn simulator_health(simulator: &Simulator) -> (&'static str, &str) {
    match (&simulator.failure, simulator.state) {
        (Some(failure), _) => ("error", failure.as_str()),
        (None, SimulatorState::Running) => ("connected", texts::SIMULATOR_RUNNING_DETAIL),
        (None, SimulatorState::Starting) => ("pending", texts::SIMULATOR_STARTING_DETAIL),
        (None, SimulatorState::NotStarted) => ("stopped", texts::SIMULATOR_STOPPED_DETAIL),
    }
}

/// While the project runs in the simulator and the simulator does not report it, the project's
/// configured runtime stands for the simulator and shows its lifecycle, as the drawn simulator
/// does; its configured connections keep their own state.
pub(super) fn stand_in_for_simulator(topology: &mut Topology, simulator: &Simulator) {
    if !simulator.runs_project {
        return;
    }
    let (health, detail) = simulator_health(simulator);
    for runtime in topology
        .runtimes_mut()
        .filter(|runtime| runtime.origin == RuntimeOrigin::Configured)
    {
        health.clone_into(&mut runtime.health);
        detail.clone_into(&mut runtime.detail);
    }
}

/// A configured local I/O connection on the drawn simulator. It is connected only when the
/// simulator runs, its protocol reports `connected`, and, for simulated and loopback I/O, the
/// simulator reports I/O values (specification 25 §5.5).
fn local_connection(device: &ConfiguredDevice, simulator: &Simulator) -> Option<Endpoint> {
    let protocol = trust_runtime::io::link_protocol(&device.protocol)?;
    let health = device.health.as_deref();
    let evidence = simulator.io_values || !matches!(protocol, "simulated" | "loopback");
    let (health, detail) =
        if simulator.state == SimulatorState::Running && health == Some("connected") && evidence {
            ("connected", texts::CONNECTED)
        } else {
            match health {
                Some("error") => ("error", texts::ERROR),
                Some("degraded") => ("degraded", texts::DEGRADED),
                _ => ("pending", texts::PENDING_PROOF),
            }
        };
    Some(Endpoint {
        id: device.id.clone(),
        kind: "field".to_owned(),
        protocol: protocol.to_owned(),
        name: device.name.clone(),
        address: None,
        role: Some("owned_driver".to_owned()),
        health: health.to_owned(),
        detail: detail.to_owned(),
        live: None,
        params: None,
        project_params: None,
        project_off: None,
        stored_off: None,
        still_runs: false,
        stored_params: None,
        not_there: false,
        refusal: None,
        children: Vec::new(),
        owned: true,
        supports_test: false,
        source: None,
        connector: None,
    })
}

/// Matches managed runtimes by control endpoint. Only a local project configuration can fall
/// back to a name when an endpoint is missing. Discovery cannot confer process ownership.
/// A managed runtime that no runtime shows joins this computer's host. While no report draws that
/// host, as while the project's runtime runs on a board, it is drawn with this computer's host ID
/// when one is known, so that it keeps one identity whether or not the board answers.
pub(super) fn inject_managed(
    topology: &mut Topology,
    managed: &[ManagedRuntime],
    this_computer: Option<&str>,
) {
    if managed.is_empty() {
        return;
    }
    let mut shown = BTreeSet::new();
    for runtime in topology.runtimes_mut() {
        if runtime.origin == RuntimeOrigin::Discovered {
            continue;
        }
        let endpoint = runtime
            .control_endpoint
            .as_deref()
            .filter(|endpoint| !endpoint.trim().is_empty());
        let local = endpoint
            .and_then(|endpoint| {
                managed
                    .iter()
                    .rev()
                    .find(|local| local.control_endpoint.as_deref() == Some(endpoint))
            })
            .or_else(|| {
                if runtime.origin != RuntimeOrigin::Configured {
                    return None;
                }
                managed.iter().rev().find(|local| {
                    let address = local.control_endpoint.as_deref().unwrap_or_default();
                    local.name == runtime.name && (endpoint.is_none() || address.trim().is_empty())
                })
            });
        if let Some(local) = local {
            mark_managed(runtime, local);
            shown.insert(local.name.as_str());
        }
    }
    let fresh: Vec<Runtime> = managed
        .iter()
        .filter(|local| !shown.contains(local.name.as_str()))
        .map(|local| {
            let mut runtime = Runtime {
                mode: "managed".to_owned(),
                control_endpoint: local
                    .control_endpoint
                    .clone()
                    .filter(|endpoint| !endpoint.trim().is_empty()),
                ..Runtime::drawn(
                    format!("managed:{}", local.name),
                    local.name.clone(),
                    RuntimeOrigin::Managed,
                )
            };
            mark_managed(&mut runtime, local);
            runtime
        })
        .collect();
    if !fresh.is_empty() {
        home(topology, this_computer).runtimes.extend(fresh);
    }
}

/// This computer, drawn while no report draws it.
pub(super) fn home<'t>(topology: &'t mut Topology, this_computer: Option<&str>) -> &'t mut Host {
    let index = this_computer_host(topology, this_computer).unwrap_or_else(|| {
        let host = Host::drawn(
            this_computer.unwrap_or(MANAGED_HOST),
            texts::THIS_COMPUTER,
            HostOrigin::ThisComputer,
        );
        topology.hosts.push(host);
        topology.hosts.len() - 1
    });
    &mut topology.hosts[index]
}

fn mark_managed(runtime: &mut Runtime, local: &ManagedRuntime) {
    let (health, detail) = match local.state {
        ManagedState::Running => ("connected", texts::MANAGED_RUNNING_DETAIL),
        ManagedState::Stopped => ("stopped", texts::MANAGED_STOPPED_DETAIL),
        ManagedState::Starting => ("pending", texts::MANAGED_STARTING_DETAIL),
        ManagedState::Stopping => ("pending", texts::MANAGED_STOPPING_DETAIL),
        ManagedState::Unavailable => ("error", texts::MANAGED_UNAVAILABLE),
    };
    health.clone_into(&mut runtime.health);
    detail.clone_into(&mut runtime.detail);
    runtime.managed = Some(local.clone());
}

/// This computer's host: the reported host with the ID `this_computer`, else a host drawn for
/// this computer.
fn this_computer_host(topology: &Topology, this_computer: Option<&str>) -> Option<usize> {
    topology
        .hosts
        .iter()
        .position(|host| this_computer == Some(host.id.as_str()))
        .or_else(|| {
            topology
                .hosts
                .iter()
                .position(|host| host.origin == HostOrigin::ThisComputer)
        })
}

/// A runtime never also appears as an external or shared system: such a system named like a
/// runtime or a managed runtime is removed, and so are the links to it, so that every link
/// still names two nodes that appear.
pub(super) fn remove_runtime_twins(topology: &mut Topology, managed: &[ManagedRuntime]) {
    let names: BTreeSet<String> = topology
        .runtimes()
        .map(|runtime| runtime.name.clone())
        .chain(managed.iter().map(|local| local.name.clone()))
        .collect();
    let mut removed = BTreeSet::new();
    topology.external.retain(|external| {
        let twin = names.contains(&external.name);
        if twin {
            removed.insert(external.id.clone());
        }
        !twin
    });
    topology.shared.retain(|shared| {
        let twin = names.contains(&shared.name);
        if twin {
            removed.insert(shared.id.clone());
        }
        !twin
    });
    topology
        .links
        .retain(|link| !removed.contains(&link.from) && !removed.contains(&link.to));
}

/// Marks each runtime with the session: whether the extension holds a session to it (the
/// simulator's is its running debug session), and whether it is the selected run target, which
/// is the simulator when nothing else is selected. The project's configured runtime counts as
/// the simulator while the project runs in it.
pub(super) fn mark_session(topology: &mut Topology, session: &Session, simulator: &Simulator) {
    let selected = session
        .run_target
        .as_deref()
        .map(str::trim)
        .filter(|target| !target.is_empty())
        .unwrap_or(SIMULATOR_RUN_TARGET);
    let running = simulator.state == SimulatorState::Running && simulator.failure.is_none();
    for runtime in topology.runtimes_mut() {
        if runtime.origin == RuntimeOrigin::Discovered {
            continue;
        }
        let is_simulator = match runtime.origin {
            RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback => true,
            RuntimeOrigin::Configured => simulator.runs_project,
            _ => false,
        };
        let endpoint = runtime.control_endpoint.as_deref();
        runtime.attached = if is_simulator {
            running
        } else {
            endpoint.is_some() && endpoint == session.attached_endpoint.as_deref()
        };
        // The endpoint in the project's files is the one of its own runtime, never the simulator's.
        runtime.run_target = if is_simulator {
            selected == SIMULATOR_RUN_TARGET
        } else {
            runtime
                .managed
                .as_ref()
                .is_some_and(|local| local.name == selected)
                || endpoint == Some(selected)
                || runtime.id == selected
        };
    }
}
