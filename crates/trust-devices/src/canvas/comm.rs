//! A setup form of the canvas applied or tested at the runtime that serves its live data, or saved
//! into the open project's files (specification 25 §5.4, §5.9 and §5.10).
//!
//! The form's values are converted here by their fields' schema types, and a field whose
//! `visible_when` predicate does not hold is left out (`panes::forms::coerce_submission`). The
//! runtime's own `comm.apply` and `comm.test` check the converted values; a secret is never sent
//! over plain TCP to another computer (`actions::write::secret_refusal`); and a failed OPC UA
//! client test answers the server's recovery text.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::act::{CanvasActRequest, CanvasReply};
use super::local;
use crate::actions::config::test_message;
use crate::actions::write;
use crate::panes::forms::{coerce_submission, Catalog, CatalogProtocol};
use crate::texts::forms as texts;
use crate::topology::{self, SIMULATOR_FALLBACK_ID};
use crate::view::types::FieldError;

#[cfg(test)]
mod form_scope_tests;

/// The wait for the runtime's answer to `comm.apply` and `comm.test`.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);

/// The arguments of `comm_apply`, `comm_test` and `comm_save`: the form's protocol, its action, the
/// canvas node of the connection it edits and whether that connection is the open project's, and
/// either the values typed into the form with the catalog that describes them, or parameters that
/// already have their types (a connection's saved configuration).
#[derive(Debug, Deserialize)]
pub(super) struct FormArgs {
    #[serde(default)]
    protocol: String,
    #[serde(default)]
    action: String,
    /// The canvas node of the connection that the inspector's form edits; none for the add form.
    #[serde(default)]
    connection: Option<String>,
    /// Whether this runtime can edit the connection, as the canvas's view says
    /// (`FleetEndpointView::project`, specification 25 §5.9).
    #[serde(default)]
    project: bool,
    /// The values typed into the form, by field ID, as the form holds them.
    #[serde(default)]
    values: Option<Map<String, Value>>,
    /// Parameters that already have their types.
    #[serde(default)]
    params: Value,
    /// The parameters that the canvas showed of the connection that the form edits, as its view
    /// gave them (`FleetEndpointView::params`): while the project's runtime runs, the ones that it
    /// reported, which `Apply to running runtime` names so that the runtime checks that the
    /// connection still has them (specification 25 §5.9).
    #[serde(default)]
    expected_params: Option<Value>,
    /// The parameters that the open project's files held of that connection when the canvas showed
    /// it (`FleetEndpointView::project_params`), which a write into those files names; without
    /// them it names `expected_params` (specification 25 §5.9).
    #[serde(default)]
    project_params: Option<Value>,
    /// The `comm.schema` answer that the canvas shows its forms from.
    #[serde(default)]
    schema: Option<Value>,
    /// The canvas node of the runtime that the form saves to.
    #[serde(default)]
    runtime_id: Option<String>,
}

/// `comm_apply`: sends the form's `comm.apply` to the runtime that serves the live data, for the
/// configured connection that the form names, which it leaves on or off as it is ([`live_action`]),
/// or as the add form's ([`target`]), and answers the runtime's result with, as `node_id`, the node
/// of the connection it wrote ([`name_node`]). A form without a protocol does nothing; a form that
/// [`target`] refuses sends nothing (specification 25 §5.9).
pub(super) fn apply(request: &CanvasActRequest, args: &FormArgs) -> CanvasReply {
    let Some(protocol) = protocol_id(&args.protocol) else {
        return CanvasReply::nothing();
    };
    let Some(runtime) = request.live() else {
        return answered(blocked(&protocol, texts::APPLY_NEEDS_REACHABLE));
    };
    let target = match target(args, &protocol) {
        Ok(target) => target,
        Err(reason) => return answered(blocked(&protocol, reason)),
    };
    let params = match form_params(&protocol, args) {
        Ok(params) => params,
        Err(refused) => return answered(refused),
    };
    let action = live_action(
        form_action(&args.action, &target, &protocol, args.schema.as_ref()),
        &target,
    );
    let payload = apply_payload(
        &protocol,
        &action,
        &params,
        &target,
        args.expected_params.as_ref(),
    );
    if let Some(field) = write::secret_refusal(&runtime.endpoint, "comm.apply", &payload) {
        return answered(secret_blocked(&protocol, &field));
    }
    let mut result = write::send_with_token(
        &runtime.endpoint,
        runtime.token.as_deref(),
        "comm.apply",
        &payload,
        REQUEST_TIMEOUT,
    )
    .unwrap_or_else(|reason| blocked(&protocol, &reason));
    if result.get("applied").and_then(Value::as_bool) == Some(true) && action != "remove" {
        name_node(&mut result, &target, args.runtime_id.as_deref());
    }
    answered(result)
}

/// `comm_test`: sends the form's `comm.test` to the runtime that serves the live data and answers
/// the test's result: `test_ok` with the runtime's detail, else `blocked` with the detail or, for
/// a failed OPC UA client test, the server's recovery text (specification 25 §5.10). An OPC UA
/// client test tests the first of its connections, whose parameters `comm.test` reads.
pub(super) fn test(request: &CanvasActRequest, args: &FormArgs) -> CanvasReply {
    let Some(protocol) = protocol_id(&args.protocol) else {
        return CanvasReply::nothing();
    };
    let Some(runtime) = request.live() else {
        return answered(blocked(&protocol, texts::TEST_NEEDS_REACHABLE));
    };
    let params = match form_params(&protocol, args) {
        Ok(params) => tested_params(&protocol, params),
        Err(refused) => return answered(refused),
    };
    let payload = json!({ "protocol": protocol, "params": params });
    if let Some(field) = write::secret_refusal(&runtime.endpoint, "comm.test", &payload) {
        return answered(secret_blocked(&protocol, &field));
    }
    let result = match write::send_with_token(
        &runtime.endpoint,
        runtime.token.as_deref(),
        "comm.test",
        &payload,
        REQUEST_TIMEOUT,
    ) {
        Ok(answer) => {
            let ok = answer.get("ok").and_then(Value::as_bool) == Some(true);
            json!({
                "schema_version": 1,
                "protocol": protocol,
                "driver": "",
                "action": "test",
                "applied": false,
                "lifecycle_effect": if ok { "test_ok" } else { "blocked" },
                "message": test_message(&protocol, &answer),
                "field_errors": answer
                    .get("field_errors")
                    .filter(|errors| errors.is_array())
                    .cloned()
                    .unwrap_or_else(|| json!([])),
            })
        }
        Err(reason) => blocked(&protocol, &reason),
    };
    answered(result)
}

/// `comm_save`: writes the form into the open project's files with `comm.apply`, which works while
/// no runtime runs: `upsert`, `remove` or `disable` of the configured connection that the form
/// names, or the add form's `add` or `upsert` ([`target`]). It answers the result with the ID of
/// the connection it wrote and, as `node_id`, the canvas node that draws it, which the canvas
/// selects (specification 25 §5.4 and §5.9). Without an open project or a protocol it does
/// nothing; a form that [`target`] refuses writes nothing.
pub(super) fn save(request: &CanvasActRequest, args: &FormArgs) -> CanvasReply {
    let Some(protocol) = protocol_id(&args.protocol) else {
        return CanvasReply::nothing();
    };
    let Some(project) = request.project() else {
        return CanvasReply::nothing();
    };
    let target = match target(args, &protocol) {
        Ok(target) => target,
        Err(reason) => return answered(blocked(&protocol, reason)),
    };
    let params = match form_params(&protocol, args) {
        Ok(params) => params,
        Err(refused) => return answered(refused),
    };
    let action = save_action(&form_action(
        &args.action,
        &target,
        &protocol,
        args.schema.as_ref(),
    ));
    let shown = args
        .project_params
        .as_ref()
        .or(args.expected_params.as_ref());
    let payload = apply_payload(&protocol, action, &params, &target, shown);
    let mut result = match trust_runtime::control::offline_comm_apply_json(project, payload) {
        Ok(answer) => answer,
        Err(reason) => blocked(&protocol, &reason),
    };
    let applied = result.get("applied").and_then(Value::as_bool) == Some(true);
    if applied && action != "remove" {
        let saved = Saved {
            project,
            protocol: &protocol,
            params: &params,
            runtime: args.runtime_id.as_deref(),
        };
        saved.name(&mut result, &target);
    }
    CanvasReply {
        applied,
        refresh: true,
        result: Some(result),
        ..CanvasReply::nothing()
    }
}

/// The `comm.apply` payload of a form's `action` with the converted `params`: for a configured
/// `io.toml` connection, with its instance ID and `shown`, the parameters that the canvas showed of
/// it as the files or the runtime that the payload goes to reported them, so that the runtime
/// refuses the request once that connection has changed (specification 11, communication apply
/// mutation; specification 25 §5.9).
fn apply_payload(
    protocol: &str,
    action: &str,
    params: &Map<String, Value>,
    target: &Target,
    shown: Option<&Value>,
) -> Value {
    let mut payload = json!({ "protocol": protocol, "action": action, "params": params });
    if let Some(instance) = target.instance() {
        payload["instance_id"] = Value::from(instance);
        if let Some(shown) = shown.filter(|shown| shown.is_object()) {
            payload["expected_params"] = shown.clone();
        }
    }
    payload
}

/// What a form acts on.
enum Target {
    /// A configured I/O connection of `io.toml`, which `comm.apply` selects by its instance ID,
    /// `{protocol}:{index}` (specification 11, communication apply mutation), and the canvas node
    /// that draws it.
    Instance { instance: String, node: String },
    /// A configured connection of a protocol that one section of the project's files configures
    /// (`runtime.toml` and the others), which `comm.apply` finds by its protocol, and the canvas
    /// node that draws it.
    Section { node: String },
    /// A connection that the form adds.
    New,
}

impl Target {
    /// The instance ID that the action names: an `io.toml` connection's.
    fn instance(&self) -> Option<&str> {
        match self {
            Self::Instance { instance, .. } => Some(instance.as_str()),
            Self::Section { .. } | Self::New => None,
        }
    }
}

/// What the form acts on (specification 25 §5.9; specification 11, communication apply mutation),
/// or the reason it is refused, when nothing is written or sent:
///
/// - The add form names no connection, and a connection that the drawn simulator shows before it
///   is saved is added as the add form adds it: a new connection, which cannot be removed or
///   disabled.
/// - A connection of another runtime than the form's owner is refused.
/// - An `io.toml` connection is the instance that its node names: the connection key of its
///   identity under a runtime or, on the drawn simulator, the instance ID that is its node. Any
///   other node is refused.
/// - A connection of a protocol that one section of the project's files configures is that
///   section.
fn target(args: &FormArgs, protocol: &str) -> Result<Target, &'static str> {
    let saved = args
        .connection
        .as_deref()
        .map(str::trim)
        .filter(|node| !node.is_empty() && !local::unsaved(node));
    let Some(node) = saved else {
        return if removes_or_disables(&args.action) {
            Err(texts::CONNECTION_NOT_SAVED)
        } else {
            Ok(Target::New)
        };
    };
    if !args.project {
        return Err(texts::CONNECTION_OF_ANOTHER_RUNTIME);
    }
    if !io_driver(protocol, args.schema.as_ref()) {
        return Ok(Target::Section {
            node: node.to_owned(),
        });
    }
    let Some(instance) = topology::connection_instance_id(node).or_else(|| instance_id(node))
    else {
        return Err(texts::CONNECTION_NOT_IDENTIFIED);
    };
    Ok(Target::Instance {
        instance,
        node: node.to_owned(),
    })
}

/// Whether `action` removes or disables a connection.
fn removes_or_disables(action: &str) -> bool {
    matches!(action.trim().to_lowercase().as_str(), "remove" | "disable")
}

/// Whether `comm.apply` writes `protocol` as an I/O driver of `io.toml`, whose connections it
/// selects by their instance ID: as the catalog's `config_home` says, and also when the catalog
/// does not say, so that a connection is never written without its instance on a guess.
fn io_driver(protocol: &str, schema: Option<&Value>) -> bool {
    described(protocol, schema)
        .and_then(|entry| entry.get("config_home"))
        .and_then(Value::as_str)
        .is_none_or(|home| home == "io.toml")
}

/// The catalog's entry of `protocol` in the `comm.schema` answer `schema`.
fn described<'a>(protocol: &str, schema: Option<&'a Value>) -> Option<&'a Value> {
    schema?
        .get("protocols")?
        .as_array()?
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(protocol))
}

/// `node` when it is an instance ID, `{protocol}:{index}`: the node of a connection on the drawn
/// simulator, which the catalog names (`saved_node`).
pub(super) fn instance_id(node: &str) -> Option<String> {
    let (protocol, index) = node.rsplit_once(':')?;
    let protocol_like = !protocol.is_empty()
        && protocol
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    (protocol_like && index.parse::<usize>().is_ok()).then(|| node.to_owned())
}

/// What names the connection that a save wrote: the project, the form's protocol and parameters,
/// and the canvas node of the runtime that the add form saves to.
struct Saved<'a> {
    project: &'a Path,
    protocol: &'a str,
    params: &'a Map<String, Value>,
    runtime: Option<&'a str>,
}

impl Saved<'_> {
    /// Names in `result` the connection that the save wrote when the runtime's answer names none:
    /// the `io.toml` instance that the form named, else the one that [`saved_connection`] finds.
    /// Then names the node that draws it ([`name_node`]).
    fn name(&self, result: &mut Value, target: &Target) {
        let named = result
            .get("instance_id")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.trim().is_empty());
        if !named {
            let instance = match target {
                Target::Instance { instance, .. } => Some(instance.clone()),
                Target::Section { .. } | Target::New => {
                    saved_connection(self.project, self.protocol, self.params)
                }
            };
            if let Some(instance) = instance {
                result["instance_id"] = Value::String(instance);
            }
        }
        name_node(result, target, self.runtime);
    }
}

/// Names in `result`, as `node_id`, the canvas node that draws the connection that a form's save or
/// apply wrote, which the canvas selects: the configured connection's own node, else, for the add
/// form, the node of the connection that `result` names (`instance_id`) under the runtime node
/// `runtime` that the form adds to (specification 25 §5.4 and §5.9), so that the add form's
/// device is added once and its second Save or Apply edits it.
fn name_node(result: &mut Value, target: &Target, runtime: Option<&str>) {
    let node = match target {
        Target::Instance { node, .. } | Target::Section { node } => Some(node.clone()),
        Target::New => result
            .get("instance_id")
            .and_then(Value::as_str)
            .zip(runtime)
            .and_then(|(instance, runtime)| saved_node(runtime, instance)),
    };
    if let Some(node) = node {
        result["node_id"] = Value::String(node);
    }
}

/// The canvas node that draws the connection `instance` (`{protocol}:{index}`, specification 11
/// §6.8.1a) of the runtime node `runtime`: the connection's owner-scoped identity under a runtime
/// that a report or the configuration gives (`topology::connection_id`), and the catalog's own ID
/// on the drawn simulator, whose connections the catalog names. `None` for any other node.
pub(super) fn saved_node(runtime: &str, instance: &str) -> Option<String> {
    if runtime == SIMULATOR_FALLBACK_ID {
        return Some(instance.to_owned());
    }
    if runtime.starts_with("managed:") {
        // A stopped managed runtime has a registry identity, not a reported owner tuple.
        let owner = topology::encode(&[
            Some("runtime"),
            Some("host:managed-local"),
            None,
            Some(runtime),
        ]);
        return topology::connection_id(&owner, instance);
    }
    topology::connection_id(runtime, instance)
}

/// The form's parameters: its typed values converted by the catalog's description of `protocol`
/// (specification 25 §5.9), else the parameters that already have their types. A value that does
/// not fit its field, or a form whose catalog does not describe its protocol, is the blocked
/// result that names why.
fn form_params(protocol: &str, args: &FormArgs) -> Result<Map<String, Value>, Value> {
    let Some(values) = &args.values else {
        return Ok(match &args.params {
            Value::Object(params) => params.clone(),
            _ => Map::new(),
        });
    };
    let Some(schema) = args
        .schema
        .as_ref()
        .and_then(Catalog::parse)
        .and_then(|catalog| catalog.protocol(protocol).cloned())
    else {
        return Err(blocked(protocol, texts::NO_NATIVE_SCHEMA));
    };
    coerce_submission(&schema, values).map_err(|errors| fields_blocked(protocol, &errors))
}

/// The parameters that `comm.test` tests: an OPC UA client's first connection when it holds a list
/// of them, else the parameters themselves.
pub(super) fn tested_params(protocol: &str, params: Map<String, Value>) -> Map<String, Value> {
    if protocol != "opcua_client" {
        return params;
    }
    match params
        .get("connections")
        .and_then(Value::as_array)
        .and_then(|connections| connections.first())
        .and_then(Value::as_object)
    {
        Some(first) => first.clone(),
        None => params,
    }
}

/// The project-local ID (`{protocol}:{index}`) of the connection that a save wrote when the
/// runtime's answer names none (specification 25 §5.4): the one connection of `protocol` in the
/// project's configuration that [`unambiguous`] names.
fn saved_connection(project: &Path, protocol: &str, params: &Map<String, Value>) -> Option<String> {
    let topology = trust_runtime::control::offline_fleet_topology_json(project).ok()?;
    let raw = unambiguous(&endpoints_of(&topology, protocol), params)?;
    instance_of(&topology, &raw)
}

/// The project-local ID of the connection whose raw endpoint ID in `topology` is `raw`: the raw ID
/// after `endpoint:<runtime ID>:`, with `:0` for the first connection of its protocol, which the
/// raw ID does not number (specification 11, "Offline communication operation and fleet-topology
/// truth").
pub(super) fn instance_of(topology: &Value, raw: &str) -> Option<String> {
    let list = |value: &Value, key: &str| -> Vec<Value> {
        value
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    list(topology, "hosts")
        .iter()
        .flat_map(|host| {
            let mut runtimes = list(host, "runtimes");
            for container in list(host, "containers") {
                runtimes.extend(list(&container, "runtimes"));
            }
            runtimes
        })
        .find_map(|runtime| {
            let runtime_id = runtime.get("runtime_id")?.as_str()?.to_owned();
            let key = raw
                .strip_prefix("endpoint:")?
                .strip_prefix(runtime_id.as_str())?
                .strip_prefix(':')?;
            Some(if key.contains(':') {
                key.to_owned()
            } else {
                format!("{key}:0")
            })
        })
}

/// The connections of `protocol` in `topology` (a `fleet.topology` report): on each computer, the
/// runtimes outside containers, then those in its containers, each connection in its order.
pub(super) fn endpoints_of<'a>(topology: &'a Value, protocol: &str) -> Vec<&'a Map<String, Value>> {
    let list = |value: &'a Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    list(topology, "hosts")
        .flat_map(|host| {
            list(host, "runtimes").chain(
                list(host, "containers").flat_map(move |container| list(container, "runtimes")),
            )
        })
        .flat_map(|runtime| list(runtime, "endpoints"))
        .filter_map(Value::as_object)
        .filter(|endpoint| endpoint.get("protocol").and_then(Value::as_str) == Some(protocol))
        .collect()
}

/// The ID of the connection among `endpoints` that a save of `params` wrote, only when that is
/// unambiguous (specification 25 §5.4): the one connection whose saved parameters agree with every
/// submitted value they hold, else the only connection. More than one candidate names none.
pub(super) fn unambiguous(
    endpoints: &[&Map<String, Value>],
    params: &Map<String, Value>,
) -> Option<String> {
    let matching: Vec<&Map<String, Value>> = endpoints
        .iter()
        .copied()
        .filter(|endpoint| {
            endpoint
                .get("params")
                .and_then(Value::as_object)
                .is_some_and(|saved| agrees(saved, params))
        })
        .collect();
    let only = match (matching.as_slice(), endpoints) {
        ([one], _) | ([], [one]) => *one,
        _ => return None,
    };
    only.get("id").and_then(Value::as_str).map(str::to_owned)
}

/// Whether every submitted value that the saved parameters hold equals the saved one.
fn agrees(saved: &Map<String, Value>, submitted: &Map<String, Value>) -> bool {
    submitted
        .iter()
        .all(|(key, value)| saved.get(key).is_none_or(|known| known == value))
}

/// The protocol ID a form names: trimmed, `-` as `_`, in lower case; `None` when blank.
pub(super) fn protocol_id(protocol: &str) -> Option<String> {
    let id = protocol.trim().replace('-', "_").to_lowercase();
    (!id.is_empty()).then_some(id)
}

/// The action that applies a form: the one it names, trimmed and in lower case; without one, the
/// add form's action for the protocol, as the panel chooses it
/// ([`CatalogProtocol::add_form_action`]), and `upsert` for a protocol that the catalog does not
/// describe.
pub(super) fn apply_action(action: &str, protocol: &str, schema: Option<&Value>) -> String {
    let action = action.trim().to_lowercase();
    if !action.is_empty() {
        return action;
    }
    described(protocol, schema)
        .and_then(CatalogProtocol::parse)
        .map_or("upsert", |protocol| protocol.add_form_action())
        .to_owned()
}

/// The action that a form applies to `target` (specification 25 §5.9): for a new connection the
/// add form's, which [`apply_action`] chooses; for a configured connection the action named, else
/// `upsert`.
fn form_action(action: &str, target: &Target, protocol: &str, schema: Option<&Value>) -> String {
    match target {
        Target::New => apply_action("", protocol, schema),
        Target::Instance { .. } | Target::Section { .. } => {
            let named = action.trim().to_lowercase();
            if named.is_empty() {
                "upsert".to_owned()
            } else {
                named
            }
        }
    }
}

/// The action of `Apply to running runtime` (specification 25 §5.9): `edit` of a configured I/O
/// connection whose form names `upsert`, which keeps its `enabled`, so that applying a disabled
/// connection's values does not turn it on; otherwise `action`, as [`form_action`] chose it.
fn live_action(action: String, target: &Target) -> String {
    if matches!(target, Target::Instance { .. }) && action == "upsert" {
        "edit".to_owned()
    } else {
        action
    }
}

/// The action of a save: `add`, `remove` and `disable` as chosen, any other `upsert`.
fn save_action(action: &str) -> &'static str {
    match action {
        "add" => "add",
        "remove" => "remove",
        "disable" => "disable",
        _ => "upsert",
    }
}

/// Report an ownership mismatch through the same form result as a refused submission.
pub(super) fn wrong_owner(protocol: &str) -> CanvasReply {
    answered(blocked(
        protocol,
        "This form no longer matches the runtime or its available actions. Refresh and reopen the connection.",
    ))
}

/// A form result that applied nothing, with `message`.
fn blocked(protocol: &str, message: &str) -> Value {
    json!({
        "schema_version": 1,
        "protocol": protocol,
        "driver": "",
        "action": "upsert",
        "applied": false,
        "lifecycle_effect": "blocked",
        "message": message,
        "field_errors": [],
    })
}

/// The result of a form whose values do not fit their fields: each refused field with its reason.
fn fields_blocked(protocol: &str, errors: &[FieldError]) -> Value {
    let mut result = blocked(protocol, texts::FIX_HIGHLIGHTED_FIELDS);
    result["field_errors"] = Value::Array(
        errors
            .iter()
            .map(|error| json!({ "field": error.field, "message": error.message }))
            .collect(),
    );
    result
}

/// The result of a form whose secret `field` was not sent (specification 25 §5.9).
fn secret_blocked(protocol: &str, field: &str) -> Value {
    write::secret_blocked_answer(&json!({ "protocol": protocol, "action": "upsert" }), field)
}

/// The reply that hands `result` to the form and reads the data again.
fn answered(result: Value) -> CanvasReply {
    CanvasReply {
        applied: result.get("applied").and_then(Value::as_bool) == Some(true),
        refresh: true,
        result: Some(result),
        ..CanvasReply::nothing()
    }
}
