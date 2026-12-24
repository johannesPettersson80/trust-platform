//! The merge of a round's snapshots (specification 25 §5.6): hosts and runtimes are unioned by
//! identity, the project's configuration is overlaid on its live runtime, and each runtime's
//! connector reports are attached to its endpoints.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use trust_runtime::fleet_topology::FleetLink;
use trust_runtime_client::ControlError;

use super::wire::{self, ConnectorReport};
use super::{
    clients, identity, nearby, pictures, Container, Endpoint, Host, HostOrigin, Runtime,
    RuntimeOrigin, RuntimeReport, Topology, TopologyIssue, IN_USE,
};
use crate::address;
use crate::texts::graph as texts;

/// Protocols of which a runtime has at most one endpoint: a configured endpoint of one of them is
/// the same endpoint as the live one of its runtime.
const SINGLETON_PROTOCOLS: [&str; 10] = [
    "simulated",
    "loopback",
    "opcua",
    "ads_server",
    "web",
    "discovery",
    "mesh",
    "openot",
    "runtime_cloud",
    "realtime_t0",
];

/// Merges snapshots in order. The result uses the highest schema version; a host keeps the facts
/// of the first snapshot that names it; hosts, containers, runtimes and endpoints are unioned by
/// identity; links and external systems are deduplicated by identity, the first kept; a shared
/// system's `used_by` lists are unioned. The configuration of the project's runtime folds into
/// the live runtime that it describes.
pub(super) fn merge_snapshots(snapshots: &[Topology]) -> Topology {
    let mut merged = Topology::default();
    for snapshot in snapshots {
        let snapshot = identity::normalize(snapshot);
        merged.schema_version = merged.schema_version.max(snapshot.schema_version);
        let mut moved = BTreeMap::new();
        for host in snapshot.hosts {
            merge_host(&mut merged.hosts, host, &mut moved);
        }
        for link in &mut merged.links {
            for end in [&mut link.from, &mut link.to] {
                if let Some(id) = moved.get(end) {
                    end.clone_from(id);
                }
            }
        }
        for link in snapshot.links {
            // The files can name the same line by another place of its connection or another name of its
            // runtime.
            let what = |link: &FleetLink| {
                let ends = (link.from.clone(), link.to.clone());
                (ends, link.protocol.clone(), link.role.clone())
            };
            let known = merged
                .links
                .iter()
                .any(|known| known.id == link.id || what(known) == what(&link));
            if !known {
                merged.links.push(link);
            }
        }
        for shared in snapshot.shared {
            match merged.shared.iter_mut().find(|known| known.id == shared.id) {
                Some(known) => {
                    for runtime in shared.used_by {
                        if !known.used_by.contains(&runtime) {
                            known.used_by.push(runtime);
                        }
                    }
                }
                None => merged.shared.push(shared),
            }
        }
        for external in snapshot.external {
            if !merged.external.iter().any(|known| known.id == external.id) {
                merged.external.push(external);
            }
        }
        merged.issues.extend(snapshot.issues);
        merged.heard.extend(snapshot.heard);
    }
    nearby::tell_apart(identity::normalize(&merged))
}

/// Places each runtime of the project's configuration `configured` that describes the runtime that
/// answered `live` where that runtime runs: on its host and, when it runs in one, in its container
/// (specification 25 §5.6). The project's runtime works on a board or another computer exactly as
/// on this one (specification 34), so that the merge folds its configuration into it there as it
/// does here. The configuration's runtimes stand on its host, as `trust-runtime comm topology`
/// reports them. A host of the configuration left with nothing is dropped: its facts are those of
/// the computer that read the configuration, not of the one that runs the runtime.
/// Whether it described the runtime.
pub(super) fn join_live_runtime(configured: &mut Topology, live: &Topology) -> bool {
    let Some((host, container, own)) = live.own_runtime_place() else {
        return false;
    };
    let mut joining = Vec::new();
    for configured_host in &mut configured.hosts {
        let (describing, others): (Vec<Runtime>, Vec<Runtime>) =
            std::mem::take(&mut configured_host.runtimes)
                .into_iter()
                .partition(|runtime| describes(runtime, own));
        configured_host.runtimes = others;
        joining.extend(describing);
    }
    if joining.is_empty() {
        return false;
    }
    configured.hosts.retain(|configured_host| {
        !configured_host.runtimes.is_empty() || !configured_host.containers.is_empty()
    });
    let mut place = Host {
        runtimes: Vec::new(),
        containers: Vec::new(),
        ..host.clone()
    };
    match container {
        None => place.runtimes = joining,
        Some(container) => place.containers.push(Container {
            runtimes: joining,
            ..container.clone()
        }),
    }
    configured.hosts.insert(0, place);
    true
}

/// `live`, the picture of one runtime, with the project's `files` joined to it (specification 25 §5.6).
/// `None` for a runtime that they do not describe. One that is known to have the project, which `brought` the
/// devices with these checksums there, is described by them whatever it calls itself, and also when it gives
/// no name, as a chip and a runtime that never answered do not.
pub(super) fn over_its_files(
    live: &Topology,
    files: &Topology,
    brought: Option<&Vec<String>>,
) -> Option<Topology> {
    let (host, _, own) = live.own_runtime_place()?;
    // One that answers is drawn at its address alone while it gives no picture of itself.
    let without_a_picture =
        host.origin == HostOrigin::Unanswered && own.origin == RuntimeOrigin::Answered;
    let mut files = files.clone();
    if brought.is_some() {
        identity::rename_own_runtime(&mut files, &own.id);
    }
    if !join_live_runtime(&mut files, live) {
        return None;
    }
    let mut joined = merge_snapshots(&[live.clone(), files]);
    if let Some(brought) = brought.filter(|_| without_a_picture) {
        came_along(&mut joined, brought);
    }
    Some(joined)
}

/// Marks the devices of the runtime in `joined` that came with its last `Download`, which `brought` those with
/// these checksums: it runs with them, and does not say so itself (specification 25 §5.6).
fn came_along(joined: &mut Topology, brought: &[String]) {
    let mut brought = brought.to_vec();
    let own = joined.own_runtime_mut().into_iter();
    for device in own.flat_map(|own| own.endpoints.iter_mut()) {
        let checksum = device.checksum();
        let Some(place) = brought.iter().position(|known| *known == checksum) else {
            continue;
        };
        brought.swap_remove(place);
        device.not_there = false;
        if device.health == "configured_policy" {
            IN_USE.clone_into(&mut device.health);
            device.detail.clear();
        }
    }
}

/// The snapshot that a runtime's answers give: its `fleet.topology` report, in which the first
/// runtime is its own, reached through `report.endpoint` and told apart by the report's stable
/// runtime ID or else by that endpoint, with the reports of `connectors.status` attached. Each
/// failed request and each invalid answer is an issue, but not one that the runtime does not know, as
/// a chip and an older truST do not; `None` when there is no topology to show.
pub(super) fn answered_snapshot(
    report: &RuntimeReport,
    origin: RuntimeOrigin,
    project: bool,
    issues: &mut Vec<TopologyIssue>,
) -> Option<Topology> {
    let source = report.source();
    let known = |answer: &&Result<Value, ControlError>| !matches!(answer, Err(error) if error.is_unsupported());
    let decoded = report.topology.as_ref().filter(known);
    let decoded = decoded.map(|answer| match answer {
        Ok(value) => {
            wire::topology(value, RuntimeOrigin::Discovered).map_err(|error| error.to_string())
        }
        Err(error) => Err(error.to_string()),
    });
    if let Some(Err(reason)) = &decoded {
        let text = if project {
            texts::topology_unavailable(reason)
        } else {
            texts::peer_topology_failed(source, reason)
        };
        issues.push(TopologyIssue {
            item: None,
            project,
            text,
        });
    }
    let mut snapshot = decoded.and_then(Result::ok).map(|mut snapshot| {
        pictures::end_the_run(&mut snapshot, report);
        let mut saved = None;
        if let Some(own) = snapshot.own_runtime_mut() {
            own.origin = origin;
            own.control_endpoint = Some(report.endpoint.clone());
            own.instance = Some(
                report
                    .stable_id
                    .clone()
                    .filter(|stable_id| !stable_id.trim().is_empty())
                    .unwrap_or_else(|| report.endpoint.clone()),
            );
            saved = own.take_saved();
        }
        let Some(saved) = saved else {
            return identity::normalize(&snapshot);
        };
        // What its files got since its start joins it as the project's configuration does.
        let mut host = Host::drawn("", "", HostOrigin::Reported);
        host.runtimes.push(saved);
        let mut files = Topology {
            hosts: vec![host],
            ..Topology::default()
        };
        join_live_runtime(&mut files, &snapshot);
        let mut merged = merge_snapshots(&[snapshot, files]);
        if let Some(own) = merged.own_runtime_mut() {
            own.settle_saved();
        }
        merged
    });
    let own = snapshot
        .as_mut()
        .and_then(Topology::own_runtime_mut)
        .map(|own| own.id.clone());
    let connectors = report.connectors.as_ref().filter(known);
    match (connectors, snapshot.as_mut()) {
        (Some(Ok(answer)), Some(snapshot)) => {
            let reports = wire::connector_reports(answer);
            let claims = attach_connectors(snapshot, &reports);
            for (connector, claim) in reports.iter().zip(claims) {
                if let Err(reason) = &connector.status {
                    issues.push(TopologyIssue {
                        item: claim.or_else(|| own.clone()),
                        project,
                        text: texts::connector_status_failed(source, reason),
                    });
                }
            }
        }
        (Some(Err(error)), _) => issues.push(TopologyIssue {
            item: own,
            project,
            text: texts::connector_status_failed(source, &error.to_string()),
        }),
        _ => {}
    }
    snapshot
}

/// Attaches connector reports to the endpoints that they name (specification 25 §5.6): the one with the
/// name of the report, else the one at exactly its address, else, for a report that says neither, the
/// one that is left of its protocol. A report that fits none or more than one is nobody's, so that no
/// connection shows the state of another. A disabled endpoint runs no connection and takes none, and neither
/// does a device whose program has ended (§5.5). An invalid report claims its endpoint but attaches nothing.
/// Returns the endpoint that each report claimed.
fn attach_connectors(snapshot: &mut Topology, reports: &[ConnectorReport]) -> Vec<Option<String>> {
    let mut endpoints: Vec<&mut Endpoint> = snapshot
        .runtimes_mut()
        .flat_map(|runtime| runtime.endpoints.iter_mut())
        .collect();
    let mut claims: Vec<Option<usize>> = vec![None; reports.len()];
    let mut claimed: Vec<bool> = endpoints
        .iter()
        .map(|endpoint| matches!(endpoint.health.as_str(), "disabled" | pictures::STOPPED))
        .collect();
    let rules: [fn(&Endpoint, &ConnectorReport) -> bool; 3] =
        [names_match, targets_match, names_nothing];
    for rule in rules {
        for (report, claim) in reports.iter().zip(&mut claims) {
            if claim.is_some() {
                continue;
            }
            let mut fitting = endpoints
                .iter()
                .enumerate()
                .filter(|(index, _)| !claimed[*index])
                .filter(|(_, endpoint)| endpoint.protocol == report.protocol)
                .filter(|(_, endpoint)| rule(endpoint, report))
                .map(|(index, _)| index);
            if let (Some(index), None) = (fitting.next(), fitting.next()) {
                *claim = Some(index);
                claimed[index] = true;
            }
        }
    }
    for (report, claim) in reports.iter().zip(&claims) {
        if let (Ok(status), Some(index)) = (&report.status, claim) {
            endpoints[*index].connector = Some(status.clone());
        }
    }
    claims
        .iter()
        .map(|claim| claim.map(|index| endpoints[index].id.clone()))
        .collect()
}

fn names_match(endpoint: &Endpoint, report: &ConnectorReport) -> bool {
    report
        .name
        .as_deref()
        .is_some_and(|name| name == endpoint.name.trim())
}

/// Whether the report says neither the connection nor the address that it is about. The one server of a
/// protocol says only where it listens.
fn names_nothing(_: &Endpoint, report: &ConnectorReport) -> bool {
    report.target.is_none() || SINGLETON_PROTOCOLS.contains(&report.protocol.as_str())
}

/// Whether the report's target is the endpoint's address or its `endpoint_url`, `broker`, `host`,
/// `listen` or `interface` parameter, whether or not a scheme stands before either of them.
fn targets_match(endpoint: &Endpoint, report: &ConnectorReport) -> bool {
    let Some(target) = report.target.as_deref() else {
        return false;
    };
    let params = endpoint.params.as_ref();
    let parameters = ["endpoint_url", "broker", "host", "listen", "interface"]
        .into_iter()
        .map(|key| {
            params
                .and_then(|params| params.get(key))
                .and_then(Value::as_str)
        });
    std::iter::once(endpoint.address.as_deref())
        .chain(parameters)
        .flatten()
        .map(address::without_scheme)
        .filter(|candidate| !candidate.is_empty())
        .any(|candidate| candidate.eq_ignore_ascii_case(address::without_scheme(target)))
}

/// The new identities of connections that the files of a project know by another name or place than
/// the program that runs, by their earlier ones.
type Moved = BTreeMap<String, String>;

fn merge_host(hosts: &mut Vec<Host>, host: Host, moved: &mut Moved) {
    let Some(known) = hosts.iter_mut().find(|candidate| candidate.id == host.id) else {
        hosts.push(host);
        return;
    };
    known.silent &= host.silent;
    merge_runtimes(&mut known.runtimes, host.runtimes, moved);
    for container in host.containers {
        let same = known
            .containers
            .iter_mut()
            .find(|candidate| candidate.id == container.id);
        match same {
            Some(same) => merge_runtimes(&mut same.runtimes, container.runtimes, moved),
            None => known.containers.push(container),
        }
    }
}

/// Unions runtimes by identity. The project's configured runtime also folds into the live runtime
/// it describes, so that the live runtime replaces the stopped overlay instead of becoming its
/// twin.
fn merge_runtimes(known: &mut Vec<Runtime>, extra: Vec<Runtime>, moved: &mut Moved) {
    for runtime in extra {
        let found = known
            .iter()
            .position(|candidate| candidate.id == runtime.id)
            .or_else(|| {
                known
                    .iter()
                    .position(|candidate| describes(&runtime, candidate))
            });
        match found {
            Some(index) => merge_endpoints(&mut known[index], runtime, moved),
            None => known.push(runtime),
        }
    }
}

/// Whether the project's configured runtime `configured` describes the live runtime `live`: the
/// runtime that the local simulator reports, whose resource name differs from the configured one,
/// or the project's own runtime answering under the configured runtime ID, on whatever computer it
/// runs ([`join_live_runtime`]).
fn describes(configured: &Runtime, live: &Runtime) -> bool {
    configured.origin == RuntimeOrigin::Configured
        && match live.origin {
            RuntimeOrigin::Simulator => true,
            RuntimeOrigin::Answered
            | RuntimeOrigin::Unreachable
            | RuntimeOrigin::AuthFailed(_)
            | RuntimeOrigin::UnknownCertificate(_) => {
                identity::raw_runtime_id(&live.id) == identity::raw_runtime_id(&configured.id)
            }
            _ => false,
        }
}

/// Unions endpoints by identity, and folds a configured endpoint into the live endpoint it
/// configures, so that no live endpoint appears twice. A configured endpoint that a running
/// runtime does not run yet stays on it and says that a restart applies it; the runtime keeps its
/// live state.
fn merge_endpoints(runtime: &mut Runtime, extra: Runtime, moved: &mut Moved) {
    let from_configuration = matches!(
        extra.origin,
        RuntimeOrigin::Configured | RuntimeOrigin::Managed
    );
    let waiting = from_configuration
        && matches!(
            runtime.origin,
            RuntimeOrigin::Answered | RuntimeOrigin::Simulator
        );
    for problem in extra.problems {
        if !runtime.problems.contains(&problem) {
            runtime.problems.push(problem);
        }
    }
    if from_configuration {
        for (index, place) in moved_servers(&runtime.endpoints, &extra.endpoints) {
            let known = &mut runtime.endpoints[index];
            if let Some(id) = identity::at_place(&known.id, place).filter(|id| *id != known.id) {
                moved.insert(std::mem::replace(&mut known.id, id.clone()), id);
            }
        }
    }
    let mut taken = BTreeSet::new();
    let mut left = Vec::new();
    for endpoint in extra.endpoints {
        let found = runtime
            .endpoints
            .iter()
            .position(|known| known.id == endpoint.id)
            .or_else(|| {
                runtime
                    .endpoints
                    .iter()
                    .position(|known| replaces(known, &endpoint, from_configuration))
            });
        if let Some(index) = found {
            taken.insert(index);
            fill(&mut runtime.endpoints[index], endpoint);
        } else {
            left.push(endpoint);
        }
    }
    let renamed = if from_configuration {
        renamed_connections(&runtime.endpoints, &taken, &left)
    } else {
        BTreeMap::new()
    };
    for (index, mut endpoint) in left.into_iter().enumerate() {
        if let Some(known) = renamed.get(&index) {
            let known = &mut runtime.endpoints[*known];
            if let Some(id) = identity::connection_key(&endpoint.id)
                .and_then(|key| identity::renamed(&known.id, key.split_once(':')?.1))
            {
                moved.insert(std::mem::replace(&mut known.id, id.clone()), id);
            }
            known.name.clone_from(&endpoint.name);
            fill(known, endpoint);
            continue;
        }
        if waiting {
            endpoint.not_there = true;
            if endpoint.health == "configured_policy" {
                texts::RESTART_TO_APPLY.clone_into(&mut endpoint.detail);
            }
        }
        runtime.endpoints.push(endpoint);
    }
}

/// The places that the live servers among `known` have in the project's files, whose connections are
/// `configured`. A client that numbers its servers runs those that it started with, while its file can
/// have got one before them or lost one. A server is the one with its name and its address, then the one
/// with its name, then the one at its address. One that the files do not hold any more gets a place after
/// all of theirs, so that nothing else is taken for it.
fn moved_servers(known: &[Endpoint], configured: &[Endpoint]) -> Vec<(usize, usize)> {
    type Rule = fn(&Endpoint, &Endpoint) -> bool;
    let rules: [Rule; 3] = [
        |live, saved| live.name == saved.name && live.address == saved.address,
        |live, saved| live.name == saved.name,
        |live, saved| live.address == saved.address,
    ];
    let mut places = Vec::new();
    let protocols: BTreeSet<&str> = configured
        .iter()
        .map(|endpoint| endpoint.protocol.as_str())
        .filter(|protocol| clients::is_numbered(protocol))
        .collect();
    for protocol in protocols {
        let mut saved: Vec<(usize, &Endpoint)> = configured
            .iter()
            .filter(|endpoint| endpoint.protocol == protocol && endpoint.address.is_some())
            .filter_map(|endpoint| Some((identity::place(&endpoint.id)?, endpoint)))
            .collect();
        let mut live: Vec<usize> = (0..known.len())
            .filter(|index| known[*index].protocol == protocol && known[*index].address.is_some())
            .collect();
        if saved.is_empty() {
            continue;
        }
        let mut free = saved
            .iter()
            .map(|(place, _)| place + 1)
            .max()
            .unwrap_or_default();
        for rule in rules {
            live.retain(|index| {
                let found = saved
                    .iter()
                    .position(|(_, saved)| rule(&known[*index], saved));
                if let Some(found) = found {
                    places.push((*index, saved.swap_remove(found).0));
                }
                found.is_none()
            });
        }
        for index in live {
            places.push((index, free));
            free += 1;
        }
    }
    places
}

/// Which of the connections `left` of the project's files is which of the live ones `known` under a
/// new name. A client that tells its connections apart by their names runs one under the old name
/// until the runtime loads the files again; it is the one connection to that address that is left on
/// either side.
fn renamed_connections(
    known: &[Endpoint],
    taken: &BTreeSet<usize>,
    left: &[Endpoint],
) -> BTreeMap<usize, usize> {
    let to = |endpoint: &Endpoint| {
        let named = clients::is_named(&endpoint.protocol);
        let address = endpoint.address.clone().filter(|_| named)?;
        Some((endpoint.protocol.clone(), address))
    };
    let mut live: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (index, endpoint) in known.iter().enumerate() {
        if let Some(place) = to(endpoint).filter(|_| !taken.contains(&index)) {
            live.entry(place).or_default().push(index);
        }
    }
    let mut configured: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (index, endpoint) in left.iter().enumerate() {
        if let Some(place) = to(endpoint) {
            configured.entry(place).or_default().push(index);
        }
    }
    configured
        .iter()
        .filter_map(
            |(place, left)| match (left.as_slice(), live.get(place)?.as_slice()) {
                ([left], [known]) => Some((*left, *known)),
                _ => None,
            },
        )
        .collect()
}

/// Whether `other` is the same endpoint as the live endpoint `known` of its runtime: the
/// configured form of a singleton protocol's endpoint, or, from the project's configuration, the
/// same configured connection (`identity::connection_key`), as when the simulator reports the
/// project's runtime under another resource name.
fn replaces(known: &Endpoint, other: &Endpoint, from_configuration: bool) -> bool {
    if known.protocol != other.protocol {
        return false;
    }
    let configured =
        other.source.as_deref() == Some("config") || other.health == "configured_policy";
    (configured && SINGLETON_PROTOCOLS.contains(&known.protocol.as_str()))
        || (from_configuration && same_connection(&known.id, &other.id))
}

fn same_connection(known: &str, other: &str) -> bool {
    identity::connection_key(known)
        .is_some_and(|key| identity::connection_key(other).as_deref() == Some(key.as_str()))
}

/// Completes `known` with what only `other` has: a live endpoint keeps its own parameters, and
/// takes those that the project's files hold for it from its configured endpoint.
fn fill(known: &mut Endpoint, other: Endpoint) {
    if known.params.is_none() {
        known.params = other.params;
    }
    if known.project_params.is_none() {
        known.project_params = other.project_params;
    }
    if known.stored_params.is_none() {
        known.stored_params = other.stored_params;
    }
    known.project_off = known.project_off.or(other.project_off);
    known.stored_off = known.stored_off.or(other.stored_off);
    if known.connector.is_none() {
        known.connector = other.connector;
    }
    if known.children.is_empty() {
        known.children = other.children;
    }
    if known.refusal.is_none() {
        known.refusal = other.refusal;
    }
    known.supports_test |= other.supports_test;
    known.owned |= other.owned;
}
