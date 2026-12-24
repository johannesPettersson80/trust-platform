//! The panel's action path: [`act`](crate::actions::act) decodes the action name and payload of a
//! view's `Op::Rust` and performs it, answering the notice, the host effects and what to refresh
//! next. A slow action answers `pending`; its result arrives exactly once, in `operations_done`.
//!
//! - `effects`: the host-effect lists of the runtime actions.
//! - `runtimes`: Add, Remove, Identify and Trust.
//! - `computers`: the computers on the canvas, and truST installed on them.
//! - `chips`: truST installed on a chip, and a chip that restarts.
//! - `program`: the program's Start, Resume and Stop of a runtime that the extension does not
//!   launch, by the controller bar's rules (specification 25 §5.1 and §6.1).
//! - `allow`: one more address or port that the project's program may use.
//! - `ports`: free ports for a managed runtime whose own another program holds.
//! - `config`: the forms and the connection actions: save, test, remove, disable and enable.
//! - `refusal`: what a form says when its values are refused, and the questions with one button that goes on.
//! - `together`: what an action does beyond the one device that it is made at, asked first.
//! - `diagnose`: the connection of a socket block, tested step by step.
//! - `write`: the one write path: the runtime that a payload names, resolved from the session, and
//!   refused when it is unknown or silent.
//! - [`browse`]: the choice of a device's variables, which has a module of its own.
//!
//! Every notice names the pane that started the action (specification 25 §5.13). An unknown action
//! name, or one whose payload does not decode, is an error reply naming it, never a silent no-op;
//! a name of the closed set that this task does not perform yet answers that it is not available.

mod allow;
mod chips;
mod computers;
pub(crate) mod config;
mod diagnose;
pub(crate) mod effects;
mod fleet;
mod plants;
mod ports;
mod program;
mod reach;
pub(crate) mod refusal;
pub(crate) mod runtimes;
pub(crate) mod together;
pub(crate) mod undo;
pub(crate) mod write;

use serde_json::Value;

use crate::browse;
use crate::request::ActRequest;
use crate::session::Session;
use crate::view::types::{ActReply, FieldError, HostEffect, Notice, PendingAction, Refresh, Tone};

pub use effects::managed_label;
pub use fleet::{fleet_lifecycle, fleet_logs, Fleet, FleetStep, SystemFleet};
pub use runtimes::lifecycle_reached;

/// The closed set of actions a view may offer.
const CLOSED_ACTIONS: [&str; 33] = [
    "runtime.program_start",
    "runtime.program_resume",
    "runtime.program_stop",
    "runtime.program_restart",
    "runtime.remove",
    "runtime.identify",
    "runtime.add",
    "runtime.trust",
    "runtime.allow",
    "runtime.use_free_ports",
    "computer.save",
    "computer.remove",
    "computer.install",
    "computer.installed",
    "computer.adopt",
    "chip.install",
    "chip.restart",
    "connection.save",
    "connection.remove",
    "connection.disable",
    "connection.enable",
    "connection.test",
    "connection.diagnose",
    "form.open",
    "form.validate",
    "browse.save",
    "browse.server",
    "browse.sign_in",
    "browse.port",
    "ads.route_add",
    "plant.save",
    "plant.remove",
    "project.undo",
];

/// Performs one action that a view offered, through the production
/// [`SystemFleet`].
#[must_use]
#[allow(
    clippy::needless_pass_by_value,
    reason = "the panel's entry point names the request by value; act_with borrows it"
)]
pub fn act(session: &mut Session, request: ActRequest) -> ActReply {
    act_with(session, &request, &SystemFleet)
}

/// [`act`] with the managed-runtime seam `fleet`: a test passes a fake, so no process is started.
#[must_use]
pub fn act_with(session: &mut Session, request: &ActRequest, fleet: &dyn Fleet) -> ActReply {
    let before = undo::before(session, request);
    let reply = perform(session, request, fleet);
    undo::offered(session, reply, before)
}

fn perform(session: &mut Session, request: &ActRequest, fleet: &dyn Fleet) -> ActReply {
    match request.op.action.as_str() {
        "runtime.identify" => runtimes::identify(session, request),
        "runtime.program_start" => program::act(session, request, "start"),
        "runtime.program_resume" => program::act(session, request, "resume"),
        "runtime.program_stop" => program::act(session, request, "stop"),
        "runtime.program_restart" => program::act(session, request, "restart"),
        "runtime.remove" => runtimes::remove(request),
        "runtime.add" => runtimes::add(session, request, fleet),
        "runtime.trust" => runtimes::trust(request),
        "runtime.allow" => allow::allow(session, request),
        "runtime.use_free_ports" => ports::use_free(session, request),
        "computer.save" => computers::save(request),
        "computer.remove" => computers::remove(request),
        "computer.install" => computers::install(request),
        "computer.installed" => computers::installed(request),
        "computer.adopt" => computers::adopt(request),
        "chip.install" => chips::install(request),
        "chip.restart" => chips::restart(session, request),
        "form.open" => config::open(session, request),
        "form.validate" => config::validate(session, request),
        "connection.save" => config::save(session, request),
        "connection.test" => config::test(session, request),
        "connection.diagnose" => diagnose::diagnose(session, request),
        "connection.remove" => config::remove(session, request),
        "connection.disable" => config::disable(session, request),
        "connection.enable" => config::enable(session, request),
        "browse.save" => browse::save(session, request),
        "browse.server" => browse::server::typed(session, request),
        "browse.sign_in" => browse::server::sign_in(session, request),
        "browse.port" => browse::port::read(session, request),
        "ads.route_add" => browse::route::add(session, request),
        "plant.save" => plants::save(session, request),
        "plant.remove" => plants::remove(session, request),
        "project.undo" => undo::undo(session, request),
        action if CLOSED_ACTIONS.contains(&action) => error(
            &pane(request),
            &format!("The action '{action}' is not available yet."),
        ),
        action => error(&pane(request), &format!("Unknown action '{action}'.")),
    }
}

/// The pane that started the action (specification 25 §5.13): the one that the payload names, the
/// form it opened, or the panel of the connection or the runtime.
pub(crate) fn pane(request: &ActRequest) -> String {
    if let Some(pane) = payload_text(&request.op.payload, "pane") {
        return pane;
    }
    if let Some(form) = payload_text(&request.op.payload, "form") {
        return format!("form:{form}");
    }
    ["connection", "runtime"]
        .into_iter()
        .find_map(|item| payload_text(&request.op.payload, item))
        .map(|item| format!("inspector:{item}"))
        .unwrap_or_default()
}

/// The trimmed, non-empty text that the user typed into the field `key`.
pub(crate) fn typed(request: &ActRequest, key: &str) -> Option<String> {
    let text = request.values.get(key).and_then(Value::as_str)?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The trimmed, non-empty string at `key` of `value`.
pub(crate) fn payload_text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// A notice without a detail.
pub(crate) fn notice(tone: Tone, pane: &str, text: impl Into<String>) -> Notice {
    notice_line(tone, pane, text, None)
}

/// A notice with an optional second line.
pub(crate) fn notice_line(
    tone: Tone,
    pane: &str,
    text: impl Into<String>,
    detail: Option<String>,
) -> Notice {
    Notice {
        pane: pane.to_owned(),
        tone,
        text: text.into(),
        detail,
        steps: Vec::new(),
        field_errors: Vec::new(),
        actions: Vec::new(),
        until_start: None,
    }
}

/// A refused field, which the pane shows beside that field, and nothing is applied.
pub(crate) fn field_error(pane: &str, field: &str, message: &str) -> ActReply {
    let mut notice = notice(Tone::Error, pane, message);
    notice.field_errors = vec![FieldError {
        field: field.to_owned(),
        message: message.to_owned(),
    }];
    reply(false, Some(notice), Vec::new(), false, Refresh::None)
}

/// A failure that is not a field error.
pub(crate) fn error(pane: &str, text: &str) -> ActReply {
    reply(
        false,
        Some(notice(Tone::Error, pane, text)),
        Vec::new(),
        false,
        Refresh::None,
    )
}

/// A direct reply of an action that finished now.
pub(crate) fn reply(
    ok: bool,
    notice: Option<Notice>,
    effects: Vec<HostEffect>,
    close_pane: bool,
    refresh: Refresh,
) -> ActReply {
    ActReply {
        ok,
        notice,
        effects,
        close_pane,
        refresh,
        pending: None,
        form: None,
        open: None,
    }
}

/// The reply of a slow action: what it is doing now, and nothing else; its result arrives later in
/// `operations_done`.
pub(crate) fn pending(operation: String, pane: String, text: String) -> ActReply {
    ActReply {
        ok: true,
        notice: None,
        effects: Vec::new(),
        close_pane: false,
        refresh: Refresh::Soon,
        pending: Some(PendingAction {
            operation,
            pane,
            text,
        }),
        form: None,
        open: None,
    }
}

#[cfg(test)]
mod tests;
