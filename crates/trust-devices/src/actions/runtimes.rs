//! The runtime actions that the panel's `act` performs (specification 25 §5.14): Identify, Remove, Trust
//! and Add, on this computer or on another device. Each one decodes its payload, applies the
//! rules of specification 25 and answers the notice, the host effects and what to refresh next.
//! Connect and the lifecycle of a managed runtime are the extension's own, by the way that the side
//! panel has too.

use serde_json::{json, Value};
use trust_runtime::computer_install::facts::other_system;
use trust_runtime::config::fleet_manifest::{runtime_project_path, validate_runtime_name};
use trust_runtime::config::workspace_projects::main_source;
use trust_runtime::search::project_choices::Computer;
use trust_runtime::search::ssh_identification;
use trust_runtime_client::{known_runtimes, AuthFailure, TargetProbe, UnknownCertificate};

use super::computers;
use super::config;
use super::effects;
use super::fleet::Fleet;
use super::reach::{self, reach, Reached};
use super::write;
use crate::address;
use crate::panes::forms::{
    DeviceAt, FormRequest, RuntimeSetup, ADDRESS, HERE, LABEL, NAME, TOKEN, WHERE,
};
use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::buttons::{ADD_ANYWAY, OPEN_GUIDE, TRUST_RUNTIME};
use crate::texts::computers as computer_texts;
use crate::texts::forms as form_texts;
use crate::texts::graph as texts;
use crate::texts::story;
use crate::topology;
use crate::view::lifecycle::{open_program, IDENTIFY_SECONDS};
use crate::view::runtimes;
use crate::view::types::{
    ActReply, Action, Emphasis, HostEffect, ItemId, Notice, Op, Refresh, Tone,
};

/// The reached state that makes a managed Start a success (specification 25:292-294).
const RUNNING: &str = "running";
/// The reached state that makes a managed Stop a success (specification 25:292-294).
const STOPPED: &str = "stopped";
/// What a new runtime of this computer starts with: inputs and outputs without hardware.
const TEMPLATE: &str = "simulate";
/// The page of the guide that says how truST gets onto a computer by its own installer.
const INSTALLATION_GUIDE: &str = "start/installation/#another-windows-computer-or-mac";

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
/// `Identifying the runtime <name>` with the seconds the runtime reports, or the runtime's refusal text as it
/// is, such as `identify is not configured: set [runtime.identify] output in runtime.toml`. A
/// runtime that did not answer the last round is refused by name, and nothing is sent.
#[must_use]
pub(crate) fn identify(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(id) = super::payload_text(&request.op.payload, "runtime") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    let Some(runtime) = session.runtime(&id) else {
        return super::error(&pane, form_texts::RUNTIME_NOT_SHOWN);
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

/// `runtime.add`: one more runtime on the canvas (specification 25 §5.2). On this computer it is
/// created. On another device truST finds out what is there: a runtime goes on the canvas, a computer
/// without one gets the form that installs truST on it, and of anything else the answer says what is
/// wrong and what to do.
#[must_use]
pub(crate) fn add(session: &Session, request: &ActRequest, fleet: &dyn Fleet) -> ActReply {
    let payload = &request.op.payload;
    // The user answers where it runs, unless the form was opened in the frame of this computer.
    let place = super::typed(request, WHERE).or_else(|| super::payload_text(payload, WHERE));
    if place.as_deref() == Some(HERE) {
        return create(session, request, fleet);
    }
    let found = super::payload_text(payload, ADDRESS);
    let typed = super::typed(request, ADDRESS);
    let at = DeviceAt {
        // The name that it was found under belongs to the address that it was found at.
        label: named(request).or_else(|| {
            super::payload_text(payload, LABEL)
                .filter(|_| typed.is_none() || typed == found || found.is_none())
        }),
        computer: super::payload_text(payload, "computer"),
        system: super::payload_text(payload, "system"),
        endpoint: typed.or(found).unwrap_or_default(),
    };
    let mut reply = join(session, request, &at);
    // A card adds without a form; the form opens when the user has to say or decide more.
    if !reply.ok && request.values.is_empty() && reply.form.is_none() {
        reply.form = Some(config::setup_form(session, request, &at.form()));
    }
    reply
}

/// The name that the user gives the runtime, unlike the one that it was found under.
fn named(request: &ActRequest) -> Option<String> {
    let found = super::payload_text(&request.op.payload, LABEL);
    super::typed(request, LABEL).filter(|name| found.as_ref() != Some(name))
}

/// Adds the runtime of the device `at`, or answers what is there instead.
fn join(session: &Session, request: &ActRequest, at: &DeviceAt) -> ActReply {
    let pane = super::pane(request);
    let payload = &request.op.payload;
    if let Some(endpoint) =
        reach::shown_already(&at.endpoint, &request.host.settings.additional_endpoints)
    {
        // A computer whose runtime is on the canvas gets one more, where truST can install itself.
        return match (&at.computer, at.system.as_deref()) {
            (None, _) => on_the_canvas_already(endpoint),
            (Some(_), Some(system)) if !system.eq_ignore_ascii_case("linux") => elsewhere_only(
                &pane,
                computer_texts::NO_SECOND_FROM_HERE.to_owned(),
                system,
            ),
            (Some(_), _) => installs(session, request, &pane, at, false),
        };
    }
    let anyway = payload.get("anyway") == Some(&Value::Bool(true));
    let trusted = trusted(payload);
    if let Some((endpoint, certificate)) = &trusted
        && let Err(reason) = record_certificate(endpoint, certificate)
    {
        return super::error(&pane, &reason);
    }
    let token = super::typed(request, TOKEN);
    let reached = match &trusted {
        Some((endpoint, _)) => reach(endpoint, token.as_deref()),
        None if anyway => reach::expected(&at.endpoint).map(|endpoint| Reached {
            endpoint,
            probe: TargetProbe::MissingEndpoint,
        }),
        None => reach(&at.endpoint, token.as_deref()),
    };
    let Some(Reached { endpoint, probe }) = reached else {
        return super::field_error(&pane, ADDRESS, form_texts::RUNTIME_ADDRESS_WRONG);
    };
    let reported = match probe {
        _ if anyway => None,
        TargetProbe::Reachable(status) => super::payload_text(&status, "resource"),
        TargetProbe::UnknownCertificate(certificate) => {
            return asks_for_trust(request, &pane, &endpoint, certificate);
        }
        TargetProbe::AuthFailed(failure) => {
            let reason = match failure {
                AuthFailure::Missing => form_texts::RUNTIME_WANTS_TOKEN,
                AuthFailure::Rejected => form_texts::RUNTIME_REFUSES_TOKEN,
            };
            return super::field_error(&pane, TOKEN, reason);
        }
        TargetProbe::Unreachable | TargetProbe::MissingEndpoint => {
            return no_runtime(session, request, at, &endpoint, &ssh_identification);
        }
    };
    let at = DeviceAt {
        label: at.label.clone().or(reported),
        ..at.clone()
    };
    show(session, request, &pane, &at, endpoint, token.is_some())
}

/// The runtime at `endpoint` goes on the canvas, with the name that it was found under, or that it
/// reports now: a Download can change what it reports. `token` says that the user typed one, which VS
/// Code keeps.
fn show(
    session: &Session,
    request: &ActRequest,
    pane: &str,
    at: &DeviceAt,
    endpoint: String,
    token: bool,
) -> ActReply {
    // Two runtimes may report one name; the user gives none twice (specification 25 §5.1).
    if let Some(name) = named(request)
        && session.runtimes().iter().any(|known| {
            known.control_endpoint.as_deref() != Some(endpoint.as_str())
                && known.base_name.eq_ignore_ascii_case(&name)
        })
    {
        return super::field_error(pane, LABEL, &texts::runtime_name_taken(&name));
    }
    if let Err(reason) = computers::keep_runtime(request, &endpoint) {
        return super::error(pane, &reason);
    }
    let item = ItemId(topology::settled_id(&runtimes::endpoint_key(&endpoint)));
    let mut effects = Vec::new();
    if token {
        effects.push(effects::store_secret(&endpoint, TOKEN));
    }
    if let Some(label) = &at.label {
        effects.push(effects::store_label(&endpoint, label));
    }
    let known = &request.host.settings.additional_endpoints;
    let endpoints: Vec<String> = known.iter().cloned().chain([endpoint]).collect();
    effects.push(effects::write_fleet_endpoints(&endpoints));
    effects.push(effects::select(item));
    super::reply(true, None, effects, true, Refresh::Now)
}

fn on_the_canvas_already(endpoint: &str) -> ActReply {
    let item = ItemId(topology::settled_id(&runtimes::endpoint_key(endpoint)));
    let notice = super::notice(
        Tone::Neutral,
        &format!("inspector:{}", item.as_str()),
        texts::runtime_already_shown(&shown(endpoint)),
    );
    let effects = vec![effects::select(item)];
    super::reply(true, Some(notice), effects, true, Refresh::Now)
}

/// No runtime answers at `endpoint`. truST looks whether it can sign in on the device and install
/// itself: `identify` gives what the SSH server at an address says of itself. A port that the user
/// typed may be the one of that server.
pub(crate) fn no_runtime(
    session: &Session,
    request: &ActRequest,
    at: &DeviceAt,
    endpoint: &str,
    identify: &dyn Fn(&str) -> Option<String>,
) -> ActReply {
    let pane = &super::pane(request);
    if let Some(port) = endpoint.strip_prefix("serial://") {
        return refused(
            pane,
            form_texts::no_runtime_on_port(port),
            form_texts::NO_RUNTIME_ON_PORT_HELP,
        );
    }
    let named_no_port = reach::only_a_host(&at.endpoint);
    let help = if named_no_port {
        form_texts::NOTHING_ANSWERS_HELP
    } else {
        form_texts::PORT_ANSWERS_NOT_HELP
    };
    let place = at.computer.as_ref().unwrap_or(&at.endpoint);
    if Computer::at(place).is_ok_and(|computer| computers::is_this_computer(&computer)) {
        return if named_no_port {
            super::field_error(pane, ADDRESS, form_texts::ADDRESS_IS_THIS_COMPUTER)
        } else {
            nothing_answers(request, pane, endpoint, help)
        };
    }
    match identify(&address::for_ssh(place)) {
        // Its SSH server names the system: `SSH-2.0-OpenSSH_for_Windows_9.5`.
        Some(line) if line.to_ascii_lowercase().contains("windows") => {
            elsewhere_only(pane, form_texts::no_runtime_yet(&at.endpoint), "Windows")
        }
        Some(_) => installs(session, request, pane, at, true),
        None => nothing_answers(request, pane, endpoint, help),
    }
}

/// The form that installs truST on the computer `at`; `first` says that no runtime is there yet.
fn installs(
    session: &Session,
    request: &ActRequest,
    pane: &str,
    at: &DeviceAt,
    first: bool,
) -> ActReply {
    if request.project.is_none() {
        return super::error(pane, computer_texts::NO_PROJECT);
    }
    let computer = match Computer::at(at.computer.as_ref().unwrap_or(&at.endpoint)) {
        Ok(computer) => computer.address,
        Err(reason) => return super::field_error(pane, ADDRESS, &reason),
    };
    let form = FormRequest {
        setup: Some(RuntimeSetup::Install),
        computer: Some(computer),
        ..FormRequest::default()
    };
    let form = config::setup_form(session, request, &form);
    let notice = first.then(|| {
        super::notice_line(
            Tone::Neutral,
            &format!("form:{}", form.id),
            form_texts::no_runtime_yet(&at.endpoint),
            Some(form_texts::INSTALLS_ITSELF.to_owned()),
        )
    });
    ActReply {
        form: Some(form),
        ..super::reply(true, notice, Vec::new(), false, Refresh::None)
    }
}

/// Nothing is added: `what` is wrong, and `help` says what the user does about it.
fn refused(pane: &str, what: String, help: &str) -> ActReply {
    let notice = super::notice_line(Tone::Error, pane, what, Some(help.to_owned()));
    super::reply(false, Some(notice), Vec::new(), false, Refresh::None)
}

/// A computer with this `system` gets its runtimes only from truST's own installer there: `what` cannot be
/// done from here, and the guide shows how it is done.
fn elsewhere_only(pane: &str, what: String, system: &str) -> ActReply {
    let mut reply = refused(pane, what, &other_system(system));
    if let Some(notice) = &mut reply.notice {
        notice.actions = vec![guide()];
    }
    reply
}

/// Opens the guide where it says how truST is installed on a computer itself.
pub(crate) fn guide() -> Action {
    Action {
        id: "open_guide".to_owned(),
        label: OPEN_GUIDE.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Host {
            effect: HostEffect::OpenGuide {
                page: INSTALLATION_GUIDE.to_owned(),
            },
        },
    }
}

/// An endpoint as the user types it: without the scheme, which the panel finds out.
fn shown(endpoint: &str) -> String {
    address::host_and_port(endpoint).unwrap_or_else(|| endpoint.to_owned())
}

/// Nothing answered at the address: the form stays open, with the reason and the way on, as a device
/// may be switched off now.
fn nothing_answers(request: &ActRequest, pane: &str, endpoint: &str, help: &str) -> ActReply {
    let mut payload = request.op.payload.clone();
    payload["anyway"] = Value::Bool(true);
    way_on(
        super::notice_line(
            Tone::Warning,
            pane,
            texts::nothing_answers(&shown(endpoint)),
            Some(help.to_owned()),
        ),
        ("add_anyway", ADD_ANYWAY, Emphasis::Secondary),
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
        ("trust_certificate", TRUST_RUNTIME, Emphasis::Primary),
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
            action: "runtime.add".to_owned(),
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

/// Creates a runtime on this computer: its name is checked with the fleet's own rule, and its folder
/// goes into the project.
fn create(session: &Session, request: &ActRequest, fleet: &dyn Fleet) -> ActReply {
    let pane = super::pane(request);
    let name = super::typed(request, NAME).unwrap_or_default();
    if validate_runtime_name(&name).is_err() {
        return super::field_error(&pane, NAME, &form_texts::runtime_name_wrong(&name));
    }
    // Names are unique in Devices & Connections (specification 25 §5.1): no runtime that the panel
    // shows may have the new runtime's name, whatever the case of its letters.
    if session
        .runtimes()
        .iter()
        .any(|known| known.base_name.eq_ignore_ascii_case(&name))
    {
        return super::field_error(&pane, NAME, &texts::runtime_name_taken(&name));
    }
    let Some(fleet_root) = request.project.as_deref() else {
        return super::error(&pane, form_texts::RUNTIME_NEEDS_PROJECT);
    };
    let Some(executable) = request.host.runtime_executable.as_deref() else {
        return super::error(&pane, form_texts::NO_TOOLS);
    };
    match fleet.add(executable, fleet_root, &name, TEMPLATE) {
        Ok(answer) => {
            let created = super::payload_text(&answer, "name").unwrap_or(name);
            let item = ItemId(topology::settled_id(&runtimes::managed_key(&created)));
            // Its card offers the start, and the message the way to what it will run.
            let mut notice = super::notice(
                Tone::Ok,
                &format!("inspector:{}", item.as_str()),
                texts::runtime_created(&created),
            );
            let project = super::payload_text(&answer, "path")
                .map(|path| runtime_project_path(fleet_root, &path));
            notice.actions = project
                .and_then(|project| main_source(&project))
                .map(|source| open_program(&source))
                .into_iter()
                .collect();
            let effects = vec![effects::select(item)];
            super::reply(true, Some(notice), effects, true, Refresh::Now)
        }
        Err(message) => refused(&pane, texts::runtime_not_created(&name), &message),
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
