//! `trust-lsp.devicesTopology` (specification 25 §5.5 and §5.6): the canvas sends what the runtime
//! that serves its live data, the open project's configuration and every other configured runtime
//! answered, and gets back the merged topology and the fleet view it draws, with what the merged
//! topology says about the ADS devices that its last search found and the add picker's groups of
//! its catalog. Nothing here reads a file, a socket or a clock.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use trust_runtime_client::{ControlError, TargetProbe};

use super::add::{self, CanvasAddGroup};
use super::add_eligibility::{self, AddOptions};
use super::ads_tags::{self, PortSelection};
use super::catalog;
use super::computer_hosts;
use super::fleet::{self, CanvasFleet};
use super::form_scope::FormScope;
use super::local::{
    self, CanvasFailure, CanvasManaged, CanvasSession, CanvasSetup, CanvasSimulator,
};
use super::views;
use super::wire;
use super::CANVAS_SCHEMA_VERSION;
use crate::gather::Reach;
use crate::inputs::{Facts, ProjectTarget, TOOL_VERSION};
use crate::request::RunMode;
use crate::topology::{
    self, MergedReports, RuntimeOrigin, RuntimeReport, Topology, TopologyInputs, TopologyIssue,
};
use crate::view::status::RuntimeStatus;

pub(super) mod controller;
mod inventory;
mod managed;
mod siblings;
mod status_only;

/// What the canvas gathered this round.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CanvasTopologyRequest {
    /// The folder whose files the extension gathered, for the form's Save (§5.9).
    pub project_dir: Option<PathBuf>,
    /// The open project's simulation service returned a plant topology this round.
    pub plant_available: bool,
    /// The control endpoint whose cached plant status the presentation holds, or `None` for a
    /// stopped project (specification 25 §5.9 and specification 47 §20.6).
    pub plant_status_endpoint: Option<String>,
    /// The open project's configured topology (`trust-runtime comm topology`), when it read one.
    pub project: Option<Value>,
    /// The runtime that serves the canvas's live data: the runtime target, or the extension's own
    /// simulator while the target does not answer. A target that does not answer comes with its
    /// probe alone.
    pub primary: Option<CanvasRuntime>,
    /// Every other configured runtime (`trust.runtime.fleetEndpoints`), in its configured order.
    pub peers: Vec<CanvasRuntime>,
    /// Independently saved computers. Rust validates their SSH destinations even on workspace reload.
    pub computers: Vec<Value>,
    /// Current discovery JSON lines. Announcements are observations, never control targets.
    pub runtime_inventory: Vec<String>,
    /// The control endpoint of the extension's own simulator while it serves the live data. Its
    /// report is the simulator's own, whose node names no control endpoint (specification 25 §5.1).
    pub simulator_endpoint: Option<String>,
    /// Whether the project runs in the simulator (`trust.runtime.mode`): the project's configured
    /// runtime is then named `Simulator` (specification 25 §5.6).
    pub run_mode: RunMode,
    /// The canvas's search: the connections it does not match are dimmed (specification 25 §5.5).
    pub search_query: String,
    /// What the canvas's last search found (`comm.discover` candidates with their `id`,
    /// `protocol`, `params` and `originRuntimeId`), so that the answer says which ADS devices the
    /// project already uses and which results can no longer be added.
    pub discovered: Vec<Value>,
    /// The local simulator, as the extension's lifecycle reports it.
    pub simulator: CanvasSimulator,
    /// The last failure of a start or a Connect.
    pub failure: Option<CanvasFailure>,
    /// The `comm.schema` answer of the runtime that serves the live data: the connections the
    /// drawn simulator holds, and the protocols that offer discovery.
    pub schema: Option<Value>,
    /// The tool's offline schema for local projects which have no running controller.
    pub offline_schema: Option<Value>,
    /// The `comm.capabilities` answer of that runtime: the health of each protocol.
    pub capabilities: Option<Value>,
    /// The runtimes this computer manages, with their state.
    pub managed: Vec<CanvasManaged>,
    /// The extension's session.
    pub session: CanvasSession,
    /// The canvas's add flow.
    pub setup: CanvasSetup,
    /// The sidebar controller's current Rust-generated bar and expected identity, when the host has
    /// one (specification 25 §5.1, §5.12 and §6.1). It contains no credential.
    pub controller: Option<controller::CanvasController>,
    /// The extension's clock when it sent the round, in milliseconds since the Unix epoch: when a
    /// system's far end was last seen is worded against it (specification 25 §5.13).
    pub now_ms: u64,
}

/// What one runtime target answered.
#[derive(Debug, Clone, Deserialize)]
pub struct CanvasRuntime {
    /// The control endpoint the target is reached through.
    pub endpoint: String,
    /// This controller's own communication schema, when it answered.
    #[serde(default)]
    pub schema: Option<Value>,
    /// The target's label; empty when it has none.
    #[serde(default)]
    pub label: String,
    /// The target's probe result as `trust-lsp.runTargets` reports it: `online_reachable`,
    /// `auth_failed`, `missing_endpoint` or `online_unreachable` (specification 25, 5.1).
    pub status: String,
    /// Why the runtime refused the token, as `runTargets` reports it: `missing` or `rejected`.
    #[serde(default)]
    pub auth_failure_kind: Option<String>,
    /// The `fleet.topology` answer; absent when it was not requested.
    #[serde(default)]
    pub topology: Option<Answer>,
    /// The `connectors.status` answer; absent when it was not requested.
    #[serde(default)]
    pub connectors: Option<Answer>,
    /// The `status` answer; absent when it was not requested. Its program state is the lifecycle
    /// evidence that the runtime's card is worded by (specification 25 §5.5 and §5.15).
    #[serde(default)]
    pub control_status: Option<Answer>,
}

/// One request's answer: its result, or why it failed.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The request's result.
    Ok(Value),
    /// Why the request failed.
    Error(String),
}

/// The merged topology and the fleet view the canvas draws.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CanvasTopology {
    /// [`CANVAS_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// The one unambiguous project runtime the toolbar may offer (§5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_runtime_id: Option<String>,
    /// Kept by the extension host, not sent to the webview. No credentials.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_scope: Option<FormScope>,
    /// One destination per editable runtime. Kept only in the extension host.
    pub form_scopes: BTreeMap<String, FormScope>,
    /// Explanations for runtime cards without an Edit menu.
    pub edit_unavailable: BTreeMap<String, String>,
    /// The project's own runtime merged with its configuration, in the `fleet.topology` shape with
    /// owner-scoped identities; `None` when neither gives a host.
    pub local: Option<Value>,
    /// The fleet view of `local` merged with every other configured runtime; `None` when no host
    /// is shown.
    pub fleet: Option<CanvasFleet>,
    /// The banner text of the reports that cannot be read (specification 25 §5.10): the project's
    /// own first, then those of the other runtimes after `Peer topology degraded:`.
    pub topology_error: Option<String>,
    /// Each ADS device of `discovered`: whether a configured connection already serves it, and
    /// the tags already imported from it per ADS port.
    pub discovered: Vec<DiscoveredAds>,
    /// Scan choices per origin. The selected Run target never supplies another runtime's rows.
    pub discovery_protocols: BTreeMap<String, Vec<String>>,
    /// The add picker's groups for the request's catalog (specification 25 §5.9); `None` while the
    /// canvas holds no catalog.
    pub add_groups: Option<Vec<CanvasAddGroup>>,
    /// Additions by eligible runtime ID. A runtime without options has no entry (§5.14).
    pub add_options: BTreeMap<String, AddOptions>,
    /// Workspace owner for saved plants and their live status (§5.9), independent of Run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plant_runtime_id: Option<String>,
    /// Whether the presentation's cached plant status is the workspace owner's current runtime at
    /// its exact endpoint, or from the stopped project when the owner is stopped (§5.9).
    pub plant_status_current: bool,
}

/// What the merged topology says about one result of the last search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscoveredAds {
    /// The search result's ID.
    pub id: String,
    /// Whether a configured ADS connection serves the device: its AMS Net ID and host do not
    /// contradict the device's, and it shares one of them. Always false for another protocol.
    pub on_canvas: bool,
    /// The tags already imported from an ADS device, per ADS port, each port and its paths
    /// sorted.
    pub imported_ads_symbols: Vec<PortSelection>,
    /// Why the result cannot be added now (specification 25 §2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<&'static str>,
    /// The runtime a device found by the search is added to: the runtime that found it while it is
    /// drawn, else the toolbar's destination. No destination when the origin is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_runtime_id: Option<String>,
    /// A runtime the search found, as the host the canvas adds for it (specification 25 §5.2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<FoundHost>,
}

/// The host the canvas adds for a runtime a search found: its control endpoint, and its label, the
/// result's own label, else its name, else none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundHost {
    /// The control endpoint the runtime announced.
    pub endpoint: String,
    /// The label the host gets; empty when the result has none.
    pub label: String,
}

// A managed target is its own project, including when a stopped process
// cannot answer. An answering target may also run a different resource.
fn separate_project(request: &CanvasTopologyRequest, merged: &Topology) -> bool {
    request.primary.as_ref().is_some_and(|target| {
        merged.runtimes().any(|runtime| {
            (runtime.origin == RuntimeOrigin::Answered || runtime.managed.is_some())
                && runtime.control_endpoint.as_ref() == Some(&target.endpoint)
        })
    })
}

fn gather(
    request: &CanvasTopologyRequest,
    controller: Option<&controller::CanvasController>,
) -> TopologyInputs {
    let simulator = local::simulator(
        &request.simulator,
        request.failure.as_ref(),
        request.schema.as_ref(),
        request.capabilities.as_ref(),
        request
            .simulator_endpoint
            .as_deref()
            .map(str::trim)
            .filter(|endpoint| !endpoint.is_empty())
            .map(str::to_owned),
        request.run_mode,
    );
    let mut session = request.session.session();
    if let Some(controller) = controller.filter(|controller| controller.expected.connected) {
        session.attached_endpoint = Some(controller.endpoint.trim().to_owned());
    }
    let mut inputs = TopologyInputs {
        project: request.project.clone(),
        primary: request.primary.as_ref().map(report),
        peers: request.peers.iter().map(report).collect(),
        simulator,
        managed: request.managed.iter().map(CanvasManaged::runtime).collect(),
        session,
        ..TopologyInputs::default()
    };
    keep_failed_target(&mut inputs, request.run_mode);
    // A managed controller can run a resource with the same name as the open project.
    // Keep the latter a separate configuration instead of joining by resource name.
    if managed::different_project(request)
        && let Some(primary) = inputs.primary.take()
        && !inputs
            .peers
            .iter()
            .any(|peer| peer.endpoint == primary.endpoint)
    {
        inputs.peers.insert(0, primary);
    }
    inputs
}

/// Merges one round of the canvas's answers (specification 25 §5.6) and projects the fleet view.
#[must_use]
pub fn topology(request: &CanvasTopologyRequest) -> CanvasTopology {
    let owned = managed::owned_reports(request);
    let request = &*owned;
    let controller = controller::resolve(request);
    let inputs = gather(request, controller);
    let MergedReports {
        mut local,
        topology: mut merged,
        nothing_local,
    } = topology::merge_reports(&inputs);
    siblings::reconcile(&mut merged, &mut local, request);
    topology::complete(&mut merged, nothing_local, &inputs);
    let managed_projects = managed::overlay(&mut merged, request);
    hide_simulator_endpoint(&mut local);
    hide_simulator_endpoint(&mut merged);
    local::show_connect_failure(&mut merged, request.failure.as_ref());
    if nothing_local {
        local::add_setup_devices(
            &mut merged,
            &request.setup,
            request.schema.as_ref(),
            &inputs.simulator,
        );
    }
    let topology_error = banner(&merged.issues);
    let catalog = catalog::of(request.schema.as_ref());
    // The facts the panel words a runtime's card by (specification 25 §5.15): the run mode, the
    // simulator's lifecycle and failed start as the panel reads them, its speed words, the project's
    // run target with its probe, and each runtime's `status` answer by its endpoint, which alone
    // proves what its program does (§5.5).
    let facts = Facts {
        mode: request.run_mode,
        simulator: inputs.simulator.state,
        simulator_failed: inputs.simulator.failure.is_some(),
        simulator_failure: inputs.simulator.failure.clone(),
        simulator_speed_text: request.simulator.speed_text.trim().to_owned(),
        separate_project: request.run_mode == RunMode::Online && separate_project(request, &merged),
        project_target: project_target(request),
        statuses: statuses(request),
        simulator_endpoint: inputs.simulator.endpoint.clone(),
        tool_version: TOOL_VERSION,
    };
    let computers = computer_hosts::place(&mut merged, &request.computers, &facts);
    let advertised = inventory::include(&mut merged, request, &computers);
    let mut editors = add_eligibility::Editors::of(&merged, &facts, request, &managed_projects);
    let mut fleet = fleet::project(
        &merged,
        &facts,
        request.now_ms,
        &request.search_query,
        request.failure.as_ref(),
        &editors.catalogs,
        controller,
    );
    computer_hosts::describe(&mut fleet.hosts, &merged, &computers);
    inventory::describe(&mut fleet.hosts, &advertised);
    let mut faults = local::faults(&merged, request.failure.as_ref(), &request.setup);
    faults.append(&mut fleet.faults);
    fleet.faults = faults;
    fleet.banner = local::banner(nothing_local, &inputs.simulator, topology_error.as_deref());
    fleet.summary = local::summary(&fleet, nothing_local, &inputs.simulator);
    let runtime_ids: Vec<&str> = merged
        .runtimes()
        .map(|runtime| runtime.id.as_str())
        .collect();
    let add_groups = add::groups(catalog.as_ref());
    let add_options = editors.options(&fleet, request.plant_available);
    let plant_status_current = editors.plant_status_current(request);
    let plant_runtime_id = editors.workspace;
    let default_runtime_id = editors.primary;
    let form_scope = default_runtime_id
        .as_ref()
        .and_then(|id| editors.scopes.get(id))
        .cloned();
    let discovery_protocols = protocols_by_origin(&editors.schemas, request);
    let discovered = request
        .discovered
        .iter()
        .filter_map(|candidate| {
            discovered(
                candidate,
                &merged,
                &runtime_ids,
                &discovery_protocols,
                &add_options,
                default_runtime_id.as_deref(),
            )
        })
        .collect();
    CanvasTopology {
        schema_version: CANVAS_SCHEMA_VERSION,
        default_runtime_id,
        form_scope,
        form_scopes: editors.scopes,
        edit_unavailable: editors.unavailable,
        local: (!local.hosts.is_empty()).then(|| wire::topology_json(&local)),
        fleet: (!fleet.hosts.is_empty()).then_some(fleet),
        topology_error,
        discovered,
        discovery_protocols,
        add_groups,
        add_options,
        plant_runtime_id,
        plant_status_current,
    }
}

fn keep_failed_target(inputs: &mut TopologyInputs, mode: RunMode) {
    // Without a configured project, the selected unreachable controller has no node of
    // its own. Use the same fallback and label as any other explicitly probed target.
    if let Some(target) = &inputs.primary
        && mode == RunMode::Online
        && inputs.project.is_none()
        && matches!(
            target.probe,
            TargetProbe::Unreachable | TargetProbe::AuthFailed(_)
        )
        && !target.endpoint.is_empty()
        && !target.endpoint.starts_with("unix://")
        && inputs.simulator.endpoint.as_ref() != Some(&target.endpoint)
        && !inputs
            .managed
            .iter()
            .any(|local| local.control_endpoint.as_ref() == Some(&target.endpoint))
        && !inputs
            .peers
            .iter()
            .any(|peer| peer.endpoint == target.endpoint)
    {
        inputs.peers.push(target.clone());
    }
}

/// In online mode, the project's run target and its probe, as the panel reads them (specification
/// 25 §5.1): the runtime that serves the live data unless it is the extension's own simulator, also
/// when nothing answered there, so that the project's configured runtime reads `Unknown` while its
/// target does not answer and `Authentication failed` after a refused token, never `Stopped` (§5.5).
fn project_target(request: &CanvasTopologyRequest) -> Option<ProjectTarget> {
    let primary = request.primary.as_ref()?;
    let endpoint = primary.endpoint.trim();
    let simulator = request.simulator_endpoint.as_deref().map(str::trim);
    if request.run_mode != RunMode::Online || simulator == Some(endpoint) {
        return None;
    }
    Some(ProjectTarget {
        endpoint: endpoint.to_owned(),
        reach: Reach::Probe(TargetProbe::from_run_target(
            primary.status.trim(),
            primary.auth_failure_kind.as_deref().map(str::trim),
        )),
    })
}

/// Each runtime's `status` answer by the endpoint that the panel's rules look it up by: only that
/// answer says what a runtime's program does (specification 25 §5.5).
fn statuses(request: &CanvasTopologyRequest) -> BTreeMap<String, RuntimeStatus> {
    request
        .primary
        .iter()
        .chain(&request.peers)
        .filter_map(|runtime| match &runtime.control_status {
            Some(Answer::Ok(status)) => Some((
                runtime.endpoint.trim().to_owned(),
                RuntimeStatus::read(status),
            )),
            _ => None,
        })
        .collect()
}

/// Scan from B uses B's catalog even while Run targets A (specification 25 §2).
fn protocols_by_origin(
    schemas: &BTreeMap<String, &Value>,
    request: &CanvasTopologyRequest,
) -> BTreeMap<String, Vec<String>> {
    let mut discovery_protocols: BTreeMap<_, _> = schemas
        .iter()
        .map(|(id, schema)| (id.clone(), discovering_protocols(Some(schema))))
        .collect();
    discovery_protocols.insert(
        "this_host".to_owned(),
        discovering_protocols(request.offline_schema.as_ref().or(request.schema.as_ref())),
    );
    discovery_protocols
}

/// The protocols that the catalog says offer discovery (`actions` holds `discover`).
fn discovering_protocols(schema: Option<&Value>) -> Vec<String> {
    schema
        .and_then(|schema| schema.get("protocols"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|protocol| {
            protocol
                .get("actions")
                .and_then(Value::as_array)
                .is_some_and(|actions| actions.iter().any(|action| action == "discover"))
        })
        .filter_map(|protocol| {
            protocol
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

/// Only the scan owner's connections supply selected tags. A peer can use the same PLC.
fn configured_connections(topology: &Topology, owner: Option<&str>) -> Value {
    Value::Array(
        topology
            .runtimes()
            .filter(|runtime| owner.is_none_or(|id| runtime.id == id))
            .flat_map(|runtime| &runtime.endpoints)
            .filter_map(|endpoint| endpoint.params.as_ref())
            .filter_map(|params| params.get("connections").and_then(Value::as_array))
            .flatten()
            .cloned()
            .collect(),
    )
}

/// What the canvas says about the result `candidate` of the last search: for an ADS device,
/// whether `configured` serves it and the tags imported from it; for every result, why it cannot
/// be added now, when the runtime that found it (`originRuntimeId`) is not among `runtimes` or its
/// protocol is not among `discovering`. `None` for a result without an ID.
fn discovered(
    candidate: &Value,
    topology: &Topology,
    runtimes: &[&str],
    discovering: &BTreeMap<String, Vec<String>>,
    options: &BTreeMap<String, AddOptions>,
    default_runtime_id: Option<&str>,
) -> Option<DiscoveredAds> {
    let id = candidate.get("id").and_then(Value::as_str)?.to_owned();
    let protocol = candidate
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let origin = candidate
        .get("originRuntimeId")
        .and_then(Value::as_str)
        .filter(|origin| !origin.is_empty());
    let origin_drawn = origin.is_none_or(|id| runtimes.contains(&id));
    let supported = discovering
        .get(origin.unwrap_or("this_host"))
        .is_some_and(|protocols| protocols.iter().any(|known| known == protocol));
    let draft_runtime_id = match origin {
        Some(id) => origin_drawn.then(|| id.to_owned()),
        None => default_runtime_id.map(str::to_owned),
    };
    let disabled_reason = views::disabled_reason(origin_drawn, supported).or_else(|| {
        let can_save = draft_runtime_id
            .as_ref()
            .and_then(|id| options.get(id))
            .is_some_and(|owner| owner.access.can_save);
        add_eligibility::missing_import_project(protocol, can_save)
    });
    let host = found_host(candidate);
    if protocol != "ads" {
        return Some(DiscoveredAds {
            id,
            on_canvas: false,
            imported_ads_symbols: Vec::new(),
            disabled_reason,
            draft_runtime_id,
            host,
        });
    }
    let configured = configured_connections(topology, origin.or(default_runtime_id));
    let device = candidate
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    Some(DiscoveredAds {
        id,
        on_canvas: !ads_tags::device_connections(&configured, &device).is_empty(),
        imported_ads_symbols: ads_tags::imported_selections(&configured, &device),
        disabled_reason,
        draft_runtime_id,
        host,
    })
}

/// The host for a result that announced a control endpoint (`params.control_endpoint`).
fn found_host(candidate: &Value) -> Option<FoundHost> {
    let params = candidate.get("params");
    let text = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let endpoint = text(params.and_then(|params| params.get("control_endpoint")))?;
    let label = text(candidate.get("label"))
        .or_else(|| text(params.and_then(|params| params.get("name"))))
        .unwrap_or_default();
    Some(FoundHost { endpoint, label })
}

/// The merge's report of one target. A failed request reads as the reason it gave.
fn report(runtime: &CanvasRuntime) -> RuntimeReport {
    let mut report = RuntimeReport {
        endpoint: runtime.endpoint.trim().to_owned(),
        label: runtime.label.trim().to_owned(),
        probe: TargetProbe::from_run_target(
            runtime.status.trim(),
            runtime.auth_failure_kind.as_deref().map(str::trim),
        ),
        topology: runtime.topology.as_ref().map(answer),
        connectors: runtime.connectors.as_ref().map(answer),
        stable_id: None,
    };
    status_only::include(runtime, &mut report);
    report
}

fn answer(answer: &Answer) -> Result<Value, ControlError> {
    match answer {
        Answer::Ok(value) => Ok(value.clone()),
        Answer::Error(reason) => Err(ControlError::transport(reason.clone())),
    }
}

/// The extension's own simulator is started and stopped by the extension, never connected to: its
/// node names no control endpoint, so that it keeps the simulator's Start and Stop (specification
/// 25 §5.1).
fn hide_simulator_endpoint(topology: &mut Topology) {
    for host in &mut topology.hosts {
        let runtimes = host.runtimes.iter_mut().chain(
            host.containers
                .iter_mut()
                .flat_map(|container| container.runtimes.iter_mut()),
        );
        for runtime in runtimes.filter(|runtime| runtime.origin == RuntimeOrigin::Simulator) {
            runtime.control_endpoint = None;
        }
    }
}

/// The banner text of this round's issues (specification 25 §5.10): the project's own, then the
/// other runtimes' after `Peer topology degraded:`, joined with `; `.
fn banner(issues: &[TopologyIssue]) -> Option<String> {
    let texts = |project: bool| -> Vec<&str> {
        issues
            .iter()
            .filter(|issue| issue.project == project)
            .map(|issue| issue.text.as_str())
            .collect()
    };
    let mut parts: Vec<String> = texts(true).into_iter().map(str::to_owned).collect();
    let peers = texts(false);
    if !peers.is_empty() {
        parts.push(format!("Peer topology degraded: {}", peers.join("; ")));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}
