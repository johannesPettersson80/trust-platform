//! `connection.diagnose`: the connection of a socket block tested step by step from where its program
//! runs (specification 25 §5.13; specification 49 §8 item 4). The notice says the cause, and lists
//! what was tried.

use trust_runtime_client::diagnose::Step;

use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::connections as texts;
use crate::traffic;
use crate::view::types::{ActReply, Refresh, Row, Tone};

/// Tests the connection that the payload names.
#[must_use]
pub(super) fn diagnose(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let item = super::payload_text(&request.op.payload, "connection").unwrap_or_default();
    let tested = traffic::place(session, &item)
        .and_then(|place| traffic::test(&place, &request.host));
    match tested {
        Ok(diagnosis) => {
            let ok = diagnosis.ok();
            let tone = if ok { Tone::Ok } else { Tone::Error };
            let mut notice = super::notice(tone, &pane, diagnosis.cause.as_str());
            notice.steps = diagnosis.steps.iter().map(row).collect();
            super::reply(ok, Some(notice), Vec::new(), false, Refresh::None)
        }
        Err(text) => super::error(&pane, &text),
    }
}

fn row(step: &Step) -> Row {
    Row {
        label: texts::step(&step.step).to_owned(),
        value: texts::step_result(&step.result, step.ms),
        tone: Some(if step.ok { Tone::Ok } else { Tone::Error }),
        wide: true,
        copy: None,
    }
}
