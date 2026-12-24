//! `runtime.allow` (specification 25 §5.12; specification 49 §3): the project allows one more address
//! that its program reaches, or one more port that it opens. The project's `runtime.toml` keeps it,
//! and a runtime that answers takes it too, so that the block or the PLC that waits for it connects
//! with its next attempt, without a restart.

use serde_json::{json, Map, Value};
use trust_runtime::control::allow_address;

use super::write;
use super::{error, notice_line, pane, payload_text, reply};
use crate::in_use::{Change, InUse};
use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::forms;
use crate::texts::story as texts;
use crate::view::types::{ActReply, Refresh, Tone};

/// Adds the address or port that the payload names to the list that it names.
pub(super) fn allow(session: &Session, request: &ActRequest) -> ActReply {
    let pane = pane(request);
    let named = |key| payload_text(&request.op.payload, key);
    let (Some(list), Some(entry)) = (named("list"), named("address")) else {
        return error(&pane, forms::NO_RUNTIME);
    };
    let runtime = match write::target(session, request) {
        Ok(target) => target.runtime,
        Err(reason) => return error(&pane, &reason),
    };
    let Some(folder) = &runtime.folder else {
        return error(&pane, &texts::only_what_is_allowed(&list, false));
    };
    if let Err(reason) = allow_address(folder, &list, &entry) {
        return error(&pane, &reason);
    }
    let running = write::live(runtime).map(|endpoint| allow_now(request, endpoint, &list, &entry));
    let (detail, next) = match running {
        Some(Ok(())) => (texts::tries_again(&runtime.name), None),
        // What the running program did not take, it reads with its next start.
        Some(Err(_)) | None => InUse::of(runtime).says(&Change::of("tcp"), false),
    };
    let mut notice = notice_line(Tone::Ok, &pane, texts::ALLOWED, Some(detail));
    notice.actions.extend(next);
    notice.until_start = Some(runtime.id.clone());
    reply(true, Some(notice), Vec::new(), false, Refresh::Now)
}

/// Adds `entry` to the `list` that the runtime at `endpoint` has now, which can hold others than
/// the project's.
fn allow_now(request: &ActRequest, endpoint: &str, list: &str, entry: &str) -> Result<(), String> {
    let key = format!("sockets.{list}");
    let has = write::send_control(request, endpoint, "config.get", &json!({}))?;
    let mut entries = has[&key].as_array().cloned().unwrap_or_default();
    let entry = entry
        .parse::<u16>()
        .map_or_else(|_| Value::from(entry), Value::from);
    if entries.contains(&entry) {
        return Ok(());
    }
    entries.push(entry);
    let change = Map::from_iter([(key, Value::from(entries))]);
    write::send_control(request, endpoint, "config.set", &Value::Object(change)).map(|_| ())
}
