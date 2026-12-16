//! The connection plans of the canvas, each written into the open project's files with
//! `comm.apply` (specification 25 §5.2, §5.4 and §5.8): globals exposed through the server that
//! owns them, the `EtherCAT` channel selection, and an OPC UA client connection built from the
//! browsed nodes. The planners are the panel engine's own (`actions::plans`).
//!
//! Expose and the channel selection change the connection whose pane they came from, as its
//! inspector's form does (specification 25 §5.8 and §5.9): Expose adds globals to the lists of the
//! server's section as the project's files store it, with `comm.apply` `expose`, which keeps the
//! rest of the section; the channel selection writes a bus by its `io.toml` instance, with the
//! parameters that the canvas showed of it, so that `comm.apply` writes that bus and refuses one
//! that has changed since.

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::act::{CanvasActRequest, CanvasReply};
use super::comm::{endpoints_of, instance_id, instance_of};
use crate::actions::plans::{
    ethercat_selection, ethercat_selection_with, expose_params, expose_request, opcua_connection,
};
use crate::texts::connections::protocol_name;
use crate::texts::forms as form_texts;
use crate::texts::plans as texts;
use crate::topology;

/// The connection whose browse pane a plan came from, as the canvas's view gave it to the pane
/// (`FleetEndpointView`; specification 25 §5.8 and §5.9): the node that draws it, whether it is
/// one of the open project's own runtime, and its parameters as the running runtime reported them
/// and as the project's files held them. The pane of a `SubDevice` that a search found came from
/// none.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Source {
    /// The canvas node of the connection.
    #[serde(default)]
    connection: Option<String>,
    /// Whether it is one of the open project's own runtime (`FleetEndpointView::project`).
    #[serde(default)]
    project: bool,
    /// Its parameters as the canvas showed them (`FleetEndpointView::params`): while the project's
    /// runtime runs, the ones that the runtime reported.
    #[serde(default)]
    expected_params: Option<Value>,
    /// The parameters that the open project's files held of it when the canvas showed it
    /// (`FleetEndpointView::project_params`).
    #[serde(default)]
    project_params: Option<Value>,
}

impl Source {
    /// The node of the connection, when the pane came from one.
    fn node(&self) -> Option<&str> {
        self.connection
            .as_deref()
            .map(str::trim)
            .filter(|node| !node.is_empty())
    }

    /// Whether the pane came from a connection of another runtime than the open project's own,
    /// whose files a plan does not write (specification 25 §5.8).
    fn of_another_runtime(&self) -> bool {
        self.node().is_some() && !self.project
    }

    /// The parameters that the canvas showed of the connection as a write into the project's files
    /// names them: the ones that the files held, else, for a connection that only the running
    /// runtime reports, the runtime's (specification 25 §5.9).
    fn shown(&self) -> Option<Map<String, Value>> {
        self.project_params
            .as_ref()
            .or(self.expected_params.as_ref())
            .and_then(Value::as_object)
            .cloned()
    }
}

/// The arguments of `expose`: the server's protocol, the chosen globals, whether they are writable,
/// and the server whose pane they were chosen in.
#[derive(Debug, Deserialize)]
pub(super) struct ExposeArgs {
    #[serde(default)]
    protocol: String,
    #[serde(default)]
    paths: Vec<Value>,
    #[serde(default)]
    writable: bool,
    #[serde(flatten)]
    source: Source,
}

/// The arguments of `ethercat_channels`: the chosen channels, the bus whose pane they were chosen
/// in, and the browsed target, whose `adapter` names the bus of a `SubDevice` that a search found.
#[derive(Debug, Deserialize)]
pub(super) struct EthercatArgs {
    #[serde(default)]
    target: Map<String, Value>,
    #[serde(default)]
    paths: Vec<Value>,
    #[serde(flatten)]
    source: Source,
}
/// The arguments of `opcua_add`: the browsed server, its label, the chosen nodes and whether they
/// are writable.
#[derive(Debug, Deserialize)]
pub(super) struct OpcuaArgs {
    #[serde(default)]
    target: Map<String, Value>,
    #[serde(default)]
    label: String,
    #[serde(default)]
    nodes: Vec<Value>,
    #[serde(default)]
    writable: bool,
}

/// `expose`: adds the chosen globals to the lists of the server whose pane they were chosen in, in
/// the section that the open project's files store for it, with `comm.apply` `expose`, which keeps
/// the rest of the section, the server's login and client routes among them (specification 25
/// §5.8; specification 11, "Communication apply mutation and security"). A server of another
/// runtime than the open project's own is refused, and so is every server while the project's files
/// cannot be read. A server that only the running runtime reports, whose section the files do not
/// store, is written into them from the runtime's parameters.
pub(super) fn expose(request: &CanvasActRequest, args: &ExposeArgs) -> CanvasReply {
    let protocol = args.protocol.trim();
    let paths = strings(&args.paths, false);
    let Some(project) = request.project() else {
        return CanvasReply::nothing();
    };
    if protocol.is_empty() || paths.is_empty() {
        return CanvasReply::nothing();
    }
    if args.source.of_another_runtime() {
        return CanvasReply::warning(form_texts::CONNECTION_OF_ANOTHER_RUNTIME);
    }
    if let Err(reason) = trust_runtime::control::offline_fleet_topology_json(project) {
        return CanvasReply::warning(texts::expose_failed(Some(&reason)));
    }
    let plan = expose_request(protocol, &paths, args.writable);
    let answer = match trust_runtime::control::offline_comm_apply_json(
        project,
        json!({ "protocol": protocol, "action": "expose", "params": plan.params }),
    ) {
        Ok(answer) => answer,
        Err(reason) => return CanvasReply::warning(texts::expose_failed(Some(&reason))),
    };
    // `comm.apply` refuses the `expose` of a server on `protocol` only where `runtime.toml` stores
    // no section for it (specification 11).
    let applied = if refuses_field(&answer, "protocol") {
        let Some(current) = args
            .source
            .expected_params
            .as_ref()
            .and_then(Value::as_object)
        else {
            return CanvasReply::warning(texts::expose_not_configured(&protocol_name(protocol)));
        };
        let reported = expose_params(current, &paths, args.writable);
        apply_offline(project, protocol, "upsert", &reported.params)
    } else {
        outcome(answer)
    };
    match applied {
        Applied::Ok(answer) => CanvasReply::done(texts::exposed(
            protocol,
            plan.names.len(),
            restart_required(&answer),
        )),
        Applied::Failed(reason) => CanvasReply::warning(texts::expose_failed(reason.as_deref())),
    }
}

/// `ethercat_channels`: adds the chosen channels to the selection of the bus whose pane they were
/// chosen in ([`Bus::of`]; [`ethercat_selection_with`]), from the parameters that the canvas
/// showed of it, as an edit of its `io.toml`
/// instance that keeps whether it is enabled and that `comm.apply` refuses once the bus no longer
/// has those parameters (specification 25 §5.8).
pub(super) fn ethercat_channels(request: &CanvasActRequest, args: &EthercatArgs) -> CanvasReply {
    let paths = strings(&args.paths, true);
    let Some(project) = request.project() else {
        return CanvasReply::nothing();
    };
    if paths.is_empty() {
        return CanvasReply::nothing();
    }
    let bus = match Bus::of(project, &args.source, &args.target) {
        Ok(bus) => bus,
        Err(NoBus::Refused(refusal)) => return CanvasReply::warning(refusal),
        Err(NoBus::Unreadable(reason)) => {
            return CanvasReply::warning(texts::ethercat_failed(Some(&reason)))
        }
    };
    let chosen = ethercat_selection(&paths);
    let mut params = bus.params.clone();
    params.insert(
        "selected_channels".to_owned(),
        json!(ethercat_selection_with(
            bus.params.get("selected_channels"),
            &chosen
        )),
    );
    let request = json!({
        "protocol": "ethercat",
        "action": "edit",
        "instance_id": bus.instance,
        "expected_params": bus.params,
        "params": params,
    });
    match apply_request(project, request) {
        Applied::Ok(answer) => CanvasReply::done(texts::ethercat_selected(
            chosen.len(),
            restart_required(&answer),
        )),
        Applied::Failed(reason) => CanvasReply::warning(texts::ethercat_failed(reason.as_deref())),
    }
}

/// The `EtherCAT` bus of a pane, on which its chosen channels are written and whose channels its
/// `Browse channels` lists: its `io.toml` instance (`{protocol}:{index}`) and its parameters as the
/// canvas showed them, from which the channels are written and which `comm.apply` checks that the
/// bus still has.
pub(super) struct Bus {
    pub(super) instance: String,
    params: Map<String, Value>,
}

/// Why a pane has no bus (specification 25 §5.8).
pub(super) enum NoBus {
    /// The pane's refusal, a sentence that says why.
    Refused(String),
    /// The project's files could not be read: the reason.
    Unreadable(String),
}

impl Bus {
    /// The bus of the pane that came from `source` with the target `target`: the connection that
    /// the pane came from, else the bus of the project's files on the adapter of the `SubDevice`
    /// that a search found (specification 25 §5.8 and §5.9).
    ///
    /// # Errors
    ///
    /// Why the pane has none; nothing is then written or browsed.
    pub(super) fn of(
        project: &Path,
        source: &Source,
        target: &Map<String, Value>,
    ) -> Result<Self, NoBus> {
        match source.node() {
            Some(node) => Self::drawn(node, source).map_err(NoBus::Refused),
            None => Self::on_adapter(project, target),
        }
    }

    /// The bus that the canvas node `node` draws, with the parameters that the canvas showed of it:
    /// refused when it is of another runtime than the open project's own, or when the node names no
    /// `io.toml` instance.
    fn drawn(node: &str, source: &Source) -> Result<Self, String> {
        if !source.project {
            return Err(form_texts::CONNECTION_OF_ANOTHER_RUNTIME.to_owned());
        }
        let instance = topology::connection_instance_id(node)
            .or_else(|| instance_id(node))
            .ok_or_else(|| form_texts::CONNECTION_NOT_IDENTIFIED.to_owned())?;
        let params = source
            .shown()
            .ok_or_else(|| texts::ETHERCAT_NOT_CONFIGURED.to_owned())?;
        Ok(Self { instance, params })
    }

    /// The one bus of the open project's files on the adapter of `target`, a `SubDevice` that a
    /// search found, as the files hold it.
    fn on_adapter(project: &Path, target: &Map<String, Value>) -> Result<Self, NoBus> {
        let refused = NoBus::Refused;
        let adapter = target
            .get("adapter")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|adapter| !adapter.is_empty())
            .ok_or_else(|| refused(texts::ETHERCAT_NOT_CONFIGURED.to_owned()))?;
        let topology = trust_runtime::control::offline_fleet_topology_json(project)
            .map_err(NoBus::Unreadable)?;
        let on_adapter: Vec<&Map<String, Value>> = endpoints_of(&topology, "ethercat")
            .into_iter()
            .filter(|bus| {
                bus.get("params")
                    .and_then(|params| params.get("adapter"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    == Some(adapter)
            })
            .collect();
        let bus = match on_adapter.as_slice() {
            [bus] => *bus,
            [] => return Err(refused(texts::ethercat_no_bus_on_adapter(adapter))),
            _ => return Err(refused(texts::ethercat_several_buses_on_adapter(adapter))),
        };
        let instance = bus
            .get("id")
            .and_then(Value::as_str)
            .and_then(|raw| instance_of(&topology, raw))
            .ok_or_else(|| refused(form_texts::CONNECTION_NOT_IDENTIFIED.to_owned()))?;
        let params = bus
            .get("params")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        Ok(Self { instance, params })
    }
}

/// `opcua_add`: builds an OPC UA client connection from the chosen nodes and adds it. Nodes that
/// cannot be saved, or a server without an endpoint URL, add nothing.
pub(super) fn opcua_add(request: &CanvasActRequest, args: &OpcuaArgs) -> CanvasReply {
    let Some(project) = request.project() else {
        return CanvasReply::nothing();
    };
    let Some(connection) = opcua_connection(&args.target, &args.label, &args.nodes, args.writable)
    else {
        return CanvasReply::nothing();
    };
    let points = connection
        .get("points")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    match apply_offline(
        project,
        "opcua_client",
        "add",
        &connections(vec![connection]),
    ) {
        Applied::Ok(answer) => {
            CanvasReply::done(texts::opcua_added(points, restart_required(&answer)))
        }
        Applied::Failed(reason) => CanvasReply::warning(texts::opcua_failed(reason.as_deref())),
    }
}

/// What one offline `comm.apply` did.
pub(super) enum Applied {
    /// It was applied; the answer.
    Ok(Value),
    /// It was not: the refused fields' messages, else the answer's message or the failure.
    Failed(Option<String>),
}

/// Writes one `comm.apply` of `action` with `params` into the open project's files, as
/// `trust-runtime comm apply` does.
pub(super) fn apply_offline(
    project: &Path,
    protocol: &str,
    action: &str,
    params: &Map<String, Value>,
) -> Applied {
    apply_request(
        project,
        json!({ "protocol": protocol, "action": action, "params": params }),
    )
}

/// Writes the `comm.apply` request `request` into the open project's files, as
/// `trust-runtime comm apply` does.
fn apply_request(project: &Path, request: Value) -> Applied {
    match trust_runtime::control::offline_comm_apply_json(project, request) {
        Err(reason) => Applied::Failed(Some(reason)),
        Ok(answer) => outcome(answer),
    }
}

/// What the `comm.apply` answer `answer` says was done.
fn outcome(answer: Value) -> Applied {
    let fields: Vec<&str> = answer
        .get("field_errors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|error| error.get("message").and_then(Value::as_str))
        .collect();
    if !fields.is_empty() {
        Applied::Failed(Some(fields.join("; ")))
    } else if answer.get("applied").and_then(Value::as_bool) == Some(true) {
        Applied::Ok(answer)
    } else {
        Applied::Failed(
            answer
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_owned),
        )
    }
}

/// Whether the `comm.apply` answer `answer` refuses the field `field` of its request.
fn refuses_field(answer: &Value, field: &str) -> bool {
    answer
        .get("field_errors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|error| error.get("field").and_then(Value::as_str) == Some(field))
}

/// The `params` of a client add: the new connections, enabled.
pub(super) fn connections(connections: Vec<Value>) -> Map<String, Value> {
    let mut params = Map::new();
    params.insert("enabled".to_owned(), Value::Bool(true));
    params.insert("connections".to_owned(), Value::Array(connections));
    params
}

/// Whether the runtime must restart to apply the change.
fn restart_required(answer: &Value) -> bool {
    answer.get("lifecycle_effect").and_then(Value::as_str) == Some("restart_required")
}

/// The texts among `values`; with `non_empty`, only those that are not blank.
fn strings(values: &[Value], non_empty: bool) -> Vec<String> {
    values
        .iter()
        .filter_map(Value::as_str)
        .filter(|text| !non_empty || !text.trim().is_empty())
        .map(str::to_owned)
        .collect()
}
