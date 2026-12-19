//! Project ownership for the programs this computer manages (§5.9). Registry entries bind
//! a folder to a runtime. A resource name in an offline or network report cannot bind one.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{CanvasRuntime, CanvasTopologyRequest, RuntimeOrigin, Topology, TopologyInputs};
use crate::canvas::comm;
use crate::texts::graph::RESTART_TO_APPLY;
use crate::topology::{self, ManagedState, Runtime};

/// A saved fleet address may answer after its managed process stopped. Exclude such
/// replies before merging, so neither the other process's connections nor its live
/// forms get attached to the local project. Keep the registry and its offline data.
pub(super) fn owned_reports(request: &CanvasTopologyRequest) -> Cow<'_, CanvasTopologyRequest> {
    let reserved = |target: &CanvasRuntime| {
        let endpoint = target.endpoint.trim();
        !endpoint.is_empty()
            && request.managed.iter().any(|entry| {
                entry.control_endpoint.trim() == endpoint
                    && ManagedState::from_status(Some(&entry.state)) != ManagedState::Running
            })
    };
    let mut filtered = Cow::Borrowed(request);
    if request.primary.as_ref().is_some_and(reserved) {
        let clean = filtered.to_mut();
        clean.primary = None;
        clean.schema.clone_from(&request.offline_schema);
        clean.capabilities = None;
    }
    if request.peers.iter().any(reserved) {
        filtered.to_mut().peers.retain(|peer| !reserved(peer));
    }
    filtered
}

pub(super) fn different_project(request: &CanvasTopologyRequest) -> bool {
    let Some(target) = &request.primary else {
        return false;
    };
    request.project.is_some()
        && request.managed.iter().any(|entry| {
            entry.control_endpoint.trim() == target.endpoint.trim()
                && !target.endpoint.trim().is_empty()
                && entry.project_dir.is_some()
                && entry.project_dir != request.project_dir
        })
}

pub(super) fn overlay(
    topology: &mut Topology,
    request: &CanvasTopologyRequest,
) -> BTreeMap<String, PathBuf> {
    let mut projects = BTreeMap::new();
    let mut routes = Vec::new();
    for host in &mut topology.hosts {
        let all = host
            .runtimes
            .iter_mut()
            .chain(host.containers.iter_mut().flat_map(|c| &mut c.runtimes));
        for runtime in all {
            let Some(owner) = &runtime.managed else {
                continue;
            };
            let mut candidates = request.managed.iter().filter(|entry| {
                entry.name == owner.name
                    && entry.control_endpoint.trim()
                        == owner.control_endpoint.as_deref().unwrap_or_default()
            });
            let Some(entry) = candidates.next() else {
                continue;
            };
            let Some(dir) = entry
                .project_dir
                .as_ref()
                .filter(|dir| !dir.as_os_str().is_empty())
            else {
                continue;
            };
            if candidates.next().is_some() || entry.project.is_none() {
                continue;
            }
            let configured = topology::merge_reports(&TopologyInputs {
                project: entry.project.clone(),
                ..TopologyInputs::default()
            })
            .local;
            let ids = {
                let mut reports = configured.runtimes();
                let Some(report) = reports.next() else {
                    continue;
                };
                if reports.next().is_some() {
                    continue;
                }
                merge_connections(runtime, report)
            };
            routes.push((ids, configured));
            projects.insert(runtime.id.clone(), dir.clone());
        }
    }
    for (ids, configured) in routes {
        merge_routes(topology, ids, configured);
    }
    projects
}

// A live endpoint already has its own routes. Copy only the wires of newly
// projected endpoints, translating each project-local ID to its new owner.
fn merge_routes(topology: &mut Topology, mut ids: BTreeMap<String, String>, configured: Topology) {
    let Topology {
        shared: systems,
        external,
        links,
        ..
    } = configured;
    for mut system in systems {
        if !links
            .iter()
            .any(|link| link.to == system.id && ids.contains_key(&link.from))
        {
            continue;
        }
        system.used_by = system
            .used_by
            .iter()
            .filter_map(|id| ids.get(id).cloned())
            .collect();
        if let Some(shared) = topology
            .shared
            .iter_mut()
            .find(|other| other.address == system.address && other.kind == system.kind)
        {
            ids.insert(system.id, shared.id.clone());
            shared.used_by.extend(system.used_by);
            shared.used_by.sort();
            shared.used_by.dedup();
        } else {
            ids.insert(system.id.clone(), system.id.clone());
            topology.shared.push(system);
        }
    }
    for mut outside in external {
        if !links
            .iter()
            .any(|link| link.to == outside.id && ids.contains_key(&link.from))
        {
            continue;
        }
        if let Some(existing) = topology
            .external
            .iter()
            .find(|other| other.id == outside.id && other.name == outside.name)
        {
            ids.insert(outside.id, existing.id.clone());
        } else {
            let key =
                topology::encode(&[Some("managed-peer"), Some(&outside.id), Some(&outside.name)]);
            ids.insert(outside.id, key.clone());
            outside.id = key;
            if !topology.external.iter().any(|other| other.id == outside.id) {
                topology.external.push(outside);
            }
        }
    }
    for mut link in links {
        if let (Some(from), Some(to)) = (ids.get(&link.from), ids.get(&link.to)) {
            link.from.clone_from(from);
            link.to.clone_from(to);
            link.id = Some(topology::encode(&[
                Some("managed-link"),
                Some(from),
                Some(to),
                link.id.as_deref(),
            ]));
            if !topology.links.iter().any(|other| {
                other.from == link.from && other.to == link.to && other.protocol == link.protocol
            }) {
                topology.links.push(link);
            }
        }
    }
}

fn merge_connections(runtime: &mut Runtime, report: &Runtime) -> BTreeMap<String, String> {
    let mut ids = BTreeMap::from([(report.id.clone(), runtime.id.clone())]);
    for endpoint in &report.endpoints {
        let instance = topology::connection_instance_id(&endpoint.id);
        let id = instance
            .as_deref()
            .and_then(|instance| comm::saved_node(&runtime.id, instance))
            .unwrap_or_else(|| {
                topology::encode(&[
                    Some("managed-connection"),
                    Some(&runtime.id),
                    Some(&endpoint.id),
                ])
            });
        if let Some(live) = runtime.endpoints.iter_mut().find(|live| live.id == id) {
            live.project_params.clone_from(&endpoint.project_params);
        } else {
            let mut configured = endpoint.clone();
            ids.insert(endpoint.id.clone(), id.clone());
            configured.id = id;
            if runtime.origin == RuntimeOrigin::Answered && configured.health == "configured_policy"
            {
                RESTART_TO_APPLY.clone_into(&mut configured.detail);
            }
            runtime.endpoints.push(configured);
        }
    }
    ids
}
