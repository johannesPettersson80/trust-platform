//! `Undo` of a connection's change and of a computer's (specification 25 §5.9): what the change replaced is read before
//! it, and a change that wrote the project offers to put it back.

use std::path::PathBuf;
use std::sync::MutexGuard;

use serde_json::Value;
use trust_runtime::search::project_choices;

use super::{computers, error, notice, pane, payload_text, reply};
use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::settings as texts;
use crate::undo::{self, alone, Texts};
use crate::view::types::{ActReply, Refresh, Tone};

/// The actions that change the connections of a runtime's project, with the variables that truST
/// declares for them and what the project allows its program.
const UNDOABLE: [&str; 8] = [
    "connection.save",
    "connection.remove",
    "connection.disable",
    "connection.enable",
    "browse.save",
    "runtime.allow",
    "plant.save",
    "plant.remove",
];

/// The actions that change which computers are on the project's canvas.
const COMPUTERS: [&str; 2] = ["computer.save", "computer.remove"];

/// The files of a project before an action changes them.
pub(super) struct Before {
    /// Nobody else changes a project until this action has.
    _alone: MutexGuard<'static, ()>,
    texts: Texts,
    /// The project whose connections change, which can also get new files.
    connections_of: Option<PathBuf>,
}

/// The files that the action may write, as they are before it; `None` for an action that `Undo` does
/// not cover or a runtime whose project is not on this computer.
pub(super) fn before(session: &Session, request: &ActRequest) -> Option<Before> {
    undo::begin();
    let action = request.op.action.as_str();
    if COMPUTERS.contains(&action) && !computers::takes_runtimes(request) {
        let file = project_choices::path(request.project.as_deref()?);
        return Some(Before {
            _alone: alone(),
            texts: Texts::read([file]),
            connections_of: None,
        });
    }
    if !UNDOABLE.contains(&action) {
        return None;
    }
    let runtime = session.runtime(&payload_text(&request.op.payload, "runtime")?)?;
    let folder = runtime.folder.clone()?;
    Some(Before {
        _alone: alone(),
        texts: Texts::of_connections(&folder),
        connections_of: Some(folder),
    })
}

/// `answered` with `Undo` when the action changed the files that `before` holds.
pub(super) fn offered(
    session: &mut Session,
    mut answered: ActReply,
    before: Option<Before>,
) -> ActReply {
    let step = before.and_then(|before| match before.connections_of {
        Some(folder) => before.texts.connections_changed(&folder),
        None => before.texts.changed(),
    });
    if let Some(step) = step {
        if let Some(notice) = &mut answered.notice {
            notice.actions.push(step.button());
        }
        session.keep_undo(step);
    }
    answered
}

/// `project.undo`: the files that the change of the button replaced get their earlier texts back,
/// while it is the last change of the panel.
pub(super) fn undo(session: &mut Session, request: &ActRequest) -> ActReply {
    let change = request.op.payload.get("change").and_then(Value::as_u64);
    let step = match session.take_undo(change) {
        Ok(step) => step,
        Err(reason) => return error(&pane(request), reason),
    };
    let _alone = alone();
    match step.restore() {
        Ok(()) => reply(
            true,
            Some(notice(Tone::Ok, &pane(request), texts::UNDONE)),
            Vec::new(),
            false,
            Refresh::Now,
        ),
        Err(reason) => error(&pane(request), &reason),
    }
}
