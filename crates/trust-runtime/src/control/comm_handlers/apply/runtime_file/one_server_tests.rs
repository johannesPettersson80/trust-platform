//! Specification 11, "Communication apply mutation and security": one server of a client, by the
//! in-process entry that Devices & Connections writes a project's files with.

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};
use smol_str::SmolStr;

use crate::bundle_template::render_runtime_toml;
use crate::control::comm_handlers::apply::apply_project_value;

const BOILER: &str =
    "[[connections]]\nname = \"boiler\"\nendpoint_url = \"opc.tcp://192.0.2.4:4840\"\n\
    security_policy = \"basic256sha256\"\nsecurity_mode = \"sign_and_encrypt\"\n\
    auth = \"username\"\nusername = \"operator\"\npassword = \"s3cret\"\n\n\
    # The level of the drum.\n[[connections.points]]\nvar = \"Level\"\nnode_id = \"ns=2;s=Level\"\n\
    type = \"REAL\"\n\n\
    [[connections.points]]\nvar = \"Pump\"\nnode_id = \"ns=2;s=Pump\"\ntype = \"BOOL\"\n\
    writable = true\n";

const PRESS: &str = "\n# The press of line 2.\n[[connections]]\nname = \"press\"\n\
    endpoint_url = \"opc.tcp://192.0.2.9:4840\"\n\n\
    [[connections.points]]\nvar = \"Force\"\nnode_id = \"ns=2;s=Force\"\ntype = \"REAL\"\n";

/// A project with an OPC UA client and a program that uses the level of the boiler.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, client: &str) -> Self {
        let project = Self(trust_test_support::unique_temp_path(name));
        let mut runtime: toml_edit::DocumentMut = render_runtime_toml(&SmolStr::new("line"), 10)
            .parse()
            .expect("the template is TOML");
        runtime["runtime"]["opcua_client"]["enabled"] = toml_edit::value(true);
        project.write("runtime.toml", &runtime.to_string());
        project.write("opcua_client.toml", client);
        project.write(
            "src/Main.st",
            "PROGRAM Main\nVAR_EXTERNAL\n    Level : REAL;\nEND_VAR\nVAR\n    High : BOOL;\nEND_VAR\n\
             High := Level > 80.0;\nEND_PROGRAM\n",
        );
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        fs::write(path, text).expect("a file");
    }

    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    fn apply(&self, request: Value) -> Value {
        let mut whole =
            json!({"protocol": "opcua_client", "credential_channel": "trusted_same_host"});
        for (key, value) in request.as_object().expect("a request") {
            whole[key] = value.clone();
        }
        apply_project_value(&self.0, whole).expect("an answer")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shown_boiler() -> Value {
    json!({
        "name": "boiler", "endpoint_url": "opc.tcp://192.0.2.4:4840",
        "points": [
            {"var": "Level", "node_id": "ns=2;s=Level", "type": "REAL", "access": "read", "writable": false},
            {"var": "Pump", "node_id": "ns=2;s=Pump", "type": "BOOL", "access": "read_write", "writable": true},
        ],
    })
}

fn shown_press() -> Value {
    json!({"name": "press", "endpoint_url": "opc.tcp://192.0.2.9:4840"})
}

/// Catches a Remove of one server that takes the others with it, their logins or their comments, and
/// one that leaves the variables of the server that went.
#[test]
fn removing_one_server_leaves_the_others_as_they_are_written() {
    let project = Project::new("one-server-remove", &format!("{BOILER}{PRESS}"));
    let answer = project.apply(json!({
        "action": "remove", "instance_id": "opcua_client:1", "expected_params": shown_press(),
    }));
    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(
        project.text("opcua_client.toml").trim_end(),
        BOILER.trim_end()
    );
    let declared = project.text("src/generated/opcua_client.st");
    assert!(declared.contains("Level : REAL;"), "{declared}");
    assert!(!declared.contains("Force"), "{declared}");
    assert!(project.text("runtime.toml").contains("enabled = true"));
}

/// Catches a client file without a server, with which the runtime does not start.
#[test]
fn removing_the_only_server_removes_the_client() {
    let project = Project::new("one-server-last", BOILER);
    let answer = project.apply(json!({
        "action": "remove", "instance_id": "opcua_client:0", "expected_params": shown_boiler(),
    }));
    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(project.text("opcua_client.toml"), "");
    let declared = project.text("src/generated/opcua_client.st");
    assert!(
        declared.contains("Level : REAL;") || declared.is_empty(),
        "{declared}"
    );
}

/// Catches a form of one server that changes the server which took its place.
#[test]
fn a_server_that_is_another_than_the_shown_one_stays() {
    let file = format!("{BOILER}{PRESS}");
    let project = Project::new("one-server-stale", &file);
    for (action, place, shown) in [
        ("remove", 0, shown_press()),
        ("edit", 1, shown_boiler()),
        ("remove", 7, shown_press()),
    ] {
        let answer = project.apply(json!({
            "action": action, "instance_id": format!("opcua_client:{place}"),
            "expected_params": shown, "params": {"timeout_ms": 500},
        }));
        assert_eq!(answer["applied"], false, "{answer}");
        assert_eq!(
            answer["field_errors"][0]["message"],
            "This connection changed since it was shown; open it again."
        );
    }
    assert_eq!(project.text("opcua_client.toml"), file);
}

/// Catches a choice of variables that rewrites those that stay, forgets the login, or drops the
/// other server.
#[test]
fn an_edit_changes_what_it_names_and_declares_the_new_variable() {
    let project = Project::new("one-server-edit", &format!("{BOILER}{PRESS}"));
    let mut points = shown_boiler()["points"].as_array().expect("points").clone();
    points.push(json!({"var": "Count", "node_id": "ns=2;i=7", "type": "DINT", "access": "read"}));
    let request = json!({
        "action": "edit", "instance_id": "opcua_client:0", "expected_params": shown_boiler(),
        "params": {"points": points},
    });
    let mut checked = request.clone();
    checked["dry_run"] = true.into();
    assert_eq!(project.apply(checked)["lifecycle_effect"], "validate_only");
    assert_eq!(
        project.text("opcua_client.toml"),
        format!("{BOILER}{PRESS}")
    );
    assert_eq!(project.text("src/generated/opcua_client.st"), "");

    assert_eq!(project.apply(request)["applied"], true);
    let file = project.text("opcua_client.toml");
    assert!(file.contains("password = \"s3cret\""), "{file}");
    assert!(file.contains("# The level of the drum."), "{file}");
    assert!(file.contains("writable = true"), "{file}");
    assert!(file.contains("# The press of line 2."), "{file}");
    let parsed: toml::Table = file.parse().expect("the client file");
    let count = &parsed["connections"][0]["points"][2];
    assert_eq!(count["var"].as_str(), Some("Count"));
    assert_eq!(count["type"].as_str(), Some("DINT"));
    let declared = project.text("src/generated/opcua_client.st");
    assert!(declared.contains("Count : DINT;"), "{declared}");
}

/// Catches a saved password that goes to another server or over weaker security.
#[test]
fn a_saved_password_stays_with_the_server_that_it_was_saved_for() {
    let project = Project::new("one-server-login", BOILER);
    for change in [
        json!({"endpoint_url": "opc.tcp://192.0.2.66:4840"}),
        json!({"username": "admin"}),
        json!({"security_policy": "none", "security_mode": "none"}),
    ] {
        let mut params = change.clone();
        let refused = project.apply(json!({
            "action": "edit", "instance_id": "opcua_client:0", "expected_params": shown_boiler(),
            "params": params,
        }));
        assert_eq!(refused["applied"], false, "{change}: {refused}");
        assert_eq!(refused["field_errors"][0]["field"], "password", "{change}");
        assert_eq!(project.text("opcua_client.toml"), BOILER);
        params["password"] = "new".into();
        params["dry_run"] = Value::Null;
        params.as_object_mut().expect("params").remove("dry_run");
        let taken = project.apply(json!({
            "action": "edit", "instance_id": "opcua_client:0", "expected_params": shown_boiler(),
            "params": params, "dry_run": true,
        }));
        assert_eq!(
            taken["lifecycle_effect"], "validate_only",
            "{change}: {taken}"
        );
    }
}

/// Catches a mistake in one server that blocks the work on another.
#[test]
fn a_mistake_in_another_server_blocks_nothing() {
    let broken = "\n[[connections]]\nname = \"scale\"\nendpoint_url = \"nowhere\"\n";
    let project = Project::new("one-server-broken", &format!("{BOILER}{broken}{PRESS}"));
    let edited = project.apply(json!({
        "action": "edit", "instance_id": "opcua_client:2", "expected_params": shown_press(),
        "params": {"timeout_ms": 500},
    }));
    assert_eq!(edited["applied"], true, "{edited}");
    assert!(project.text("opcua_client.toml").contains("nowhere"));
    let removed = project.apply(json!({
        "action": "remove", "instance_id": "opcua_client:1",
        "expected_params": {"name": "scale"},
    }));
    assert_eq!(removed["applied"], true, "{removed}");
    let file = project.text("opcua_client.toml");
    assert!(
        !file.contains("nowhere") && file.contains("timeout_ms = 500"),
        "{file}"
    );
}

/// Catches a server that the reader refuses and that is written all the same.
#[test]
fn an_edit_that_the_runtime_would_refuse_writes_nothing() {
    let project = Project::new("one-server-refused", BOILER);
    let mut points = shown_boiler()["points"].as_array().expect("points").clone();
    points[1]["var"] = "Level".into();
    let answer = project.apply(json!({
        "action": "edit", "instance_id": "opcua_client:0", "expected_params": shown_boiler(),
        "params": {"points": points},
    }));
    assert_eq!(answer["applied"], false, "{answer}");
    assert_eq!(project.text("opcua_client.toml"), BOILER);
}

/// Catches an ID that names none of the servers and stands for all of them: a removal then took the whole
/// client with every other server.
#[test]
fn an_id_that_names_no_server_changes_none() {
    let file = format!("{BOILER}{PRESS}");
    let project = Project::new("one-server-id", &file);
    let runtime = project.text("runtime.toml");
    for id in ["1", "opcua_client", "opcua_client:first", "ads:0"] {
        let answer = project.apply(json!({"action": "remove", "instance_id": id, "params": {}}));
        assert_eq!(answer["applied"], false, "{id}: {answer}");
        assert_eq!(answer["field_errors"][0]["field"], "instance_id", "{id}");
        assert_eq!(
            answer["field_errors"][0]["message"],
            format!("{id:?} names no connection. Use opcua_client:0 for the first one."),
        );
    }
    assert_eq!(project.text("opcua_client.toml"), file);
    assert_eq!(project.text("runtime.toml"), runtime);
}

/// Specification 11, "Communication apply mutation and security": turning a client on changes nothing else of
/// it. Catches the interval that the user chose going back to the default.
#[test]
fn turning_a_client_on_keeps_its_settings() {
    let project = Project::new("one-server-on", BOILER);
    let off = project
        .text("runtime.toml")
        .replace("poll_interval_ms = 250", "poll_interval_ms = 40 # fast")
        .replace(
            "[runtime.opcua_client]\nenabled = true",
            "[runtime.opcua_client]\nenabled = false # for now",
        );
    assert!(off.contains("= 40 # fast") && off.contains("enabled = false # for now"));
    project.write("runtime.toml", &off);

    let answer = project.apply(json!({"action": "upsert", "params": {"enabled": true}}));

    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(
        project.text("runtime.toml"),
        off.replace("enabled = false # for now", "enabled = true # for now")
    );
    assert_eq!(project.text("opcua_client.toml"), BOILER);
}
