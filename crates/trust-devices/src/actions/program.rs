//! The program's `Start`, `Resume` and `Stop` of a runtime that the extension does not launch
//! (specification 25 §5.1 and §6.1). The panel takes the right to send to the runtime, reads its
//! `status` again with the endpoint's credential and, while the runtime still answers the state that
//! the action was decided from, sends the request that the controller bar's rules give for that
//! state, once. A lost answer is never followed by the request again: the panel reads the state.

use std::time::Duration;

use trust_runtime_client::ControlError;

use super::write;
use crate::controller::{self, Installed, Sending};
use crate::request::{ActRequest, Token};
use crate::session::Session;
use crate::texts::controller as texts;
use crate::texts::forms as form_texts;
use crate::view::status::RuntimeStatus;
use crate::view::types::{ActReply, Refresh, Tone};

/// How long the runtime may take to answer, as long as the controller bar waits.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

/// Performs the program control `control` (`start`, `resume` or `stop`) of the runtime that the
/// request names, and answers the outcome as the notice of the pane that started it.
pub(crate) fn act(session: &Session, request: &ActRequest, control: &str) -> ActReply {
    let pane = super::pane(request);
    let Some(id) = super::payload_text(&request.op.payload, "runtime") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    let Some(runtime) = session.runtime(&id) else {
        return super::error(&pane, &form_texts::runtime_not_shown(&id));
    };
    let Some(endpoint) = runtime
        .control_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|endpoint| !endpoint.is_empty())
    else {
        return read_again(&pane, texts::CHANGED);
    };
    let Some(_sending) = Sending::take(endpoint) else {
        return super::error(&pane, texts::RUNTIME_BUSY);
    };
    let token = request.host.token(endpoint).map(Token::secret);
    let mut client = match write::connect_with_token(endpoint, token, ANSWER_TIMEOUT) {
        Ok(client) => client,
        Err(error) => return read_again(&pane, &error),
    };
    let mut status = match client.request("status", None) {
        Ok(status) => RuntimeStatus::read(&status),
        Err(error) => return read_again(&pane, &write::error_text(error)),
    };
    if status.needs_program() {
        match client.request("program.active", None) {
            Ok(program) => status.installed = Installed::read(program.get("active")),
            // A runtime without a store refuses this read (specification 34 §11.2).
            Err(ControlError::Refused { .. }) => {}
            Err(error) => return read_again(&pane, &write::error_text(error)),
        }
    }
    if controller::program_expected(&status) != request.op.payload["expected"] {
        return read_again(&pane, texts::CHANGED);
    }
    let Some(control) = controller::program_controls(&runtime.name, &status)
        .into_iter()
        .find(|shown| shown.id == control)
    else {
        return read_again(&pane, texts::CHANGED);
    };
    let Some(sent) = control.request.as_ref().filter(|_| control.enabled) else {
        let reason = control.reason.as_deref().unwrap_or(texts::CHANGED);
        return super::error(&pane, reason);
    };
    match client.request(sent.kind, sent.params.clone()) {
        Ok(_) => super::reply(
            true,
            Some(super::notice(Tone::Ok, &pane, texts::done(control.id))),
            Vec::new(),
            false,
            Refresh::Now,
        ),
        Err(ControlError::Refused { error, .. }) => read_again(&pane, &texts::refused(&error)),
        Err(_) => read_again(&pane, texts::NO_ANSWER),
    }
}

/// An error notice, after which the panel reads the runtime's state again.
fn read_again(pane: &str, text: &str) -> ActReply {
    super::reply(
        false,
        Some(super::notice(Tone::Error, pane, text)),
        Vec::new(),
        false,
        Refresh::Now,
    )
}
