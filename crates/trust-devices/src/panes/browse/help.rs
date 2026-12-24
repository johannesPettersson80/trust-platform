//! What helps when a device cannot be read (specification 25 §5.4): each failure says what is
//! wrong in the user's words and offers the one step that solves it, in place.

use serde_json::{json, Value};

use super::{read_again, Browse, PANE};
use crate::browse::{route, server, twincat, BrowsedError};
use crate::texts::browse as texts;
use crate::view::types::{
    Action, Emphasis, ErrorBox, HostEffect, LoginField, Op, RouteHelp, Row, UiOp,
};

/// Nobody could be asked, or the answer made no sense.
pub(super) fn failed(data: &Browse<'_>, port: u16, message: &str) -> ErrorBox {
    ErrorBox {
        actions: vec![again(data, port)],
        ..ErrorBox::new(texts::BROWSE_FAILED, message)
    }
}

/// The device answered why it shows nothing.
pub(super) fn problem(data: &Browse<'_>, port: u16, error: &BrowsedError) -> ErrorBox {
    let Some((title, help)) = texts::problem(&error.code, &data.resolved.name) else {
        return failed(data, port, &error.message);
    };
    let known = data.resolved.connections.first();
    let settings = |find: &str| {
        known.map(|connection| Action {
            id: "settings".to_owned(),
            label: texts::OPEN_SETTINGS.to_owned(),
            enabled: true,
            reason: None,
            emphasis: Emphasis::Secondary,
            confirm: None,
            op: Op::Ui {
                ui: UiOp::Settings {
                    item: connection.id.clone(),
                    find: Some(find.to_owned()),
                },
            },
        })
    };
    let mut shown = ErrorBox::new(title, help);
    match error.code.as_str() {
        "cert_untrusted" => {
            let found = || twincat::text(&data.resolved.params, &["certificate_sha256"]);
            if let Some(sum) = error.server_certificate.as_deref().or_else(found) {
                shown.detail = format!("{help} {}", texts::certificate(sum));
            }
            shown.actions.push(Action {
                emphasis: Emphasis::Primary,
                ..read_again(data, port, "trust_certificate", texts::TRUST_SERVER, true)
            });
        }
        "auth_required" | "browse_denied" => {
            if let Some(settings) = settings("password") {
                texts::SAVED_LOGIN_REFUSED.clone_into(&mut shown.detail);
                shown.actions.push(settings);
            } else {
                if data.resolved.signed_in {
                    texts::LOGIN_REFUSED.clone_into(&mut shown.detail);
                }
                shown.fields = fields(&server::LOGIN);
                shown.actions.push(sign_in(data, port));
            }
        }
        "client_cert_refused" => {
            shown.actions.push(Action {
                emphasis: Emphasis::Primary,
                ..again(data, port)
            });
            if let Some(own) = &error.own_certificate {
                shown.detail = texts::let_trust_in(&own.name, &own.thumbprint);
                shown.actions.push(save_certificate(&own.der));
            }
        }
        "unsupported_security_profile" => {
            if let Some(security) = server::security(&data.resolved.params) {
                shown.detail = texts::asked_for_security(&security);
            }
            shown.actions.extend(settings("security"));
        }
        "endpoint_unreachable" => {
            shown.actions.push(again(data, port));
            shown.actions.extend(settings("endpoint"));
        }
        _ => shown.actions.push(again(data, port)),
    }
    shown
}

/// Saves truST's certificate as a file: some servers, such as those of Siemens PLCs, take the
/// certificates that they accept only as files.
fn save_certificate(der: &str) -> Action {
    Action {
        id: "save_certificate".to_owned(),
        label: texts::SAVE_CERTIFICATE.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Host {
            effect: HostEffect::SaveFile {
                title: texts::SAVE_CERTIFICATE.to_owned(),
                name: texts::CERTIFICATE_FILE.to_owned(),
                base64: der.to_owned(),
            },
        },
    }
}

fn again(data: &Browse<'_>, port: u16) -> Action {
    read_again(data, port, "read_again", texts::READ_AGAIN, false)
}

fn fields(login: &[(&str, &str); 2]) -> Vec<LoginField> {
    login
        .iter()
        .map(|(id, label)| LoginField {
            id: (*id).to_owned(),
            label: (*label).to_owned(),
            secret: *id == "password",
        })
        .collect()
}

/// Keeps the login for this server and reads it again.
fn sign_in(data: &Browse<'_>, port: u16) -> Action {
    let first = Op::Rust {
        action: "browse.sign_in".to_owned(),
        payload: json!({
            "pane": PANE,
            "endpoint_url": twincat::text(&data.resolved.params, &["endpoint_url"]),
        }),
    };
    followed(data, port, "sign_in", texts::SIGN_IN, first)
}

/// An action that reads the device again once `first` succeeded.
fn followed(data: &Browse<'_>, port: u16, id: &str, label: &str, first: Op) -> Action {
    Action {
        emphasis: Emphasis::Primary,
        op: Op::Followed {
            first: Box::new(first),
            then: Box::new(again(data, port).op),
        },
        ..read_again(data, port, id, label, false)
    }
}

/// A controller that does not know the computer that runs the program: its administrator signs in once
/// and the route is there, or takes the files that create it.
pub(super) fn route(data: &Browse<'_>, port: u16, plan: Option<&Value>) -> RouteHelp {
    let said = |key: &str| plan.and_then(|plan| plan.get(key));
    let create = (|| {
        let runtime = data.resolved.runtime.as_ref()?;
        let name = said("route_name")?
            .as_str()
            .filter(|name| !name.is_empty())?;
        let target = said("target").filter(|part| part.is_object())?;
        let local = said("local").filter(|part| part.is_object())?;
        let first = Op::Rust {
            action: "ads.route_add".to_owned(),
            payload: json!({
                "pane": PANE,
                "runtime": runtime,
                "route_name": name,
                "target": target,
                "local": local,
            }),
        };
        Some(followed(
            data,
            port,
            "create_route",
            texts::CREATE_ROUTE,
            first,
        ))
    })();
    let runtime = &data.resolved.runtime_name;
    let end = |label: &str, key: &str| {
        let end = said(key)?;
        let text = |key: &str| end.get(key)?.as_str().filter(|text| !text.is_empty());
        let parts = [text("ip").or_else(|| text("chosen_ip")), text("ams_net_id")];
        let value: Vec<&str> = parts.into_iter().flatten().collect();
        let mut letters = label.chars();
        let first = letters.next()?.to_uppercase();
        (!value.is_empty()).then(|| Row {
            label: first.chain(letters).collect(),
            value: value.join(" · "),
            tone: None,
            wide: true,
            copy: None,
            link: None,
        })
    };
    RouteHelp {
        title: texts::no_route(runtime),
        ends: [
            end(texts::CONTROLLER, "target"),
            end(&texts::computer_of(runtime), "local"),
        ]
        .into_iter()
        .flatten()
        .collect(),
        text: if create.is_some() {
            texts::ROUTE_HELP
        } else {
            texts::ROUTE_NEEDS_TARGET
        }
        .to_owned(),
        fields: create
            .as_ref()
            .map(|_| fields(&route::LOGIN))
            .unwrap_or_default(),
        create,
        by_hand: texts::ROUTE_BY_HAND.to_owned(),
        files: said("artifacts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(copy)
            .collect(),
    }
}

/// Copies one of the files that create the route on the controller itself.
fn copy(artifact: &Value) -> Option<Action> {
    let content = artifact.get("content")?.as_str()?;
    let kind = artifact.get("kind")?.as_str()?;
    Some(Action {
        id: format!("copy_{kind}"),
        label: texts::copy_route(kind)?.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Host {
            effect: HostEffect::Copy {
                text: content.to_owned(),
            },
        },
    })
}
