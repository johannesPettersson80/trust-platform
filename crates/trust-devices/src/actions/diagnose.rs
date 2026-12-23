//! `connection.diagnose`: the connection of a socket block tested step by step from where its program
//! runs (specification 25 §5.13; specification 49 §8 item 4). The notice says what the test found, and
//! has a short line for each of its steps.

use trust_runtime_client::diagnose::Step;

use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::traffic::{self as texts, Socket};
use crate::traffic;
use crate::view::types::{ActReply, Refresh, Row, Tone};

/// Tests the connection that the payload names.
#[must_use]
pub(super) fn diagnose(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let item = super::payload_text(&request.op.payload, "connection").unwrap_or_default();
    let tested = traffic::place(session, &item)
        .and_then(|place| Ok((place.socket(), traffic::test(&place, &request.host)?)));
    match tested {
        Ok((socket, diagnosis)) => {
            let ok = diagnosis.ok();
            let tone = if ok { Tone::Ok } else { Tone::Error };
            let said = if ok && socket == Socket::Client {
                texts::WORKS.to_owned()
            } else {
                texts::cause(&diagnosis.cause)
            };
            let mut notice = super::notice(tone, &pane, said);
            notice.steps = diagnosis
                .steps
                .iter()
                .map(|step| row(socket, step))
                .collect();
            super::reply(ok, Some(notice), Vec::new(), false, Refresh::None)
        }
        Err(text) => super::error(&pane, &text),
    }
}

fn row(socket: Socket, step: &Step) -> Row {
    let (label, value) = texts::step(socket, &step.step, step.ok, &step.result, step.ms);
    Row {
        label,
        value,
        tone: Some(if step.ok { Tone::Ok } else { Tone::Error }),
        wide: false,
        copy: None,
        link: None,
    }
}
