//! Bind a connection form to its exact runtime and project (specification 25 §5.9).
//! The extension keeps this part of the latest topology outside the webview. A form names a
//! card, never its transport. The actual destination must still agree at submission time.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::add_eligibility::AddOptions;
use super::{comm, CanvasActRequest, CanvasReply, CanvasTopologyRequest};
use crate::engine::ReplyError;
use crate::inputs::Facts;
use crate::panes::forms::Catalog;
use crate::request::RunMode;
use crate::topology::{Runtime, RuntimeOrigin, Topology};
use crate::view::runtimes;

/// One runtime and its editable connections in one drawing. An offline project can
/// be saved. A controller without a local project can only receive live requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormScope {
    pub(super) runtime_id: String,
    connections: BTreeMap<String, String>,
    add_protocols: BTreeSet<String>,
    add_connections: BTreeSet<String>,
    actions: Option<BTreeMap<String, BTreeSet<String>>>,
    endpoint: Option<String>,
    project_dir: Option<PathBuf>,
    run_target: Option<String>,
}

impl FormScope {
    pub(super) fn primary<'a>(
        topology: &'a Topology,
        facts: &Facts,
        request: &CanvasTopologyRequest,
    ) -> Option<&'a str> {
        let run_target = request.session.run_target.as_deref().map(str::trim);
        // A live target can run a different resource from the one configured on disk.
        // In that case the merge shows both. Only the answering target owns live actions.
        let live = topology.runtimes().any(|runtime| {
            runtime.origin == RuntimeOrigin::Answered && eligible(runtime, facts, run_target)
        });
        let mut candidates = topology.runtimes().filter(|runtime| {
            (!live || runtime.origin == RuntimeOrigin::Answered)
                && eligible(runtime, facts, run_target)
        });
        let owner = candidates.next()?;
        if candidates.next().is_some() || owner.id.is_empty() {
            return None;
        }
        Some(&owner.id)
    }

    pub(super) fn new(
        owner: &Runtime,
        endpoint: Option<String>,
        project_dir: Option<PathBuf>,
        run_target: Option<String>,
        catalog: Option<&Catalog>,
    ) -> Self {
        let connections = owner
            .endpoints
            .iter()
            .filter(|item| item.kind != "driver" && !item.id.is_empty())
            .filter_map(|item| Some((item.id.clone(), comm::protocol_id(&item.protocol)?)))
            .collect();
        let actions = catalog.map(|catalog| {
            catalog
                .protocols
                .iter()
                .map(|protocol| {
                    let mut actions = protocol.actions.iter().cloned().collect::<BTreeSet<_>>();
                    if protocol.supports_test {
                        actions.insert("test".to_owned());
                    }
                    (protocol.id.clone(), actions)
                })
                .collect()
        });
        Self {
            runtime_id: owner.id.clone(),
            connections,
            add_protocols: BTreeSet::new(),
            add_connections: BTreeSet::new(),
            endpoint,
            project_dir,
            run_target,
            actions,
        }
    }

    pub(super) fn reachable(&self) -> bool {
        self.endpoint
            .as_ref()
            .is_some_and(|endpoint| !endpoint.trim().is_empty())
    }

    pub(super) fn endpoint(&self) -> Option<&str> {
        self.endpoint.as_deref()
    }

    pub(super) fn has_project(&self) -> bool {
        self.project_dir
            .as_ref()
            .is_some_and(|path| !path.as_os_str().is_empty())
    }

    pub(super) fn can_add(&self) -> bool {
        self.run_target.as_deref().is_some_and(|id| !id.is_empty())
            && (self.has_project() || self.reachable())
    }

    pub(super) fn record_options(&mut self, options: &AddOptions) {
        self.add_protocols = options
            .groups
            .iter()
            .flat_map(|group| &group.entries)
            .filter_map(|entry| comm::protocol_id(&entry.protocol))
            .collect();
        self.add_connections = options.connections.keys().cloned().collect();
    }

    fn current(&self, target: &str) -> bool {
        !self.runtime_id.is_empty()
            && !target.trim().is_empty()
            && self.run_target.as_deref() == Some(target.trim())
    }

    fn project_matches(&self, request: &CanvasActRequest) -> bool {
        request
            .project()
            .is_some_and(|dir| self.project_dir.as_deref() == Some(dir))
    }

    fn accepts(&self, form: &Submission, request: &CanvasActRequest, protocol: &str) -> bool {
        if !self.current(&form.run_target) {
            return false;
        }
        let owner = self.runtime_id.as_str();
        let owns = |node: &str| {
            !node.is_empty() && self.connections.get(node).is_some_and(|id| id == protocol)
        };
        let identity_matches = match (
            form.runtime_id.as_deref(),
            form.connection.as_deref(),
            form.target.as_deref(),
        ) {
            // The add pane also echoes its runtime as target.
            (Some(id), None, target) => {
                id == owner
                    && target.is_none_or(|echo| echo == id)
                    && self.add_protocols.contains(protocol)
            }
            // The connection's own form, including its Test.
            (runtime, Some(node), None) => runtime.is_none_or(|id| id == owner) && owns(node),
            // The inspector summary has no edit form. Its Test names the selected node.
            (None, None, Some(node)) => request.op == "comm_test" && owns(node),
            _ => false,
        };
        if !identity_matches {
            return false;
        }
        if let Some(actions) = &self.actions {
            let Some(allowed) = actions.get(protocol) else {
                return false;
            };
            let supported = match request.op.as_str() {
                "comm_test" => allowed.contains("test"),
                _ if form.connection.is_none() => self.add_protocols.contains(protocol),
                _ => match request.args["action"].as_str().unwrap_or("").trim() {
                    "" | "upsert" => allowed.contains("upsert"),
                    action @ ("disable" | "remove") if request.op == "comm_save" => {
                        allowed.contains(action)
                    }
                    "edit" => allowed.contains("edit"),
                    _ => false,
                },
            };
            if !supported {
                return false;
            }
        }
        match request.op.as_str() {
            "comm_save" => self.project_matches(request),
            "comm_test" | "comm_apply" => request
                .live()
                .is_some_and(|live| self.endpoint.as_ref() == Some(&live.endpoint)),
            _ => false,
        }
    }
}

/// A discovered neighbour or an unanswered peer cannot own the project's files. The
/// configured runtime can stand for the selected controller while it is offline.
fn eligible(runtime: &Runtime, facts: &Facts, selected: Option<&str>) -> bool {
    if !runtimes::is_project(runtime, facts, runtime.control_endpoint.as_deref()) {
        return false;
    }
    let selected_here = selected.is_none() || runtime.run_target;
    match runtime.origin {
        RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback => {
            facts.mode == RunMode::Simulate && selected_here
        }
        RuntimeOrigin::Configured => {
            selected_here
                || facts.project_target.as_ref().is_some_and(|target| {
                    !target.endpoint.is_empty() && Some(target.endpoint.as_str()) == selected
                })
        }
        RuntimeOrigin::Answered => selected_here,
        _ => false,
    }
}

#[derive(Deserialize)]
struct Submission {
    form_scope: FormScope,
    run_target: String,
    runtime_id: Option<String>,
    connection: Option<String>,
    target: Option<String>,
}

#[derive(Deserialize)]
struct BrowseWrite {
    form_scope: FormScope,
    run_target: String,
    connection: String,
}

impl BrowseWrite {
    fn accepts(&self, request: &CanvasActRequest) -> bool {
        let scope = &self.form_scope;
        if !scope.current(&self.run_target)
            || !scope.project_matches(request)
            || !scope.add_connections.contains(&self.connection)
        {
            return false;
        }
        let Some(protocol) = scope.connections.get(&self.connection) else {
            return false;
        };
        match request.op.as_str() {
            "expose" => {
                matches!(protocol.as_str(), "opcua" | "ads_server")
                    && request.args["protocol"].as_str() == Some(protocol.as_str())
            }
            "ethercat_channels" => protocol == "ethercat",
            "opcua_add" => protocol == "opcua_client",
            "ads_tag_remove" => protocol == "ads",
            "ads_tags_import" | "ads_tags_add" => {
                protocol == "ads"
                    && request
                        .live()
                        .is_none_or(|live| scope.endpoint.as_ref() == Some(&live.endpoint))
            }
            _ => false,
        }
    }
}

/// Search results have a runtime owner before they have a connection (§2).
#[derive(Deserialize)]
struct DiscoveryWrite {
    form_scope: FormScope,
    run_target: String,
    runtime_id: String,
}

impl DiscoveryWrite {
    fn accepts(&self, request: &CanvasActRequest) -> bool {
        let scope = &self.form_scope;
        let protocol = match request.op.as_str() {
            "ads_add_device" | "ads_tags_import" | "ads_tags_add" | "ads_tag_remove" => "ads",
            "ethercat_channels" => "ethercat",
            "opcua_add" => "opcua_client",
            _ => return false,
        };
        scope.current(&self.run_target)
            && scope.runtime_id == self.runtime_id
            && scope.project_matches(request)
            && scope.add_protocols.contains(protocol)
            && request
                .live()
                .is_none_or(|live| scope.endpoint.as_ref() == Some(&live.endpoint))
    }
}

fn refused_browse(op: &str) -> CanvasReply {
    let message = "This connection is no longer available for that action. Refresh and reopen the connection.";
    let mut reply = CanvasReply::warning(message);
    if matches!(op, "ads_tags_add" | "ads_tag_remove") {
        reply.result = Some(json!({
            "operation": if op == "ads_tag_remove" { "remove" } else { "add" },
            "applied": false, "addedCount": 0, "removedCount": 0,
            "restartRequired": false, "ports": [], "summary": message,
        }));
    }
    reply
}

/// Performs one canvas action. A missing, stale or mismatched form destination refuses the
/// action before the form handler can touch any project or runtime.
///
/// # Errors
///
/// The action is unknown or its arguments do not decode.
pub fn act(request: &CanvasActRequest) -> Result<CanvasReply, ReplyError> {
    // A discovery pane has no connection. A pane opened from a node must still name a
    // supported action on that exact connection in the current drawing.
    if matches!(
        request.op.as_str(),
        "ads_add_device"
            | "expose"
            | "ethercat_channels"
            | "opcua_add"
            | "ads_tags_import"
            | "ads_tags_add"
            | "ads_tag_remove"
    ) {
        let valid = if request.args.get("connection").is_some() {
            BrowseWrite::deserialize(&request.args).is_ok_and(|write| write.accepts(request))
        } else if request.args.get("runtime_id").is_some() {
            DiscoveryWrite::deserialize(&request.args).is_ok_and(|write| write.accepts(request))
        } else {
            // Callers outside the canvas have no drawing.
            request.args.get("form_scope").is_none()
        };
        if !valid {
            return Ok(refused_browse(&request.op));
        }
    }
    // With no live endpoint the handlers return their specific connection guidance.
    if matches!(request.op.as_str(), "comm_apply" | "comm_test") && request.live().is_none() {
        return super::act::act(request);
    }
    if matches!(
        request.op.as_str(),
        "comm_apply" | "comm_test" | "comm_save"
    ) {
        let protocol = request.args["protocol"]
            .as_str()
            .and_then(comm::protocol_id)
            .unwrap_or_default();
        let accepted = Submission::deserialize(&request.args)
            .is_ok_and(|form| form.form_scope.accepts(&form, request, &protocol));
        if !accepted {
            return Ok(comm::wrong_owner(&protocol));
        }
    }
    super::act::act(request)
}
