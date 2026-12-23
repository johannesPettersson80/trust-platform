//! Where the computers and their runtimes stand (specification 25 §5.14): in the order in which they
//! were added. Nothing that a runtime does moves one, and neither does the choice of the run target.

use std::collections::BTreeMap;

use super::lifecycle::Owner;
use super::runtimes;
use crate::inputs::Facts;
use crate::topology::{Host, HostOrigin, Runtime, Topology, TopologyInputs};

/// Puts this computer first, then the computers that the user put on the canvas, then the others by
/// their runtimes. On each computer the Simulator comes first, then the runtimes that this computer
/// manages, then the ones that the user added by their address, each in the order of its list. What
/// is only reported comes last, as it was reported. Answers the place of every runtime among all of
/// them, by its identity.
pub(super) fn settle(
    topology: &mut Topology,
    inputs: &TopologyInputs,
    facts: &Facts,
) -> BTreeMap<String, usize> {
    let place = |runtime: &Runtime| place(runtime, inputs, facts);
    for host in &mut topology.hosts {
        host.runtimes.sort_by_cached_key(place);
        for container in &mut host.containers {
            container.runtimes.sort_by_cached_key(place);
        }
    }
    let this_computer = topology.this_computer.clone();
    topology.hosts.sort_by_cached_key(|host: &Host| {
        let here =
            host.origin == HostOrigin::ThisComputer || this_computer.as_ref() == Some(&host.id);
        let kept = host.kept.as_ref().and_then(|own| {
            let mut computers = inputs.computers.iter();
            computers.position(|computer| computer.address == own.address)
        });
        (
            !here,
            kept.unwrap_or(usize::MAX),
            host.all_runtimes().map(place).min(),
        )
    });
    topology
        .runtimes()
        .map(|runtime| (runtime.id.clone(), place(runtime)))
        .collect()
}

/// The place of a runtime among the others.
fn place(runtime: &Runtime, inputs: &TopologyInputs, facts: &Facts) -> usize {
    let managed = &inputs.managed;
    let listed = match runtimes::owner(runtime, facts) {
        Owner::Simulator => return 0,
        Owner::Managed(own) => managed.iter().position(|known| known.name == own.name),
        Owner::Session => {
            let endpoint = runtime.control_endpoint.as_deref().map(str::trim);
            let mut added = facts.added_endpoints.iter();
            added
                .position(|added| Some(added.trim()) == endpoint)
                .map(|index| managed.len() + index)
        }
    };
    listed.map_or(usize::MAX, |index| index + 1)
}
