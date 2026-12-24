//! A server or a controller whose variables the program does not use yet (specification 25 §5.4):
//! `browse.server` asks the address that the user typed and opens the choice of its variables, and
//! `browse.sign_in` keeps the login of an OPC UA server for this panel until the variables are
//! added. The login never returns to the webview.

use serde_json::{json, Map, Value};
use trust_runtime::ads::canonicalize_ams_net_id;
use trust_runtime::control::offline_comm_discover_json;

use super::cache::Login;
use super::twincat;
use crate::actions;
use crate::actions::write::{self, Asker};
use crate::panes::browse::Found;
use crate::request::ActRequest;
use crate::session::Session;
use crate::texts::browse as texts;
use crate::view::types::{ActReply, FieldError, Refresh, Tone};

/// How long the server has to answer, in milliseconds.
const TIMEOUT_MS: u64 = 1500;

/// The login of a server, as the pane asks for it.
pub(crate) const LOGIN: [(&str, &str); 2] = [
    ("username", texts::USER_NAME),
    ("password", texts::PASSWORD),
];

#[must_use]
pub(crate) fn typed(session: &Session, request: &ActRequest) -> ActReply {
    let pane = actions::pane(request);
    let payload = &request.op.payload;
    let Some(protocol) = actions::payload_text(payload, "protocol") else {
        return actions::error(&pane, texts::NO_SOURCE);
    };
    let address = request
        .values
        .get("address")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if address.is_empty() {
        return refused(&pane, &[("address", texts::ENTER_ADDRESS)]);
    }
    let net_id = twincat::text(&request.values, &["ams_net_id"]);
    let known = match net_id.map(canonicalize_ams_net_id) {
        Some(None) => return refused(&pane, &[("ams_net_id", texts::NET_ID_FORM)]),
        Some(Some(id)) => Some(json!({ "host": address, "target_net_id": id })),
        None => None,
    };
    let target = match write::target(session, request) {
        Ok(target) => target,
        Err(message) => return actions::error(&pane, &message),
    };
    let Some(asker) = write::asker(target.runtime) else {
        return actions::error(&pane, texts::NOT_BROWSED);
    };
    let (name, params) = if let Some(known) = known {
        (texts::ADS_DEVICE.to_owned(), known)
    } else {
        let question = json!({
            "protocol": protocol,
            "scope": { "host": address, "timeout_ms": TIMEOUT_MS },
        });
        let answer = match asker {
            Asker::Here(_) => offline_comm_discover_json(question),
            Asker::Runtime(endpoint) => {
                write::send_control(request, &endpoint, "comm.discover", &question)
            }
        };
        let answer = match answer {
            Ok(answer) => answer,
            Err(reason) => return refused(&pane, &[("address", &reason)]),
        };
        let Some(found) = best(&answer) else {
            let nobody = texts::no_server(&protocol, address);
            let mut wrong = vec![("address", nobody.as_str())];
            if protocol == "ads" {
                wrong.push(("ams_net_id", texts::ENTER_NET_ID));
            }
            return refused(&pane, &wrong);
        };
        found
    };
    let mut reply = actions::reply(true, None, Vec::new(), true, Refresh::None);
    let found = Found {
        id: &format!("typed:{protocol}:{address}"),
        name: &name,
        protocol: &protocol,
        target: &params,
        runtime: Some(target.runtime.id.as_str()),
    };
    reply.open = Some(found.choose(None));
    reply
}

/// `browse.sign_in`: the login that the user gives for one server.
#[must_use]
pub(crate) fn sign_in(session: &Session, request: &ActRequest) -> ActReply {
    let pane = actions::pane(request);
    let Some(endpoint) = actions::payload_text(&request.op.payload, "endpoint_url") else {
        return actions::error(&pane, texts::NO_SOURCE);
    };
    match login(&request.values, &LOGIN) {
        Ok([username, password]) => {
            session
                .browse()
                .sign_in(&endpoint, Login { username, password });
            actions::reply(true, None, Vec::new(), false, Refresh::None)
        }
        Err(missing) => {
            let mut notice = actions::notice(Tone::Error, &pane, texts::LOGIN_INCOMPLETE);
            notice.field_errors = missing;
            actions::reply(false, Some(notice), Vec::new(), false, Refresh::None)
        }
    }
}

/// The login that `values` carries, or the fields of `asked` that are still empty.
pub(super) fn login(
    values: &Map<String, Value>,
    asked: &[(&str, &str); 2],
) -> Result<[String; 2], Vec<FieldError>> {
    let value = |field: &str| {
        values
            .get(field)
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .map(str::to_owned)
    };
    match asked.map(|(field, _)| value(field)) {
        [Some(username), Some(password)] => Ok([username, password]),
        _ => Err(asked
            .iter()
            .filter(|(field, _)| value(field).is_none())
            .map(|(field, label)| FieldError {
                field: (*field).to_owned(),
                message: texts::enter(label),
            })
            .collect()),
    }
}

/// What the user typed cannot be used: why, beside each field that it concerns.
fn refused(pane: &str, wrong: &[(&str, &str)]) -> ActReply {
    let mut notice = actions::notice(Tone::Error, pane, wrong[0].1);
    let fields = wrong.iter().map(|(field, message)| FieldError {
        field: (*field).to_owned(),
        message: (*message).to_owned(),
    });
    notice.field_errors = fields.collect();
    actions::reply(false, Some(notice), Vec::new(), false, Refresh::None)
}

/// The server's name and the way to it.
fn best(answer: &Value) -> Option<(String, Value)> {
    let candidates = answer["candidates"].as_array()?;
    let best = safest(candidates.iter(), |candidate| &candidate["params"])?;
    let name = best["label"].as_str().unwrap_or_default();
    Some((name.to_owned(), best["params"].clone()))
}

/// Of the ways that a server offers, the safest one that truST can use.
pub(crate) fn safest<'a, T>(
    ways: impl Iterator<Item = &'a T>,
    params: impl Fn(&T) -> &Value,
) -> Option<&'a T> {
    let safety = |params: &Value| {
        let mode = match params["security_mode"].as_str() {
            Some("sign_and_encrypt") => 2,
            Some("sign") => 1,
            _ => 0,
        };
        (mode, params["security_policy"] == "aes128sha256rsaoaep")
    };
    ways.filter(|way| params(way)["unsupported"] != true)
        .max_by_key(|way| safety(params(way)))
}

/// The security that the settings of an OPC UA server ask for, in the user's words; `None` for settings of
/// anything else.
pub(crate) fn security(params: &Map<String, Value>) -> Option<String> {
    let said = |key: &str| twincat::text(params, &[key]);
    said("endpoint_url")?;
    Some(texts::opcua_security(
        said("security_policy"),
        said("security_mode"),
    ))
}

/// Puts the login that the user gave this panel for the server into `target`, and says whether
/// there is one.
pub(super) fn signed_in(session: &Session, target: &mut Map<String, Value>) -> bool {
    let login = twincat::text(target, &["endpoint_url"])
        .and_then(|endpoint| session.browse().login(endpoint));
    let Some(login) = login else {
        return false;
    };
    target.insert("auth".to_owned(), json!("username"));
    target.insert("username".to_owned(), json!(login.username));
    target.insert("password".to_owned(), json!(login.password));
    true
}

/// Leaves the login out of `target`. A server that wants one is asked like that first: its answer
/// says whether its certificate is trusted, before the user types a password for it.
pub(super) fn without_login(target: &mut Map<String, Value>) {
    for login in ["username", "password"] {
        target.remove(login);
    }
    target.insert("auth".to_owned(), json!("anonymous"));
}

/// Whether the server lets nobody in without a login, which the user has not given yet.
pub(super) fn needs_login(target: &Map<String, Value>) -> bool {
    twincat::text(target, &["auth"]) == Some("username") && !target.contains_key("password")
}
