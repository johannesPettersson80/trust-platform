//! Place workspace computers beside the local computer (specification 25 §§5.2, 5.5–5.6).
//! This runs after owner-scoping the reports. It groups frames without changing a runtime,
//! connection, link or control endpoint, including when a second runtime joins a computer.

use serde_json::Value;

mod route;
pub use route::ControlRoute;

use super::computers::{read, Computer};
use super::fleet::FleetHostView;
use crate::inputs::Facts;
use crate::texts::graph as texts;
use crate::topology::{Host, HostOrigin, RuntimeOrigin, Topology};
use crate::view::types::{Look, Tone};
use crate::view::{address, chips};

fn controller(host: &Host, facts: &Facts) -> bool {
    host.all_runtimes().any(|runtime| {
        if !matches!(
            runtime.origin,
            RuntimeOrigin::Answered | RuntimeOrigin::Unreachable | RuntimeOrigin::AuthFailed(_)
        ) {
            return false;
        }
        let Some(endpoint) = runtime.control_endpoint.as_deref() else {
            return false;
        };
        endpoint.starts_with("serial://")
            || facts
                .statuses
                .get(endpoint)
                .and_then(|status| status.platform.as_deref())
                .and_then(chips::model)
                .is_some()
    })
}

/// A forwarded port on the editor's loopback interface belongs to the computer that
/// explicitly bound it. Never use a display label as evidence of local ownership.
fn local(host: &Host, this: Option<&str>, computers: &[Computer]) -> bool {
    host.origin == HostOrigin::ThisComputer
        || this == Some(host.id.as_str())
        || host.all_runtimes().any(|runtime| {
            if runtime.managed.is_some()
                || matches!(
                    runtime.origin,
                    RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback
                )
            {
                return true;
            }
            if !matches!(
                runtime.origin,
                RuntimeOrigin::Answered | RuntimeOrigin::Unreachable | RuntimeOrigin::AuthFailed(_)
            ) {
                return false;
            }
            runtime.control_endpoint.as_ref().is_some_and(|endpoint| {
                address::is_local_socket(endpoint)
                    || ((this.is_none() || host.origin == HostOrigin::Unanswered)
                        && address::endpoint_host(endpoint)
                            .is_some_and(|name| address::is_loopback(&name))
                        && !computers
                            .iter()
                            .any(|computer| computer.endpoints.contains(endpoint)))
            })
        })
}

/// A binding records the exact address that the tools reached, which can differ from the
/// machine's own addresses (SSH aliases and forwarded ports). Otherwise require an exact
/// remote address from a live report. No other machine's discovery can claim a host.
fn owner(host: &Host, computers: &[Computer]) -> Option<usize> {
    let mut bound = computers.iter().enumerate().filter(|(_, computer)| {
        host.all_runtimes().any(|runtime| {
            matches!(
                runtime.origin,
                RuntimeOrigin::Answered | RuntimeOrigin::Unreachable | RuntimeOrigin::AuthFailed(_)
            ) && runtime
                .control_endpoint
                .as_ref()
                .is_some_and(|endpoint| computer.endpoints.contains(endpoint))
        })
    });
    if let Some((index, _)) = bound.next() {
        return bound.next().is_none().then_some(index);
    }
    let mut candidates = computers.iter().enumerate().filter(|(_, computer)| {
        let address = computer.host();
        !address::is_loopback(address)
            && host.all_runtimes().any(|runtime| {
                runtime.origin == RuntimeOrigin::Answered
                    && (host.ips.iter().any(|ip| ip == address)
                        || runtime
                            .control_endpoint
                            .as_deref()
                            .and_then(address::endpoint_host)
                            .is_some_and(|name| address.eq_ignore_ascii_case(&name)))
            })
    });
    let (index, _) = candidates.next()?;
    candidates.next().is_none().then_some(index)
}

/// Preserve the local computer even when the selected remote runtime now carries the whole
/// project configuration. A frame by itself does not imply a runtime or a control endpoint.
pub(super) fn frame(id: String, hostname: String, origin: HostOrigin) -> Host {
    Host {
        id,
        hostname,
        origin,
        arch: String::new(),
        os: String::new(),
        board: None,
        ips: Vec::new(),
        temp_c: None,
        uptime_s: None,
        load: None,
        source: None,
        last_seen_ms: None,
        containers: Vec::new(),
        runtimes: Vec::new(),
    }
}

pub(super) fn place(topology: &mut Topology, rows: &[Value], facts: &Facts) -> Vec<Computer> {
    let computers = read(rows);
    let this = topology.this_computer.as_deref();
    let mut matches: Vec<Vec<Host>> = (0..computers.len()).map(|_| Vec::new()).collect();
    let mut here = Vec::new();
    let mut remote = Vec::new();
    for host in std::mem::take(&mut topology.hosts) {
        if controller(&host, facts) {
            remote.push(host);
        } else if local(&host, this, &computers) {
            here.push(host);
        } else if let Some(index) = owner(&host, &computers) {
            matches[index].push(host);
        } else {
            remote.push(host);
        }
    }

    // The local simulator and managed processes can have placeholder frames until the
    // first actual local report arrives. Keep all their children under one local frame.
    let mut computer = if here
        .iter()
        .all(|host| host.origin == HostOrigin::Unanswered)
    {
        let mut id = this.unwrap_or("host:this-computer").to_owned();
        while remote.iter().any(|host| host.id == id) {
            id.push_str("-local");
        }
        frame(
            id,
            texts::THIS_COMPUTER.to_owned(),
            HostOrigin::ThisComputer,
        )
    } else {
        let first = here
            .iter()
            .position(|host| host.origin == HostOrigin::Reported)
            .unwrap_or(0);
        here.remove(first)
    };
    for host in here {
        computer.containers.extend(host.containers);
        computer.runtimes.extend(host.runtimes);
    }
    topology.this_computer = Some(computer.id.clone());
    let mut others = vec![computer];
    for (computer, mut hosts) in computers.iter().zip(matches) {
        // Distinct live machines cannot both own a single saved address. Preserve both reports
        // rather than moving either machine's children to a guessed owner.
        if hosts
            .iter()
            .filter(|host| host.origin == HostOrigin::Reported)
            .count()
            > 1
        {
            others.append(&mut hosts);
        }
        let mut host = if hosts.is_empty() {
            frame(computer.id(), computer.name.clone(), HostOrigin::Unanswered)
        } else {
            let first = hosts
                .iter()
                .position(|host| host.origin == HostOrigin::Reported)
                .unwrap_or(0);
            let mut first = hosts.remove(first);
            first.id = computer.id();
            // The remaining frames are placeholders for explicitly bound offline endpoints.
            for other in hosts {
                first.runtimes.extend(other.runtimes);
            }
            first
        };
        // A remembered SSH destination is never a reported address or proof of reachability.
        if host.origin == HostOrigin::Unanswered && host.ips.is_empty() {
            host.ips.push(computer.host().to_owned());
        }
        others.push(host);
    }
    others.extend(remote);
    topology.hosts = others;
    computers
}

/// A saved empty host has no evidence either way about reachability. Keep its header, inspector
/// and hover in agreement. The ordinary runtime projection owns all other states.
pub(super) fn describe(hosts: &mut [FleetHostView], topology: &Topology, computers: &[Computer]) {
    for (view, host) in hosts.iter_mut().zip(&topology.hosts) {
        if let Some(local) = topology.this_computer.as_deref() {
            if local == host.id {
                view.local_setup = true;
                continue;
            }
            route::describe(view, host, local, computers);
        }
        if host.source.as_deref() == Some("discovery")
            && host
                .all_runtimes()
                .all(|runtime| runtime.origin == RuntimeOrigin::Discovered)
        {
            "unknown".clone_into(&mut view.health);
            "Discovered".clone_into(&mut view.reachability_word);
            view.reachability_tone = Tone::Neutral;
            view.look = Look::Pending;
            for row in view.summary.iter_mut().chain(&mut view.hover) {
                if row.label == texts::ROW_STATE {
                    row.value.clone_from(&view.reachability_word);
                    row.tone = Some(Tone::Neutral);
                }
            }
        }
        let Some(computer) = computers.iter().find(|saved| saved.id() == host.id) else {
            continue;
        };
        view.computer_id = Some(computer.id());
        view.computer_address = Some(computer.address().to_owned());
        view.hostname = if computer.name.is_empty() || computer.name == computer.host() {
            texts::computer_at(computer.host())
        } else {
            computer.name.clone()
        };
        if view.runtime_count == 0 {
            view.label = computer.address().to_owned();
            "unknown".clone_into(&mut view.health);
            "No runtime".clone_into(&mut view.reachability_word);
            view.reachability_tone = Tone::Neutral;
            view.look = Look::Pending;
            for row in view.summary.iter_mut().chain(&mut view.hover) {
                if row.label == texts::ROW_STATE {
                    row.value.clone_from(&view.reachability_word);
                    row.tone = Some(Tone::Neutral);
                }
            }
        }
    }
}
