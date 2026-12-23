//! A simulated plant is saved into its project, and taken out of it (specification 47 §13 and §16).

use super::{effects, error, notice, notice_line, pane, payload_text, reply};
use crate::in_use::{Change, InUse};
use crate::plants::{self, Refused};
use crate::request::ActRequest;
use crate::session::{KnownRuntime, Session};
use crate::texts::plants as texts;
use crate::view::types::{ActReply, Action, Emphasis, ItemId, Op, Pane, Refresh, Tone, UiOp};

/// The code of a change whose file somebody else changed first.
const CONFLICT: &str = "revision_conflict";

/// `plant.save`: the plant of the setup window goes into the runtime's project.
pub(super) fn save(session: &Session, request: &ActRequest) -> ActReply {
    let pane = pane(request);
    let runtime = match runtime(session, request) {
        Ok(runtime) => runtime,
        Err(reason) => return error(&pane, &reason),
    };
    let folder = match plants::folder(session, runtime.id.as_str()) {
        Ok(folder) => folder,
        Err(reason) => return error(&pane, &reason),
    };
    let Some(plant) = request
        .values
        .get("plant")
        .filter(|plant| plant.is_object())
    else {
        return error(&pane, texts::NOTHING_TO_SAVE);
    };
    let revision = payload_text(&request.op.payload, "revision");
    if let Err(refused) = plants::save(&folder, plant, revision.as_deref()) {
        return refusal(&pane, runtime, request, &refused);
    }
    let id = plant["id"].as_str().unwrap_or_default();
    let name = plant["name"].as_str().unwrap_or(id);
    let item = plants::item(&runtime.id, id);
    let (effect, next) = InUse::of(runtime).says(&Change::of_a_device(), false);
    let mut saved = notice_line(
        Tone::Ok,
        &format!("inspector:{}", item.as_str()),
        texts::saved(name),
        Some(effect),
    );
    saved.actions.extend(next);
    reply(
        true,
        Some(saved),
        vec![effects::select(item)],
        true,
        Refresh::Now,
    )
}

/// `plant.remove`: the plant leaves the runtime's project.
pub(super) fn remove(session: &Session, request: &ActRequest) -> ActReply {
    let pane = pane(request);
    let removed = runtime(session, request).and_then(|runtime| {
        let item = payload_text(&request.op.payload, "connection").unwrap_or_default();
        let shown = runtime
            .connection(&item)
            .ok_or_else(|| texts::PLANT_NOT_SHOWN.to_owned())?;
        let id = plants::plant_of(runtime, &item).ok_or(texts::PLANT_NOT_SHOWN)?;
        let folder = plants::folder(session, runtime.id.as_str())?;
        plants::remove(&folder, &id, None).map_err(|refused| refused.message)?;
        Ok((runtime, shown.name.clone()))
    });
    match removed {
        Ok((runtime, name)) => {
            let (effect, next) = InUse::of(runtime).says(&Change::of_a_device(), false);
            let mut removed = notice_line(
                Tone::Ok,
                &format!("inspector:{}", runtime.id.as_str()),
                texts::removed(&name),
                Some(effect),
            );
            removed.actions.extend(next);
            reply(
                true,
                Some(removed),
                vec![effects::select(runtime.id.clone())],
                true,
                Refresh::Now,
            )
        }
        Err(reason) => error(&pane, &reason),
    }
}

fn runtime<'a>(session: &'a Session, request: &ActRequest) -> Result<&'a KnownRuntime, String> {
    payload_text(&request.op.payload, "runtime")
        .and_then(|id| session.runtime(&id))
        .ok_or_else(|| texts::NOT_SHOWN.to_owned())
}

/// Why the plant was not saved. After somebody else's change the window can start again from the
/// saved plant.
fn refusal(
    pane: &str,
    runtime: &KnownRuntime,
    request: &ActRequest,
    refused: &Refused,
) -> ActReply {
    if refused.code != CONFLICT {
        return error(pane, &refused.message);
    }
    let mut conflict = notice(Tone::Error, pane, texts::CHANGED_SINCE);
    conflict.actions.push(Action {
        id: "load_saved".to_owned(),
        label: texts::LOAD_SAVED.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Plant {
                    runtime: runtime.id.clone(),
                    plant: payload_text(&request.op.payload, "plant").map(ItemId),
                },
            },
        },
    });
    reply(false, Some(conflict), Vec::new(), false, Refresh::None)
}
