//! `runtime.use_free_ports` (specification 25 §5.1): a managed runtime whose port another program
//! holds gets a free one in `fleet.toml` and in its own `runtime.toml`, and starts with it.

use trust_runtime::config::fleet_manifest::use_free_ports;

use super::effects;
use super::{error, notice_line, pane, payload_text, reply};
use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::forms;
use crate::texts::story as texts;
use crate::view::types::{ActReply, HostEffect, ManagedAction, Refresh, Tone};

/// Gives the managed runtime that the payload names free ports, and starts it.
pub(super) fn use_free(session: &Session, request: &ActRequest) -> ActReply {
    let pane = pane(request);
    let named = |key| payload_text(&request.op.payload, key);
    let runtime = named("runtime").and_then(|id| session.runtime(&id));
    let (Some(runtime), Some(name), Some(root)) =
        (runtime, named("name"), session.project_folder())
    else {
        return error(&pane, forms::NO_RUNTIME);
    };
    let moved = match use_free_ports(root, &name) {
        Ok(moved) => moved,
        Err(reason) => return error(&pane, &format!("{reason:#}")),
    };
    let mut next = Vec::new();
    let control = moved.and_then(|ports| ports.control);
    if let (Some(port), Some(old)) = (control, runtime.control_endpoint.as_deref()) {
        next.extend(effects::follow_endpoint(&request.host, old, port.free));
    }
    next.push(HostEffect::Managed {
        name,
        action: ManagedAction::Start,
    });
    let (text, detail) = match moved.and_then(|ports| Some((ports, ports.first()?))) {
        Some((ports, port)) => (
            texts::uses_port(&runtime.name, port.free),
            ports.web.map(|web| texts::web_page_at(web.free)),
        ),
        None => (texts::PORTS_ARE_FREE.to_owned(), None),
    };
    let notice = notice_line(Tone::Ok, &pane, &text, detail);
    reply(true, Some(notice), next, false, Refresh::Now)
}
