//! `Apply to running runtime` of the panel's add form adds the device to the running runtime as
//! the form's Save adds it to the project's files, and selects the connection that it added
//! (specification 25 §5.9 and §5.14; checklist G554).

use std::time::Instant;

use serde_json::{json, Value};

use super::config::{
    applied, configured_topology, named, project_target, request, script, seen, topology_of, TOKEN,
};
use crate::actions::act;
use crate::fake_runtime::{FakeRuntime, Reply};
use crate::request::{ActRequest, Token};
use crate::session::Session;
use crate::topology;
use crate::view::types::{Form, HostEffect, ItemId, Op};

/// The second Modbus TCP connection, `modbus_tcp:1`, of the project's runtime `line` on
/// `host:line-pc` that answered at its control endpoint `endpoint`:
/// `["endpoint","host:line-pc",null,"line","endpoint:line:modbus_tcp:1",endpoint]`.
fn second_coupler(endpoint: &str) -> ItemId {
    ItemId(topology::encode(&[
        Some("endpoint"),
        Some("host:line-pc"),
        None,
        Some("line"),
        Some("endpoint:line:modbus_tcp:1"),
        Some(endpoint),
    ]))
}

/// What the runtime answers of a saved I/O configuration that it applies on its next start.
const SAVED: &str = "I/O configuration saved. Restart the runtime to apply it.";

/// The add form of `protocol` for `runtime`, as `form.open` answers it without a connection.
fn add_form(session: &mut Session, runtime: &str, protocol: &str) -> Form {
    let reply = act(
        session,
        request(
            "form.open",
            json!({ "protocol": protocol, "runtime": runtime }),
        ),
    );
    reply.form.expect("form.open answers the add form")
}

/// `Apply to running runtime` of `form` with `values`, as the panel sends it, with the token that
/// the extension stored for the control endpoint of `runtime`.
fn apply(form: &Form, values: &Value, runtime: &FakeRuntime) -> ActRequest {
    let button = form
        .buttons
        .iter()
        .find(|button| button.id == "apply_live")
        .expect("the form's Apply to running runtime button");
    let Op::Rust { action, payload } = &button.op else {
        panic!("Apply to running runtime performs a Rust action");
    };
    let mut pressed = request(action, payload.clone());
    pressed.values = values.as_object().cloned().expect("the form's values");
    pressed
        .host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));
    pressed
}

/// A runtime of the project, `line`, that answers each `comm.apply` with `answer`.
fn running(answer: Value) -> FakeRuntime {
    FakeRuntime::start(
        script(topology_of("host:line-pc", "line", "line"))
            .answer("comm.apply", Reply::Result(answer)),
    )
}

#[test]
fn the_add_forms_apply_adds_a_second_device_and_selects_it() {
    // Specification 25 §5.9: "The add form's Save and `Apply to running runtime` apply `add` to a
    // protocol that holds several instances and can be added to"; §5.14: the panel's form column
    // keeps §5.4 and §5.9, so a successful Apply of the add form closes it and selects the
    // connection that it added. The running runtime `line` holds one Modbus TCP connection; the add
    // form applies a second device at 10.0.0.9:502, unit 9, and the runtime answers that it added
    // `modbus_tcp:1`. A wrong implementation sends `upsert` without an instance, which the runtime
    // applies to its first Modbus TCP connection, or leaves the add form open, so that a second
    // Apply or a Save adds the device again.
    let runtime = running(json!({
        "schema_version": 1, "protocol": "modbus_tcp", "driver": "modbus-tcp", "action": "add",
        "applied": true, "lifecycle_effect": "restart_required", "message": SAVED,
        "instance_id": "modbus_tcp:1", "params": { "address": "10.0.0.9:502", "unit_id": 9 },
    }));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let line = named(&view, "line").id.as_str().to_owned();
    let form = add_form(session, &line, "modbus_tcp");

    let reply = act(
        session,
        apply(
            &form,
            &json!({ "address": "10.0.0.9:502", "unit_id": 9 }),
            &runtime,
        ),
    );

    assert!(reply.ok, "{reply:?}");
    let sent = applied(&runtime);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        sent[0]["params"],
        json!({
            "protocol": "modbus_tcp",
            "action": "add",
            "params": { "address": "10.0.0.9:502", "unit_id": 9 },
        })
    );
    assert_eq!(
        reply.notice.as_ref().map(|notice| notice.text.as_str()),
        Some(SAVED)
    );
    assert!(reply.close_pane, "the add form closes");
    assert_eq!(
        reply.effects,
        vec![HostEffect::Select {
            item: second_coupler(&runtime.endpoint),
        }]
    );
}

#[test]
fn the_add_form_of_a_server_applies_its_section() {
    // Specification 25 §5.9: a protocol that cannot be added to, such as the OPC UA server that
    // one section of runtime.toml configures, is applied with `upsert`, and its add form closes.
    // A wrong implementation sends `add`, an action that the runtime's catalog does not offer for
    // that protocol, so the request no longer says what the specification and the catalog say.
    let runtime = running(json!({
        "schema_version": 1, "protocol": "opcua", "action": "upsert", "applied": true,
        "lifecycle_effect": "restart_required", "message": "OPC UA server saved.",
    }));
    let (mut panel, view) = seen(
        Some(configured_topology(false)),
        vec![project_target(&runtime)],
    );
    let session = panel.session("dc-test", Instant::now());
    let line = named(&view, "line").id.as_str().to_owned();
    let form = add_form(session, &line, "opcua");

    let reply = act(
        session,
        apply(&form, &json!({ "listen": "0.0.0.0:4840" }), &runtime),
    );

    assert!(reply.ok, "{reply:?}");
    let sent = applied(&runtime);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["params"]["action"], json!("upsert"));
    assert_eq!(sent[0]["params"].get("instance_id"), None);
    assert!(reply.close_pane, "the add form closes");
    assert!(reply.effects.is_empty(), "{:?}", reply.effects);
}
