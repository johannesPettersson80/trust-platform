//! Devices whose address means something only at one computer (specification 25 §5.7): the network port
//! of a fieldbus, and an address such as `127.0.0.1`. The same words at two computers are two devices.

use std::collections::{BTreeMap, BTreeSet};

use trust_runtime::fleet_topology::{FleetExternal, FleetShared};

use super::Topology;
use crate::address;

/// Gives such a device an identity for each computer whose runtimes use it.
pub(super) fn tell_apart(mut topology: Topology) -> Topology {
    let (computers, runtimes) = places(&topology);
    let mut split: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for link in &mut topology.links {
        if let Some(computer) = computers.get(&link.from).filter(|_| is_near(&link.to)) {
            let near = at(&link.to, computer);
            split
                .entry(std::mem::replace(&mut link.to, near))
                .or_default()
                .insert(computer);
        }
    }
    let external = std::mem::take(&mut topology.external);
    topology.external = external
        .into_iter()
        .flat_map(|device| match split.get(&device.id) {
            None => vec![device],
            Some(computers) => computers
                .iter()
                .map(|computer| FleetExternal {
                    id: at(&device.id, computer),
                    ..device.clone()
                })
                .collect(),
        })
        .collect();
    let shared = std::mem::take(&mut topology.shared);
    topology.shared = shared
        .into_iter()
        .flat_map(|device| match split.get(&device.id) {
            None => vec![device],
            Some(computers) => computers
                .iter()
                .map(|computer| FleetShared {
                    id: at(&device.id, computer),
                    used_by: device
                        .used_by
                        .iter()
                        .filter(|runtime| {
                            runtimes.get(*runtime).map(String::as_str) == Some(*computer)
                        })
                        .cloned()
                        .collect(),
                    ..device.clone()
                })
                .collect(),
        })
        .collect();
    topology
}

type Places = BTreeMap<String, String>;

/// Where every endpoint and every runtime is: on its computer, or in its container, which has a
/// network of its own.
fn places(topology: &Topology) -> (Places, Places) {
    let mut endpoints = Places::new();
    let mut runtimes = Places::new();
    for host in &topology.hosts {
        let contained = host.containers.iter().flat_map(|container| {
            container
                .runtimes
                .iter()
                .map(|runtime| (&container.id, runtime))
        });
        let own = host.runtimes.iter().map(|runtime| (&host.id, runtime));
        for (place, runtime) in own.chain(contained) {
            runtimes.insert(runtime.id.clone(), place.clone());
            for endpoint in &runtime.endpoints {
                endpoints.insert(endpoint.id.clone(), place.clone());
            }
        }
    }
    (endpoints, runtimes)
}

/// Whether the identity `id` of a device holds an address that only its own computer understands.
fn is_near(id: &str) -> bool {
    let device = id
        .strip_prefix("external:")
        .or_else(|| id.strip_prefix("shared:"))
        .and_then(|device| device.split_once(':'));
    match device {
        Some(("ethercat", _)) => true,
        Some((_, address)) => address::on_this_computer(address),
        None => false,
    }
}

fn at(id: &str, computer: &str) -> String {
    format!("{id}@{computer}")
}
