//! Specification 11, "Communication apply mutation and security": the PLCs of the S7 and the
//! EtherNet/IP client, by the in-process entry that Devices & Connections writes a project's files
//! with.

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};
use smol_str::SmolStr;

use crate::bundle_template::render_runtime_toml;
use crate::control::comm_handlers::apply::apply_project_value;

const PRESS: &str =
    "# The press of line 1.\n[[connections]]\nname = \"press\"\nhost = \"192.0.2.20\"\n\
    slot = 1\ntimeout_ms = 900\n\n\
    # In kilonewton.\n[[connections.points]]\nvar = \"Force\"\naddress = \"DB1.DBD4\"\n\
    type = \"REAL\"\n";

const OVEN: &str =
    "\n# The oven behind it.\n[[connections]]\nname = \"oven\"\nhost = \"192.0.2.21\"\n\
    slot = 2\n\n\
    [[connections.points]]\nvar = \"Heat\"\naddress = \"DB7.DBW0\"\ntype = \"INT\"\n";

/// A project whose program uses the force of the press.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(trust_test_support::unique_temp_path(name));
        project.write(
            "runtime.toml",
            &render_runtime_toml(&SmolStr::new("line"), 10),
        );
        project.write(
            "src/Main.st",
            "PROGRAM Main\nVAR_EXTERNAL\n    Force : REAL;\nEND_VAR\nVAR\n    High : BOOL;\nEND_VAR\n\
             High := Force > 80.0;\nEND_PROGRAM\n",
        );
        project
    }

    /// A project whose S7 client reads `plcs`.
    fn with_s7(name: &str, plcs: &str) -> Self {
        let project = Self::new(name);
        project.write("s7.toml", plcs);
        let on = project.apply(
            "s7",
            json!({"action": "upsert", "params": {"enabled": true}}),
        );
        assert_eq!(on["applied"], true, "{on}");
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

    /// Whether the runtime runs the client; `None` without its section.
    fn enabled(&self, client: &str) -> Option<bool> {
        let runtime: toml::Table = self.text("runtime.toml").parse().expect("runtime.toml");
        runtime["runtime"].get(client)?.get("enabled")?.as_bool()
    }

    fn apply(&self, protocol: &str, request: Value) -> Value {
        let mut whole = json!({"protocol": protocol, "credential_channel": "trusted_same_host"});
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

/// What the form sends for the press: every field that it shows, those of `More settings` with
/// their defaults.
fn press_form() -> Value {
    json!({
        "name": "press", "host": "192.0.2.20", "slot": 1,
        "points": [{"var": "Force", "address": "DB1.DBD4", "type": "REAL", "access": "read"}],
        "rack": 0, "port": 102, "connection_type": "pg", "cycle_ms": 250, "timeout_ms": 5000,
        "retry_ms": 5000, "pdu_size": 960,
    })
}

/// Catches a PLC that is saved while its client stays off or its variables stay unknown to the
/// program, and a file full of settings that nobody chose.
#[test]
fn the_first_plc_turns_its_client_on_and_declares_its_variables() {
    let project = Project::new("plc-first");
    let answer = project.apply("s7", json!({"action": "add", "params": press_form()}));
    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(answer["instance_id"], "s7:press");
    let file: toml::Table = project.text("s7.toml").parse().expect("s7.toml");
    let press = file["connections"][0].as_table().expect("the press");
    let keys: Vec<&str> = press.keys().map(String::as_str).collect();
    let mut written = keys.clone();
    written.sort_unstable();
    assert_eq!(written, ["cycle_ms", "host", "name", "points", "slot"]);
    assert_eq!(press["points"][0]["address"].as_str(), Some("DB1.DBD4"));
    assert_eq!(project.enabled("s7"), Some(true));
    let declared = project.text("src/generated/s7.st");
    assert!(declared.contains("Force : REAL;"), "{declared}");
    assert_eq!(answer["program_changed"], true, "the program has Force now");
    let mut moved = press_form();
    moved["host"] = json!("192.0.2.22");
    let edit = json!({"action": "edit", "instance_id": "s7:press", "params": moved});
    let answer = project.apply("s7", edit);
    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(
        answer["program_changed"],
        Value::Null,
        "another address changes no variable"
    );
}

/// Catches an Add that rewrites the PLCs which are there, or forgets their comments.
#[test]
fn one_more_plc_leaves_the_others_as_they_are_written() {
    let project = Project::with_s7("plc-second", PRESS);
    let answer = project.apply(
        "s7",
        json!({"action": "add", "params": {
            "name": "oven", "host": "192.0.2.21", "slot": 2,
            "points": [{"var": "Heat", "address": "DB7.DBW0", "type": "INT", "access": "read"}],
        }}),
    );
    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(answer["instance_id"], "s7:oven");
    let file = project.text("s7.toml");
    assert!(file.starts_with(PRESS.trim_end()), "{file}");
    let parsed: toml::Table = file.parse().expect("s7.toml");
    assert_eq!(
        parsed["connections"][1]["host"].as_str(),
        Some("192.0.2.21")
    );
    let declared = project.text("src/generated/s7.st");
    assert!(
        declared.contains("Force : REAL;") && declared.contains("Heat : INT;"),
        "{declared}"
    );
}

/// Catches a refusal at the top of a form with ten fields, and one that names what the user cannot
/// see, such as the number of the entry in the file.
#[test]
fn a_refusal_stands_at_the_field_that_is_wrong() {
    let project = Project::with_s7("plc-refused", PRESS);
    let oven = |change: Value| {
        let mut plc = json!({"name": "oven", "host": "192.0.2.21", "slot": 2, "points": []});
        for (key, value) in change.as_object().expect("a change") {
            plc[key] = value.clone();
        }
        plc
    };
    let motor = |change: Value| {
        let mut plc = json!({"name": "motor", "host": "192.0.2.30",
            "points": [{"var": "Speed", "tag": "Motor.Speed", "type": "REAL"}]});
        for (key, value) in change.as_object().expect("a change") {
            plc[key] = value.clone();
        }
        plc
    };
    let point = |address: &str| json!([{"var": "Heat", "address": address, "type": "INT"}]);
    for (protocol, plc, field) in [
        ("s7", oven(json!({"name": "the oven"})), "name"),
        ("s7", oven(json!({"name": "PRESS"})), "name"),
        ("s7", oven(json!({"host": ""})), "host"),
        ("s7", oven(json!({"slot": 99})), "slot"),
        ("s7", oven(json!({"pdu_size": 12})), "pdu_size"),
        (
            "s7",
            oven(json!({"points": point("DB7.nothing")})),
            "points",
        ),
        ("enip", motor(json!({"name": ""})), "name"),
        ("enip", motor(json!({"host": ""})), "host"),
        ("enip", motor(json!({"cycle_ms": 1})), "cycle_ms"),
        ("enip", motor(json!({"points": []})), "points"),
        (
            "enip",
            motor(json!({"points": [{"var": "Speed", "tag": "Motor.Speed", "type": "FLOAT"}]})),
            "points",
        ),
    ] {
        let answer = project.apply(protocol, json!({"action": "add", "params": plc}));
        assert_eq!(answer["applied"], false, "{plc}: {answer}");
        let error = &answer["field_errors"][0];
        assert_eq!(error["field"], field, "{plc}: {answer}");
        let message = error["message"].as_str().expect("a reason");
        assert!(!message.contains("connection "), "{message}");
    }
    assert_eq!(project.text("s7.toml"), PRESS);
    assert_eq!(project.enabled("enip"), None);
    assert_eq!(project.text("enip.toml"), "");
}

/// Catches a check that writes.
#[test]
fn a_check_writes_nothing() {
    let project = Project::new("plc-check");
    let runtime = project.text("runtime.toml");
    for request in [
        json!({"action": "validate", "params": press_form()}),
        json!({"action": "add", "params": press_form(), "dry_run": true}),
    ] {
        let answer = project.apply("s7", request.clone());
        assert_eq!(answer["lifecycle_effect"], "validate_only", "{answer}");
        assert_eq!(answer["applied"], false, "{answer}");
    }
    assert_eq!(project.text("runtime.toml"), runtime);
    assert!(!project.0.join("s7.toml").exists());
    assert!(!project.0.join("src/generated").exists());
}

/// Catches a PLC that is looked for by its place in the file while the canvas knows its name.
#[test]
fn a_plc_is_changed_and_removed_by_its_name() {
    let project = Project::with_s7("plc-named", &format!("{PRESS}{OVEN}"));
    let edited = project.apply(
        "s7",
        json!({
            "action": "edit", "instance_id": "s7:oven",
            "expected_params": {"name": "oven", "host": "192.0.2.21"},
            "params": {"name": "kiln", "host": "192.0.2.22"},
        }),
    );
    assert_eq!(edited["applied"], true, "{edited}");
    assert_eq!(edited["instance_id"], "s7:kiln", "its new name names it");
    let file = project.text("s7.toml");
    assert!(file.starts_with(PRESS), "{file}");
    assert!(file.contains("# The oven behind it."), "{file}");
    assert!(file.contains("host = \"192.0.2.22\""), "{file}");

    let gone = project.apply("s7", json!({"action": "remove", "instance_id": "s7:oven"}));
    assert_eq!(gone["applied"], false, "{gone}");
    let removed = project.apply("s7", json!({"action": "remove", "instance_id": "s7:kiln"}));
    assert_eq!(removed["applied"], true, "{removed}");
    assert_eq!(project.text("s7.toml").trim_end(), PRESS.trim_end());
    let declared = project.text("src/generated/s7.st");
    assert!(
        declared.contains("Force : REAL;") && !declared.contains("Heat"),
        "{declared}"
    );
    assert_eq!(project.enabled("s7"), Some(true));
}

/// Catches a client that stays configured without a PLC, and a program that loses a variable which
/// it still uses.
#[test]
fn the_only_plc_takes_its_client_along() {
    let project = Project::with_s7("plc-last", PRESS);
    let answer = project.apply("s7", json!({"action": "remove", "instance_id": "s7:press"}));
    assert_eq!(answer["applied"], true, "{answer}");
    assert!(!project.0.join("s7.toml").exists());
    assert_eq!(project.enabled("s7"), None);
    let all: String = ["src/generated/s7.st", "src/generated/without_device.st"]
        .iter()
        .map(|file| project.text(file))
        .collect();
    assert!(all.contains("Force : REAL;"), "{all}");
}

/// Catches a client that is turned off and on again with other PLCs than before.
#[test]
fn a_client_is_turned_off_and_on_with_its_plcs() {
    let plcs = format!("{PRESS}{OVEN}");
    let project = Project::with_s7("plc-off", &plcs);
    assert_eq!(
        project.apply("s7", json!({"action": "disable"}))["applied"],
        true
    );
    assert_eq!(project.enabled("s7"), Some(false));
    assert_eq!(project.text("s7.toml"), plcs);
    let on = project.apply(
        "s7",
        json!({"action": "upsert", "params": {"enabled": true}}),
    );
    assert_eq!(on["applied"], true, "{on}");
    assert_eq!(project.enabled("s7"), Some(true));
    assert_eq!(project.text("s7.toml"), plcs);
}

/// Specification 50 §5: a point with a type is a variable that truST declares; one without a type
/// is declared by the program. Catches a tag of a controller whose variable nobody declares.
#[test]
fn a_tag_with_a_type_is_declared() {
    let project = Project::new("plc-enip");
    let answer = project.apply(
        "enip",
        json!({"action": "add", "params": {
            "name": "motor", "host": "192.0.2.30", "slot": 0, "port": 44818,
            "points": [
                {"var": "Speed", "tag": "Motor.Speed", "type": "REAL", "access": "read_write"},
                {"var": "Own", "tag": "Motor.Own", "access": "read"},
            ],
        }}),
    );
    assert_eq!(answer["applied"], true, "{answer}");
    assert_eq!(answer["instance_id"], "enip:motor");
    let declared = project.text("src/generated/ethernet_ip.st");
    assert!(
        declared.contains("Speed : REAL;") && !declared.contains("Own"),
        "{declared}"
    );
}
