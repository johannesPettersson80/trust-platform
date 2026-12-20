//! A sibling's discovery record and a directly reached program represent one instance
//! only when the stable ID proves it (specification 25 §5.6).

use std::collections::{BTreeMap, BTreeSet};

use super::{Answer, CanvasTopologyRequest, RuntimeOrigin, Topology};

pub(super) fn reconcile(
    merged: &mut Topology,
    local: &mut Topology,
    request: &CanvasTopologyRequest,
) {
    let mut direct = BTreeMap::new();
    for target in request.primary.iter().chain(&request.peers) {
        if target.status.trim() != "online_reachable" || target.endpoint.trim().is_empty() {
            continue;
        }
        let Some(Answer::Ok(status)) = &target.control_status else {
            continue;
        };
        let Some(stable) = status["runtime_id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let Some(answer) = merged.runtimes().find(|runtime| {
            matches!(
                runtime.origin,
                RuntimeOrigin::Answered | RuntimeOrigin::Simulator
            ) && runtime.control_endpoint.as_deref() == Some(target.endpoint.trim())
        }) else {
            continue;
        };
        direct
            .entry(stable)
            .and_modify(|id| *id = None)
            .or_insert_with(|| Some(answer.id.clone()));
    }
    if !direct.is_empty() {
        reconcile_hosts(merged, &direct);
        reconcile_hosts(local, &direct);
    }
}

pub(super) fn reconcile_hosts(topology: &mut Topology, direct: &BTreeMap<&str, Option<String>>) {
    let mut replacements = BTreeMap::new();
    let mut removed = BTreeSet::new();
    topology.hosts.retain(|host| {
        let Some(stable) = host.id.strip_prefix("host:discovery:") else {
            return true;
        };
        let Some(Some(id)) = direct.get(stable) else {
            return true;
        };
        let [sibling] = host.runtimes.as_slice() else {
            return true;
        };
        if host.source.as_deref() != Some("discovery")
            || sibling.origin != RuntimeOrigin::Discovered
            || !host.containers.is_empty()
        {
            return true;
        }
        replacements.insert(sibling.id.clone(), id.clone());
        removed.extend(sibling.endpoints.iter().map(|endpoint| endpoint.id.clone()));
        false
    });
    topology.external.retain(|system| {
        if system.source.as_deref() == Some("discovery")
            && let Some(stable) = system.id.strip_prefix("external:discovery:")
            && let Some(Some(id)) = direct.get(stable)
        {
            replacements.insert(system.id.clone(), id.clone());
            return false;
        }
        true
    });
    // The local-only report may not contain the direct answer. Keep an observation link
    // only when its new destination is present; never move it to a same-named endpoint.
    let present: BTreeSet<_> = topology
        .runtimes()
        .map(|runtime| runtime.id.clone())
        .collect();
    let resolve = |node: &mut String| {
        if let Some(id) = replacements.get(node) {
            node.clone_from(id);
            present.contains(id)
        } else {
            !removed.contains(node)
        }
    };
    topology
        .links
        .retain_mut(|link| resolve(&mut link.from) && resolve(&mut link.to));
    for system in &mut topology.shared {
        system.used_by.retain_mut(resolve);
    }
}
