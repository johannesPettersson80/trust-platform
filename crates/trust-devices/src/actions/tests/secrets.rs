//! The check that keeps a form's secret from travelling over plain TCP to another computer
//! (specification 25 §5.9).

use std::time::Instant;

use serde_json::json;

use super::config::{
    applied, named, project_target_with, request, script, seen, topology_of, TOKEN,
};
use crate::actions::act;
use crate::actions::write::secret_refusal;
use crate::fake_runtime::FakeRuntime;
use crate::request::Token;

/// Specification 25 §5.9 and specification 11, communication apply mutation and security: over
/// plain TCP to another computer, a `comm.apply` of an `io.toml` connection whose password is the
/// marker `<redacted>` of a stored password is sent, since the runtime keeps the stored value in
/// its place; a typed secret is refused by its field, at any depth, beside a marker too; a
/// `comm.test` with the marker is refused, as its probe reads the value it is given, and so is a
/// `comm.apply` with the marker of a protocol that `runtime.toml` configures, which takes the text
/// as it is given; to a runtime on this computer this check refuses nothing, as the runtime
/// decides. Wrong behaviour caught: the marker refused in an Apply of an `io.toml` connection
/// (until checklist G580), a typed secret sent, and the marker sent in a Test or in an Apply of
/// OPC UA's or the mesh's settings.
#[test]
fn the_marker_of_a_stored_secret_is_no_secret_in_an_apply_to_another_computer() {
    let remote = "tcp://192.0.2.10:9901";
    let mqtt = |params: serde_json::Value| json!({ "protocol": "mqtt", "params": params });
    let kept = mqtt(json!({ "broker": "10.0.0.7:1883", "password": "<redacted>" }));
    let typed = mqtt(json!({ "broker": "10.0.0.7:1883", "password": "s3cret" }));
    let beside = mqtt(json!({
        "connections": [
            { "name": "a", "password": "<redacted>" },
            { "name": "b", "token": "t0k3n" },
        ],
    }));

    assert_eq!(secret_refusal(remote, "comm.apply", &kept), None);
    assert_eq!(
        secret_refusal(remote, "comm.apply", &typed).as_deref(),
        Some("password")
    );
    assert_eq!(
        secret_refusal(remote, "comm.apply", &beside).as_deref(),
        Some("token")
    );
    assert_eq!(
        secret_refusal(remote, "comm.test", &kept).as_deref(),
        Some("password")
    );
    for (protocol, key) in [("opcua", "password"), ("mesh", "auth_token")] {
        let marked = json!({ "protocol": protocol, "params": { key: "<redacted>" } });
        assert_eq!(
            secret_refusal(remote, "comm.apply", &marked).as_deref(),
            Some(key),
            "{protocol}"
        );
    }
    for local in ["tcp://127.0.0.1:9901", "unix:///run/trust/control.sock"] {
        assert_eq!(secret_refusal(local, "comm.apply", &typed), None, "{local}");
    }
}

/// Specification 25 §5.9: the form never shows a password, so that an empty one is the saved one, and a
/// runtime on another computer has it alone. Catches the changed topic that erases the broker's password.
/// A login whose user name is taken out goes with its password.
#[test]
fn an_edit_on_another_computer_keeps_the_password_that_the_form_does_not_show() {
    let mut topology = topology_of("host:line-pc", "line", "line");
    topology["hosts"][0]["runtimes"][0]["endpoints"] = json!([{
        "id": "endpoint:line:mqtt", "kind": "broker", "protocol": "mqtt", "name": "Broker",
        "role": "client", "health": "connected", "detail": "", "owned": true, "supports_test": true,
        "source": "self",
        "params": {
            "broker": "10.0.0.7:1883", "client_id": "line", "topic_in": "line/in", "topic_out": "line/out",
            "username": "operator", "password": "<redacted>",
        },
    }]);
    let runtime = FakeRuntime::start(script(topology.clone()));
    let (mut panel, view) = seen(None, vec![project_target_with(&runtime, topology)]);
    let session = panel.session("dc-test", Instant::now());
    let line = named(&view, "line");
    let broker = &line.connections[0];

    let payload = json!({
        "protocol": "mqtt", "runtime": line.id.as_str(), "connection": broker.id.as_str(),
    });
    let mut open = request("form.open", payload.clone());
    open.host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));
    let form = act(session, open).form.expect("the form of the broker");
    let password = form
        .sections
        .iter()
        .flat_map(|section| &section.fields)
        .find(|field| field.id == "password")
        .expect("the password's field");
    assert!(
        password.value.is_null(),
        "no page gets it: {}",
        password.value
    );
    assert_eq!(
        password.placeholder.as_deref(),
        Some("Saved. Type a new one to replace it.")
    );

    for (user, typed, sent) in [
        ("operator", "", json!("<redacted>")),
        ("operator", "EXAMPLE", json!("EXAMPLE")),
        ("", "", json!("")),
    ] {
        let mut save = request("connection.save", payload.clone());
        save.op.payload["form"] = json!(form.id);
        for (key, value) in [
            ("broker", "10.0.0.7:1883"),
            ("client_id", "line"),
            ("topic_in", "line/new"),
            ("topic_out", "line/out"),
            ("username", user),
            ("password", typed),
        ] {
            save.values.insert(key.to_owned(), json!(value));
        }
        save.host
            .tokens
            .insert(runtime.endpoint.clone(), Token::new(TOKEN));

        let answer = act(session, save);
        assert!(answer.ok, "{answer:?}");

        let applied = applied(&runtime)
            .pop()
            .expect("the change reached the runtime");
        let params = &applied["params"]["params"];
        assert_eq!(params["topic_in"], "line/new");
        assert_eq!(
            params.get("password").unwrap_or(&json!("")),
            &sent,
            "{user} {typed}"
        );
    }
}
