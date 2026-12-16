//! The canvas's form actions on a project that holds two connections of one protocol
//! (specification 25 §5.9; specification 11, communication apply mutation): `Save`, `Enable`,
//! `Disable`, `Remove` and `Apply to running runtime` act on the connection that the inspector
//! shows, named by its node identity, and only on a connection of the open project's own runtime;
//! the add form adds a connection beside the others. Every expected value is written out from the
//! project's files below.

use serde_json::{json, Map, Value};

use super::tests::{
    act_json, answered, catalog, connection, endpoint, fleet_of, report, result, runtime as named,
    runtimes,
};
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::test_project::{runtime_toml, TempFolder};
use crate::texts::forms as form_texts;
use crate::topology;

/// Two Modbus TCP connections: `10.0.0.1:502` (unit 1) and `10.0.0.2:502` (unit 2), the second
/// disabled when `second_disabled`.
fn two_connections(second_disabled: bool) -> String {
    let enabled = if second_disabled {
        "enabled = false\n"
    } else {
        ""
    };
    format!(
        "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = {{ address = \"10.0.0.1:502\", unit_id = 1 }}\n\n\
         [[io.drivers]]\nname = \"modbus-tcp\"\n{enabled}params = {{ address = \"10.0.0.2:502\", unit_id = 2 }}\n"
    )
}

/// A project whose `io.toml` is `io`.
pub(super) fn project(label: &str, io: &str) -> TempFolder {
    let project = TempFolder::new(label);
    project.write("io.toml", io);
    project
}

/// The project's runtime `line` on `host:line-pc`, as the canvas draws it.
fn runtime() -> String {
    topology::encode(&[
        Some("runtime"),
        Some("host:line-pc"),
        None,
        Some("line"),
        None,
    ])
}

/// The node of the connection `instance` (`modbus_tcp:<index>`) under that runtime.
fn node(instance: &str) -> String {
    topology::connection_id(&runtime(), instance).expect("a connection identity")
}

/// The form of `protocol` as the inspector holds it: the catalog's default of every field, with the
/// values `given`.
pub(super) fn form_values(protocol: &str, given: &[(&str, &str)]) -> Map<String, Value> {
    let schema = catalog();
    let described = schema["protocols"]
        .as_array()
        .and_then(|protocols| {
            protocols
                .iter()
                .find(|entry| entry["id"] == json!(protocol))
        })
        .unwrap_or_else(|| panic!("the catalog's {protocol}"));
    let mut values = Map::new();
    for field in described["fields"].as_array().expect("its fields") {
        let text = match &field["default"] {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        values.insert(
            field["id"].as_str().expect("a field ID").to_owned(),
            Value::String(text),
        );
    }
    for (field, value) in given {
        values.insert((*field).to_owned(), json!(value));
    }
    values
}

/// The values that the inspector's form of `node` holds: for each field of the catalog's
/// `protocol`, the text of the value that the node's form parameters give (an empty text for a
/// null, compact JSON for a list or an object), else the field's default (`valuesFor`,
/// SchemaFields.tsx), with `changed` typed over them.
pub(super) fn shown_form(
    node: &Value,
    protocol: &str,
    changed: &[(&str, &str)],
) -> Map<String, Value> {
    let schema = catalog();
    let fields: Vec<String> = schema["protocols"]
        .as_array()
        .and_then(|protocols| {
            protocols
                .iter()
                .find(|entry| entry["id"] == json!(protocol))
        })
        .and_then(|entry| entry["fields"].as_array())
        .expect("the catalog's fields")
        .iter()
        .map(|field| field["id"].as_str().expect("a field ID").to_owned())
        .collect();
    let mut given: Vec<(String, String)> = Vec::new();
    for field in &fields {
        let shown = match node["formParams"].get(field) {
            None => continue,
            Some(Value::Null) => String::new(),
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
        };
        given.push((field.clone(), shown));
    }
    for (field, text) in changed {
        given.retain(|(name, _)| name != field);
        given.push(((*field).to_owned(), (*text).to_owned()));
    }
    let given: Vec<(&str, &str)> = given
        .iter()
        .map(|(field, text)| (field.as_str(), text.as_str()))
        .collect();
    form_values(protocol, &given)
}

/// The Modbus TCP form as the inspector holds it, with the address and unit ID given.
fn modbus_values(address: &str, unit_id: u64) -> Map<String, Value> {
    form_values(
        "modbus_tcp",
        &[("address", address), ("unit_id", &unit_id.to_string())],
    )
}

/// The report of a runtime `name` on `host` that runs two Modbus TCP connections, `{label} 1` and
/// `{label} 2`, which it numbers as every runtime does.
fn modbus_report(host: &str, ip: &str, name: &str, label: &str) -> Value {
    let drive = |id: &str, number: u8| {
        endpoint(
            id,
            "modbus_tcp",
            &format!("{label} {number}"),
            "connected",
            "Polling.",
        )
    };
    report(
        host,
        ip,
        name,
        "connected",
        &[
            drive("endpoint:RESOURCE:modbus_tcp", 1),
            drive("endpoint:RESOURCE:modbus_tcp:1", 2),
        ],
    )
}

/// The text of the project's file `name`.
fn file(project: &TempFolder, name: &str) -> String {
    std::fs::read_to_string(project.join(name)).expect("read the project's file")
}

/// A `comm_save` of the project with `args` and the protocol `modbus_tcp` and the catalog added, as
/// the extension sends the inspector's message (its action, values, `connection`, its node, and
/// `project`, the view's word on whether it is the open project's) or the add form's (its values and
/// `runtime_id`, the runtime it adds to).
pub(super) fn save(project: &TempFolder, mut args: Value) -> super::CanvasReply {
    args["protocol"] = json!("modbus_tcp");
    args["schema"] = catalog();
    act_json(json!({ "op": "comm_save", "project": project.path, "args": args }))
}

/// Each Modbus TCP connection of the project's `io.toml`: its address and whether it is enabled.
fn written(project: &TempFolder) -> Vec<(String, bool)> {
    let io: toml::Table = std::fs::read_to_string(project.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is TOML");
    io["io"]["drivers"]
        .as_array()
        .expect("the drivers")
        .iter()
        .map(|driver| {
            let address = driver["params"]["address"].as_str().expect("an address");
            let enabled = driver
                .get("enabled")
                .and_then(toml::Value::as_bool)
                .unwrap_or(true);
            (address.to_owned(), enabled)
        })
        .collect()
}

fn pairs(expected: &[(&str, bool)]) -> Vec<(String, bool)> {
    expected
        .iter()
        .map(|(address, enabled)| ((*address).to_owned(), *enabled))
        .collect()
}

#[test]
fn a_save_writes_only_the_connection_that_the_inspector_shows() {
    // Specification 11: an edit writes one exact selected instance. The inspector of the second
    // connection saves `10.0.0.9:502` into it, and the first stays; the answer names the second,
    // `modbus_tcp:1`, and its node. A wrong implementation writes over the first connection, which
    // the canvas did while it named no instance (until checklist G536).
    let project = project("canvas-save-second", &two_connections(false));

    let reply = save(
        &project,
        json!({
            "action": "upsert",
            "values": modbus_values("10.0.0.9:502", 2),
            "connection": node("modbus_tcp:1"),
            "project": true,
        }),
    );

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        written(&project),
        pairs(&[("10.0.0.1:502", true), ("10.0.0.9:502", true)])
    );
    assert_eq!(result(&reply)["instance_id"], json!("modbus_tcp:1"));
    assert_eq!(result(&reply)["node_id"], json!(node("modbus_tcp:1")));
}

#[test]
fn a_save_on_the_drawn_simulator_names_its_connection_by_its_instance() {
    // Specification 25 §5.9: on the drawn simulator a connection's node is its instance ID, as the
    // catalog names it. Saving the second connection there writes the second and keeps the first,
    // and the canvas selects the same node. A wrong implementation reads only encoded identities
    // and refuses the simulator's nodes, or writes over the first connection.
    let project = project("canvas-save-simulator", &two_connections(false));

    let reply = save(
        &project,
        json!({
            "action": "upsert",
            "values": modbus_values("10.0.0.7:502", 2),
            "connection": "modbus_tcp:1",
            "project": true,
        }),
    );

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        written(&project),
        pairs(&[("10.0.0.1:502", true), ("10.0.0.7:502", true)])
    );
    assert_eq!(result(&reply)["node_id"], json!("modbus_tcp:1"));
}

#[test]
fn enable_turns_on_the_connection_that_the_inspector_shows_and_no_other() {
    // Specification 25 §5.9: `Enable` writes the form's values and turns the connection back on.
    // Enabling the disabled second connection enables it and leaves the first as it was. A wrong
    // implementation writes the second's values over the first and leaves the second disabled.
    let project = project("canvas-enable-second", &two_connections(true));

    let reply = save(
        &project,
        json!({
            "action": "upsert",
            "values": modbus_values("10.0.0.2:502", 2),
            "connection": node("modbus_tcp:1"),
            "project": true,
        }),
    );

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        written(&project),
        pairs(&[("10.0.0.1:502", true), ("10.0.0.2:502", true)])
    );
}

#[test]
fn disable_and_remove_act_on_the_connection_that_the_inspector_shows() {
    // Specification 25 §5.3 and §5.9: Disable keeps the connection with `enabled = false`, and Remove takes
    // it out; each acts on the connection that the inspector shows. Disabling the second and then
    // removing the first leaves the disabled second alone. A wrong implementation names no
    // instance, which `comm.apply` refuses ("Choose the configured instance to disable.").
    let project = project("canvas-disable-remove", &two_connections(false));

    let disabled = save(
        &project,
        json!({
            "action": "disable",
            "values": modbus_values("10.0.0.2:502", 2),
            "connection": node("modbus_tcp:1"),
            "project": true,
        }),
    );
    assert!(disabled.applied, "{disabled:?}");
    assert_eq!(
        written(&project),
        pairs(&[("10.0.0.1:502", true), ("10.0.0.2:502", false)])
    );

    let removed = save(
        &project,
        json!({
            "action": "remove",
            "values": modbus_values("10.0.0.1:502", 1),
            "connection": node("modbus_tcp:0"),
            "project": true,
        }),
    );
    assert!(removed.applied, "{removed:?}");
    assert_eq!(written(&project), pairs(&[("10.0.0.2:502", false)]));
}

#[test]
fn the_add_form_adds_a_connection_beside_the_others() {
    // Specification 25 §5.9: the add form applies `add` to a protocol that holds several instances
    // and can be added to, as Modbus TCP is. Its Save names no action and no connection, and
    // writes `10.0.0.3:502` as a third connection, `modbus_tcp:2`, which the canvas selects under
    // the runtime it was added to. The add form's draft, a node that nothing has saved, adds in
    // the same way when its inspector saves it. A wrong implementation applies `upsert`, which
    // writes the new device over the first connection, or refuses the draft's node.
    let cases = [
        json!({ "values": modbus_values("10.0.0.3:502", 3), "runtime_id": runtime() }),
        json!({
            "action": "upsert",
            "values": modbus_values("10.0.0.3:502", 3),
            "connection": "draft:modbus_tcp",
            "project": true,
        }),
    ];
    for (case, args) in cases.into_iter().enumerate() {
        let project = project("canvas-add-third", &two_connections(false));

        let reply = save(&project, args);

        assert!(reply.applied, "case {case}: {reply:?}");
        assert_eq!(
            written(&project),
            pairs(&[
                ("10.0.0.1:502", true),
                ("10.0.0.2:502", true),
                ("10.0.0.3:502", true)
            ]),
            "case {case}"
        );
        assert_eq!(
            result(&reply)["instance_id"],
            json!("modbus_tcp:2"),
            "case {case}"
        );
    }

    let project = project("canvas-add-node", &two_connections(false));
    let reply = save(
        &project,
        json!({ "values": modbus_values("10.0.0.3:502", 3), "runtime_id": runtime() }),
    );
    assert_eq!(result(&reply)["node_id"], json!(node("modbus_tcp:2")));
}

#[test]
fn a_connection_that_names_no_instance_is_refused_and_nothing_is_written() {
    // Specification 25 §5.9 and specification 11: an `io.toml` instance that cannot be selected
    // fails closed. A node that is a runtime, an identity that does not decode, and text that is no
    // `protocol:index` are each refused with the reason, and `io.toml` stays byte for byte. A wrong
    // implementation falls back to the protocol's first connection and writes over it.
    let io = two_connections(false);
    let project = project("canvas-unnamed", &io);

    let refused = [
        runtime(),
        "trust-fleet-v1:not-an-identity".to_owned(),
        "modbus".to_owned(),
        "modbus_tcp:x".to_owned(),
    ];
    for connection in &refused {
        let reply = save(
            &project,
            json!({
                "action": "upsert",
                "values": modbus_values("10.0.0.9:502", 9),
                "connection": connection,
                "project": true,
            }),
        );
        assert!(!reply.applied, "{connection}: {reply:?}");
        assert_eq!(
            result(&reply)["message"],
            json!(form_texts::CONNECTION_NOT_IDENTIFIED),
            "{connection}"
        );
        assert_eq!(file(&project, "io.toml"), io, "{connection} wrote io.toml");
    }
    // Without the catalog a connection's form is still one of `io.toml`, which names its instance:
    // a form of typed parameters on such a node is refused too, and does not write the protocol's
    // first connection.
    let typed = act_json(json!({
        "op": "comm_save",
        "project": project.path,
        "args": {
            "protocol": "modbus_tcp",
            "action": "upsert",
            "params": { "address": "10.0.0.9:502", "unit_id": 9 },
            "connection": "modbus_tcp:x",
            "project": true,
        },
    }));
    assert_eq!(
        result(&typed)["message"],
        json!(form_texts::CONNECTION_NOT_IDENTIFIED)
    );
    assert_eq!(
        file(&project, "io.toml"),
        io,
        "the typed form wrote io.toml"
    );

    // `Apply to running runtime` of such a node sends the runtime nothing.
    let live = FakeRuntime::start(Script::running());
    for connection in &refused {
        let reply = act_json(json!({
            "op": "comm_apply",
            "runtime": { "endpoint": live.endpoint },
            "args": {
                "protocol": "modbus_tcp",
                "action": "upsert",
                "values": modbus_values("10.0.0.9:502", 9),
                "schema": catalog(),
                "connection": connection,
                "project": true,
            },
        }));
        assert_eq!(
            result(&reply)["message"],
            json!(form_texts::CONNECTION_NOT_IDENTIFIED),
            "{connection}"
        );
    }
    assert_eq!(live.count("comm.apply"), 0);
}

#[test]
fn apply_to_the_running_runtime_names_the_connection_that_the_inspector_shows() {
    // Specification 25 §5.9: `Apply to running runtime` applies the inspector's form to the running
    // runtime's own copy of the same connection, and leaves it on or off as it is. The `comm.apply`
    // that reaches the runtime is an `edit` of `modbus_tcp:1`. A wrong implementation names no
    // instance, so the runtime writes the form over its first Modbus TCP connection, or sends the
    // inspector's `upsert`, which writes the connection enabled (checklist G535).
    let runtime = FakeRuntime::start(Script::running());

    let reply = act_json(json!({
        "op": "comm_apply",
        "runtime": { "endpoint": runtime.endpoint },
        "args": {
            "protocol": "modbus_tcp",
            "action": "upsert",
            "values": modbus_values("10.0.0.9:502", 2),
            "schema": catalog(),
            "connection": node("modbus_tcp:1"),
            "project": true,
        },
    }));

    assert!(reply.result.is_some(), "{reply:?}");
    let applied: Vec<Value> = runtime
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "comm.apply")
        .collect();
    assert_eq!(applied.len(), 1, "{applied:?}");
    assert_eq!(applied[0]["params"]["instance_id"], json!("modbus_tcp:1"));
    assert_eq!(applied[0]["params"]["action"], json!("edit"));
}

#[test]
fn apply_to_the_running_runtime_leaves_the_connection_on_or_off_as_it_is() {
    // Specification 25 §5.9: `Apply to running runtime` of a configured connection leaves it on or
    // off as it is: `edit` keeps an I/O connection's `enabled` (specification 11, communication
    // apply mutation). The runtime's own `comm.apply` of the request that reaches the runtime, on
    // files whose first Modbus TCP connection is enabled and whose second is disabled, writes the
    // address that the inspector applied, 10.0.0.9:502, to the connection that it shows, keeps that
    // connection enabled or disabled as it was, and leaves the other as it was. A wrong
    // implementation sends the inspector's `upsert`, which writes the disabled connection enabled,
    // so that the runtime starts it at its next start, or writes the connection disabled whatever
    // it was (checklist G535).
    for (index, expected) in [
        (0_u64, [("10.0.0.9:502", true), ("10.0.0.2:502", false)]),
        (1, [("10.0.0.1:502", true), ("10.0.0.9:502", false)]),
    ] {
        let runtime = FakeRuntime::start(Script::running());

        let reply = act_json(json!({
            "op": "comm_apply",
            "runtime": { "endpoint": runtime.endpoint },
            "args": {
                "protocol": "modbus_tcp",
                "action": "upsert",
                "values": modbus_values("10.0.0.9:502", index + 1),
                "schema": catalog(),
                "connection": node(&format!("modbus_tcp:{index}")),
                "project": true,
            },
        }));

        assert!(reply.result.is_some(), "{reply:?}");
        let applied: Vec<Value> = runtime
            .requests()
            .into_iter()
            .filter(|request| request["type"] == "comm.apply")
            .collect();
        assert_eq!(applied.len(), 1, "{applied:?}");
        let project = project(&format!("live-apply-{index}"), &two_connections(true));
        let answer = trust_runtime::control::offline_comm_apply_json(
            &project.path,
            applied[0]["params"].clone(),
        )
        .expect("the runtime's comm.apply answers");
        assert_eq!(answer["applied"], json!(true), "{answer}");
        assert_eq!(written(&project), pairs(&expected), "modbus_tcp:{index}");
    }
}

#[test]
fn apply_of_the_add_form_answers_the_node_of_the_connection_that_it_added() {
    // Specification 25 §5.9: a successful `Apply to running runtime` of the add form closes it and
    // selects the connection that it added, whose node Rust names from the runtime's answer, as it
    // names a Save's. The add form names no action and no connection; the runtime adds
    // `10.0.0.3:502` as its third Modbus TCP connection and answers `modbus_tcp:2`, so the reply
    // names that connection's node under the runtime that the form adds to. A wrong
    // implementation answers no node, so that the add form stayed open and its second Save or
    // Apply added the device again (checklist G540).
    let added = json!({
        "schema_version": 1,
        "protocol": "modbus_tcp",
        "driver": "modbus-tcp",
        "action": "add",
        "applied": true,
        "lifecycle_effect": "restart_required",
        "message": "I/O configuration saved. Restart the runtime to apply it.",
        "instance_id": "modbus_tcp:2",
        "field_errors": [],
    });
    let live = FakeRuntime::start(Script::running().answer("comm.apply", Reply::Result(added)));

    let reply = act_json(json!({
        "op": "comm_apply",
        "runtime": { "endpoint": live.endpoint },
        "args": {
            "protocol": "modbus_tcp",
            "values": modbus_values("10.0.0.3:502", 3),
            "schema": catalog(),
            "runtime_id": runtime(),
        },
    }));

    assert!(reply.applied, "{reply:?}");
    assert_eq!(result(&reply)["node_id"], json!(node("modbus_tcp:2")));
    let applied: Vec<Value> = live
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "comm.apply")
        .collect();
    assert_eq!(applied.len(), 1, "{applied:?}");
    assert_eq!(applied[0]["params"]["action"], json!("add"));
}

#[test]
fn a_form_on_another_runtimes_connection_changes_nothing() {
    // Specification 25 §5.9: the inspector's form writes into the open project's files and applies
    // at its run target, so it changes only a connection of the open project's own runtime, here
    // the runtime that answered at the project's control endpoint. Another runtime's second Modbus
    // TCP connection is `modbus_tcp:1` there too: its Save and Enable (`upsert`), Disable, Remove
    // and Apply are each refused with the reason, write nothing and send nothing. The project's own
    // second connection saves. Both nodes, and whether each is the project's, come from the
    // canvas's view. A wrong implementation writes the other runtime's form into the project's
    // second connection, or disables or removes it.
    let fleet = fleet_of(json!({
        "primary": answered("tcp://10.0.0.5:9901", "Line",
            modbus_report("host:plc-01", "10.0.0.5", "line", "Drive")),
        "peers": [answered("tcp://10.0.0.6:9901", "Press",
            modbus_report("host:plc-02", "10.0.0.6", "press", "Press"))],
        "run_mode": "online",
    }));
    let own = connection(named(&fleet, "line"), "Drive 2");
    let other = connection(named(&fleet, "press"), "Press 2");
    assert!(
        own.project,
        "the runtime at the project's control endpoint is the project's"
    );
    assert!(
        !other.project,
        "another runtime's connection is not the project's"
    );

    let io = two_connections(false);
    let project = project("canvas-other-runtime", &io);
    for action in ["upsert", "disable", "remove"] {
        let reply = save(
            &project,
            json!({
                "action": action,
                "values": modbus_values("10.0.0.9:502", 9),
                "connection": other.id,
                "project": other.project,
            }),
        );
        assert!(!reply.applied, "{action}: {reply:?}");
        assert_eq!(
            result(&reply)["message"],
            json!(form_texts::CONNECTION_OF_ANOTHER_RUNTIME),
            "{action}"
        );
        assert_eq!(file(&project, "io.toml"), io, "{action} wrote io.toml");
    }
    let live = FakeRuntime::start(Script::running());
    let reply = act_json(json!({
        "op": "comm_apply",
        "runtime": { "endpoint": live.endpoint },
        "args": {
            "protocol": "modbus_tcp",
            "action": "upsert",
            "values": modbus_values("10.0.0.9:502", 9),
            "schema": catalog(),
            "connection": other.id,
            "project": other.project,
        },
    }));
    assert_eq!(
        result(&reply)["message"],
        json!(form_texts::CONNECTION_OF_ANOTHER_RUNTIME)
    );
    assert_eq!(live.count("comm.apply"), 0);

    let saved = save(
        &project,
        json!({
            "action": "upsert",
            "values": modbus_values("10.0.0.9:502", 2),
            "connection": own.id,
            "project": own.project,
        }),
    );
    assert!(saved.applied, "{saved:?}");
    assert_eq!(
        written(&project),
        pairs(&[("10.0.0.1:502", true), ("10.0.0.9:502", true)])
    );
}

#[test]
fn a_service_of_the_runtime_file_saves_its_section_while_the_simulator_runs_the_project() {
    // Specification 25 §5.9: the form of a protocol that one section of the project's files
    // configures acts on that section. While the simulator runs the project, the simulator's node
    // holds the project's runtime discovery, which the simulator does not report itself; the
    // project's resource is `line`, and the simulator reports as `RESOURCE`. The discovery form's
    // Save writes the service name `line-7` into `[runtime.discovery]`, and its Apply sends the
    // simulator the section's `comm.apply`, which names no instance. The node, and that it is the
    // project's, come from the canvas's view. A wrong implementation looks for an `io.toml`
    // instance in the node, finds none, and refuses the form.
    let project = project("canvas-runtime-section", &two_connections(false));
    let runtime_file = format!(
        "{}\n[runtime.discovery]\nenabled = true\nservice_name = \"truST\"\nadvertise = true\ninterfaces = []\n",
        runtime_toml("line", "unix:///tmp/trust-canvas-section.sock", None)
    );
    project.write("runtime.toml", &runtime_file);
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    // The simulator runs on this computer, so it reports the host that the project's configuration,
    // built on this computer, names.
    let this_computer = configured["hosts"][0]["host_id"]
        .as_str()
        .expect("the host of the project's configuration")
        .to_owned();
    let fleet = fleet_of(json!({
        "project": configured,
        "primary": answered("unix:///tmp/trust-sim.sock", "Simulator",
            modbus_report(&this_computer, "10.0.0.2", "line", "Modbus")),
        "simulator_endpoint": "unix:///tmp/trust-sim.sock",
        "run_mode": "simulate",
    }));
    assert_eq!(
        runtimes(&fleet).len(),
        1,
        "the project's configuration describes the simulator"
    );
    let discovery = named(&fleet, "Simulator")
        .endpoints
        .iter()
        .find(|endpoint| endpoint.protocol == "discovery")
        .expect("the project's discovery on the simulator");
    assert!(discovery.project, "the simulator runs the project");
    let args = json!({
        "protocol": "discovery",
        "action": "upsert",
        "values": form_values("discovery", &[("service_name", "line-7")]),
        "schema": catalog(),
        "connection": discovery.id,
        "project": discovery.project,
    });

    let saved = act_json(json!({ "op": "comm_save", "project": project.path, "args": args }));

    assert!(saved.applied, "{saved:?}");
    let written: toml::Table = file(&project, "runtime.toml")
        .parse()
        .expect("runtime.toml is TOML");
    assert_eq!(
        written["runtime"]["discovery"]["service_name"].as_str(),
        Some("line-7")
    );
    let live = FakeRuntime::start(Script::running());
    act_json(json!({
        "op": "comm_apply",
        "runtime": { "endpoint": live.endpoint },
        "args": args,
    }));
    let applied: Vec<Value> = live
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "comm.apply")
        .collect();
    assert_eq!(applied.len(), 1, "{applied:?}");
    assert_eq!(applied[0]["params"]["protocol"], json!("discovery"));
    assert_eq!(
        applied[0]["params"]["instance_id"],
        Value::Null,
        "{applied:?}"
    );
}

#[test]
fn remove_and_disable_of_a_connection_not_saved_yet_change_nothing() {
    // Specification 25 §5.9: a connection that the drawn simulator shows before it is saved has
    // nothing to remove or disable. The add form saved `10.0.0.3:502` with every field of its form,
    // as a third connection, and the add form's draft holds the same values. The draft's Remove and
    // Disable are each refused with the reason, and `io.toml` stays byte for byte. A wrong
    // implementation sends them without an instance, and `comm.apply` takes the one configured
    // connection whose parameters match, the third, and removes or disables it.
    let project = project("canvas-draft-remove", &two_connections(false));
    let added = save(
        &project,
        json!({ "values": modbus_values("10.0.0.3:502", 3), "runtime_id": runtime() }),
    );
    assert!(added.applied, "{added:?}");
    let io = file(&project, "io.toml");
    for action in ["remove", "disable"] {
        let reply = save(
            &project,
            json!({
                "action": action,
                "values": modbus_values("10.0.0.3:502", 3),
                "connection": "draft:modbus_tcp",
                "project": true,
            }),
        );
        assert!(!reply.applied, "{action}: {reply:?}");
        assert_eq!(
            result(&reply)["message"],
            json!(form_texts::CONNECTION_NOT_SAVED),
            "{action}"
        );
        assert_eq!(file(&project, "io.toml"), io, "{action} wrote io.toml");
    }
}

/// The refusal of a form's action about a connection that changed since the canvas showed it.
const CHANGED: &str = "This connection changed since it was shown; open it again.";

#[test]
fn a_second_remove_from_the_same_inspector_keeps_the_connection_that_took_its_place() {
    // Specification 25 §5.9; specification 11, communication apply mutation. The inspector shows the
    // first connection (`10.0.0.1:502`, unit 1) and removes it; its second Remove, its Save and its
    // Disable still name `modbus_tcp:0` with the parameters that the canvas showed, which the second
    // connection now at that place does not have, so each is refused and writes nothing; an
    // inspector that shows the second connection saves it. A wrong implementation removes the
    // second connection with the second Remove, as a stale form did until checklist G549.
    let project = project("canvas-stale-inspector", &two_connections(false));
    let first = json!({ "address": "10.0.0.1:502", "unit_id": 1 });
    let send = |action: &str, shown: &Value| {
        save(
            &project,
            json!({
                "action": action,
                "values": modbus_values("10.0.0.9:502", 9),
                "connection": node("modbus_tcp:0"),
                "project": true,
                "expected_params": shown,
            }),
        )
    };

    let removed = send("remove", &first);
    assert!(removed.applied, "{removed:?}");
    assert_eq!(written(&project), pairs(&[("10.0.0.2:502", true)]));
    let stored = file(&project, "io.toml");

    for action in ["remove", "upsert", "disable"] {
        let refused = send(action, &first);
        assert!(!refused.applied, "{action}: {refused:?}");
        assert_eq!(
            result(&refused)["field_errors"],
            json!([{ "field": "instance_id", "message": CHANGED }]),
            "{action}"
        );
        assert_eq!(
            file(&project, "io.toml"),
            stored,
            "the stale {action} wrote io.toml"
        );
    }

    let saved = send(
        "upsert",
        &json!({ "address": "10.0.0.2:502", "unit_id": 2 }),
    );
    assert!(saved.applied, "{saved:?}");
    assert_eq!(written(&project), pairs(&[("10.0.0.9:502", true)]));
}

#[test]
fn apply_to_the_running_runtime_names_the_parameters_that_the_canvas_showed() {
    // Specification 25 §5.9: `Apply to running runtime` sends the runtime the parameters that the
    // canvas showed of the connection as the runtime reported them, with its instance, which the
    // runtime checks that connection still has; the parameters that the project's files hold are
    // for writes into those files. A wrong implementation names only the instance, which the
    // runtime applies to whichever connection holds its place, or names the project's parameters,
    // which a runtime deployed from another folder does not have.
    let runtime = FakeRuntime::start(Script::running());
    let shown = json!({ "address": "10.0.0.2:502", "unit_id": 2 });

    let reply = act_json(json!({
        "op": "comm_apply",
        "runtime": { "endpoint": runtime.endpoint },
        "args": {
            "protocol": "modbus_tcp",
            "action": "upsert",
            "values": modbus_values("10.0.0.9:502", 2),
            "schema": catalog(),
            "connection": node("modbus_tcp:1"),
            "project": true,
            "expected_params": shown,
            "project_params": { "address": "10.0.0.2:502", "unit_id": 9 },
        },
    }));

    assert!(reply.result.is_some(), "{reply:?}");
    let applied: Vec<Value> = runtime
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "comm.apply")
        .collect();
    assert_eq!(applied.len(), 1, "{applied:?}");
    assert_eq!(applied[0]["params"]["instance_id"], json!("modbus_tcp:1"));
    assert_eq!(applied[0]["params"]["expected_params"], shown);
}

#[test]
fn the_canvas_gives_a_running_connection_the_parameters_that_the_projects_files_hold() {
    // Specification 25 §5.9. The simulator runs the project's first connection with unit 7, as it
    // reports, while the project's files hold unit 1: the canvas shows that connection with the
    // simulator's parameters and gives it the files' parameters as `projectParams`, which the
    // inspector's writes into those files name. The second connection, which the files configure
    // and the simulator does not run, has the files' parameters as both. A wrong implementation
    // drops the files' parameters of the connection that the simulator runs, so that a Save names
    // the simulator's and is refused, or shows the files' parameters as the running ones.
    let project = project("canvas-project-params", &two_connections(false));
    project.write(
        "runtime.toml",
        &runtime_toml("line", "unix:///tmp/trust-canvas-params.sock", None),
    );
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let this_computer = configured["hosts"][0]["host_id"]
        .as_str()
        .expect("the host of the project's configuration")
        .to_owned();
    let running = json!({ "address": "10.0.0.1:502", "unit_id": 7 });
    let mut first = endpoint(
        "endpoint:RESOURCE:modbus_tcp",
        "modbus_tcp",
        "Modbus 1",
        "connected",
        "Polling.",
    );
    first["params"] = running.clone();

    let fleet = fleet_of(json!({
        "project": configured,
        "primary": answered("unix:///tmp/trust-sim.sock", "Simulator",
            report(&this_computer, "10.0.0.2", "line", "connected", &[first])),
        "simulator_endpoint": "unix:///tmp/trust-sim.sock",
        "run_mode": "simulate",
    }));

    let simulator = named(&fleet, "Simulator");
    let modbus: Vec<_> = simulator
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.protocol == "modbus_tcp")
        .collect();
    let in_files = |address: &str, unit_id: u64| json!({ "address": address, "unit_id": unit_id });
    let params: Vec<(Option<&Value>, Option<&Value>)> = modbus
        .iter()
        .map(|endpoint| (endpoint.params.as_ref(), endpoint.project_params.as_ref()))
        .collect();
    assert_eq!(
        params,
        [
            (Some(&running), Some(&in_files("10.0.0.1:502", 1))),
            (
                Some(&in_files("10.0.0.2:502", 2)),
                Some(&in_files("10.0.0.2:502", 2))
            ),
        ]
    );
    let drawn = serde_json::to_value(modbus[0]).expect("the connection's JSON");
    assert_eq!(drawn["projectParams"], in_files("10.0.0.1:502", 1));
}

#[test]
fn a_save_names_what_the_projects_files_held_while_the_runtime_runs_other_settings() {
    // Specification 25 §5.9. The project's runtime, deployed from another folder, runs the first
    // connection with unit 7, which the canvas shows, while the project's files hold unit 1. Save
    // writes the project's files, so it names the parameters that they held of the connection and
    // acts on it; a Save that names only what the runtime reported is refused, since the project's
    // connection does not have those. A wrong implementation names the running runtime's
    // parameters for a write into the project's files, which refuses every Save of the connection
    // until the next deploy.
    let project = project("canvas-deployed-runtime", &two_connections(false));
    let send = |project_params: Option<Value>| {
        let mut args = json!({
            "action": "upsert",
            "values": modbus_values("10.0.0.5:502", 1),
            "connection": node("modbus_tcp:0"),
            "project": true,
            "expected_params": { "address": "10.0.0.1:502", "unit_id": 7 },
        });
        if let Some(params) = project_params {
            args["project_params"] = params;
        }
        save(&project, args)
    };

    let refused = send(None);
    assert_eq!(
        result(&refused)["field_errors"],
        json!([{ "field": "instance_id", "message": CHANGED }])
    );
    assert_eq!(
        written(&project),
        pairs(&[("10.0.0.1:502", true), ("10.0.0.2:502", true)])
    );

    let saved = send(Some(json!({ "address": "10.0.0.1:502", "unit_id": 1 })));
    assert!(saved.applied, "{saved:?}");
    assert_eq!(
        written(&project),
        pairs(&[("10.0.0.5:502", true), ("10.0.0.2:502", true)])
    );
}
