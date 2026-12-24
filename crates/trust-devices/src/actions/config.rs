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
use trust_runtime::computer_install::target::DEFAULT_RUNTIME;
use trust_runtime::control::{comm_apply_keeps_stored_secrets, offline_comm_test_json};
use trust_runtime::security::SECRET_MARKER;

use super::computers;
use super::effects;
use super::ports;
use super::refusal;
use super::together;
use super::write::{self, Asker, Target, Writes, Written};
use crate::browse::server;
use crate::exchange;
use crate::found::usb;
use crate::in_use::{Change, InUse};
use crate::panes::forms::{
    self, coerce_change, visible, At, Catalog, CatalogProtocol, EditedConnection, FormInputs,
    FormRequest, RuntimeSetup, Site, ETHERCAT,
};
use crate::plants;
use crate::request::ActRequest;
use crate::session::{self, KnownRuntime, Session};
use crate::texts::connections::{self as connection_texts, protocol_name};
use crate::texts::forms as texts;
use crate::texts::loss::Loss;
use crate::texts::settings::project_elsewhere;
use crate::topology;
use crate::view::types::{ActReply, FieldError, Form, ItemId, Notice, Refresh, RuntimeRef, Tone};
use crate::view::updating::UPDATE;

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
    if form_request.setup.is_some() {
        return form_reply(setup_form(session, request, &form_request));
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
            protocol_name: protocol_name(&connection.protocol),
            params: connection.params.clone(),
            params_known: connection.params_known,
            disabled: connection.disabled,
        });
    // A chooser reopens the form with the values typed so far as its prefill: only it posts values
    // to `form.open`, and a payload's own prefill wins over them (specification 25 §5.14).
    let posted = (!request.values.is_empty()).then_some(&request.values);
    let prefill = form_request.prefill.as_ref().or(posted);
    let only_there = form_request.only_there;
    match form_of(
        session,
        &target,
        &protocol,
        (prefill, only_there),
        edited.as_ref(),
    ) {
        Ok(form) => form_reply(form),
        Err(message) => super::error(&pane, &message),
    }
}

/// The form that `form` opens with its setup, with what the project, the canvas and the USB ports of
/// this computer say.
pub(super) fn setup_form(session: &Session, request: &ActRequest, form: &FormRequest) -> Form {
    let site = Site {
        computer: form
            .computer
            .as_deref()
            .map(|address| computers::known(request.project.as_deref(), address)),
        user: request.host.ssh_user.as_deref(),
        ports: form
            .prefill
            .as_ref()
            .and_then(|prefill| prefill.get("chip")?.as_str())
            .map(usb::ports_of)
            .unwrap_or_default(),
        free_name: Some(free_name(session)),
    };
    forms::setup_form(form.setup.unwrap_or(RuntimeSetup::Runtime), form, &site)
}

/// The name that a runtime on another computer starts with: `plc`, or `plc2` when the canvas has one.
fn free_name(session: &Session) -> String {
    let taken = |name: &String| {
        let mut known = session.runtimes().iter();
        known.any(|known| known.base_name.eq_ignore_ascii_case(name))
    };
    // One name more than there are runtimes, so that one of them is free.
    let more = 2..=session.runtimes().len() + 1;
    std::iter::once(DEFAULT_RUNTIME.to_owned())
        .chain(more.map(|number| format!("{DEFAULT_RUNTIME}{number}")))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

/// The form of `protocol` for `target`'s runtime: the form of `edited`, or the add form with
/// `prefill`, for that runtime `only_there` or for another one that the user chooses (specification 25
/// §5.2 and §5.14).
///
/// # Errors
///
/// The runtime serves no catalog, its catalog has no `protocol`, or the form cannot be built.
fn form_of(
    session: &Session,
    target: &Target<'_>,
    protocol: &str,
    (prefill, only_there): (Option<&Map<String, Value>>, bool),
    edited: Option<&EditedConnection>,
) -> Result<Form, String> {
    let runtime = runtime_ref(target.runtime);
    if protocol == plants::PROTOCOL {
        let with_plants = session.runtimes().iter().filter(|other| other.has_plants());
        let others: Vec<RuntimeRef> = with_plants.map(runtime_ref).collect();
        return Ok(forms::plant_elsewhere(&runtime, &others));
    }
    let catalog = catalog_of(target.runtime)?;
    if catalog.offered(protocol).is_none() {
        return Err(no_schema(protocol));
    }
    let buses = target.runtime.connections.iter();
    let at = At {
        name: &runtime.name,
        simulator: target.runtime.simulator,
        chip: target.runtime.chip,
        system: &target.runtime.system,
        drives_a_bus: buses
            .filter(|connection| !connection.disabled)
            .any(|connection| connection.protocol == ETHERCAT),
        elsewhere: target.runtime.folder.is_none(),
    };
    let choices = if only_there {
        vec![runtime.clone()]
    } else {
        // What does not work here can work at the other runtime of this project.
        let every = forms::limit(catalog, protocol, at).is_some();
        choices(session, target, every)
    };
    let used = InUse::of(target.runtime);
    let adds = Change::of(protocol).with_variables(topology::declares_variables(protocol));
    let (used, _) = used.says(&adds, used.stores(&adds));
    let inputs = FormInputs {
        catalog,
        runtime: &runtime,
        runtime_choices: &choices,
        only_there,
        at,
        update: target
            .runtime
            .actions
            .iter()
            .find(|action| action.id == UPDATE),
        asks: write::asker(target.runtime).is_some(),
        used: &used,
        prefill,
        connection: edited,
    };
    let mut form = forms::connection_form(protocol, &inputs)?;
    if edited.is_none() {
        ports::beside_the_others(session, target.runtime, &mut form);
    }
    Ok(form)
}

/// The runtimes that a new connection can be saved to. Two runtimes of one project, as the
/// simulator and the project's run target are, take the same files: one of them is offered, the
/// form's own when it is one of them, else the run target. `every` offers both.
fn choices(session: &Session, target: &Target<'_>, every: bool) -> Vec<RuntimeRef> {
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
            every
                || runtime.folder.is_none()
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
        protocol_name: protocol_name(&protocol),
        params,
        params_known: true,
        disabled,
    };
    form_of(session, &target, &protocol, (None, false), Some(&edited)).ok()
}

/// `form.validate`: converts the values with [`refusal::submitted`] and has the target check them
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
    let params = match refusal::submitted(&schema, request) {
        Ok(params) => params,
        Err(errors) => return refusal::of_fields(&pane, errors),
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
        Sent::Fields(errors) => refusal::by_the_runtime(request, &pane, Some(&schema), errors),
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
    let mut params = match refusal::submitted(&schema, request) {
        Ok(params) => params,
        Err(errors) => return refusal::of_fields(&pane, errors),
    };
    let edited = super::payload_text(&request.op.payload, "connection");
    let action = if edited.is_some() {
        "edit"
    } else {
        schema.add_form_action()
    };
    let shown = shown_params(target.runtime, request);
    let gains = exchange::gains(
        &protocol,
        shown.as_ref().filter(|_| edited.is_some()),
        &Value::Object(params.clone()),
    );
    // The variables of new values are declared in the project, which the runtime itself does not have.
    if gains.contains(&true) && matches!(target.writes, Writes::Endpoint(_)) {
        let reason = project_elsewhere(&target.runtime.name);
        return super::error(&pane, &reason);
    }
    let chosen = params.get("expose").and_then(Value::as_array);
    let asked =
        together::publishes_everything(request, &pane, &protocol, chosen.map_or(0, Vec::len));
    let asked = asked.or_else(|| {
        let adds = edited.is_none();
        adds.then(|| together::turns_on_others(request, &pane, target.runtime, &protocol, &[]))?
    });
    let asked = asked.or_else(|| {
        let own = edited.as_deref();
        together::goes_to_others_too(request, &pane, target.runtime, own, gains)
    });
    if let Some(question) = asked {
        return question;
    }
    let instance_id = instance_id(target.runtime, request);
    if action == "edit" && instance_id.is_none() {
        return super::error(&pane, NO_INSTANCE);
    }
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
                Some(notice_of(
                    &shown_in,
                    texts::SAVED,
                    &target,
                    &protocol,
                    &written,
                )),
                item.map(effects::select).into_iter().collect(),
                true,
                Refresh::Now,
            )
        }
        Sent::Fields(errors) => refusal::by_the_runtime(request, &pane, Some(&schema), errors),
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
        Err(Tested::Fields(errors)) => return refusal::of_fields(&pane, errors),
        Err(Tested::Unknown(message)) => return super::error(&pane, &message),
    };
    let security = server::security(&params);
    let sent = match &tester {
        Asker::Runtime(endpoint) => send_entry(
            request,
            endpoint,
            "comm.test",
            &json!({ "protocol": protocol, "params": params }),
        ),
        Asker::Here(folder) => classify(Written::answered(offline_comm_test_json(
            folder,
            &protocol,
            Value::Object(params),
        ))),
    };
    match sent {
        Sent::Answered(Written { answer, .. }) => {
            let ok = answer.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let tone = if ok { Tone::Ok } else { Tone::Error };
            let said = test_message(&protocol, &answer, security.as_deref());
            super::reply(
                ok,
                Some(super::notice(tone, &pane, said)),
                Vec::new(),
                false,
                Refresh::None,
            )
        }
        Sent::Fields(errors) => {
            let schema = schema_of(runtime, &protocol).ok();
            refusal::by_the_runtime(request, &pane, schema.as_ref(), errors)
        }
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
        return Err(texts::RUNTIME_NOT_SHOWN.to_owned());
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
        return refusal::submitted(&schema, request).map_err(Tested::Fields);
    }
    let id = super::payload_text(&request.op.payload, "connection")
        .ok_or_else(|| Tested::Unknown(NO_CONNECTION.to_owned()))?;
    let connection = runtime
        .connection(&id)
        .ok_or_else(|| Tested::Unknown(NO_CONNECTION.to_owned()))?;
    Ok(connection.params.clone())
}

/// The text one `comm.test` answer gives (specification 25 §5.10 and §5.14): what the test proved, or
/// how the device got lost, with what to check. A failed OPC UA client test names the server's recovery
/// text by its error code, with the `security` that its settings ask for. Everything else keeps the answer's own
/// `detail`.
pub(crate) fn test_message(protocol: &str, answer: &Value, security: Option<&str>) -> String {
    let detail = super::payload_text(answer, "detail").unwrap_or_default();
    let ok = answer.get("ok").and_then(Value::as_bool) == Some(true);
    if matches!(protocol, "modbus_tcp" | "mqtt") {
        if ok {
            return texts::PORT_ANSWERS.to_owned();
        }
        let reached = answer.pointer("/evidence/target").and_then(Value::as_str);
        return Loss::of_words(&detail).map_or(detail, |lost| {
            format!(
                "{}. {}",
                lost.title(protocol),
                lost.what_helps(protocol, reached)
            )
        });
    }
    if protocol != "opcua_client" || ok {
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
        Some("unsupported_security_profile") => texts::opcua_unsupported_security(security),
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
    // Turned on with the settings that it has, it goes on as before (§5.3).
    let mut as_it_was = with_values && request.values.is_empty();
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
            let params = match refusal::submitted(&schema, request) {
                Ok(params) => params,
                Err(errors) => return refusal::of_fields(&pane, errors),
            };
            as_it_was |= shown
                .as_ref()
                .and_then(Value::as_object)
                .is_some_and(|stored| {
                    coerce_change(&schema, &forms::untouched(&schema, stored), stored)
                        .is_ok_and(|untouched| untouched == params)
                });
            params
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
            let mut told = notice_of(&shown_in, done, &target, &protocol, &written);
            if as_it_was && still_runs(target.runtime, request) {
                // The program never stopped using it, so nothing waits.
                told = super::notice_line(Tone::Ok, &shown_in, told.text, None);
            }
            let mut reply = super::reply(
                true,
                Some(told),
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
        Sent::Fields(errors) => {
            let schema = schema_of(target.runtime, &protocol).ok();
            refusal::by_the_runtime(request, &pane, schema.as_ref(), errors)
        }
        Sent::Refused(message) => failure(&pane, message),
    }
}

/// The notice of a change of `protocol` that was written: what was done, when it is used, and the button
/// that puts it into use now.
fn notice_of(
    pane: &str,
    done: &str,
    target: &Target<'_>,
    protocol: &str,
    written: &Written,
) -> Notice {
    let name = target.runtime.name.as_str();
    let text = match &target.writes {
        Writes::Project { .. } => texts::done(done, None),
        Writes::Endpoint(_) => texts::done(done, Some(name)),
    };
    let change = Change::of(protocol).with_variables(written.changes_the_program());
    let (effect, next) = InUse::of(target.runtime).says(&change, written.stored);
    let effect = write::with_the_note(effect, written.unnoted.as_deref());
    let mut notice = super::notice_line(Tone::Ok, pane, text, Some(effect));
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
        Ok(answer) => classify(Written::answered(answer)),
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
        .ok_or_else(|| texts::CATALOG_UNAVAILABLE.to_owned())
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
    format!("This runtime does not know {protocol}. Update truST there, then try again.")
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

/// Whether the running program still uses the connection that the payload names, though it is turned off.
fn still_runs(runtime: &KnownRuntime, request: &ActRequest) -> bool {
    super::payload_text(&request.op.payload, "connection")
        .and_then(|connection| runtime.connection(&connection))
        .is_some_and(|known| known.still_runs)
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
