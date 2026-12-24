//! What each runtime of one round gives to the canvas (specification 25 §5.6): the picture that it answers with,
//! the one that it gave last, or the target that it is.

use std::collections::BTreeSet;

use trust_runtime_client::TargetProbe;

use super::{clients, merge, synthetic, ManagedRuntime, RuntimeOrigin, RuntimeReport, Topology};
use super::{TopologyInputs, TopologyIssue, IN_USE};
use crate::view::status::RuntimeStatus;

/// The words with which a runtime tells how a device is that its program runs with.
const OF_A_RUN: [&str; 6] = [
    "connected",
    IN_USE,
    "idle",
    "connecting",
    "degraded",
    "error",
];
/// The word of a device whose program does not run.
pub(super) const STOPPED: &str = "stopped";

/// Takes back what the devices of an ended program said (specification 25 §5.5). A runtime keeps the last word
/// of each, although nothing reads or writes them any more. A program in fault keeps them, because they show
/// what stopped it, and a server goes on with its runtime.
pub(super) fn end_the_run(snapshot: &mut Topology, report: &RuntimeReport) {
    let TargetProbe::Reachable(status) = &report.probe else {
        return;
    };
    if RuntimeStatus::read(status).is_started() {
        return;
    }
    let mut ended = BTreeSet::new();
    let own = snapshot.own_runtime_mut();
    for device in own.into_iter().flat_map(|own| &mut own.endpoints) {
        if !clients::is_device(device.protocol.trim()) {
            continue;
        }
        device.still_runs = false;
        if !OF_A_RUN.contains(&device.health.trim()) {
            continue;
        }
        STOPPED.clone_into(&mut device.health);
        device.detail.clear();
        device.live = None;
        for part in &mut device.children {
            STOPPED.clone_into(&mut part.health);
        }
        ended.insert(device.id.clone());
    }
    for link in &mut snapshot.links {
        if ended.contains(&link.from) {
            STOPPED.clone_into(&mut link.status);
        }
    }
}

/// Whether `report` is that of the Simulator or of any other runtime that answers.
pub(super) fn origin(inputs: &TopologyInputs, report: &RuntimeReport) -> RuntimeOrigin {
    if inputs.simulator.endpoint.as_deref() == Some(report.endpoint.as_str()) {
        RuntimeOrigin::Simulator
    } else {
        RuntimeOrigin::Answered
    }
}

/// Whether the runtime of `report` is drawn from its own project while it does not answer, as one that this
/// computer manages is. The user's run target can be the same runtime, and its last picture would stand beside
/// that.
fn drawn_from_its_project(inputs: &TopologyInputs, report: &RuntimeReport) -> bool {
    let endpoint = Some(report.endpoint.trim());
    inputs.managed.iter().any(|local| {
        local.project.is_some() && local.control_endpoint.as_deref().map(str::trim) == endpoint
    })
}

/// The picture of the project's own runtime target; none where the project's files stand for it. What it
/// could not say goes into `issues`.
pub(super) fn of_the_primary(
    inputs: &TopologyInputs,
    primary: &RuntimeReport,
    issues: &mut Vec<TopologyIssue>,
) -> Option<Topology> {
    let from_its_project = drawn_from_its_project(inputs, primary);
    if matches!(primary.probe, TargetProbe::Reachable(_)) {
        // What is wrong with a runtime of this computer is said among the others, by its name.
        let mut said_there = Vec::new();
        let issues = if from_its_project {
            &mut said_there
        } else {
            issues
        };
        let picture = merge::answered_snapshot(primary, origin(inputs, primary), true, issues);
        // On this computer the project's files stand for one that gives none.
        let elsewhere = inputs.primary_elsewhere;
        return picture.or_else(|| elsewhere.then(|| synthetic::answered_peer(primary))?);
    }
    (!from_its_project).then(|| synthetic::unanswered_peer(primary))?
}

/// The picture of another configured runtime; none for one that is drawn from its own project. What it could
/// not say goes into `issues`.
pub(super) fn of_a_peer(
    inputs: &TopologyInputs,
    peer: &RuntimeReport,
    issues: &mut Vec<TopologyIssue>,
) -> Option<Topology> {
    if matches!(peer.probe, TargetProbe::Reachable(_)) {
        let picture = merge::answered_snapshot(peer, origin(inputs, peer), false, issues);
        let managed =
            |local: &ManagedRuntime| local.control_endpoint.as_deref() == Some(&peer.endpoint);
        return picture.or_else(|| {
            (!inputs.managed.iter().any(managed)).then(|| synthetic::answered_peer(peer))?
        });
    }
    (!drawn_from_its_project(inputs, peer)).then(|| synthetic::unanswered_peer(peer))?
}
