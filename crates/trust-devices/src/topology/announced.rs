//! The runtimes that announce themselves in the network (specification 25 §5.2). One on a computer of the
//! canvas is drawn in that computer's frame, so that every runtime of a computer is seen without a search
//! and without adding it; the others are cards of the shelf. An announcement says that a runtime is there
//! and nothing more: nobody has asked it, and the card says so. This computer hears them, and every runtime
//! of the canvas tells the ones that it hears.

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
    /// The port of its web pages.
    pub web: Option<u16>,
}

/// A runtime that a runtime of the canvas hears in its network.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    /// The addresses of its computer.
    pub addresses: Vec<String>,
    /// What it announces.
    pub runtime: Runtime,
}

/// Takes the runtimes out of the computers of a report that the reporting runtime only hears: it reports
/// each as a computer of its own.
pub(super) fn take_heard(hosts: &mut Vec<Host>) -> Vec<Heard> {
    const HEARD: Option<&str> = Some("discovery");
    let mut heard = Vec::new();
    for host in hosts.iter_mut() {
        let id = host.id.strip_prefix("host:discovery:").map(str::to_owned);
        let (others, own) = std::mem::take(&mut host.runtimes)
            .into_iter()
            .partition(|runtime: &Runtime| runtime.source.as_deref() == HEARD);
        host.runtimes = own;
        heard.extend(others.into_iter().map(|runtime| Heard {
            addresses: host.ips.clone(),
            runtime: Runtime {
                announced: Some(id.clone().unwrap_or_else(|| runtime.id.clone())),
                ..runtime
            },
        }));
    }
    hosts.retain(|host| host.source.as_deref() != HEARD || host.all_runtimes().next().is_some());
    heard
}

/// Finds each announced runtime on the canvas, and draws it there when its computer is.
pub(super) fn place(topology: &mut Topology, inputs: &TopologyInputs) {
    let own = inputs.announced.runtimes.iter().map(|announced| {
        let drawn = Runtime {
            control_endpoint: announced.endpoint.clone(),
            ..Runtime::drawn(
                String::new(),
                announced.name.clone(),
                RuntimeOrigin::Discovered,
            )
        };
        (announced.clone(), drawn)
    });
    let heard = std::mem::take(&mut topology.heard);
    let heard = heard.into_iter().map(|heard| {
        let runtime = heard.runtime;
        let announced = AnnouncedRuntime {
            id: runtime.announced.clone().unwrap_or_default(),
            name: runtime.name.clone(),
            endpoint: runtime.control_endpoint.clone(),
            addresses: heard.addresses,
            web: web_port(&runtime),
        };
        (announced, runtime)
    });
    for (announced, runtime) in own.chain(heard) {
        draw(topology, inputs, &announced, runtime);
    }
}

/// Finds `announced` on the canvas, else draws it as `runtime` when its computer is there.
fn draw(
    topology: &mut Topology,
    inputs: &TopologyInputs,
    announced: &AnnouncedRuntime,
    mut runtime: Runtime,
) {
    let mut addresses = announced.addresses.iter();
    let here = addresses.any(|address| is_own(address, &inputs.announced.own));
    if let Some(shown) = shown(topology, announced, here, inputs) {
        shown.announced = Some(announced.id.clone());
        return;
    }
    runtime.id = format!("announced:{}", announced.id);
    runtime.announced = Some(announced.id.clone());
    if runtime.name.trim().is_empty() {
        texts::KIND_RUNTIME.clone_into(&mut runtime.name);
    }
    for endpoint in &mut runtime.endpoints {
        endpoint.id = format!("{}:{}", runtime.id, endpoint.protocol);
    }
    if here {
        let this_computer = topology.this_computer.clone();
        home(topology, this_computer.as_deref())
            .runtimes
            .push(runtime);
    } else if let Some(host) = (topology.hosts.iter_mut()).find(|host| is_on(host, announced)) {
        host.runtimes.push(runtime);
    }
}

/// The runtime of the canvas that `announced` is: the one that reports its ID, else the one with its
/// control endpoint, else, on the same computer, the one with its web pages' port or its name.
fn shown<'t>(
    topology: &'t mut Topology,
    announced: &AnnouncedRuntime,
    here: bool,
    inputs: &TopologyInputs,
) -> Option<&'t mut Runtime> {
    let Announced { own, reported, .. } = &inputs.announced;
    let reports = |runtime: &Runtime| {
        runtime.announced.as_ref() == Some(&announced.id)
            || endpoint_of(runtime)
                .is_some_and(|endpoint| reported.get(endpoint) == Some(&announced.id))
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
    let beside = || {
        let hosts = topology.hosts.iter().filter(|host| {
            if here {
                is_this(host, topology)
            } else {
                is_on(host, announced)
            }
        });
        hosts
            .flat_map(Host::all_runtimes)
            .filter(|runtime| !simulated(runtime))
    };
    // Two programs of one computer never share a port, and can have one name.
    let on_its_port =
        || beside().find(|runtime| announced.web.is_some() && web_port(runtime) == announced.web);
    let named = || {
        beside().find(|runtime| {
            (announced.web.is_none() || web_port(runtime).is_none())
                && runtime.name.trim().to_lowercase() == announced.name.trim().to_lowercase()
        })
    };
    let id = certain.or_else(on_its_port).or_else(named)?;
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

/// The port of the web pages of `runtime`.
fn web_port(runtime: &Runtime) -> Option<u16> {
    let (_, port) = runtime.web_listen.as_deref()?.rsplit_once(':')?;
    port.parse().ok()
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
