//! The computers that the user put on the canvas (specification 25 §5.2). Each stands there with or
//! without a runtime: a host that turns out to be one of them becomes one with it, and one that no
//! host stands for is drawn, without a claim that anything answers there.

use trust_runtime::search::project_choices::Computer;

use super::{Host, HostOrigin, Topology};
use crate::address;
use crate::texts::graph as texts;

/// What a title and a sentence call `computer`: its name, else where it is.
#[must_use]
pub fn title(computer: &Computer) -> String {
    match computer.name.trim() {
        "" => texts::computer_at(computer.host()),
        name => name.to_owned(),
    }
}

/// Puts the computers that the user `kept` into `topology`.
pub(super) fn place(topology: &mut Topology, kept: &[Computer]) {
    let this_computer = topology.this_computer.clone();
    let owners: Vec<Option<usize>> = topology
        .hosts
        .iter()
        .map(|host| owner(host, kept, &topology.hosts))
        .collect();
    let is_this = |host: &Host| {
        host.origin == HostOrigin::ThisComputer || this_computer.as_ref() == Some(&host.id)
    };
    for (position, computer) in kept.iter().enumerate() {
        let mut hosts = topology.hosts.iter().zip(&owners);
        // The computer that the user sits at is on the canvas already, under its own heading.
        if hosts.any(|(host, owner)| *owner == Some(position) && is_this(host)) {
            continue;
        }
        let members = || {
            topology
                .hosts
                .iter()
                .zip(&owners)
                .filter(|(_, owner)| **owner == Some(position))
                .map(|(host, _)| host)
        };
        // Of its runtimes, one that answers tells about the computer; the others only join it.
        let own = members()
            .find(|host| host.origin == HostOrigin::Reported)
            .or_else(|| members().next())
            .map(|host| host.id.clone());
        let Some(own) = own else {
            continue;
        };
        let mut joining = Vec::new();
        for (host, owner) in topology.hosts.iter_mut().zip(&owners) {
            if *owner == Some(position) && host.origin == HostOrigin::Unanswered && host.id != own {
                joining.append(&mut host.runtimes);
            }
        }
        if let Some(host) = topology.hosts.iter_mut().find(|host| host.id == own) {
            host.runtimes.append(&mut joining);
            host.kept = Some(computer.clone());
        }
    }
    topology.hosts.retain(|host| {
        host.origin != HostOrigin::Unanswered || host.all_runtimes().next().is_some()
    });
    let shown: Vec<Host> = kept
        .iter()
        .enumerate()
        .filter(|(position, _)| !owners.contains(&Some(*position)))
        .map(|(_, computer)| Host {
            kept: Some(computer.clone()),
            ..Host::drawn(
                &format!("computer:{}", computer.address),
                computer.host(),
                HostOrigin::Kept,
            )
        })
        .collect();
    topology.hosts.extend(shown);
}

/// Which of the computers in `kept` the host is: the one that the user added one of its runtimes to,
/// else the one with its address, else the one with its name, when no other of `hosts` has that name.
fn owner(host: &Host, kept: &[Computer], hosts: &[Host]) -> Option<usize> {
    let endpoints = || {
        host.all_runtimes()
            .filter_map(|runtime| runtime.control_endpoint.as_deref())
            .map(str::trim)
    };
    let added = |computer: &Computer| {
        endpoints().any(|endpoint| computer.runtimes.iter().any(|own| own == endpoint))
    };
    let at = |computer: &Computer| {
        let reached = endpoints().filter_map(address::endpoint_host);
        host.ips.iter().any(|ip| computer.is_at(ip))
            || reached.into_iter().any(|name| computer.is_at(&name))
    };
    let named = |computer: &Computer| {
        let of_that_name =
            |host: &&Host| host.origin == HostOrigin::Reported && computer.is_at(&host.hostname);
        of_that_name(&host) && hosts.iter().filter(of_that_name).count() == 1
    };
    let first = |is: &dyn Fn(&Computer) -> bool| kept.iter().position(is);
    first(&added)
        .or_else(|| first(&at))
        .or_else(|| first(&named))
}

/// Whether `host` is the computer at `address`: the user put it on the canvas with that address, it reports
/// the address, or one of its runtimes is reached there.
#[must_use]
pub fn stands_at(host: &Host, address: &str) -> bool {
    host.kept.as_ref().is_some_and(|kept| kept.is_at(address))
        || host.ips.iter().any(|own| own == address)
        || host
            .all_runtimes()
            .filter_map(|runtime| runtime.control_endpoint.as_deref())
            .filter_map(address::endpoint_host)
            .any(|own| own == address)
}
