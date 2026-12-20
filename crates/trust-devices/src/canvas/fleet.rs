//! The fleet view that the canvas draws from a merged topology (specification 25 §5.5): each
//! computer headed `This computer`, `Computer <IP>`, `Computer <host name>` or the configured label
//! of a target that did not answer, with its reachability as its health; each runtime with its
//! product name and its health rolled up from its own and its connections' health words; each
//! connection with its product name, whether the search dims it, the target its browse pane
//! opens and the summary of its settings; the faults; and the summary. The health rules,
//! headings, names and settings summaries are the panel engine's own (`view::health`,
//! `view::computers`, `view::runtimes` and `view::connections`).

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value};
use trust_runtime::fleet_topology::{same_params, FleetEndpointChild};

use super::ads::DEFAULT_ADS_PORT;
use super::ads_tags;
use super::computer_hosts::ControlRoute;
use super::controls::{runtime_controls, NodeFacts, NodeOwner, RuntimeNodeControl};
use super::local::{CanvasBanner, CanvasFailure};
use super::topology::controller::{project_node, transition, CanvasController};
use super::views::{self, AdsClientSummaryView};
use super::wire;
use super::words::{self, external_view, rows_of};
use crate::inputs::Facts;
use crate::panes::forms::Catalog;
use crate::texts::connections as connection_texts;
use crate::texts::forms as form_texts;
use crate::texts::graph as texts;
use crate::topology::{Container, Endpoint, Host, ManagedState, Runtime, RuntimeOrigin, Topology};
use crate::view::devices;
use crate::view::health::{self, Health};
use crate::view::lifecycle::Owner;
use crate::view::types::{ArrowAt, Computer, Look, MeshBus, Pill, Row, RuntimeIcon, Tone};
use crate::view::{computers, connections, runtimes};

/// The fleet view: the computers with their containers, runtimes and connections, the links, the
/// shared and external systems, the faults and the summary.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasFleet {
    /// The computers, the project's own first.
    pub hosts: Vec<FleetHostView>,
    /// The links between connections, runtimes, shared and external systems.
    pub links: Vec<FleetLinkView>,
    /// The panel's mesh projection, including the evidence for every drop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh_bus: Option<MeshBus>,
    /// The shared systems, then the external systems, as the nodes the canvas draws for them.
    pub external: Vec<ExternalView>,
    /// How many external systems the topology has.
    pub external_count: usize,
    /// How many shared systems the topology has.
    pub shared_count: usize,
    /// `<n> hosts · <n> runtimes · <n> endpoints`.
    pub summary: String,
    /// The connections that report an error or are degraded, and the issues that belong to an item.
    pub faults: Vec<FleetFault>,
    /// The banner: a hint or a failure, with its actions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner: Option<CanvasBanner>,
    /// The connection that the add flow places before Apply, worded as a draft (§5.13).
    pub add_draft: words::AddDraftView,
}

/// A computer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FleetHostView {
    /// The saved computer to install on, resolved again at the time of the request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer_id: Option<String>,
    /// Its SSH address, with the port when it differs from 22.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer_address: Option<String>,
    /// Local runtime creation belongs only on this computer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub local_setup: bool,
    /// The editor's control path from this computer, separate from program traffic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_route: Option<ControlRoute>,
    /// The host's identity.
    pub id: String,
    /// Its heading.
    pub hostname: String,
    /// Its supporting detail: the host name with its operating system and architecture.
    pub label: String,
    /// The board, operating system and architecture, or the chip model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// Its reachability: `connected` or `runtime_unreachable`.
    pub health: String,
    /// How many runtimes it has, in containers or not.
    pub runtime_count: usize,
    /// How many connections its runtimes have.
    pub endpoint_count: usize,
    /// The containers that run a runtime.
    pub containers: Vec<FleetContainerView>,
    /// The runtimes outside a container.
    pub runtimes: Vec<FleetRuntimeView>,
    /// Its reachability as the panel's computer card words it: what its node's band shows.
    pub reachability_word: String,
    /// The tone of that word, as the panel's card draws it.
    pub reachability_tone: Tone,
    /// How its frame is drawn, as the panel's card draws it.
    pub look: Look,
    /// What its inspector calls it, as the panel's does: `Computer` or `Chip`.
    pub kind_label: String,
    /// The rows of its inspector, as the panel's computer inspector shows them (specification 25
    /// §5.15): its address, state, runtimes and connections, and the facts it reports.
    pub summary: Vec<Row>,
    /// The facts its hover card shows, as the panel's hover card of the computer shows them.
    pub hover: Vec<Row>,
}

/// A container that runs a runtime.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FleetContainerView {
    /// The container's identity.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The image it runs.
    pub image: String,
    /// Its state.
    pub status: String,
    /// Its runtimes.
    pub runtimes: Vec<FleetRuntimeView>,
    /// What its inspector calls it, as the panel's does: `Container`.
    pub kind_label: String,
    /// The rows of its inspector, as the panel's container inspector shows them (specification
    /// 25 §5.12): its image, state, restart policy, limits, mounts and runtimes, each when known.
    pub summary: Vec<Row>,
    /// The facts its hover card shows: its image and state.
    pub hover: Vec<Row>,
}

/// A runtime.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FleetRuntimeView {
    /// The runtime's identity.
    pub id: String,
    /// Its product name: `Simulator` for the simulator, else its own name, else `Runtime`.
    pub name: String,
    /// The kind of runtime that this card represents.
    pub icon: RuntimeIcon,
    /// The runtime card can say that it has no devices yet (§5.12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty_hint: Option<String>,
    /// The measured cycle time of the running program, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<String>,
    /// Its mode.
    pub mode: String,
    /// Its health, rolled up from its own and its connections' health words.
    pub health: String,
    /// The sentence that explains its own health.
    pub detail: String,
    /// How many connections it has.
    pub endpoint_count: usize,
    /// The control endpoint it is reached through; none for the extension's own simulator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_endpoint: Option<String>,
    /// The panel's address for this runtime. A local socket path is never shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_address: Option<String>,
    /// Its connections.
    pub endpoints: Vec<FleetEndpointView>,
    /// Whether this computer manages it (`fleet.toml`): its node offers Start, Stop and Logs.
    pub managed: bool,
    /// The managed runtime's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub managed_name: Option<String>,
    /// The managed runtime's lifecycle: `running`, `stopped`, `starting`, `stopping` or
    /// `unavailable`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lifecycle_state: Option<&'static str>,
    /// Whether the extension holds a session to it.
    pub attached: bool,
    /// Whether it is the selected run target.
    pub run_target: bool,
    /// `Identify`: whether it can be asked now, and why not.
    pub identify: CanvasActionState,
    /// The controls its node offers, the primary one first (specification 25 §5.5).
    pub controls: Vec<RuntimeNodeControl>,
    /// Whether a search can start from it, and why not (specification 25 §2).
    pub discovery: DiscoveryOrigin,
    /// Its state, worded as the panel's card words it (specification 25 §5.2): the word of its
    /// node's band.
    pub state_word: String,
    /// Its state's pill as the panel's card draws it: the word, its tone (only a running
    /// runtime's is `ok`, drawn green) and whether its dot pulses (only while it runs, §5.12).
    pub state_pill: Pill,
    /// How its card is drawn: dashed while its state is not proven (§5.12).
    pub look: Look,
    /// The rows of its inspector, as the panel's inspector shows them (specification 25 §5.15):
    /// State, Run target, Mode (the simulator's with its speed words while it runs,
    /// specification 35 B9.2), Address, Connections and Container, each when it applies.
    pub summary: Vec<Row>,
    /// The facts its hover card shows, as the panel's hover card of the runtime shows them.
    pub hover: Vec<Row>,
}

/// Whether a search can start from a runtime: from one the extension is attached to or that runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscoveryOrigin {
    /// Whether it can.
    pub ready: bool,
    /// Why it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Whether an action can run now, and why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CanvasActionState {
    /// Whether it can run.
    pub enabled: bool,
    /// Why it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

/// A connection or service of a runtime.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the contract's JSON"
)]
pub struct FleetEndpointView {
    /// The connection's identity.
    pub id: String,
    /// `field`, `service`, `peer` or a read-only `driver` reported by status alone.
    pub kind: String,
    /// The protocol.
    pub protocol: String,
    /// The protocol's product name, which its node's title shows, such as `Modbus TCP` or `TCP
    /// client` (specification 25 §5.13 and §5.15).
    pub protocol_name: String,
    /// Its product name: `Simulated I/O` and `Loopback I/O` for local I/O, else its own name or
    /// its protocol.
    pub name: String,
    /// The runtime's role on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Its health word.
    pub health: String,
    /// The sentence that explains it.
    pub detail: String,
    /// Whether its runtime owns its configuration.
    pub owned: bool,
    /// The runtime's form may edit this connection (§5.9). Its independent form scope
    /// determines live availability and whether there is an owning project to save to.
    pub project: bool,
    /// The live evidence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<Value>,
    /// The connector status its runtime reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector: Option<Value>,
    /// Its configuration without secrets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
    /// The configuration that the open project's files hold for it, without secrets, when they
    /// configure it; while the project's runtime runs, `params` are the ones that it reported. The
    /// inspector's form names these in its writes into the project's files (specification 25 §5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_params: Option<Value>,
    /// The parameters that the inspector's form shows and edits: the ones that the open project's
    /// files hold when they configure it, else the ones that its runtime reported (specification 25
    /// §5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_params: Option<Value>,
    /// What the inspector's form says above its fields while the running runtime runs other
    /// settings for it than the project's files hold (specification 25 §5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_note: Option<&'static str>,
    /// The devices on its bus.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<FleetEndpointChild>,
    /// Whether the canvas's search dims it: a search is under way and none of its computer's,
    /// container's, runtime's and own words contain it (specification 25 §5.5).
    pub dimmed: bool,
    /// The target that its browse pane opens with, for an ADS or OPC UA client connection that
    /// holds connections (specification 25 §5.4); without one the pane opens with `params`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browse_target: Option<Value>,
    /// For a socket block of the program, the traffic that its inspector's `Traffic` opens
    /// (specification 25 §5.13).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traffic: Option<TrafficTarget>,
    /// Whether it needs attention: its health is neither good nor a quiet state, so a filter that
    /// hides it reports it (specification 25 §5.5).
    pub attention: bool,
    /// The ADS client's summary (specification 25 §5.13).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ads_summary: Option<AdsClientSummaryView>,
    /// The summary that the panel's inspector shows for it (specification 25 §5.15): for a
    /// protocol that the catalog describes its name, where a server listens and what proves it,
    /// its settings and its state; for one that it does not describe, or while the canvas holds no
    /// catalog, its protocol, role and state. None for an ADS client that the catalog describes,
    /// whose summary is `ads_summary`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<Row>,
    /// Whether it is a draft that nothing has applied yet, drawn muted and dashed (specification 25
    /// §5.3).
    pub draft: bool,
    /// Its state as the panel words it, `DRAFT` for a draft: the word of its node's band.
    pub state_word: String,
    /// Its state and detail as a link to it shows them on hover: `Degraded — Two configured peers.`
    pub hover_text: String,
    /// The role word of its band, `DRAFT` for a draft (specification 25 §5.13).
    pub role_word: String,
    /// Its role word as its inspector's kind writes it, such as `Pub/Sub`.
    pub role_caption: String,
    /// The facts its hover card shows, as the panel's hover card of the connection shows them.
    pub hover: Vec<Row>,
}

/// A link.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FleetLinkView {
    /// The link's identity.
    pub id: String,
    /// The node it starts at.
    pub from: String,
    /// The node it ends at.
    pub to: String,
    /// The protocol.
    pub protocol: String,
    /// Its product name.
    pub protocol_name: String,
    /// Whether the link is established. Unproven links are dashed (§5.7).
    pub proven: bool,
    /// Its health tone.
    pub tone: Tone,
    /// Its status in the panel's words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_pill: Option<Pill>,
    /// The runtime's role on the link; empty when the report names none.
    pub role: String,
    /// Its health word.
    pub status: String,
    /// The sentence that explains it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Whether it is protected.
    pub secure: bool,
    /// Its status and detail as the panel's hover shows them: `Degraded — Broker is slow.`
    pub hover_text: String,
    /// The end its arrow points at, by its direction (specification 25 §5.7): `to` the
    /// counterpart for outbound traffic, `from` it, at the runtime's end, for inbound traffic, and
    /// `none` for another direction, such as `publish_subscribe`, `observed` or `policy`.
    pub arrow: ArrowAt,
}

/// A shared or external system, as a node of the canvas.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalView {
    /// Its identity.
    pub id: String,
    /// Its name, or a shared system's address when it has no name.
    pub name: String,
    /// Its kind.
    pub kind: String,
    /// Its label, as the panel's card of the system names it from its link.
    pub label: String,
    /// What it presents to the runtime, such as `OPC UA server`.
    pub presents: String,
    /// The system's status when its link supplies one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_pill: Option<Pill>,
    /// What its inspector calls it, as the panel's does: `Shared system` or `External system`.
    pub kind_label: String,
    /// The rows of its inspector, as the panel's system card shows them (specification 25 §5.13):
    /// what it presents, its address, protocols and users, its state, when its far end was last
    /// seen and its response time, and its scope.
    pub summary: Vec<Row>,
    /// The facts its hover card shows, as the panel's hover card of the system shows them.
    pub hover: Vec<Row>,
}

/// A fault that the canvas lists and that focuses its item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FleetFault {
    /// The fault's identity.
    pub id: String,
    /// Its sentence.
    pub label: String,
    /// The item it focuses.
    pub target_node_id: String,
    /// `warning` or `error`.
    pub severity: &'static str,
    /// Whether it is the fault of the add form's refused result, which the canvas hides while the
    /// user edits the form (specification 25 §5.9).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub form: bool,
}

/// The fleet view of `topology`. `facts` are what the panel words a runtime's card by: the run mode,
/// which decides whether the project's configured runtime is the simulator's node (specification 25
/// §5.6), the simulator's lifecycle and each runtime's `status` (§5.15); `query` is the canvas's
/// search.
pub(super) fn project(
    topology: &Topology,
    facts: &Facts,
    now_ms: u64,
    query: &str,
    failure: Option<&CanvasFailure>,
    catalogs: &BTreeMap<String, Catalog>,
    controller: Option<&CanvasController>,
) -> CanvasFleet {
    // The runtime a Connect found without a token, or with one it refused, offers Set auth token
    // (specification 25 §5.5); the Connect classifies it by the refusal's code (`workspace_permission`).
    let auth_endpoint = failure
        .filter(|failure| failure.kind == AUTH_FAILURE)
        .and_then(|failure| failure.endpoint.as_deref())
        .map(str::trim);
    let search = Search::new(query);
    // The panel's own projection of the topology: the canvas's computers, containers and systems
    // take its words (specification 25 §5.15).
    let panel = computers::computers(topology, facts, now_ms);
    let graph = devices::graph(topology, &panel, now_ms);
    let shared = runtimes::SharedNames::of(topology, facts);
    let hosts: Vec<FleetHostView> = topology
        .hosts
        .iter()
        .zip(&panel)
        .map(|(host, computer)| {
            host_view(
                host,
                computer,
                facts,
                &search,
                auth_endpoint,
                catalogs,
                &shared,
                controller,
            )
        })
        .collect();
    let runtime_count: usize = hosts.iter().map(|host| host.runtime_count).sum();
    let endpoint_count: usize = hosts.iter().map(|host| host.endpoint_count).sum();
    let mut faults: Vec<FleetFault> = hosts.iter().flat_map(connection_faults).collect();
    faults.extend(
        topology
            .issues
            .iter()
            .filter_map(|issue| issue.item.as_ref().map(|item| (item, &issue.text)))
            .map(|(item, text)| FleetFault {
                id: format!("issue:{item}"),
                label: text.clone(),
                target_node_id: item.clone(),
                severity: "error",
                form: false,
            }),
    );
    CanvasFleet {
        summary: format!(
            "{} · {} · {}",
            connection_texts::counted(hosts.len(), "host"),
            connection_texts::counted(runtime_count, "runtime"),
            connection_texts::counted(endpoint_count, "endpoint")
        ),
        hosts,
        links: topology.links.iter().map(words::link_view).collect(),
        external: topology
            .shared
            .iter()
            .map(|shared| {
                let name = if shared.name.is_empty() {
                    &shared.address
                } else {
                    &shared.name
                };
                external_view(&graph, &shared.id, name, &shared.kind)
            })
            .chain(topology.external.iter().map(|external| {
                external_view(&graph, &external.id, &external.name, &external.kind)
            }))
            .collect(),
        mesh_bus: graph.mesh.into_iter().next(),
        external_count: topology.external.len(),
        shared_count: topology.shared.len(),
        faults,
        banner: None,
        add_draft: words::add_draft(),
    }
}

#[allow(clippy::too_many_arguments)]
fn host_view(
    host: &Host,
    computer: &Computer,
    facts: &Facts,
    search: &Search,
    auth_endpoint: Option<&str>,
    catalogs: &BTreeMap<String, Catalog>,
    shared: &runtimes::SharedNames,
    controller: Option<&CanvasController>,
) -> FleetHostView {
    // The panel's heading, which names a chip by its model (specification 25 §5.12).
    let heading = computer.heading.clone();
    let haystack = lower(&[&host.hostname, &host.os, &host.arch, &host.ips.join(" ")]);
    let place = runtimes::Place {
        computer: &heading,
        container: None,
        container_framed: true,
        shared,
    };
    let bare: Vec<FleetRuntimeView> = host
        .runtimes
        .iter()
        .map(|runtime| {
            runtime_view(
                runtime,
                facts,
                search,
                &haystack,
                auth_endpoint,
                catalogs.get(&runtime.id),
                place,
                controller,
            )
        })
        .collect();
    let containers: Vec<FleetContainerView> = host
        .containers
        .iter()
        .map(|container| {
            let place = runtimes::Place {
                container: Some(container.name.as_str()),
                ..place
            };
            let mut view = container_view(
                container,
                facts,
                search,
                &haystack,
                auth_endpoint,
                catalogs,
                place,
                controller,
            );
            if let Some(panel) = computer
                .containers
                .iter()
                .find(|panel| panel.id.0 == container.id)
            {
                view.summary = rows_of(&panel.inspector);
                view.hover.clone_from(&panel.hover.rows);
                view.kind_label.clone_from(&panel.inspector.kind);
            }
            view
        })
        .collect();
    let all = || {
        bare.iter()
            .chain(containers.iter().flat_map(|container| &container.runtimes))
    };
    let running = host.all_runtimes().any(|runtime| rollup(runtime).running());
    FleetHostView {
        computer_id: None,
        computer_address: None,
        local_setup: false,
        control_route: None,
        id: host.id.clone(),
        label: words::host_detail(host, &heading),
        platform: computer.platform.clone().or_else(|| {
            host.all_runtimes()
                .filter_map(|runtime| runtime.control_endpoint.as_deref())
                .filter_map(|endpoint| facts.statuses.get(endpoint))
                .find_map(|status| status.platform.clone())
        }),
        hostname: heading,
        health: if health::host_reachable(host, running) {
            "connected"
        } else {
            "runtime_unreachable"
        }
        .to_owned(),
        runtime_count: all().count(),
        endpoint_count: all().map(|runtime| runtime.endpoint_count).sum(),
        containers,
        runtimes: bare,
        reachability_word: computer.reachability.word.clone(),
        reachability_tone: computer.reachability.tone,
        look: computer.look,
        kind_label: computer.inspector.kind.clone(),
        summary: rows_of(&computer.inspector),
        hover: computer.hover.rows.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
fn container_view(
    container: &Container,
    facts: &Facts,
    search: &Search,
    host: &str,
    auth_endpoint: Option<&str>,
    catalogs: &BTreeMap<String, Catalog>,
    place: runtimes::Place<'_>,
    controller: Option<&CanvasController>,
) -> FleetContainerView {
    let haystack = format!(
        "{host} {}",
        lower(&[&container.name, &container.image, &container.status])
    );
    FleetContainerView {
        id: container.id.clone(),
        name: container.name.clone(),
        image: container.image.clone(),
        status: container.status.clone(),
        kind_label: texts::KIND_CONTAINER.to_owned(),
        summary: Vec::new(),
        hover: Vec::new(),
        runtimes: container
            .runtimes
            .iter()
            .map(|runtime| {
                runtime_view(
                    runtime,
                    facts,
                    search,
                    &haystack,
                    auth_endpoint,
                    catalogs.get(&runtime.id),
                    place,
                    controller,
                )
            })
            .collect(),
    }
}

fn runtime_search_text(parent: &str, runtime: &Runtime) -> String {
    format!(
        "{parent} {}",
        lower(&[
            &runtime.name,
            &runtime.mode,
            &runtime.health,
            &runtime.detail
        ])
    )
}

fn controls_for(
    runtime: &Runtime,
    owner: Owner<'_>,
    control_endpoint: Option<&str>,
    auth_token_required: bool,
    on_disk: bool,
) -> Vec<RuntimeNodeControl> {
    if on_disk || (runtime.origin == RuntimeOrigin::Discovered && control_endpoint.is_none()) {
        return Vec::new();
    }
    runtime_controls(&NodeFacts {
        owner: match owner {
            Owner::Managed(_) => NodeOwner::Managed,
            Owner::Simulator => NodeOwner::Simulator,
            Owner::Session => NodeOwner::Session,
        },
        health: health_word(rollup(runtime)),
        attached: runtime.attached,
        control_endpoint,
        auth_token_required,
    })
}

fn needs_token(
    runtime: &Runtime,
    control_endpoint: Option<&str>,
    auth_endpoint: Option<&str>,
) -> bool {
    // A Connect refused for its token names the runtime it tried (§5.1). The project's configured
    // runtime, which stands for the simulator while the project runs in it (§5.6), is then the
    // runtime connected to, under its own name: no Start fixes a refused token.
    runtime.managed.is_none()
        && !matches!(
            runtime.origin,
            RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback
        )
        && control_endpoint.is_some_and(|endpoint| auth_endpoint == Some(endpoint))
}

#[allow(clippy::too_many_arguments)]
fn runtime_view(
    runtime: &Runtime,
    facts: &Facts,
    search: &Search,
    parent: &str,
    auth_endpoint: Option<&str>,
    catalog: Option<&Catalog>,
    place: runtimes::Place<'_>,
    controller: Option<&CanvasController>,
) -> FleetRuntimeView {
    let haystack = runtime_search_text(parent, runtime);
    let health = health_word(rollup(runtime));
    let on_disk = facts.separate_project && runtime.origin == RuntimeOrigin::Configured;
    let control_endpoint = runtime
        .control_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|endpoint| !on_disk && !endpoint.is_empty());
    let auth_token_required = needs_token(runtime, control_endpoint, auth_endpoint);
    let owner = if auth_token_required {
        Owner::Session
    } else {
        runtimes::owner(runtime, facts)
    };
    let mut controls = controls_for(
        runtime,
        owner,
        control_endpoint,
        auth_token_required,
        on_disk,
    );
    // The node's band and inspector word its state and rows as the panel's card does
    // (specification 25 §5.2 and §5.15), and it has the card's name.
    let progress = transition(controller, runtime, control_endpoint);
    let card = runtimes::card_for(runtime, place, facts, owner, progress);
    let name = card.name.clone();
    let mut summary: Vec<Row> = card
        .inspector
        .sections
        .into_iter()
        .flat_map(|section| section.rows)
        .collect();
    project_node(
        controller,
        runtime,
        owner,
        control_endpoint,
        facts,
        &mut controls,
        &mut summary,
    );
    // A peer can edit its own supported connections without access to the open project's files.
    let endpoints: Vec<FleetEndpointView> = runtime
        .endpoints
        .iter()
        .map(|endpoint| {
            endpoint_view(
                endpoint,
                search,
                &haystack,
                &runtime.health,
                traffic_target(runtime, endpoint, control_endpoint),
                catalog,
                card.project
                    || catalog.is_some_and(|schema| schema.protocol(&endpoint.protocol).is_some()),
            )
        })
        .collect();
    // A search starts from a runtime the extension is attached to or whose program runs (§2): its
    // health `connected` says only that it answered (§5.5).
    let discovery_ready = runtime.attached || runtimes::runs(runtime, facts);
    let discovery = DiscoveryOrigin {
        ready: discovery_ready,
        reason: (!discovery_ready)
            .then(|| format!("Start or connect {name} before scanning from it.")),
    };
    FleetRuntimeView {
        id: runtime.id.clone(),
        name,
        icon: card.icon,
        empty_hint: card.empty_hint.map(|hint| hint.title),
        cycle: card.cycle,
        mode: runtime.mode.clone(),
        health: if runtime.origin == RuntimeOrigin::Discovered || on_disk {
            "unknown".to_owned()
        } else {
            health.to_owned()
        },
        detail: runtime.detail.clone(),
        endpoint_count: endpoints.len(),
        control_endpoint: control_endpoint.map(str::to_owned),
        control_address: card.address,
        endpoints,
        managed: runtime.managed.is_some(),
        managed_name: runtime.managed.as_ref().map(|local| local.name.clone()),
        lifecycle_state: runtime.managed.as_ref().map(|local| match local.state {
            ManagedState::Running => "running",
            ManagedState::Stopped => "stopped",
            ManagedState::Starting => "starting",
            ManagedState::Stopping => "stopping",
            ManagedState::Unavailable => "unavailable",
        }),
        attached: runtime.attached,
        run_target: !on_disk && runtime.run_target,
        identify: identify(runtime),
        controls,
        discovery,
        state_word: card.state.word.clone(),
        state_pill: card.state,
        look: card.look,
        summary,
        hover: card.hover.rows,
    }
}

/// `Identify` of a runtime (specification 25 §5.12): it can be asked of a runtime that answered
/// this round, the extension's simulator included; any other runtime did not answer, and nothing
/// is sent to it. The runtime itself refuses a role below Operator and a missing identify output.
fn identify(runtime: &Runtime) -> CanvasActionState {
    let answered = matches!(
        runtime.origin,
        RuntimeOrigin::Answered | RuntimeOrigin::Simulator
    );
    CanvasActionState {
        enabled: answered,
        reason: (!answered).then_some(texts::IDENTIFY_UNREACHABLE),
    }
}

/// The traffic of a socket block's connection: the block's link, and the control endpoint of its
/// runtime, through which `trust-lsp.devicesTraffic` reads it (specification 25 §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficTarget {
    /// The block's link (`tcp:Main.Scale`).
    pub link: String,
    /// The control endpoint of the block's runtime; none for the simulator, which the extension
    /// reaches through its own target, as `identify` does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_endpoint: Option<String>,
}

/// The traffic that the inspector of `endpoint`, a connection of `runtime`, opens (specification
/// 25 §5.13): a socket block's, while its runtime answered this round, the extension's simulator
/// included, read through the runtime's control endpoint as `Identify` reaches it (§5.12). A
/// runtime that did not answer is not asked.
fn traffic_target(
    runtime: &Runtime,
    endpoint: &Endpoint,
    control_endpoint: Option<&str>,
) -> Option<TrafficTarget> {
    let answered = matches!(
        runtime.origin,
        RuntimeOrigin::Answered | RuntimeOrigin::Simulator
    );
    let link = connections::socket_link(endpoint)?;
    answered.then(|| TrafficTarget {
        link,
        control_endpoint: control_endpoint.map(str::to_owned),
    })
}

/// The view of `endpoint`, a connection of the runtime whose search text is `runtime` and whose
/// health word is `runtime_health`, with the traffic its inspector opens; `project` says whether
/// that runtime is the open project's own (specification 25 §5.9).
fn endpoint_view(
    endpoint: &Endpoint,
    search: &Search,
    runtime: &str,
    runtime_health: &str,
    traffic: Option<TrafficTarget>,
    catalog: Option<&Catalog>,
    project: bool,
) -> FleetEndpointView {
    let haystack = format!(
        "{runtime} {}",
        lower(&[
            &endpoint.name,
            &endpoint.protocol,
            &endpoint.kind,
            endpoint.role.as_deref().unwrap_or_default(),
            &endpoint.detail,
        ])
    );
    let state = words::endpoint_state(endpoint);
    FleetEndpointView {
        id: endpoint.id.clone(),
        kind: endpoint.kind.clone(),
        protocol: endpoint.protocol.clone(),
        protocol_name: connection_texts::protocol_name(&endpoint.protocol),
        name: connections::display_name(endpoint),
        role: endpoint.role.clone(),
        health: endpoint.health.clone(),
        detail: endpoint.detail.clone(),
        owned: endpoint.owned,
        project: project && endpoint.kind != "driver",
        live: endpoint.live.clone(),
        connector: endpoint.connector.as_ref().map(wire::connector_json),
        params: endpoint.params.clone(),
        project_params: endpoint.project_params.clone(),
        form_params: endpoint
            .project_params
            .clone()
            .or_else(|| endpoint.params.clone()),
        form_note: runs_other_settings(endpoint).then_some(form_texts::RUNS_OTHER_SETTINGS),
        children: endpoint.children.clone(),
        dimmed: search.dims(&haystack),
        browse_target: endpoint
            .params
            .as_ref()
            .and_then(|params| browse_target(&endpoint.protocol, params)),
        traffic: traffic.filter(|_| endpoint.kind != "driver"),
        attention: needs_attention(&endpoint.health),
        ads_summary: (endpoint.protocol == "ads" && endpoint.kind != "driver").then(|| {
            views::ads_summary(
                endpoint.params.as_ref(),
                &endpoint.health,
                &endpoint.detail,
                runtime_health,
            )
        }),
        summary: match catalog.and_then(|catalog| catalog.protocol(endpoint.protocol.trim())) {
            _ if endpoint.kind == "driver" => connections::plain_summary(endpoint),
            Some(_) if endpoint.protocol == "ads" => Vec::new(),
            Some(schema) => connections::settings_summary(endpoint, schema),
            None => connections::plain_summary(endpoint),
        },
        draft: state.draft,
        state_word: state.word,
        hover_text: state.hover_text,
        role_word: state.role_word,
        role_caption: state.role_caption,
        hover: state.hover,
    }
}

/// Whether the running runtime runs other settings for `endpoint` than the open project's files
/// hold: its runtime reported parameters, the files hold some, and they are not the same settings
/// ([`same_params`]; specification 25 §5.9).
fn runs_other_settings(endpoint: &Endpoint) -> bool {
    matches!(
        (&endpoint.params, &endpoint.project_params),
        (Some(running), Some(in_files)) if !same_params(running, in_files)
    )
}

/// Whether a connection's health word asks for attention: any word but a good or quiet one
/// (`connected`, `configured`, `configured_policy`, `disabled`, `stopped`, `simulate`) or none.
fn needs_attention(health: &str) -> bool {
    !matches!(
        health,
        "" | "connected" | "configured" | "configured_policy" | "disabled" | "stopped" | "simulate"
    ) && !health.trim().is_empty()
}

/// The canvas's search, trimmed and in lower case; empty while none is under way.
struct Search(String);

impl Search {
    fn new(query: &str) -> Self {
        Self(query.trim().to_lowercase())
    }

    /// Whether the search dims an item whose words, in lower case, are `haystack`.
    fn dims(&self, haystack: &str) -> bool {
        !self.0.is_empty() && !haystack.contains(&self.0)
    }
}

/// The target that the browse pane of a client connection opens with (specification 25 §5.4): an
/// OPC UA client browses its first configured connection, and an ADS client its first configured
/// connection with every configured connection, the ADS ports of the connections that serve the
/// same device, the tags already imported from that device, and its own ADS port, 851 when it names
/// none. `None` for another protocol, or when no first connection is configured.
fn browse_target(protocol: &str, params: &Value) -> Option<Value> {
    let connections = params.get("connections")?.as_array()?;
    let first = connections.first()?.as_object()?;
    match protocol {
        "opcua_client" => Some(Value::Object(first.clone())),
        "ads" => {
            let configured = Value::Array(
                connections
                    .iter()
                    .filter(|connection| connection.is_object())
                    .cloned()
                    .collect(),
            );
            let mut ports: Vec<u16> = ads_tags::device_connections(&configured, first)
                .into_iter()
                .filter_map(|connection| connection.get("ams_port").and_then(ads_tags::ads_port))
                .collect();
            ports.sort_unstable();
            ports.dedup();
            let mut target: Map<String, Value> = first.clone();
            let own_port = first
                .get("ams_port")
                .and_then(ads_tags::ads_port)
                .unwrap_or(DEFAULT_ADS_PORT);
            // The first connection's own tags count on the port it is browsed at.
            let mut with_own_port = configured.clone();
            if let Some(own) = with_own_port
                .as_array_mut()
                .and_then(|connections| connections.first_mut())
                .and_then(Value::as_object_mut)
            {
                own.insert("ams_port".to_owned(), Value::from(own_port));
            }
            target.insert(
                "imported_ads_symbols".to_owned(),
                serde_json::to_value(ads_tags::imported_selections(&with_own_port, first))
                    .unwrap_or_default(),
            );
            target.insert("responding_ads_ports".to_owned(), Value::from(ports));
            target.insert("connections".to_owned(), configured);
            target.insert("ams_port".to_owned(), Value::from(own_port));
            Some(Value::Object(target))
        }
        _ => None,
    }
}

/// The connections of a computer that report an error or are degraded, as faults that name the
/// connection and its detail (specification 25 §5.5).
fn connection_faults(host: &FleetHostView) -> Vec<FleetFault> {
    host.runtimes
        .iter()
        .chain(
            host.containers
                .iter()
                .flat_map(|container| &container.runtimes),
        )
        .flat_map(|runtime| &runtime.endpoints)
        .filter_map(|endpoint| {
            let severity = match endpoint.health.as_str() {
                "error" => "error",
                "degraded" => "warning",
                _ => return None,
            };
            Some(FleetFault {
                id: format!("fleet:{}", endpoint.id),
                label: format!("{}: {}", endpoint.name, endpoint.detail),
                target_node_id: endpoint.id.clone(),
                severity,
                form: false,
            })
        })
        .collect()
}

/// A runtime's health rolled up from its own and its connections' raw health words
/// (specification 25 §5.5).
fn rollup(runtime: &Runtime) -> Health {
    health::runtime_rollup(
        &runtime.health,
        runtime
            .endpoints
            .iter()
            .map(|endpoint| endpoint.health.as_str()),
    )
}

/// The kind of a Connect failure whose refusal said that a token is missing or was rejected (the
/// run-target Connect, `trust-lsp.runTargets`, classifies it by the refusal's code).
const AUTH_FAILURE: &str = "workspace_permission";

/// The health word of a rolled-up health, in the vocabulary the canvas draws.
fn health_word(health: Health) -> &'static str {
    match health {
        Health::Error => "error",
        Health::Degraded => "degraded",
        Health::Connected => "connected",
        Health::Simulate => "simulate",
        Health::Stopped => "stopped",
        Health::Pending => "pending",
        Health::Unknown => "unknown",
    }
}

/// `parts` in lower case, joined by spaces.
fn lower(parts: &[&str]) -> String {
    parts.join(" ").to_lowercase()
}
