//! Contextual additions on the canvas (specification 25 §5.9 and §5.14). Each controller
//! supplies its own catalog. A local managed project can also be edited offline.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;

use super::form_scope::FormScope;
use super::{
    add, catalog, comm, CanvasAddGroup, CanvasFleet, CanvasTopologyRequest, FleetEndpointView,
    FleetRuntimeView,
};
use crate::inputs::Facts;
use crate::panes::browse;
use crate::panes::forms::Catalog;
use crate::texts::browse as texts;
use crate::topology::{self, RuntimeOrigin, Topology};
use crate::view::types::BrowseKind;

/// Where a form can send its changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FormAccess {
    /// A live Test or Apply can reach this runtime.
    pub reachable: bool,
    /// A local project accepts saves for this runtime.
    pub can_save: bool,
}

/// These discovery pickers write the project's files even when the runtime
/// is reachable. Live Test and Apply through ordinary forms need no folder (§5.9).
pub(super) fn missing_import_project(protocol: &str, can_save: bool) -> Option<&'static str> {
    if can_save {
        return None;
    }
    match browse::capability(protocol)?.kind {
        BrowseKind::AdsTags => Some("Open this runtime’s project to import ADS tags."),
        BrowseKind::Nodes => Some("Open this runtime’s project to import OPC UA nodes."),
        BrowseKind::Channels => Some("Open this runtime’s project to add EtherCAT channels."),
        BrowseKind::Expose => None,
    }
}

/// What Edit can add to this runtime and its existing connections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddOptions {
    /// Schema for these forms, without the runtime's current instance data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
    /// Destinations available to this program's forms.
    #[serde(flatten)]
    pub access: FormAccess,
    /// The destination as the canvas names its computer, container and runtime.
    pub destination: String,
    /// Whether to offer a menu on the runtime itself, independently of connection actions.
    pub menu: bool,
    /// The addable protocols in picker order.
    pub groups: Vec<CanvasAddGroup>,
    /// Whether this project supplied a simulation service.
    pub plant: bool,
    /// Each connection that can be extended and what its plus does.
    pub connections: BTreeMap<String, &'static str>,
    /// Public ADS route identities and selected paths for the preview of this owner.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ads_routes: Vec<Value>,
}

#[derive(Default)]
pub(super) struct Editors<'a> {
    pub primary: Option<String>,
    pub scopes: BTreeMap<String, FormScope>,
    pub catalogs: BTreeMap<String, Catalog>,
    pub unavailable: BTreeMap<String, String>,
    pub(super) schemas: BTreeMap<String, &'a Value>,
    pub workspace: Option<String>,
}

impl<'a> Editors<'a> {
    pub(super) fn of(
        topology: &Topology,
        facts: &Facts,
        request: &'a CanvasTopologyRequest,
        managed: &BTreeMap<String, PathBuf>,
    ) -> Self {
        let mut editors = Self::default();
        let primary = FormScope::primary(topology, facts, request);
        let separate = facts.separate_project
            && topology.runtimes().any(|runtime| {
                runtime.origin == RuntimeOrigin::Configured && runtime.managed.is_none()
            });
        for runtime in topology.runtimes() {
            let id = &runtime.id;
            if runtime.origin == RuntimeOrigin::Discovered || id.is_empty() {
                continue;
            }
            let selected = primary == Some(id.as_str());
            let is_managed = runtime.managed.is_some();
            let live = match runtime.origin {
                RuntimeOrigin::Answered => runtime.control_endpoint.as_deref(),
                RuntimeOrigin::Simulator => facts.simulator_endpoint.as_deref(),
                _ => None,
            };
            let mut reports = request
                .primary
                .iter()
                .chain(&request.peers)
                .filter(|target| Some(target.endpoint.trim()) == live);
            let report = reports.next();
            if reports.next().is_some()
                || topology.runtimes().filter(|other| other.id == *id).count() != 1
            {
                editors.unavailable.insert(
                    id.clone(),
                    "More than one program matches. Refresh the runtime list.".into(),
                );
                continue;
            }
            let workspace = !is_managed
                && runtime.source.as_deref() != Some("status")
                && if separate {
                    runtime.origin == RuntimeOrigin::Configured
                } else {
                    selected
                };
            let folder = if workspace {
                request.project_dir.clone()
            } else {
                managed.get(id).cloned()
            };
            // Older callers supplied the primary schema alone. With separate offline
            // data the shared value may be the editor's fallback, never evidence of a
            // live controller's capabilities.
            let legacy_primary = selected
                && !is_managed
                && request.offline_schema.is_none()
                && runtime.source.as_deref() != Some("status");
            let served = report
                .and_then(|target| target.schema.as_ref())
                .or(if legacy_primary {
                    request.schema.as_ref()
                } else {
                    None
                });
            let live = live.filter(|_| served.is_some() || legacy_primary);
            let schema = if live.is_some() {
                served
            } else if workspace || (is_managed && folder.is_some()) {
                request.offline_schema.as_ref().or(served)
            } else {
                None
            };
            let catalog = catalog::of(schema);
            if !legacy_primary && (catalog.is_none() || (folder.is_none() && live.is_none())) {
                let reason = unavailable_reason(runtime, folder.is_some());
                editors.unavailable.insert(id.clone(), reason.to_owned());
                continue;
            }
            let scope = FormScope::new(
                runtime,
                live.map(str::to_owned),
                folder,
                request
                    .session
                    .run_target
                    .as_deref()
                    .map(str::trim)
                    .map(str::to_owned),
                catalog.as_ref(),
            );
            if selected {
                editors.primary = Some(id.clone());
            }
            if workspace && scope.has_project() {
                editors.workspace = Some(id.clone());
            }
            if let (Some(schema), Some(catalog)) = (schema, catalog) {
                editors.catalogs.insert(id.clone(), catalog);
                editors.schemas.insert(id.clone(), schema);
            }
            editors.scopes.insert(id.clone(), scope);
        }
        editors
    }

    pub(super) fn options(
        &mut self,
        fleet: &CanvasFleet,
        plant_available: bool,
    ) -> BTreeMap<String, AddOptions> {
        let mut result = BTreeMap::new();
        for (id, scope) in &mut self.scopes {
            let plant =
                plant_available && self.workspace.as_ref() == Some(id) && scope.has_project();
            let catalog = self.catalogs.get(id);
            if let Some(options) =
                options(fleet, scope, catalog, self.schemas.get(id).copied(), plant)
            {
                scope.record_options(&options);
                result.insert(id.clone(), options);
            }
            if !result.get(id).is_some_and(|options| options.menu) {
                self.unavailable.insert(
                    id.clone(),
                    "No additions available. Check the project and runtime configuration.".into(),
                );
            }
        }
        result
    }

    pub(super) fn plant_status_current(&self, request: &CanvasTopologyRequest) -> bool {
        let Some(owner) = self.workspace.as_ref() else {
            return false;
        };
        request.plant_available
            && self
                .scopes
                .get(owner)
                .is_some_and(|scope| scope.endpoint() == request.plant_status_endpoint.as_deref())
    }
}

fn unavailable_reason(runtime: &topology::Runtime, has_project: bool) -> &'static str {
    if runtime.source.as_deref() == Some("status") {
        "This runtime reports status only. It did not provide a list of supported connections."
    } else if runtime.managed.is_some() && !has_project {
        "The managed project could not be read. Check its folder and refresh."
    } else {
        "Configuration unavailable. Check the runtime connection and refresh."
    }
}

fn form_schema(schema: &Value) -> Value {
    let mut schema = schema.clone();
    if let Some(object) = schema.as_object_mut() {
        object.retain(|key, _| {
            matches!(
                key.as_str(),
                "protocols" | "picker_groups" | "schema_version"
            )
        });
    }
    if let Some(protocols) = schema["protocols"].as_array_mut() {
        for protocol in protocols.iter_mut().filter_map(Value::as_object_mut) {
            protocol.remove("instances");
        }
    }
    schema
}

fn options(
    fleet: &CanvasFleet,
    scope: &FormScope,
    catalog: Option<&Catalog>,
    schema: Option<&Value>,
    plant: bool,
) -> Option<AddOptions> {
    if !scope.can_add() {
        return None;
    }
    let (destination, runtime) = destination(fleet, &scope.runtime_id)?;
    let mut groups = add::groups(catalog).unwrap_or_default();
    for group in &mut groups {
        group.entries.retain(|entry| {
            entry.protocol != "discovery"
                && catalog
                    .and_then(|schema| schema.protocol(&entry.protocol))
                    .is_some_and(|p| p.allows("add") || p.allows("upsert"))
        });
    }
    groups.retain(|group| !group.entries.is_empty());
    let mut connections = BTreeMap::new();
    if scope.has_project()
        && let Some(catalog) = catalog
    {
        for endpoint in &runtime.endpoints {
            if let Some(label) = addition(endpoint, catalog) {
                connections.insert(endpoint.id.clone(), label);
            }
        }
    }
    let menu = !groups.is_empty() || plant;
    if !menu && connections.is_empty() && (catalog.is_none() || runtime.endpoints.is_empty()) {
        return None;
    }
    Some(AddOptions {
        schema: schema.map(form_schema),
        access: FormAccess {
            reachable: scope.reachable(),
            can_save: scope.has_project(),
        },
        destination,
        menu,
        groups,
        plant,
        connections,
        ads_routes: runtime
            .endpoints
            .iter()
            .filter(|endpoint| endpoint.protocol == "ads")
            .filter_map(|endpoint| endpoint.form_params.as_ref())
            .filter_map(|params| params["connections"].as_array())
            .flatten()
            .filter_map(super::ads_tags::preview_route)
            .collect(),
    })
}

fn destination<'a>(fleet: &'a CanvasFleet, id: &str) -> Option<(String, &'a FleetRuntimeView)> {
    for host in &fleet.hosts {
        if let Some(runtime) = host.runtimes.iter().find(|runtime| runtime.id == id) {
            return Some((format!("{} › {}", host.hostname, runtime.name), runtime));
        }
        for container in &host.containers {
            if let Some(runtime) = container.runtimes.iter().find(|runtime| runtime.id == id) {
                return Some((
                    format!("{} › {} › {}", host.hostname, container.name, runtime.name),
                    runtime,
                ));
            }
        }
    }
    None
}

/// The canvas browses through the project's tools, including while its runtime is offline.
/// A client needs a configured destination and a bus needs the instance that Add channels
/// will update. Server globals come from the project itself.
fn addition(endpoint: &FleetEndpointView, catalog: &Catalog) -> Option<&'static str> {
    if !endpoint.project
        || endpoint.draft
        || endpoint.id.is_empty()
        || !catalog
            .protocol(&endpoint.protocol)?
            .allows("browse_symbols")
    {
        return None;
    }
    match browse::capability(&endpoint.protocol)?.kind {
        BrowseKind::AdsTags => endpoint.browse_target.as_ref().map(|_| texts::ADS_ADD),
        BrowseKind::Nodes => endpoint.browse_target.as_ref().map(|_| texts::NODES_ADD),
        BrowseKind::Expose => Some(texts::ENTRY_GLOBALS),
        BrowseKind::Channels => {
            endpoint.form_params.as_ref()?.as_object()?;
            topology::connection_instance_id(&endpoint.id)
                .or_else(|| comm::instance_id(&endpoint.id))?;
            Some(texts::CHANNELS_ADD)
        }
    }
}
