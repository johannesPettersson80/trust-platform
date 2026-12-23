//! The one write path of the panel's connection actions (specification 25 §5.9 and §5.14): resolve
//! the runtime that a payload names from what the session last showed, and write one `comm.apply`.
//!
//! - The project on this computer is what the user edits, so a runtime whose project is here is
//!   written into that project's files, in process with
//!   [`offline_comm_apply_json`](trust_runtime::control::offline_comm_apply_json), whether it runs
//!   or not. A run target that runs a copy of the project stores the same change, so that a
//!   restart is enough to use it; when it does not take the change, a Download brings it.
//! - A runtime whose project is not here is written over its control endpoint while it answers.
//!   One that answers nowhere is a refusal, and nothing is written.
//!
//! One place decides which runtime gets a write and when a write is refused, so that a form and the
//! choice of a device's variables cannot drift apart.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use trust_runtime::control::offline_comm_apply_json;
use trust_runtime_client::{ControlClient, ControlEndpoint, ControlError, RESPONSE_LINE_LIMIT};

use crate::address;
use crate::request::{ActRequest, Token};
use crate::session::{KnownRuntime, Session};
use crate::texts::forms as texts;
use crate::topology;

/// The wait for one `comm.apply` on a runtime.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

/// Where one `comm.apply` is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Writes {
    /// The files of the runtime's project on this computer.
    Project {
        /// The project's folder.
        folder: PathBuf,
        /// The control endpoint of the run target that runs a copy of the project and answers.
        copy: Option<String>,
    },
    /// The control endpoint of a runtime whose project is not on this computer.
    Endpoint(String),
}

/// The control endpoint of a runtime that answered this round.
#[must_use]
pub(crate) fn live(runtime: &KnownRuntime) -> Option<&str> {
    runtime
        .control_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|endpoint| runtime.answers && !endpoint.is_empty())
}

/// Who asks a device for a runtime: it must be reached from where the program will reach it
/// (specification 25 §5.13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asker {
    /// The runtime itself, at its control endpoint.
    Runtime(String),
    /// This computer, where a runtime with its project here runs too, so that a device can be asked
    /// before anything was started.
    Here(PathBuf),
}

/// Who asks a device for `runtime`: nobody while it runs elsewhere and does not answer.
#[must_use]
pub(crate) fn asker(runtime: &KnownRuntime) -> Option<Asker> {
    match (&runtime.folder, live(runtime)) {
        (Some(folder), _) if !runtime.runs_copy => Some(Asker::Here(folder.clone())),
        (_, Some(endpoint)) => Some(Asker::Runtime(endpoint.to_owned())),
        (Some(folder), None) if runs_here(runtime.control_endpoint.as_deref()) => {
            Some(Asker::Here(folder.clone()))
        }
        _ => None,
    }
}

/// Whether anyone can ask the devices of the runtime that `card` shows: the rule of [`asker`].
#[must_use]
pub(crate) fn can_ask(card: &crate::view::types::Runtime) -> bool {
    card.answers
        || (card.folder.is_some()
            && (!card.runs_copy || runs_here(card.control_endpoint.as_deref())))
}

/// Whether a runtime runs on this computer; one without an endpoint has no other place.
fn runs_here(endpoint: Option<&str>) -> bool {
    endpoint.is_none_or(|endpoint| {
        address::is_local_socket(endpoint) || address::on_this_computer(endpoint)
    })
}

/// How a runtime is written to: `None` when its project is not on this computer and it answers
/// nowhere.
#[must_use]
pub(crate) fn writes(runtime: &KnownRuntime) -> Option<Writes> {
    let live = live(runtime).map(str::to_owned);
    match &runtime.folder {
        Some(folder) => Some(Writes::Project {
            folder: folder.clone(),
            copy: live.filter(|_| runtime.runs_copy),
        }),
        None => live.map(Writes::Endpoint),
    }
}

/// What one `comm.apply` did.
#[derive(Debug, Clone)]
pub(crate) struct Written {
    /// The answer of the project's files, or of the runtime that has no project here.
    pub(crate) answer: Value,
    /// Whether the run target that runs a copy of the project took the change too, or why not.
    pub(crate) copy: Option<Result<(), String>>,
}

/// The runtime that an action writes to, resolved from what the session last showed, and how it is
/// reached.
pub(crate) struct Target<'a> {
    /// The runtime, as the last view showed it.
    pub(crate) runtime: &'a KnownRuntime,
    /// Where its change is applied.
    pub(crate) writes: Writes,
}

/// The target that the payload names, resolved from what the session last showed. An ID the
/// session does not know, or a session that has shown no view yet, is a refusal.
///
/// # Errors
///
/// The payload named no runtime, the session has not shown it, or its project is not on this
/// computer and it answered nowhere.
pub(crate) fn target<'a>(session: &'a Session, request: &ActRequest) -> Result<Target<'a>, String> {
    let Some(id) = super::payload_text(&request.op.payload, "runtime") else {
        return Err(texts::NO_RUNTIME.to_owned());
    };
    let Some(runtime) = session.runtime(&id) else {
        return Err(texts::runtime_not_shown(&id));
    };
    let Some(writes) = writes(runtime) else {
        return Err(texts::runtime_did_not_answer(&runtime.name));
    };
    Ok(Target { runtime, writes })
}

/// The target of a change of the connection's `protocol`. The variables of a client belong to the
/// program, so both change in the project together, and a run target gets them with the next
/// Download.
///
/// # Errors
///
/// As [`target`], and for a client whose project is not on this computer.
pub(crate) fn target_of<'a>(
    session: &'a Session,
    request: &ActRequest,
    protocol: &str,
) -> Result<Target<'a>, String> {
    let mut target = target(session, request)?;
    if topology::is_client(protocol) {
        match &mut target.writes {
            Writes::Project { copy, .. } => *copy = None,
            Writes::Endpoint(_) => {
                return Err(crate::texts::browse::project_elsewhere(
                    &target.runtime.name,
                ))
            }
        }
    }
    Ok(target)
}

/// Writes one `comm.apply` at `writes` (specification 25 §5.9 and §5.14).
///
/// # Errors
///
/// The project or the runtime refused the change, or the runtime could not be reached.
pub(crate) fn apply(
    request: &ActRequest,
    writes: &Writes,
    params: &Value,
) -> Result<Written, String> {
    match writes {
        Writes::Endpoint(endpoint) => Ok(Written {
            answer: send_control(request, endpoint, "comm.apply", params)?,
            copy: None,
        }),
        Writes::Project { folder, copy } => {
            let answer = offline_comm_apply_json(folder, params.clone())?;
            if copy.is_some() {
                crate::undo::written(folder);
            }
            let copy = copy
                .as_deref()
                .filter(|_| answer["applied"] == true)
                .and_then(|endpoint| store_copy(request, endpoint, params, &answer));
            Ok(Written { answer, copy })
        }
    }
}

/// Stores the change of the project's files `written` in the run target at `endpoint` too, which
/// runs a copy of the project. `None` when it runs from those files themselves. The change names
/// the settings that the user saw, so a run target that has others keeps them and says so.
fn store_copy(
    request: &ActRequest,
    endpoint: &str,
    params: &Value,
    written: &Value,
) -> Option<Result<(), String>> {
    if address::on_this_computer(endpoint) {
        let mut question = params.clone();
        question["dry_run"] = Value::Bool(true);
        let same_file = send_control(request, endpoint, "comm.apply", &question)
            .is_ok_and(|answer| same_path(&answer["config_path"], &written["config_path"]));
        if same_file {
            return None;
        }
    }
    Some(
        send_control(request, endpoint, "comm.apply", params).and_then(|answer| {
            if answer["applied"] == true {
                return Ok(());
            }
            let refused = answer["field_errors"][0]["message"]
                .as_str()
                .or_else(|| answer["message"].as_str());
            Err(refused.unwrap_or_default().to_owned())
        }),
    )
}

/// Whether two answers name one file.
fn same_path(one: &Value, other: &Value) -> bool {
    let read = |value: &Value| {
        let path = Path::new(value.as_str()?).to_path_buf();
        Some(path.canonicalize().unwrap_or(path))
    };
    read(one).is_some_and(|one| read(other) == Some(one))
}

/// Sends one control request `entry` (`comm.apply` or `comm.test`) to `endpoint`, with the token the
/// extension stored for it. A secret that the request would carry over plain TCP to another
/// computer is never sent: the answer is the refusal of [`secret_refusal`] in the runtime's own
/// blocked shape (specification 25 §5.9). On a channel of this computer the runtime itself refuses
/// a secret it does not trust, as it stamps the channel (specification 11 §6.9.7).
///
/// # Errors
///
/// `endpoint` is not a control endpoint, the client cannot connect or times out, or the runtime
/// refused the request.
pub(crate) fn send_control(
    request: &ActRequest,
    endpoint: &str,
    entry: &str,
    params: &Value,
) -> Result<Value, String> {
    if matches!(entry, "comm.apply" | "comm.test")
        && let Some(field) = secret_refusal(endpoint, entry, params)
    {
        return Ok(secret_blocked_answer(params, &field));
    }
    let token = request.host.token(endpoint).map(Token::secret);
    send_with_token(endpoint, token, entry, params, REQUEST_TIMEOUT)
}

/// Sends one control request `entry` to `endpoint` with `token`, waiting `timeout` for the answer.
///
/// # Errors
///
/// `endpoint` is not a control endpoint, the client cannot connect or times out, or the runtime
/// refused the request; the error is the runtime's text, or the client's.
pub(crate) fn send_with_token(
    endpoint: &str,
    token: Option<&str>,
    entry: &str,
    params: &Value,
    timeout: Duration,
) -> Result<Value, String> {
    connect_with_token(endpoint, token, timeout)?
        .request(entry, Some(params.clone()))
        .map_err(error_text)
}

/// A client of the runtime at `endpoint` with `token`, which waits `timeout` for each answer.
///
/// # Errors
///
/// `endpoint` is not a control endpoint, or the client cannot connect or times out; the error is
/// the client's text.
pub(crate) fn connect_with_token(
    endpoint: &str,
    token: Option<&str>,
    timeout: Duration,
) -> Result<ControlClient, String> {
    let Some(address) = ControlEndpoint::parse(endpoint.trim()) else {
        return Err(format!("{endpoint} is not a control endpoint."));
    };
    let client = ControlClient::connect(&address, token, timeout)
        .map_err(|error| error.to_string())?
        .with_response_limit(RESPONSE_LINE_LIMIT);
    client
        .set_timeout(timeout)
        .map_err(|error| error.to_string())?;
    Ok(client)
}

/// The text of a failed request: the runtime's own for a refusal, else the client's.
pub(crate) fn error_text(error: ControlError) -> String {
    match error {
        ControlError::Refused { error, .. } => error,
        other => other.to_string(),
    }
}

/// The secret field that the request `entry` (`comm.apply` or `comm.test`), whose `protocol` and
/// `params` `request` gives, would carry over plain TCP to another computer, when it carries one
/// (specification 25 §5.9): `endpoint` is a `tcp://` endpoint whose host is not this computer, and
/// a value under a secret key (specification 11 §6.9.7) is a text that is not blank, at any depth.
/// The marker `<redacted>` is no secret in a `comm.apply` of an `io.toml` connection, as the
/// runtime keeps the value stored in its place; in a `comm.test`, whose probe reads the value it is
/// given, and in a `comm.apply` of a protocol that `runtime.toml` configures, which takes the text
/// as it is given, it is one. A Unix socket, a serial line and a loopback address stay on this
/// computer.
#[must_use]
pub(crate) fn secret_refusal(endpoint: &str, entry: &str, request: &Value) -> Option<String> {
    if travels_open(endpoint) {
        let protocol = request
            .get("protocol")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let marker_kept = entry == "comm.apply"
            && trust_runtime::control::comm_apply_keeps_stored_secrets(protocol);
        secret_field(request.get("params").unwrap_or(&Value::Null), marker_kept)
    } else {
        None
    }
}

/// Whether what is sent to `endpoint` leaves this computer without encryption.
pub(crate) fn travels_open(endpoint: &str) -> bool {
    let endpoint = endpoint.trim();
    endpoint.starts_with("tcp://")
        && address::endpoint_host(endpoint).is_some_and(|host| !address::is_loopback(&host))
}

/// The first key that holds a secret text that is not blank, at any depth of `params`; the marker
/// `<redacted>` is none where `marker_kept`.
fn secret_field(params: &Value, marker_kept: bool) -> Option<String> {
    match params {
        Value::Object(values) => values.iter().find_map(|(key, value)| {
            let secret = trust_runtime::security::is_secret_param_key(key.trim())
                && value.as_str().is_some_and(|text| {
                    let blank = text.trim().is_empty();
                    let kept = marker_kept && text == trust_runtime::security::SECRET_MARKER;
                    !(blank || kept)
                });
            if secret {
                Some(key.clone())
            } else {
                secret_field(value, marker_kept)
            }
        }),
        Value::Array(values) => values
            .iter()
            .find_map(|value| secret_field(value, marker_kept)),
        _ => None,
    }
}

/// The blocked `comm.apply` or `comm.test` answer of a secret that was not sent, in the shape the
/// runtime answers its own refusal: nothing applied, and the secret's field refused with the reason.
pub(crate) fn secret_blocked_answer(request: &Value, field: &str) -> Value {
    serde_json::json!({
        "schema_version": 1,
        "protocol": request.get("protocol").cloned().unwrap_or(Value::Null),
        "driver": "",
        "action": request.get("action").cloned().unwrap_or_else(|| Value::from("upsert")),
        "applied": false,
        "ok": false,
        "lifecycle_effect": "blocked",
        "message": texts::SECRET_NOT_SENT,
        "field_errors": [{ "field": field, "message": texts::SECRET_FIELD_NOT_SENT }],
    })
}
