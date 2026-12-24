//! The program's `Start`, `Resume` and `Stop` of a runtime that the extension does not launch
//! (specification 25 §5.1 and §6.1). The panel takes the right to send to the runtime, reads its
//! `status` again with the endpoint's credential and, while the runtime still answers the state that
//! the action was decided from, sends the request that the controller bar's rules give for that
//! state, once. A lost answer is never followed by the request again: the panel reads the state.

use std::time::{Duration, Instant};

use serde_json::json;
use trust_runtime_client::{ControlClient, ControlError};

use super::write;
use crate::controller::{self, Installed, Sending};
use crate::request::{ActRequest, Token};
use crate::session::Session;
use crate::texts::controller as texts;
use crate::texts::forms as form_texts;
use crate::view::status::{ProgramState, RuntimeStatus};
use crate::view::types::{ActReply, Refresh, Tone};

/// How long the runtime may take to answer, as long as the controller bar waits.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a program may take to stop before its restart is given up: its outputs, its retained
/// values and its devices are closed first.
const STOP_TIMEOUT: Duration = Duration::from_secs(15);
/// How often the state is read while the program stops.
const STATE_POLL: Duration = Duration::from_millis(100);

/// Performs the program control `control` (`start`, `resume`, `stop` or `restart`) of the runtime that the
/// request names, and answers the outcome as the notice of the pane that started it.
pub(crate) fn act(session: &Session, request: &ActRequest, control: &str) -> ActReply {
    let pane = super::pane(request);
    let Some(id) = super::payload_text(&request.op.payload, "runtime") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    let Some(runtime) = session.runtime(&id) else {
        return super::error(&pane, form_texts::RUNTIME_NOT_SHOWN);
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
        status.installed = Installed::from_lookup(&client.request("program.active", None));
    }
    if controller::program_expected(&status) != request.op.payload["expected"] {
        return read_again(&pane, texts::CHANGED);
    }
    // Start, Stop and Restart do not depend on the debugger.
    let bar = controller::program_bar(&runtime.name, &status, false);
    if control == "restart" {
        return match (&bar.restart.reason, bar.restart.enabled) {
            (_, true) => restart(&mut client, &pane, &status),
            (reason, false) => super::error(&pane, reason.as_deref().unwrap_or(texts::CHANGED)),
        };
    }
    let Some(control) = [bar.start, bar.stop]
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
        // The card says that the program starts, and then that it runs.
        Ok(_) => super::reply(true, None, Vec::new(), false, Refresh::Now),
        Err(ControlError::Refused { error, .. }) => read_again(&pane, &texts::refused(&error)),
        Err(_) => read_again(&pane, texts::NO_ANSWER),
    }
}

/// Stops the program and starts it again with the retained values, so that it loads the saved
/// settings of its devices: only a program that starts from Stopped reads them (specification 34
/// STATE-08). A program that does not stop in time is not started a second time.
fn restart(client: &mut ControlClient, pane: &str, status: &RuntimeStatus) -> ActReply {
    if status.state != Some(ProgramState::Stopped) {
        if let Err(error) = client.request("shutdown", None) {
            return read_again(pane, &write::error_text(error));
        }
        let deadline = Instant::now() + STOP_TIMEOUT;
        loop {
            let state = match client.request("status", None) {
                Ok(status) => RuntimeStatus::read(&status).state,
                Err(error) => return read_again(pane, &write::error_text(error)),
            };
            if state == Some(ProgramState::Stopped) {
                break;
            }
            if Instant::now() >= deadline {
                return read_again(pane, texts::RESTART_DID_NOT_STOP);
            }
            std::thread::sleep(STATE_POLL);
        }
    }
    match client.request("restart", Some(json!({ "mode": controller::START_MODE }))) {
        Ok(_) => super::reply(
            true,
            Some(super::notice(Tone::Ok, pane, texts::RESTARTED)),
            Vec::new(),
            false,
            Refresh::Now,
        ),
        Err(ControlError::Refused { error, .. }) => read_again(pane, &texts::refused(&error)),
        Err(_) => read_again(pane, texts::NO_ANSWER),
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
