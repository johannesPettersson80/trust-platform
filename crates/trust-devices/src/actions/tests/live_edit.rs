//! `Apply to running runtime` of a configured connection's form applies the form's values to the
//! running runtime and leaves the connection on or off as it is: it sends `edit` of the
//! connection's instance, which keeps an I/O connection's `enabled`, as the form's Save does, and
//! opens the form again on the connection on or off as it is (specification 25 §5.9 and §5.14;
//! specification 11, communication apply mutation; checklist G535).

use std::time::Instant;

use serde_json::{json, Value};

use super::config::{
    applied, configured_topology, named, project_target_with, request, script, seen, topology_of,
    TOKEN,
};
use crate::actions::act;
use crate::fake_runtime::{FakeRuntime, Reply};
use crate::request::Token;
use crate::test_project::TempFolder;
use crate::topology;
use crate::view::types::{ActReply, Op};

/// What the runtime answers of a saved I/O configuration that it applies on its next start.
const SAVED: &str = "I/O configuration saved. Restart the runtime to apply it.";

/// The first Modbus TCP connection, `modbus_tcp:0`, of the running runtime `line` on
/// `host:line-pc` that answered at its control endpoint `endpoint`:
/// `["endpoint","host:line-pc",null,"line","endpoint:line:modbus_tcp",endpoint]`.
fn coupler(endpoint: &str) -> String {
    topology::encode(&[
        Some("endpoint"),
        Some("host:line-pc"),
        None,
        Some("line"),
        Some("endpoint:line:modbus_tcp"),
        Some(endpoint),
    ])
}

/// What `Apply to running runtime` did: the buttons of the form that it was pressed on, the panel's
/// reply and the requests that reached the runtime's `comm.apply`.
struct Applied {
    opened: Vec<String>,
    reply: ActReply,
    sent: Vec<Value>,
}

/// Presses `Apply to running runtime` on the form of the running runtime `line`'s Modbus TCP
/// connection at 10.0.0.5:502, unit 2, with the address 10.0.0.9:502. When `disabled`, the runtime
/// reports the connection disabled, with the health `disabled`, as it reports a driver that
/// `io.toml` disables, and the project's files hold it disabled.
fn apply_to_running(disabled: bool) -> Applied {
    let mut topology = topology_of("host:line-pc", "line", "line");
    if disabled {
        let endpoint = &mut topology["hosts"][0]["runtimes"][0]["endpoints"][0];
        endpoint["health"] = json!("disabled");
        endpoint["detail"] = json!("Disabled in io.toml; it will not run until enabled again.");
    }
    let runtime = FakeRuntime::start(script(topology.clone()).answer(
        "comm.apply",
        Reply::Result(json!({
            "schema_version": 1, "protocol": "modbus_tcp", "driver": "modbus-tcp",
            "action": "edit", "applied": true, "lifecycle_effect": "restart_required",
            "message": SAVED, "instance_id": "modbus_tcp:0",
            "params": { "address": "10.0.0.9:502", "unit_id": 2 },
        })),
    ));
    let (mut panel, view) = seen(
        Some(configured_topology(disabled)),
        vec![project_target_with(&runtime, topology)],
    );
    let session = panel.session("dc-test", Instant::now());
    let line = named(&view, "line").id.as_str().to_owned();
    let form = act(
        session,
        request(
            "form.open",
            json!({
                "protocol": "modbus_tcp",
                "runtime": line,
                "connection": coupler(&runtime.endpoint),
            }),
        ),
    )
    .form
    .expect("form.open answers the connection's form");
    let opened = form
        .buttons
        .iter()
        .map(|button| button.id.clone())
        .collect();
    let button = form
        .buttons
        .iter()
        .find(|button| button.id == "apply_live")
        .expect("the form's Apply to running runtime button");
    let Op::Rust { action, payload } = &button.op else {
        panic!("Apply to running runtime performs a Rust action");
    };
    let mut pressed = request(action, payload.clone());
    pressed.values = json!({ "address": "10.0.0.9:502", "unit_id": 2 })
        .as_object()
        .cloned()
        .expect("the form's values");
    pressed
        .host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));
    let reply = act(session, pressed);
    Applied {
        opened,
        reply,
        sent: applied(&runtime),
    }
}

#[test]
fn the_apply_of_a_connection_leaves_it_on_or_off_as_it_is() {
    // Specification 25 §5.9: `Apply to running runtime` of a configured connection leaves it on or
    // off as it is; for an I/O connection of `io.toml` it applies `edit` to the connection's
    // instance, which keeps its `enabled` (specification 11, communication apply mutation). The
    // running runtime `line` holds its Modbus TCP connection at 10.0.0.5:502, unit 2, once disabled
    // and once enabled, and the form applies 10.0.0.9:502 to it. The request names `modbus_tcp:0`
    // with `edit`, and the runtime's own `comm.apply` of that request, on files that hold the
    // connection as the runtime reported it, writes the new address and leaves the connection
    // disabled or enabled as it was. A wrong implementation sends `upsert`, which writes a disabled
    // connection enabled, so that the runtime starts it at its next start, or writes the connection
    // disabled whatever it was.
    for disabled in [true, false] {
        let Applied { reply, sent, .. } = apply_to_running(disabled);

        assert!(reply.ok, "disabled {disabled}: {reply:?}");
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(
            sent[0]["params"]["action"],
            json!("edit"),
            "disabled {disabled}"
        );
        assert_eq!(sent[0]["params"]["instance_id"], json!("modbus_tcp:0"));
        let project = TempFolder::new("live-edit");
        let enabled = if disabled { "enabled = false\n" } else { "" };
        project.write(
            "io.toml",
            &format!(
                "[[io.drivers]]\nname = \"modbus-tcp\"\n{enabled}params = {{ address = \"10.0.0.5:502\", unit_id = 2 }}\n"
            ),
        );
        let answer = trust_runtime::control::offline_comm_apply_json(
            &project.path,
            sent[0]["params"].clone(),
        )
        .expect("the runtime's comm.apply answers");
        assert_eq!(answer["applied"], json!(true), "{answer}");
        let io: toml::Table = std::fs::read_to_string(project.join("io.toml"))
            .expect("read io.toml")
            .parse()
            .expect("io.toml is TOML");
        let driver = &io["io"]["drivers"][0];
        assert_eq!(
            driver
                .get("enabled")
                .and_then(toml::Value::as_bool)
                .unwrap_or(true),
            !disabled,
            "disabled {disabled}: {io}"
        );
        assert_eq!(driver["params"]["address"].as_str(), Some("10.0.0.9:502"));
    }
}

#[test]
fn the_form_opens_again_on_the_connection_on_or_off_as_it_is() {
    // Specification 25 §5.9: after its `Apply to running runtime` the panel's form shows the
    // connection again as the runtime stored it, and the Apply leaves the connection on or off as
    // it is. The form of a connection offers Enable when it is disabled, and Save and Disable when it
    // is enabled (§5.3 and §5.4). So the form opens again with the buttons it had: for the disabled
    // connection Enable and neither Save nor Disable, for the enabled one Save and Disable and not
    // Enable. A wrong implementation opens the form again as if every Apply enabled the connection,
    // so that the form of a disabled connection hides its Enable and offers Save and Disable.
    for disabled in [true, false] {
        let Applied { opened, reply, .. } = apply_to_running(disabled);

        let form = reply
            .form
            .unwrap_or_else(|| panic!("disabled {disabled}: the Apply opens the form again"));
        let buttons: Vec<&str> = form
            .buttons
            .iter()
            .map(|button| button.id.as_str())
            .collect();
        assert_eq!(buttons, opened, "disabled {disabled}");
        assert_eq!(
            buttons.contains(&"enable"),
            disabled,
            "disabled {disabled}: {buttons:?}"
        );
        assert_eq!(
            buttons.contains(&"save"),
            !disabled,
            "disabled {disabled}: {buttons:?}"
        );
        assert_eq!(
            buttons.contains(&"disable"),
            !disabled,
            "disabled {disabled}: {buttons:?}"
        );
    }
}
