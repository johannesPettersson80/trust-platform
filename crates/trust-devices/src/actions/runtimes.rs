//! The runtime actions that the panel's `act` performs (specification 25 §5.14): Identify, Remove,
//! `Runtime you already have`, `Runtime on this computer` and Adopt. Each one decodes its payload, applies the
//! rules of specification 25 and answers the notice, the host effects and what to refresh next.
//! Connect and the lifecycle of a managed runtime are the extension's own, by the way that the side
//! panel has too.

use serde_json::{json, Value};
use trust_runtime::config::fleet_manifest::validate_runtime_name;
use trust_runtime_client::{known_runtimes, AuthFailure, TargetProbe, UnknownCertificate};

use super::computers;
use super::effects;
use super::fleet::Fleet;
use super::reach::{self, reach, Reached};
use super::write;
use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::forms as form_texts;
use crate::texts::graph as texts;
use crate::texts::story;
use crate::topology;
use crate::address;
use crate::view::lifecycle::{start_managed, IDENTIFY_SECONDS};
use crate::view::runtimes;
use crate::view::types::{ActReply, Action, Emphasis, ItemId, Notice, Op, Refresh, Tone};

/// The reached state that makes a managed Start a success (specification 25:292-294).
const RUNNING: &str = "running";
/// The reached state that makes a managed Stop a success (specification 25:292-294).
const STOPPED: &str = "stopped";
/// The extension sent no path of `trust-runtime` (`host.runtime_executable`).
const NO_TOOLS: &str = "The trust-runtime executable was not found; set trust.runtime.cli.path.";
/// `Add a runtime` without an open workspace folder.
const ADD_LOCAL_NO_WORKSPACE: &str = "Open a workspace folder to add a runtime.";

/// `runtime.remove`: takes a runtime that the user added by its address off the canvas. Nothing
/// is sent to it.
#[must_use]
pub(crate) fn remove(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(endpoint) = super::payload_text(&request.op.payload, "endpoint") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    if let Some(project) = request.project.as_deref()
        && let Err(reason) = computers::forget_runtime(project, &endpoint)
    {
        return super::error(&pane, &reason);
    }
    let known = &request.host.settings.additional_endpoints;
    let rest: Vec<String> = known
        .iter()
        .filter(|known| **known != endpoint)
        .cloned()
        .collect();
    let effects = if rest.len() == known.len() {
        Vec::new()
    } else {
        vec![effects::write_fleet_endpoints(&rest)]
    };
    super::reply(true, None, effects, true, Refresh::Now)
}

/// Whether a managed Start (`start`) or Stop reached its state: `running` after a Start, `stopped`
/// after a Stop. `starting`, `stopping` and every other state are no success (specification 25
/// §5.1). The panel, the canvas and the sidebar decide with it.
#[must_use]
pub fn lifecycle_reached(start: bool, status: &str) -> bool {
    status == if start { RUNNING } else { STOPPED }
}

/// `runtime.identify`: asks the runtime that the payload names to show where it is, with
/// `identify {"duration_s": 10}` over its control endpoint (specification 25 §5.12; specification
/// 11, "Identify"), and shows the runtime's own answer as the notice of the pane that started it:
/// `Identifying <name>` with the seconds the runtime reports, or the runtime's refusal text as it
/// is, such as `identify is not configured: set [runtime.identify] output in runtime.toml`. A
/// runtime that did not answer the last round is refused by name, and nothing is sent.
#[must_use]
pub(crate) fn identify(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(id) = super::payload_text(&request.op.payload, "runtime") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    let Some(runtime) = session.runtime(&id) else {
        return super::error(&pane, &form_texts::runtime_not_shown(&id));
    };
    let endpoint = runtime
        .control_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|endpoint| runtime.answers && !endpoint.is_empty());
    let Some(endpoint) = endpoint else {
        return super::error(&pane, &texts::identify_unanswered(&runtime.name));
    };
    let params = json!({ "duration_s": IDENTIFY_SECONDS });
    match write::send_control(request, endpoint, "identify", &params) {
        Ok(answer) => {
            let seconds = answer
                .get("duration_s")
                .and_then(Value::as_u64)
                .unwrap_or(IDENTIFY_SECONDS);
            super::reply(
                true,
                Some(super::notice(
                    Tone::Ok,
                    &pane,
                    texts::identifying(&runtime.name, seconds),
                )),
                Vec::new(),
                false,
                Refresh::None,
            )
        }
        Err(message) => super::error(&pane, &message),
    }
}

/// `runtime.add_host`: asks the runtime at the typed address and shows it on the canvas
/// (specification 25 §5.2). A form that takes an address and says nothing is no help when it holds
/// a typing error, so the answer decides: a runtime that wants its token gets the reason beside
/// that field, and where nothing answers the form stays open and offers `Add it anyway`, as a
/// machine may be switched off now.
#[must_use]
pub(crate) fn add_host(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let typed = request
        .values
        .get("endpoint")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let known = &request.host.settings.additional_endpoints;
    if let Some(endpoint) = reach::shown_already(typed, known) {
        if let Err(reason) = computers::keep_runtime(request, endpoint) {
            return super::error(&pane, &reason);
        }
        let item = ItemId(topology::settled_id(&runtimes::endpoint_key(endpoint)));
        let notice = super::notice(
            Tone::Neutral,
            &format!("inspector:{}", item.as_str()),
            texts::runtime_already_shown(&shown(endpoint)),
        );
        return super::reply(
            true,
            Some(notice),
            vec![effects::select(item)],
            true,
            Refresh::Now,
        );
    }
    let anyway = request.op.payload.get("anyway") == Some(&Value::Bool(true));
    let trusted = trusted(&request.op.payload);
    if let Some((endpoint, certificate)) = &trusted {
        if let Err(reason) = record_certificate(endpoint, certificate) {
            return super::error(&pane, &reason);
        }
    }
    let token = super::typed(request, TOKEN_FIELD);
    let reached = match &trusted {
        Some((endpoint, _)) => reach(endpoint, token.as_deref()),
        None if anyway => reach::expected(typed).map(|endpoint| Reached {
            endpoint,
            probe: TargetProbe::MissingEndpoint,
        }),
        None => reach(typed, token.as_deref()),
    };
    let Some(Reached { endpoint, probe }) = reached else {
        return super::field_error(&pane, "endpoint", form_texts::RUNTIME_ADDRESS_WRONG);
    };
    let item = ItemId(topology::settled_id(&runtimes::endpoint_key(&endpoint)));
    if !anyway {
        match probe {
            TargetProbe::Reachable(_) => {}
            TargetProbe::UnknownCertificate(certificate) => {
                return asks_for_trust(request, &pane, &endpoint, certificate);
            }
            TargetProbe::AuthFailed(failure) => {
                let reason = match failure {
                    AuthFailure::Missing => form_texts::RUNTIME_WANTS_TOKEN,
                    AuthFailure::Rejected => form_texts::RUNTIME_REFUSES_TOKEN,
                };
                return super::field_error(&pane, TOKEN_FIELD, reason);
            }
            TargetProbe::Unreachable | TargetProbe::MissingEndpoint => {
                return nothing_answers(request, &pane, &endpoint);
            }
        }
    }
    if let Err(reason) = computers::keep_runtime(request, &endpoint) {
        return super::error(&pane, &reason);
    }
    let mut effects = Vec::new();
    if token.is_some() {
        effects.push(effects::store_secret(&endpoint, TOKEN_FIELD));
    }
    if let Some(label) = &super::payload_text(&request.op.payload, "label") {
        effects.push(effects::store_label(&endpoint, label));
    }
    let endpoints: Vec<String> = known.iter().cloned().chain([endpoint]).collect();
    effects.push(effects::write_fleet_endpoints(&endpoints));
    effects.push(effects::select(item));
    super::reply(true, None, effects, true, Refresh::Now)
}

/// The form's field that takes a runtime's token.
const TOKEN_FIELD: &str = "token";

/// An endpoint as the user types it: without the scheme, which the panel finds out.
fn shown(endpoint: &str) -> String {
    address::host_and_port(endpoint).unwrap_or_else(|| endpoint.to_owned())
}

/// Nothing answered at the address: the form stays open, with the reason and the way on.
fn nothing_answers(request: &ActRequest, pane: &str, endpoint: &str) -> ActReply {
    let mut payload = request.op.payload.clone();
    payload["anyway"] = Value::Bool(true);
    way_on(
        super::notice_line(
            Tone::Warning,
            pane,
            texts::nothing_answers(&shown(endpoint)),
            Some(form_texts::NOTHING_ANSWERS_HELP.to_owned()),
        ),
        ("add_anyway", form_texts::ADD_ANYWAY, Emphasis::Secondary),
        payload,
    )
}

/// A runtime answered with a certificate that this computer does not know: the user compares it
/// and decides, before a token is sent (specification 11, 6.8.0b).
fn asks_for_trust(
    request: &ActRequest,
    pane: &str,
    endpoint: &str,
    certificate: UnknownCertificate,
) -> ActReply {
    let mut payload = request.op.payload.clone();
    payload["trust"] = json!({ "endpoint": endpoint, "certificate": certificate.sum() });
    way_on(
        super::notice_line(
            Tone::Warning,
            pane,
            story::unknown_certificate(certificate.changed).to_owned(),
            Some(story::certificate_check(certificate)),
        ),
        ("trust_certificate", texts::TRUST_RUNTIME, Emphasis::Primary),
        payload,
    )
}

/// The form stays open with `notice` and one button that sends it again with `payload`.
fn way_on(
    mut notice: Notice,
    (id, label, emphasis): (&str, &str, Emphasis),
    payload: Value,
) -> ActReply {
    notice.actions = vec![Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op: Op::Rust {
            action: "runtime.add_host".to_owned(),
            payload,
        },
    }];
    super::reply(false, Some(notice), Vec::new(), false, Refresh::None)
}

/// The endpoint and the certificate that the user just decided to trust in the form.
fn trusted(payload: &Value) -> Option<(String, String)> {
    let trust = payload.get("trust")?;
    Some((
        super::payload_text(trust, "endpoint")?,
        super::payload_text(trust, "certificate")?,
    ))
}

/// Keeps `certificate` as the one that the runtime at `endpoint` shows, in truST's known runtimes,
/// which every tool reads (specification 11, 6.8.0b).
fn record_certificate(endpoint: &str, certificate: &str) -> Result<(), String> {
    let file = known_runtimes::path().ok_or(texts::NO_DATA_FOLDER)?;
    known_runtimes::record(&file, endpoint, certificate)
        .map_err(|error| texts::certificate_not_kept(&file.display().to_string(), &error))
}

/// `runtime.trust`: keeps the certificate that a runtime on the canvas shows, and asks it again.
#[must_use]
pub(crate) fn trust(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let payload = &request.op.payload;
    let (Some(endpoint), Some(certificate)) = (
        super::payload_text(payload, "endpoint"),
        super::payload_text(payload, "certificate"),
    ) else {
        return super::error(&pane, "The action did not name the runtime to trust.");
    };
    match record_certificate(&endpoint, &certificate) {
        Ok(()) => super::reply(true, None, Vec::new(), false, Refresh::Now),
        Err(reason) => super::error(&pane, &reason),
    }
}

/// `runtime.add_local`: checks the name with the fleet's own rule and scaffolds the runtime.
#[must_use]
pub(crate) fn add_local(session: &Session, request: &ActRequest, fleet: &dyn Fleet) -> ActReply {
    let pane = super::pane(request);
    let name = request
        .values
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if let Err(error) = validate_runtime_name(name) {
        return super::field_error(&pane, "name", &error.to_string());
    }
    // Names are unique in Devices & Connections (specification 25 §5.1): no runtime that the panel
    // shows may have the new runtime's name, whatever the case of its letters.
    if session
        .runtimes()
        .iter()
        .any(|known| known.base_name.eq_ignore_ascii_case(name))
    {
        return super::field_error(&pane, "name", &texts::runtime_name_taken(name));
    }
    let template = if super::typed(request, "template").as_deref() == Some("empty") {
        "empty"
    } else {
        "simulate"
    };
    let Some(fleet_root) = request.project.as_deref() else {
        return super::error(&pane, ADD_LOCAL_NO_WORKSPACE);
    };
    let Some(executable) = request.host.runtime_executable.as_deref() else {
        return super::error(&pane, NO_TOOLS);
    };
    match fleet.add(executable, fleet_root, name, template) {
        Ok(answer) => {
            let created = super::payload_text(&answer, "name").unwrap_or_else(|| name.to_owned());
            let item = ItemId(topology::settled_id(&runtimes::managed_key(&created)));
            let mut notice = super::notice(
                Tone::Ok,
                &format!("inspector:{}", item.as_str()),
                texts::runtime_created(&created),
            );
            notice.actions = vec![start_managed(&created)];
            super::reply(
                true,
                Some(notice),
                vec![effects::select(item)],
                true,
                Refresh::Now,
            )
        }
        Err(message) => super::reply(
            false,
            Some(super::notice_line(
                Tone::Error,
                &pane,
                texts::runtime_not_created(name),
                Some(message),
            )),
            Vec::new(),
            false,
            Refresh::None,
        ),
    }
}

/// Normalises a typed runtime address (specification 25 §5.2): a bare
/// `host:port` becomes `tcp://host:port`, a `tcp://`, `tls://` or `unix://` endpoint is kept as
/// typed. A serial port uses the same parser as the runtime client.
#[must_use]
pub fn normalize_endpoint(typed: &str) -> Option<String> {
    let trimmed = typed.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("serial://") {
        return trust_runtime_client::ControlEndpoint::parse(trimmed).map(|port| port.to_string());
    }
    if trimmed.starts_with("unix://")
        || ["tcp://", "tls://"]
            .into_iter()
            .any(|scheme| trimmed.strip_prefix(scheme).is_some_and(is_host_port))
    {
        return Some(trimmed.to_owned());
    }
    if is_host_port(trimmed) {
        return Some(format!("tcp://{trimmed}"));
    }
    None
}

/// Whether `value` is `host:port` (`/^[^/\s:]+:\d+$/`) or `[host]:port` (`/^\[[^\]]+\]:\d+$/`).
fn is_host_port(value: &str) -> bool {
    let Some((host, port)) = value.rsplit_once(':') else {
        return false;
    };
    if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    match host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
    {
        Some(inner) => {
            !inner.is_empty() && !inner.chars().any(|ch| ch.is_whitespace() || ch == ']')
        }
        None => {
            !host.is_empty()
                && !host
                    .chars()
                    .any(|ch| ch == '/' || ch == ':' || ch.is_whitespace())
        }
    }
}
