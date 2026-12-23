//! The form and connection actions of the panel's `act`: open a form, validate it, save it, and
//! remove, disable or enable a connection. Each one writes through the one write path of `write`,
//! which resolves the runtime it writes to from what the session last showed and sends the matching
//! `comm.apply` (specification 25 §5.4, §5.9 and §5.14).
//!
//! - `form.open`: the form that [`panes::forms`] builds from the session's
//!   runtime, or an error naming the protocol.
//! - `form.validate`: `comm.apply` `validate`, whose field errors are the notice's, and nothing is
//!   written.
//! - `connection.save`: `add`, `upsert` or `edit`; a success names the runtime's message, selects
//!   the written connection, closes the pane and refreshes now.
//! - `connection.test`: `comm.test` from where the program reaches the device, answered in the pane
//!   that asked; a runtime of another computer makes it itself and must answer.
//! - `connection.remove`, `connection.disable` and `connection.enable`: the matching action for
//!   the connection's instance ID.
//!
//! Every notice names the pane that started the action (specification 25 §5.13).

use serde_json::{json, Map, Value};
use trust_runtime::control::{comm_apply_keeps_stored_secrets, offline_comm_test_json};
use trust_runtime::security::SECRET_MARKER;

use super::computers;
use super::effects;
use super::write::{self, Asker, Target, Writes, Written};
use crate::found::usb;
use crate::panes::forms::{
    self, coerce_submission, visible, Catalog, CatalogProtocol, EditedConnection, FormInputs,
    FormRequest, Site,
};
use crate::request::ActRequest;
use crate::session::{self, KnownRuntime, Session};
use crate::settings;
use crate::texts::connections as connection_texts;
use crate::texts::forms as texts;
use crate::topology;
use crate::view::types::{ActReply, FieldError, Form, ItemId, Notice, Refresh, RuntimeRef, Tone};

/// The action's payload did not name the protocol.
const NO_PROTOCOL: &str = "The action did not name the protocol.";
/// The action's payload did not name the connection.
const NO_CONNECTION: &str = "The action did not name the connection.";
/// A form that edits a connection whose instance ID cannot be read.
const NO_INSTANCE: &str = "The action did not name the connection to edit.";

/// `form.open`: the form that the payload describes, built by [`panes::forms`]
/// from the runtime that the session last showed (specification 25 §5.4
/// and §5.14). The form names that runtime, whether it answers, the runtimes a new connection can
/// be saved to, and the catalog it serves; an edit shows the connection's current values. A
/// protocol that the catalog does not hold answers an error naming it, never a form of another
/// protocol.
#[must_use]
pub(crate) fn open(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let form_request: FormRequest = match serde_json::from_value(request.op.payload.clone()) {
        Ok(value) => value,
        Err(error) => {
            return super::error(&pane, &format!("The form request did not decode: {error}"));
        }
    };
    if let Some(setup) = form_request.setup {
        let site = Site {
            computer: form_request
                .computer
                .as_deref()
                .map(|address| computers::known(request.project.as_deref(), address)),
            user: request.host.ssh_user.as_deref(),
            ports: form_request
                .prefill
                .as_ref()
                .and_then(|prefill| prefill.get("chip")?.as_str())
                .map(usb::ports_of)
                .unwrap_or_default(),
        };
        return form_reply(forms::setup_form(setup, &form_request, &site));
    }
    let target = match write::target(session, request) {
        Ok(target) => target,
        Err(message) => return super::error(&pane, &message),
    };
    let Some(protocol) = protocol_of(request) else {
        return super::error(&pane, NO_PROTOCOL);
    };
    let edited = form_request
        .connection
        .as_deref()
        .and_then(|id| target.runtime.connection(id))
        .map(|connection| EditedConnection {
            id: connection.id.clone(),
            protocol_name: connection_texts::protocol_name(&connection.protocol),
            params: connection.params.clone(),
            params_known: connection.params_known,
            disabled: connection.disabled,
        });
    // A chooser reopens the form with the values typed so far as its prefill: only it posts values
    // to `form.open`, and a payload's own prefill wins over them (specification 25 §5.14).
    let posted = (!request.values.is_empty()).then_some(&request.values);
    let prefill = form_request.prefill.as_ref().or(posted);
    match form_of(session, &target, &protocol, prefill, edited.as_ref()) {
        Ok(form) => form_reply(form),
        Err(message) => super::error(&pane, &message),
    }
}

/// The form of `protocol` for `target`'s runtime: the form of `edited`, or the add form with
/// `prefill` (specification 25 §5.3, §5.4 and §5.14).
///
/// # Errors
///
/// The runtime serves no catalog, its catalog has no `protocol`, or the form cannot be built.
fn form_of(
    session: &Session,
    target: &Target<'_>,
    protocol: &str,
    prefill: Option<&Map<String, Value>>,
    edited: Option<&EditedConnection>,
) -> Result<Form, String> {
    let catalog = catalog_of(target.runtime)?;
    if catalog.protocol(protocol).is_none() {
        return Err(no_schema(protocol));
    }
    let runtime = runtime_ref(target.runtime);
    let choices = choices(session, target);
    let inputs = FormInputs {
        catalog,
        runtime: &runtime,
        runtime_choices: &choices,
        simulator: target.runtime.simulator,
        asks: write::asker(target.runtime).is_some(),
        prefill,
        connection: edited,
    };
    forms::connection_form(protocol, &inputs)
}

/// The runtimes that a new connection can be saved to. Two runtimes of one project, as the
/// simulator and the project's run target are, take the same files: one of them is offered, the
/// form's own when it is one of them, else the run target.
fn choices(session: &Session, target: &Target<'_>) -> Vec<RuntimeRef> {
    let offered: Vec<&KnownRuntime> = session
        .runtimes()
        .iter()
        .filter(|candidate| candidate.accepts_connections())
        .collect();
    let rank = |(index, runtime): (usize, &KnownRuntime)| {
        (runtime.id != target.runtime.id, !runtime.runs_copy, index)
    };
    offered
        .iter()
        .enumerate()
        .filter(|(index, runtime)| {
            runtime.folder.is_none()
                || !offered.iter().enumerate().any(|(other_index, other)| {
                    other.folder == runtime.folder
                        && rank((other_index, other)) < rank((*index, runtime))
                })
        })
        .map(|(_, runtime)| runtime_ref(runtime))
        .collect()
}

/// The form of the connection that `request`'s form edits, opened again on that connection as the
/// runtime's `answer` says that it now stores it: its `params`, which the form's next action names,
/// and `disabled` (specification 25 §5.9 and §5.14). `None` when the answer names no stored
/// parameters, as a remove's and a protocol section's do not, or the form names no connection.
fn reopened(
    session: &Session,
    request: &ActRequest,
    answer: &Value,
    disabled: bool,
) -> Option<Form> {
    let params = answer.get("params")?.as_object()?.clone();
    let connection = super::payload_text(&request.op.payload, "connection")?;
    let protocol = protocol_of(request)?;
    let target = write::target(session, request).ok()?;
    let edited = EditedConnection {
        id: ItemId(connection),
        protocol_name: connection_texts::protocol_name(&protocol),
        params,
        params_known: true,
        disabled,
    };
    form_of(session, &target, &protocol, None, Some(&edited)).ok()
}

/// `form.validate`: converts the values with [`coerce_submission`] and has the target check them
/// with `comm.apply` `validate`, which writes nothing. The refused fields
/// are the notice's own.
#[must_use]
pub(crate) fn validate(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let target = match write::target(session, request) {
        Ok(target) => target,
        Err(message) => return super::error(&pane, &message),
    };
    let Some(protocol) = protocol_of(request) else {
        return super::error(&pane, NO_PROTOCOL);
    };
    let schema = match schema_of(target.runtime, &protocol) {
        Ok(schema) => schema,
        Err(message) => return super::error(&pane, &message),
    };
    let params = match coerce_submission(&schema, &request.values) {
        Ok(params) => params,
        Err(errors) => return field_errors(&pane, errors),
    };
    let instance_id = instance_id(target.runtime, request);
    match send(
        request,
        &target,
        &apply_request(&protocol, "validate", instance_id.as_deref(), None, &params),
    ) {
        Sent::Answered(written) => super::reply(
            true,
            Some(super::notice(
                Tone::Ok,
                &pane,
                reply_message(&written.answer),
            )),
            Vec::new(),
            false,
            Refresh::None,
        ),
        Sent::Fields(errors) => field_errors(&pane, errors),
        Sent::Refused(message) => failure(&pane, message),
    }
}

/// `connection.save`: converts the values, sends `comm.apply` `add`, `upsert` or `edit`, and on
/// success selects the written connection without a second read of the topology.
#[must_use]
pub(crate) fn save(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(protocol) = protocol_of(request) else {
        return super::error(&pane, NO_PROTOCOL);
    };
    let target = match write::target_of(session, request, &protocol) {
        Ok(target) => target,
        Err(message) => return super::error(&pane, &message),
    };
    let schema = match schema_of(target.runtime, &protocol) {
        Ok(schema) => schema,
        Err(message) => return super::error(&pane, &message),
    };
    let mut params = match coerce_submission(&schema, &request.values) {
        Ok(params) => params,
        Err(errors) => return field_errors(&pane, errors),
    };
    let edited = super::payload_text(&request.op.payload, "connection");
    let action = if edited.is_some() {
        "edit"
    } else {
        schema.add_form_action()
    };
    let instance_id = instance_id(target.runtime, request);
    if action == "edit" && instance_id.is_none() {
        return super::error(&pane, NO_INSTANCE);
    }
    let shown = shown_params(target.runtime, request);
    if let Some(shown) = shown.as_ref().filter(|_| action == "edit") {
        keep_secrets(&schema, &request.values, shown, &mut params);
    }
    match send(
        request,
        &target,
        &apply_request(
            &protocol,
            action,
            instance_id.as_deref(),
            shown.as_ref(),
            &params,
        ),
    ) {
        Sent::Answered(written) => {
            let item = written_connection(request, &written.answer);
            // The form closes, so the notice stands in the panel of what was saved.
            let shown_in = item.as_ref().map_or_else(
                || pane.clone(),
                |item| format!("inspector:{}", item.as_str()),
            );
            super::reply(
                true,
                Some(notice_of(&shown_in, texts::SAVED, &target, &written)),
                item.map(effects::select).into_iter().collect(),
                true,
                Refresh::Now,
            )
        }
        Sent::Fields(errors) => field_errors(&pane, errors),
        Sent::Refused(message) => failure(&pane, message),
    }
}

/// Keeps in `params`, which the form's `values` give an edited connection, each secret that the user left
/// alone (specification 25 §5.9): the form shows none, so an empty one means the stored one, as `shown`
/// says that there is one. The settings of an I/O driver are replaced as a whole, so the runtime gets
/// the marker that keeps it; a client keeps what a change does not name. A login whose user name is
/// taken out goes with its password.
fn keep_secrets(
    schema: &CatalogProtocol,
    values: &Map<String, Value>,
    shown: &Value,
    params: &mut Map<String, Value>,
) {
    let empty = |params: &Map<String, Value>, key: &str| {
        let text = params.get(key).and_then(Value::as_str);
        text.is_none_or(|text| text.trim().is_empty())
    };
    let secrets = schema.fields.iter().filter(|field| field.secret);
    if !comm_apply_keeps_stored_secrets(&schema.id) {
        let user = (shown.get("username_set") == Some(&Value::Bool(true))).then_some("username");
        for key in secrets.map(|field| field.id.as_str()).chain(user) {
            if empty(params, key) {
                params.remove(key);
            }
        }
        return;
    }
    if shown.get("username").is_some() && empty(params, "username") {
        return;
    }
    for field in secrets {
        let stored = shown.get(&field.id).and_then(Value::as_str) == Some(SECRET_MARKER);
        if stored && visible(schema, field, values) && empty(params, &field.id) {
            params.insert(field.id.clone(), Value::String(SECRET_MARKER.to_owned()));
        }
    }
}

/// `connection.test`: tests what the form says now, or the saved connection, from where the program
/// reaches it (specification 25 §5.10 and §5.13): in this process for a runtime of this computer,
/// also before it was started, and by the runtime itself elsewhere. A failed OPC UA client test
/// carries the server's recovery text.
#[must_use]
pub(crate) fn test(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(protocol) = protocol_of(request) else {
        return super::error(&pane, NO_PROTOCOL);
    };
    let (runtime, tester) = match tester(session, request) {
        Ok(tester) => tester,
        Err(message) => return super::error(&pane, &message),
    };
    let params = match tested(runtime, request, &protocol) {
        Ok(params) => params,
        Err(Tested::Fields(errors)) => return field_errors(&pane, errors),
        Err(Tested::Unknown(message)) => return super::error(&pane, &message),
    };
    let sent = match &tester {
        Asker::Runtime(endpoint) => send_entry(
            request,
            endpoint,
            "comm.test",
            &json!({ "protocol": protocol, "params": params }),
        ),
        Asker::Here(folder) => classify(Written {
            answer: offline_comm_test_json(folder, &protocol, Value::Object(params)),
            copy: None,
        }),
    };
    match sent {
        Sent::Answered(Written { answer, .. }) => {
            let ok = answer.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let tone = if ok { Tone::Ok } else { Tone::Error };
            super::reply(
                ok,
                Some(super::notice(tone, &pane, test_message(&protocol, &answer))),
                Vec::new(),
                false,
                Refresh::None,
            )
        }
        Sent::Fields(errors) => field_errors(&pane, errors),
        Sent::Refused(message) => failure(&pane, message),
    }
}

/// The runtime that the payload names, and who tests for it.
fn tester<'a>(
    session: &'a Session,
    request: &ActRequest,
) -> Result<(&'a KnownRuntime, Asker), String> {
    let Some(id) = super::payload_text(&request.op.payload, "runtime") else {
        return Err(texts::NO_RUNTIME.to_owned());
    };
    let Some(runtime) = session.runtime(&id) else {
        return Err(texts::runtime_not_shown(&id));
    };
    let tester =
        write::asker(runtime).ok_or_else(|| connection_texts::TEST_NEEDS_RUNTIME.to_owned())?;
    Ok((runtime, tester))
}

/// Why there is nothing to test.
enum Tested {
    Fields(Vec<FieldError>),
    Unknown(String),
}

/// What a test reaches: what the form says now, or the connection as it is saved.
fn tested(
    runtime: &KnownRuntime,
    request: &ActRequest,
    protocol: &str,
) -> Result<Map<String, Value>, Tested> {
    if !request.values.is_empty() {
        let schema = schema_of(runtime, protocol).map_err(Tested::Unknown)?;
        return coerce_submission(&schema, &request.values).map_err(Tested::Fields);
    }
    let id = super::payload_text(&request.op.payload, "connection")
        .ok_or_else(|| Tested::Unknown(NO_CONNECTION.to_owned()))?;
    let connection = runtime
        .connection(&id)
        .ok_or_else(|| Tested::Unknown(NO_CONNECTION.to_owned()))?;
    Ok(connection.params.clone())
}

/// The text one `comm.test` answer gives, as the extension's `commTestMessage` does
/// (specification 25 §5.10): the answer's own `detail`, except a failed OPC UA client test, whose
/// error code names the server's recovery text; an unknown code keeps the answer's detail.
pub(crate) fn test_message(protocol: &str, answer: &Value) -> String {
    let detail = super::payload_text(answer, "detail").unwrap_or_default();
    if protocol != "opcua_client" || answer.get("ok").and_then(Value::as_bool) == Some(true) {
        return detail;
    }
    let code = answer
        .get("error")
        .and_then(|error| error.get("code"))
        .and_then(Value::as_str);
    match code {
        Some("endpoint_unreachable") => texts::OPCUA_UNREACHABLE.to_owned(),
        Some("auth_required") => texts::OPCUA_AUTH_REQUIRED.to_owned(),
        Some("cert_untrusted") => texts::OPCUA_CERT_UNTRUSTED.to_owned(),
        Some("client_cert_refused") => texts::OPCUA_CLIENT_REFUSED.to_owned(),
        Some("unsupported_security_profile") => texts::OPCUA_UNSUPPORTED_SECURITY.to_owned(),
        Some("browse_denied") => texts::OPCUA_BROWSE_DENIED.to_owned(),
        _ => detail,
    }
}

/// `connection.remove`: sends `comm.apply` `remove` for the connection.
#[must_use]
pub(crate) fn remove(session: &Session, request: &ActRequest) -> ActReply {
    change(session, request, "remove", false)
}

/// `connection.disable`: sends `comm.apply` `disable` for the connection.
#[must_use]
pub(crate) fn disable(session: &Session, request: &ActRequest) -> ActReply {
    change(session, request, "disable", false)
}

/// `connection.enable`: writes the connection enabled again, with the submitted values or, when
/// its panel submitted none, with the settings it has: an `upsert` of its
/// instance, which writes it enabled, where an `edit` keeps a disabled connection disabled
/// (specification 11, communication apply mutation).
#[must_use]
pub(crate) fn enable(session: &Session, request: &ActRequest) -> ActReply {
    change(session, request, "upsert", true)
}

/// One of `remove`, `disable` and `enable`: the matching `comm.apply` for the connection's
/// instance ID. `with_values` writes the converted values, which `enable` needs and the others do
/// not. A form that asked for it is opened again on what the runtime stored ([`reopened`]), disabled
/// after a disable.
fn change(session: &Session, request: &ActRequest, action: &str, with_values: bool) -> ActReply {
    let pane = super::pane(request);
    let Some(protocol) = protocol_of(request) else {
        return super::error(&pane, NO_PROTOCOL);
    };
    let target = match write::target_of(session, request, &protocol) {
        Ok(target) => target,
        Err(message) => return super::error(&pane, &message),
    };
    let Some(instance_id) = instance_id(target.runtime, request) else {
        return super::error(&pane, NO_CONNECTION);
    };
    if is_another(target.runtime, request) {
        return super::error(&pane, connection_texts::CHANGED_SINCE);
    }
    // The servers of a client are turned on and off together, by the client's own switch.
    let whole_client = action != "remove" && topology::is_client(&protocol);
    let instance_id = (!whole_client).then_some(instance_id);
    let shown = shown_params(target.runtime, request).filter(|_| !whole_client);
    let params = match (&shown, with_values) {
        (_, false) => Map::new(),
        _ if whole_client => Map::from_iter([("enabled".to_owned(), json!(true))]),
        (Some(Value::Object(stored)), true) if request.values.is_empty() => {
            let mut params = stored.clone();
            if params.contains_key("enabled") {
                params.insert("enabled".to_owned(), Value::Bool(true));
            }
            params
        }
        (_, true) => {
            let Ok(schema) = schema_of(target.runtime, &protocol) else {
                return super::error(&pane, &no_schema(&protocol));
            };
            match coerce_submission(&schema, &request.values) {
                Ok(params) => params,
                Err(errors) => return field_errors(&pane, errors),
            }
        }
    };
    match send(
        request,
        &target,
        &apply_request(
            &protocol,
            action,
            instance_id.as_deref(),
            shown.as_ref(),
            &params,
        ),
    ) {
        Sent::Answered(written) => {
            let done = match action {
                "remove" => texts::REMOVED,
                "disable" => texts::TURNED_OFF,
                _ => texts::TURNED_ON,
            };
            // What was removed has no panel any more: the notice stands in its runtime's.
            let shown_in = if action == "remove" {
                format!("inspector:{}", target.runtime.id.as_str())
            } else {
                pane.clone()
            };
            let mut reply = super::reply(
                true,
                Some(notice_of(&shown_in, done, &target, &written)),
                (action == "remove")
                    .then(|| effects::select(target.runtime.id.clone()))
                    .into_iter()
                    .collect(),
                false,
                Refresh::Now,
            );
            // The panel of a connection goes on showing it; only a form is opened again.
            if !pane.starts_with("inspector:") {
                reply.form = reopened(session, request, &written.answer, action == "disable");
            }
            reply
        }
        Sent::Fields(errors) => field_errors(&pane, errors),
        Sent::Refused(message) => failure(&pane, message),
    }
}

/// The notice of a change that was written: what was done, when it is used, and the button that
/// puts it into use now.
fn notice_of(pane: &str, done: &str, target: &Target<'_>, written: &Written) -> Notice {
    let name = target.runtime.name.as_str();
    let text = match &target.writes {
        Writes::Project { .. } => texts::done(done, None),
        Writes::Endpoint(_) => texts::done(done, Some(name)),
    };
    let (effect, next) = settings::in_use(target.runtime, written.copy.as_ref());
    let tone = if matches!(written.copy, Some(Err(_))) {
        Tone::Warning
    } else {
        Tone::Ok
    };
    let mut notice = super::notice_line(tone, pane, text, Some(effect));
    notice.actions.extend(next);
    notice.until_start = Some(target.runtime.id.clone());
    notice
}

/// What one `comm.apply` or `comm.test` answered.
enum Sent {
    /// It answered; the target's own result.
    Answered(Written),
    /// The fields were refused, and nothing was applied.
    Fields(Vec<FieldError>),
    /// The target refused the action, or it could not be reached.
    Refused(String),
}

/// Sends one `comm.apply` to the action's target.
fn send(request: &ActRequest, target: &Target<'_>, params: &Value) -> Sent {
    match write::apply(request, &target.writes, params) {
        Ok(written) => classify(written),
        Err(message) => Sent::Refused(message),
    }
}

/// Sends one control request `entry` (`comm.apply` or `comm.test`) to a live endpoint and reads its
/// answer, as `send` reads one `comm.apply`.
fn send_entry(request: &ActRequest, endpoint: &str, entry: &str, params: &Value) -> Sent {
    match write::send_control(request, endpoint, entry, params) {
        Ok(answer) => classify(Written { answer, copy: None }),
        Err(message) => Sent::Refused(message),
    }
}

/// Reads a `comm.apply` answer: its `field_errors` are refusals that nothing applied, else the
/// answer is an applied change.
fn classify(written: Written) -> Sent {
    let errors: Vec<FieldError> = written
        .answer
        .get("field_errors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|error| {
            Some(FieldError {
                field: error.get("field")?.as_str()?.to_owned(),
                message: error.get("message")?.as_str()?.to_owned(),
            })
        })
        .collect();
    if errors.is_empty() {
        Sent::Answered(written)
    } else {
        Sent::Fields(errors)
    }
}

/// One `comm.apply` payload, as the runtime and the offline applier read it: with the instance
/// that it selects, if any, and the parameters that the form showed of that instance, which the
/// runtime checks it still has (specification 11, communication apply mutation).
fn apply_request(
    protocol: &str,
    action: &str,
    instance_id: Option<&str>,
    shown: Option<&Value>,
    params: &Map<String, Value>,
) -> Value {
    let mut request = json!({ "protocol": protocol, "action": action, "params": params });
    if let Some(instance_id) = instance_id {
        request["instance_id"] = Value::String(instance_id.to_owned());
        if let Some(shown) = shown {
            request["expected_params"] = shown.clone();
        }
    }
    request
}

/// The settings that the user saw of the connection that the action changes: those that its form
/// carries ([`forms::connection_form`]), else those of the last view. `None` for the add form and
/// for a connection whose settings the view did not give.
fn shown_params(runtime: &KnownRuntime, request: &ActRequest) -> Option<Value> {
    if let Some(shown) = request
        .op
        .payload
        .get("expected_params")
        .filter(|shown| shown.is_object())
    {
        return Some(shown.clone());
    }
    let connection = super::payload_text(&request.op.payload, "connection")?;
    runtime
        .connection(&connection)
        .filter(|known| known.params_known)
        .map(|known| Value::Object(known.params.clone()))
}

/// The catalog that the runtime serves, else the tool's own (specification 25 §5.14); it is what
/// the view's `comm.schema` fallback and the add dialog read. `None` when neither is available.
fn catalog_of(runtime: &KnownRuntime) -> Result<&Catalog, String> {
    runtime
        .catalog
        .as_ref()
        .ok_or_else(|| texts::DEVICE_CATALOG_UNAVAILABLE.to_owned())
}

/// The catalog's protocol `protocol`, or why the catalog does not hold it.
fn schema_of(runtime: &KnownRuntime, protocol: &str) -> Result<CatalogProtocol, String> {
    catalog_of(runtime)?
        .protocol(protocol)
        .cloned()
        .ok_or_else(|| no_schema(protocol))
}

/// Why no form or coercion exists for `protocol`.
fn no_schema(protocol: &str) -> String {
    format!("The catalog does not hold the protocol '{protocol}'.")
}

/// The payload's protocol, if it named one.
fn protocol_of(request: &ActRequest) -> Option<String> {
    super::payload_text(&request.op.payload, "protocol")
}

/// Whether another connection stands by now where the one stood whose button was pressed.
fn is_another(runtime: &KnownRuntime, request: &ActRequest) -> bool {
    let said = |key| super::payload_text(&request.op.payload, key);
    said("shown")
        .zip(said("connection"))
        .and_then(|(shown, connection)| Some((shown, runtime.connection(&connection)?)))
        .is_some_and(|(shown, known)| {
            known.params_known && session::fingerprint(&known.params) != shown
        })
}

/// The `instance_id` of the connection the payload names: the session's own entry for that
/// connection, else the item ID it names. `None` when it named none.
pub(super) fn instance_id(runtime: &KnownRuntime, request: &ActRequest) -> Option<String> {
    let connection = super::payload_text(&request.op.payload, "connection")?;
    runtime
        .connection(&connection)
        .and_then(|known| known.instance_id.clone())
        .or_else(|| topology::connection_instance_id(&connection))
}

/// The item ID of the connection that `answer` wrote, from the request's runtime and the
/// `instance_id` the answer carries. `None` when the answer names
/// none, which selects nothing (specification 25 §5.4).
fn written_connection(request: &ActRequest, answer: &Value) -> Option<ItemId> {
    let runtime = super::payload_text(&request.op.payload, "runtime")?;
    let instance_id = super::payload_text(answer, "instance_id")?;
    topology::connection_id(&runtime, &instance_id).map(ItemId)
}

/// The runtime as the form names and picks it.
fn runtime_ref(runtime: &KnownRuntime) -> RuntimeRef {
    RuntimeRef {
        id: runtime.id.clone(),
        name: runtime.name.clone(),
    }
}

/// The runtime's message, which a successful action shows.
fn reply_message(answer: &Value) -> String {
    super::payload_text(answer, "message").unwrap_or_default()
}

/// The reply of `form.open`: the form and nothing else.
fn form_reply(form: Form) -> ActReply {
    ActReply {
        ok: true,
        notice: None,
        effects: Vec::new(),
        close_pane: false,
        refresh: Refresh::None,
        pending: None,
        form: Some(form),
        open: None,
    }
}

/// A reply whose fields were refused, shown beside those fields, with nothing applied.
fn field_errors(pane: &str, errors: Vec<FieldError>) -> ActReply {
    let text = errors
        .first()
        .map_or_else(String::new, |error| error.message.clone());
    let mut notice = super::notice(Tone::Error, pane, text);
    notice.field_errors = errors;
    super::reply(false, Some(notice), Vec::new(), false, Refresh::None)
}

/// A reply that failed for a reason that is not a field error.
fn failure(pane: &str, message: String) -> ActReply {
    super::reply(
        false,
        Some(super::notice(Tone::Error, pane, message)),
        Vec::new(),
        false,
        Refresh::None,
    )
}
