//! The runtimes that announce themselves in the network (specification 25 §5.2). One on a computer of the
//! canvas is drawn in that computer's frame, so that every runtime of a computer is seen without a search
//! and without adding it; the others are cards of the shelf. An announcement says that a runtime is there
//! and nothing more: nobody has asked it, and the card says so.

use std::collections::BTreeMap;
use std::net::IpAddr;

use super::synthetic::home;
use super::{computers, Host, HostOrigin, Runtime, RuntimeOrigin, Topology, TopologyInputs};
use crate::address;
use crate::texts::graph as texts;

/// What announces itself around this computer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Announced {
    /// This computer's own addresses.
    pub own: Vec<IpAddr>,
    /// The runtimes, each once.
    pub runtimes: Vec<AnnouncedRuntime>,
    /// The runtime ID that the runtime at each control endpoint reports.
    pub reported: BTreeMap<String, String>,
}

/// A runtime that announces itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnnouncedRuntime {
    /// Its runtime ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its control endpoint, when another computer can use it.
    pub endpoint: Option<String>,
    /// The addresses that it announces.
    pub addresses: Vec<String>,
}

/// Finds each announced runtime on the canvas, and draws it there when its computer is.
pub(super) fn place(topology: &mut Topology, inputs: &TopologyInputs) {
    let announced = &inputs.announced;
    let this_computer = topology.this_computer.clone();
    for runtime in &announced.runtimes {
        let here = runtime
            .addresses
            .iter()
            .any(|address| is_own(address, &announced.own));
        if let Some(shown) = shown(topology, runtime, here, inputs) {
            shown.announced = Some(runtime.id.clone());
            continue;
        }
        let drawn = Runtime {
            control_endpoint: runtime.endpoint.clone(),
            announced: Some(runtime.id.clone()),
            ..Runtime::drawn(
                format!("announced:{}", runtime.id),
                match runtime.name.trim() {
                    "" => texts::KIND_RUNTIME.to_owned(),
                    name => name.to_owned(),
                },
                RuntimeOrigin::Discovered,
            )
        };
        if here {
            home(topology, this_computer.as_deref())
                .runtimes
                .push(drawn);
        } else if let Some(host) = topology.hosts.iter_mut().find(|host| is_on(host, runtime)) {
            host.runtimes.push(drawn);
        }
    }
}

/// The runtime of the canvas that `announced` is: the one that reports its ID, else the one with its
/// control endpoint, else the one with its name on the same computer.
fn shown<'t>(
    topology: &'t mut Topology,
    announced: &AnnouncedRuntime,
    here: bool,
    inputs: &TopologyInputs,
) -> Option<&'t mut Runtime> {
    let Announced { own, reported, .. } = &inputs.announced;
    let reports = |runtime: &Runtime| {
        endpoint_of(runtime).is_some_and(|endpoint| reported.get(endpoint) == Some(&announced.id))
    };
    let listens = |runtime: &Runtime| {
        let theirs = announced.endpoint.as_deref().and_then(host_and_port);
        let ours = endpoint_of(runtime).and_then(host_and_port);
        match (theirs, ours) {
            (Some((host, port)), Some((our_host, our_port))) => {
                port == our_port && (host == our_host || (here && is_own(&our_host, own)))
            }
            _ => false,
        }
    };
    // The simulator announces nothing, whatever its project is called.
    let simulated = |runtime: &Runtime| match runtime.origin {
        RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback => true,
        RuntimeOrigin::Configured => inputs.simulator.runs_project,
        _ => false,
    };
    let real = || topology.runtimes().filter(|runtime| !simulated(runtime));
    let certain = real().find(|runtime| reports(runtime) || listens(runtime));
    let id = certain.or_else(|| {
        let named = |runtime: &&Runtime| {
            !simulated(runtime)
                && runtime.name.trim().to_lowercase() == announced.name.trim().to_lowercase()
        };
        topology
            .hosts
            .iter()
            .filter(|host| {
                if here {
                    is_this(host, topology)
                } else {
                    is_on(host, announced)
                }
            })
            .flat_map(Host::all_runtimes)
            .find(named)
    })?;
    let id = id.id.clone();
    topology.runtimes_mut().find(|runtime| runtime.id == id)
}

fn endpoint_of(runtime: &Runtime) -> Option<&str> {
    runtime
        .control_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|endpoint| !endpoint.is_empty())
}

/// Whether `host` stands for this computer.
fn is_this(host: &Host, topology: &Topology) -> bool {
    host.origin == HostOrigin::ThisComputer || topology.this_computer.as_deref() == Some(&host.id)
}

/// Whether `host` is the computer that `runtime` announces itself from.
fn is_on(host: &Host, runtime: &AnnouncedRuntime) -> bool {
    runtime
        .addresses
        .iter()
        .any(|address| computers::stands_at(host, address))
}

/// Whether `host` names this computer, whose addresses are `own`.
fn is_own(host: &str, own: &[IpAddr]) -> bool {
    address::is_loopback(host)
        || host
            .parse::<IpAddr>()
            .is_ok_and(|address| own.contains(&address))
}

/// The host and the port of a network endpoint.
fn host_and_port(endpoint: &str) -> Option<(String, u16)> {
    let network = endpoint.starts_with("tcp://") || endpoint.starts_with("tls://");
    let port = endpoint.trim_end_matches('/').rsplit_once(':')?.1;
    Some((
        address::endpoint_host(endpoint).filter(|_| network)?,
        port.parse().ok()?,
    ))
}
