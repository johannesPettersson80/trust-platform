//! `ads.route_add` (specification 25 §5.4; specification 11 §6.9.7): a `TwinCAT` controller answers
//! only computers that it has a route to. The administrator of the controller signs in once in the
//! pane, whoever reaches the controller for the program creates the route, and the pane reads the
//! tags. The login is held only for the one request that carries it: it is never stored, echoed or
//! logged.

use std::net::SocketAddr;

use serde_json::{json, Value};
use trust_runtime::control::offline_ads_route_add_json;

use super::server::login;
use crate::actions::write::{self, Asker};
use crate::actions::{self, payload_text};
use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::browse as texts;
use crate::view::types::{ActReply, Refresh, Tone};

/// The login of the controller's administrator, as the pane asks for it.
pub(crate) const LOGIN: [(&str, &str); 2] = [
    ("username", texts::ADMINISTRATOR),
    ("password", texts::PASSWORD),
];

#[must_use]
pub(crate) fn add(session: &Session, request: &ActRequest) -> ActReply {
    let pane = actions::pane(request);
    let target = match write::target(session, request) {
        Ok(target) => target,
        Err(message) => return actions::error(&pane, &message),
    };
    let login = match login(&request.values, &LOGIN) {
        Ok(login) => login,
        Err(missing) => {
            let mut notice = actions::notice(Tone::Error, &pane, texts::ROUTE_NEEDS_LOGIN);
            notice.field_errors = missing;
            return actions::reply(false, Some(notice), Vec::new(), false, Refresh::None);
        }
    };
    let answer = match write::asker(target.runtime) {
        None => Err(crate::texts::forms::runtime_did_not_answer(
            &target.runtime.name,
        )),
        Some(Asker::Here(_)) => {
            route(request, &login, "trusted_same_host").and_then(offline_ads_route_add_json)
        }
        Some(Asker::Runtime(endpoint)) => route(request, &login, credential_channel(&endpoint))
            .and_then(|route| write::send_control(request, &endpoint, "ads.route_add", &route)),
    };
    match answer {
        Ok(_) => actions::reply(
            true,
            Some(actions::notice(
                Tone::Ok,
                &pane,
                texts::route_created(&target.runtime.name),
            )),
            Vec::new(),
            false,
            Refresh::None,
        ),
        Err(reason) => actions::error(&pane, &reason),
    }
}

/// The route as the controller's own answer planned it, with the administrator's login.
fn route(
    request: &ActRequest,
    [username, password]: &[String; 2],
    channel: &str,
) -> Result<Value, String> {
    let payload = &request.op.payload;
    let part = |key: &str| {
        payload
            .get(key)
            .filter(|part| part.is_object())
            .ok_or_else(|| texts::ROUTE_NEEDS_TARGET.to_owned())
    };
    Ok(json!({
        "route_name": payload_text(payload, "route_name").ok_or(texts::ROUTE_NEEDS_TARGET)?,
        "target": part("target")?,
        "local": part("local")?,
        "channel": channel,
        "credentials": { "username": username, "password": password },
    }))
}

/// The panel's own classification of its control connection; the runtime classifies it too and
/// decides whether the login may travel over it.
#[must_use]
pub(crate) fn credential_channel(endpoint: &str) -> &'static str {
    let endpoint = endpoint.trim();
    if endpoint.starts_with("tls://") {
        return "trusted_tls_admin";
    }
    let same_host = endpoint.starts_with("unix://")
        || endpoint
            .strip_prefix("tcp://")
            .and_then(|address| address.parse::<SocketAddr>().ok())
            .is_some_and(|address| address.ip().is_loopback());
    if same_host {
        "trusted_same_host"
    } else {
        "untrusted_remote_plain_tcp"
    }
}
