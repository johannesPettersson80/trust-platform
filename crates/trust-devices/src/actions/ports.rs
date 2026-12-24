//! `runtime.use_free_ports` (specification 25 §5.1): a managed runtime whose port another program
//! holds gets a free one in `fleet.toml` and in its own `runtime.toml`, and starts with it. And the
//! port of a new server, beside the other runtimes of its computer (§5.8).

use std::collections::BTreeSet;

use serde_json::json;
use trust_runtime::config::fleet_manifest::use_free_ports;

use super::effects;
use super::{error, notice_line, pane, payload_text, reply};
use crate::address;
use crate::request::ActRequest;
use crate::session::{KnownRuntime, Session};
use crate::texts::forms;
use crate::texts::story as texts;
use crate::view::types::{ActReply, Form, HostEffect, ManagedAction, Refresh, Tone};

/// The setting of a server that says where it listens.
const LISTEN: &str = "listen";

/// Lets the new server in `form` start with a port that no other runtime of the same computer listens at
/// (specification 25 §5.8). The Simulator serves nobody, so it takes no port away.
pub(super) fn beside_the_others(session: &Session, runtime: &KnownRuntime, form: &mut Form) {
    // Where a runtime is that is not on this computer.
    let elsewhere = |known: &KnownRuntime| {
        let endpoint = known.control_endpoint.as_deref();
        endpoint
            .filter(|endpoint| !address::on_this_computer(endpoint))
            .and_then(address::endpoint_host)
    };
    let split = |listen: &str| {
        let (network, port) = listen.rsplit_once(':')?;
        Some((network.to_owned(), port.parse::<u16>().ok()?))
    };
    let place = elsewhere(runtime);
    let taken: BTreeSet<u16> = session
        .runtimes()
        .iter()
        .filter(|other| other.id != runtime.id && !other.simulator && elsewhere(other) == place)
        .flat_map(|other| &other.connections)
        .filter_map(|connection| split(connection.params.get(LISTEN)?.as_str()?))
        .map(|(_, port)| port)
        .collect();
    let sections = form.sections.iter_mut();
    let fields = sections.flat_map(|section| &mut section.fields);
    for field in fields.filter(|field| field.id == LISTEN) {
        let Some((network, usual)) = field.value.as_str().and_then(split) else {
            continue;
        };
        if let Some(free) = (usual..=u16::MAX).find(|port| !taken.contains(port)) {
            field.value = json!(format!("{network}:{free}"));
        }
    }
}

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
