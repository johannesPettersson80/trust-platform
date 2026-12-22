//! The add form's Save on a running runtime whose project is not on this computer: it adds the
//! device to that runtime and selects the connection that it added (specification 25 §5.9 and
//! §5.14; checklist G554).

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
/// `["endpoint","panel",null,"at:<endpoint>","endpoint:at:<endpoint>:modbus_tcp:1"]`.
fn second_coupler(endpoint: &str) -> ItemId {
    ItemId(topology::encode(&[
        Some("endpoint"),
        Some("panel"),
        None,
        Some(&format!("at:{endpoint}")),
        Some(&format!("endpoint:at:{endpoint}:modbus_tcp:1")),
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

/// Save of `form` with `values`, as the panel sends it, with the token that the extension stored
/// for the control endpoint of `runtime`.
fn save(form: &Form, values: &Value, runtime: &FakeRuntime) -> ActRequest {
    let button = form
        .buttons
        .iter()
        .find(|button| button.id == "save")
        .expect("the form's Save button");
    let Op::Rust { action, payload } = &button.op else {
        panic!("Save performs a Rust action");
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
fn the_add_forms_save_adds_a_second_device_and_selects_it() {
    // Specification 25 §5.9: the add form's Save applies `add` to a protocol that holds several
    // instances and can be added to; §5.14: a successful Save of the add form closes it and selects
    // the connection that it added. The running runtime `line` holds one Modbus TCP connection; the add
    // form saves a second device at 10.0.0.9:502, unit 9, and the runtime answers that it added
    // `modbus_tcp:1`. A wrong implementation sends `upsert` without an instance, which the runtime
    // applies to its first Modbus TCP connection, or leaves the add form open, so that a second
    // Save adds the device again.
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
        save(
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
        Some("Saved in line.")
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
fn the_add_form_of_a_server_writes_its_section() {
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
        save(&form, &json!({ "listen": "0.0.0.0:4840" }), &runtime),
    );

    assert!(reply.ok, "{reply:?}");
    let sent = applied(&runtime);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["params"]["action"], json!("upsert"));
    assert_eq!(sent[0]["params"].get("instance_id"), None);
    assert!(reply.close_pane, "the add form closes");
    assert!(reply.effects.is_empty(), "{:?}", reply.effects);
}
