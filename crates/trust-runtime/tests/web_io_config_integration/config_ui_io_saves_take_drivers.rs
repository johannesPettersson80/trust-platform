//! Specification 11, I/O configuration routes: `GET /api/config-ui/io/config` gives a runtime's I/O
//! configuration as structured drivers beside its text, and `POST /api/config-ui/io/config` saves
//! structured drivers as the IDE's route saves them, on that runtime's own `io.toml`. Until
//! checklist G529b (8 December 2026) the route took text only, so the standalone IDE's Settings and
//! Hardware read and wrote `io.toml` in JavaScript, which kept each driver's name and parameters
//! only: every save wrote a driver that the user had disabled enabled.

use super::config_ui_io_saves_name_the_revision::{read, revision_of, save, serve_runtime_a};
use super::web_io_config_integration_part_21::{create_runtime_project, runtime_toml};
use super::*;

/// A line whose Modbus/TCP drive is out of service, as Devices & Connections' Disable leaves it,
/// beside an MQTT broker that takes a user name and password. The drive's 0 ms timeout is one that
/// the driver's rules refuse, which the runtime does not check while it does not start the driver.
const DRIVE_OUT_OF_SERVICE: &str = r#"# Line 2: the supervisory broker, and the capper's drive out of service.
[[io.drivers]]
name = "mqtt"

[io.drivers.params]
broker = "127.0.0.1:1883"
username = "line2"
password = "line2-broker-secret"
topic_in = "line2/in"
topic_out = "line2/out"

[[io.drivers]]
name = "modbus-tcp"
enabled = false

[io.drivers.params]
address = "192.168.10.5:502"
unit_id = 3
timeout_ms = 0

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// Each driver of the `io.toml` at `path` with its `enabled`, as the runtime reads them.
fn driver_flags(path: &std::path::Path) -> Vec<(String, bool)> {
    trust_runtime::config::IoConfig::load(path)
        .expect("io.toml")
        .drivers
        .into_iter()
        .map(|driver| (driver.name.to_string(), driver.enabled))
        .collect()
}

/// The drivers of `read`'s configuration as Hardware's canvas sends them: name and parameters, no
/// `enabled`.
fn drivers_by_name(read: &Value) -> Value {
    read["config"]["drivers"]
        .as_array()
        .expect("the read's drivers")
        .iter()
        .map(|driver| json!({ "name": driver["name"], "params": driver["params"] }))
        .collect()
}

/// The structured save of `drivers` for runtime-a at the revision that `read` gave.
fn save_drivers(read: &Value, drivers: Value) -> Value {
    json!({
        "runtime_id": "runtime-a",
        "config": {
            "drivers": drivers,
            "safe_state": read["config"]["safe_state"],
            "use_system_io": false,
        },
        "expected_revision": read["revision"],
    })
}

/// The read gives, beside the text and its revision, the configuration that the text holds: each
/// driver with its `enabled`, the safe state, and the password as the marker. Wrong behaviour
/// caught: no structured configuration (until G529b), which left the standalone tabs to parse the
/// text in JavaScript, and a password given in clear.
#[test]
fn the_configuration_routes_read_gives_the_drivers_with_their_enabled() {
    let (base, project) = serve_runtime_a("config-ui-io-read-drivers", Some(DRIVE_OUT_OF_SERVICE));
    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["revision"], json!(revision_of(DRIVE_OUT_OF_SERVICE)));
    let config = &read["config"];
    assert_eq!(config["source"], json!("project"), "{read}");
    assert_eq!(config["drivers"][0]["name"], json!("mqtt"));
    assert_eq!(config["drivers"][0]["enabled"], json!(true));
    assert_eq!(
        config["drivers"][0]["params"]["password"],
        json!("<redacted>")
    );
    assert_eq!(config["drivers"][0]["params"]["username"], json!("line2"));
    assert_eq!(config["drivers"][1]["name"], json!("modbus-tcp"));
    assert_eq!(config["drivers"][1]["enabled"], json!(false));
    assert_eq!(config["drivers"][1]["params"]["unit_id"], json!(3));
    assert_eq!(
        config["safe_state"],
        json!([{ "address": "%QX0.0", "value": "FALSE" }])
    );
    assert!(
        !read.to_string().contains("line2-broker-secret"),
        "the read gives the password: {read}"
    );
    let _ = std::fs::remove_dir_all(project);
}

/// A runtime without `io.toml` reads as the default configuration, the safe loopback driver in the
/// `driver` form with no `drivers`, at the revision of the empty text; an `io.toml` that is valid
/// TOML but not a valid I/O configuration reads with a null configuration, and its text and
/// revision, so that it can still be replaced. Wrong behaviour caught: a read refused for a runtime
/// that has no `io.toml` yet, whose first driver Settings could then not save, and one refused for a
/// file that the text editor must repair.
#[test]
fn a_missing_or_invalid_io_toml_reads_as_the_default_or_a_null_configuration() {
    let (base, project) = serve_runtime_a("config-ui-io-read-default", None);
    let (status, default) = read(&base);
    assert_eq!(status, 200, "{default}");
    assert_eq!(default["revision"], json!(revision_of("")));
    assert_eq!(default["config"]["source"], json!("default"), "{default}");
    assert_eq!(default["config"]["driver"], json!("loopback"), "{default}");
    assert_eq!(default["config"]["drivers"], json!([]), "{default}");
    let _ = std::fs::remove_dir_all(project);

    let invalid = "[io]\ndriver = 5\n";
    let (base, project) = serve_runtime_a("config-ui-io-read-invalid", Some(invalid));
    let (status, answer) = read(&base);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["config"], Value::Null, "{answer}");
    assert_eq!(answer["text"], json!(invalid));
    assert_eq!(answer["revision"], json!(revision_of(invalid)));
    let _ = std::fs::remove_dir_all(project);
}

/// An `io.toml` that is not valid TOML is refused (400, `io_read_failed`): its secrets cannot be told
/// from the rest of its text, so the read gives neither its text nor a revision, which every save
/// names. Wrong behaviour caught: a read that gives such a file's text, with its password in clear.
#[test]
fn an_io_toml_that_is_not_toml_is_refused_on_read() {
    let broken = "[io\ndriver = \"mqtt\"\npassword = \"line2-broker-secret\"\n";
    let (base, project) = serve_runtime_a("config-ui-io-read-not-toml", Some(broken));
    let (status, answer) = read(&base);
    assert_eq!(status, 400, "{answer}");
    assert_eq!(answer["error_code"], json!("io_read_failed"), "{answer}");
    assert_eq!(
        answer["message"],
        json!("invalid config 'invalid I/O configuration; inspect the local file'")
    );
    assert!(
        !answer.to_string().contains("line2-broker-secret"),
        "{answer}"
    );
    assert_eq!(answer.get("revision"), None, "{answer}");
    assert_eq!(answer.get("text"), None, "{answer}");
    let _ = std::fs::remove_dir_all(project);
}

/// A structured save replaces `io.toml` whole: the new text goes to a temporary file beside it, which
/// is renamed over it, so that a stop leaves the old file or the whole new one, and no temporary file
/// stays. Wrong behaviour caught: a save that writes `io.toml` in place (until G529b's review), which
/// a stop or a power cut in the middle leaves cut short, so that the runtime does not start.
#[cfg(unix)]
#[test]
fn a_structured_save_replaces_io_toml_whole() {
    use std::os::unix::fs::MetadataExt;

    let (base, project) = serve_runtime_a("config-ui-io-save-whole", Some(DRIVE_OUT_OF_SERVICE));
    let path = project.join("io.toml");
    let before = std::fs::metadata(&path).expect("io.toml").ino();
    let (_, read) = read(&base);
    let mut drivers = drivers_by_name(&read);
    drivers[0]["params"]["topic_in"] = json!("line2/in-2");

    let (status, answer) = save(&base, save_drivers(&read, drivers));
    assert_eq!(status, 200, "{answer}");
    let after = std::fs::metadata(&path).expect("io.toml").ino();
    assert_ne!(after, before, "io.toml was written in place");
    let left: Vec<String> = std::fs::read_dir(&project)
        .expect("the runtime's folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.contains("io.toml") && name != "io.toml")
        .collect();
    assert_eq!(left, Vec::<String>::new());
    let _ = std::fs::remove_dir_all(project);
}

/// The drivers saved as the canvas sends them, by name and parameters with the password's marker,
/// and the MQTT topic changed: the drive stays out of service and unchecked, the stored password
/// stays, and the save gives the revision of the text that it wrote. Wrong behaviour caught: the
/// standalone save writing the drive enabled (until G529b), so that the runtime starts it, the
/// save refused over the disabled drive's timeout, and the password lost or written as the marker.
#[test]
fn a_structured_save_keeps_a_disabled_driver_disabled_and_the_stored_password() {
    let (base, project) = serve_runtime_a("config-ui-io-save-drivers", Some(DRIVE_OUT_OF_SERVICE));
    let (_, read) = read(&base);
    let mut drivers = drivers_by_name(&read);
    drivers[0]["params"]["topic_in"] = json!("line2/in-b");

    let (status, answer) = save(&base, save_drivers(&read, drivers));
    assert_eq!(status, 200, "{answer}");
    let path = project.join("io.toml");
    let written = std::fs::read_to_string(&path).expect("read io.toml");
    assert_eq!(answer["revision"], json!(revision_of(&written)), "{answer}");
    assert_eq!(answer["runtime_id"], json!("runtime-a"));
    assert_eq!(
        driver_flags(&path),
        [
            ("mqtt".to_string(), true),
            ("modbus-tcp".to_string(), false)
        ]
    );
    let config = trust_runtime::config::IoConfig::load(&path).expect("io.toml");
    let mqtt = &config.drivers[0].params;
    assert_eq!(
        mqtt.get("topic_in").and_then(toml::Value::as_str),
        Some("line2/in-b")
    );
    assert_eq!(
        mqtt.get("password").and_then(toml::Value::as_str),
        Some("line2-broker-secret"),
        "{written}"
    );
    let _ = std::fs::remove_dir_all(project);
}

/// A structured save that a stale revision names is a conflict (409) that names the current
/// revision, and one whose enabled MQTT driver has a keep-alive above 65,535 s (specification 32
/// §2) is refused (400) with the driver's refusal; neither writes. The broker here takes no
/// credentials, so that no stored password's context is checked first. Wrong behaviour caught: a
/// structured save that skips the revision or the drivers' rules that the text save applies.
#[test]
fn a_structured_save_is_refused_at_a_stale_revision_or_over_a_refused_driver() {
    let stored = DRIVE_OUT_OF_SERVICE.replace(
        "username = \"line2\"\npassword = \"line2-broker-secret\"\n",
        "",
    );
    let (base, project) = serve_runtime_a("config-ui-io-save-refused", Some(&stored));
    let path = project.join("io.toml");
    let (_, read) = read(&base);

    let mut stale = save_drivers(&read, drivers_by_name(&read));
    stale["expected_revision"] = json!(revision_of(""));
    let (status, answer) = save(&base, stale);
    assert_eq!(status, 409, "{answer}");
    assert_eq!(answer["conflict_version"], json!(revision_of(&stored)));

    let mut drivers = drivers_by_name(&read);
    drivers[0]["params"]["keep_alive_s"] = json!(70_000);
    let (status, answer) = save(&base, save_drivers(&read, drivers));
    assert_eq!(status, 400, "{answer}");
    let message = answer["message"].as_str().expect("the refusal's message");
    assert!(message.contains("mqtt: keep_alive_s: "), "{answer}");
    assert_eq!(
        std::fs::read_to_string(&path).expect("read io.toml"),
        stored
    );
    let _ = std::fs::remove_dir_all(project);
}

/// A save that gives the configuration both as text and as drivers, or neither, is refused as
/// malformed (400) on `config`, and nothing is written. Wrong behaviour caught: one of the two
/// chosen silently, which writes a configuration that the caller did not mean.
#[test]
fn a_save_must_give_the_text_or_the_drivers_one_of_the_two() {
    let (base, project) = serve_runtime_a("config-ui-io-save-one-form", Some(DRIVE_OUT_OF_SERVICE));
    let (_, read) = read(&base);
    let mut both = save_drivers(&read, drivers_by_name(&read));
    both["text"] = json!("[io]\ndriver = \"simulated\"\nparams = {}\n");
    let mut neither = save_drivers(&read, drivers_by_name(&read));
    neither.as_object_mut().expect("the save").remove("config");
    for body in [both, neither] {
        let (status, answer) = save(&base, body);
        assert_eq!(status, 400, "{answer}");
        assert_eq!(
            answer["field_errors"][0]["path"],
            json!("config"),
            "{answer}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        DRIVE_OUT_OF_SERVICE
    );
    let _ = std::fs::remove_dir_all(project);
}

/// In a workspace of two runtimes, whose own folder holds no runtime, a structured save for
/// runtime-b writes runtime-b's `io.toml` only: neither the workspace's folder nor runtime-a's gets
/// the configuration. Wrong behaviour caught: the save written where the IDE serves from, which no
/// runtime reads (G525), or to another runtime.
#[test]
fn a_structured_save_writes_the_named_runtimes_io_toml_only() {
    let workspace = make_project("config-ui-io-save-workspace");
    for (runtime, folder) in [("runtime-a", "line-a"), ("runtime-b", "line-b")] {
        create_runtime_project(
            &workspace,
            folder,
            runtime_toml(runtime, "line-2", "").as_str(),
            DRIVE_OUT_OF_SERVICE,
        );
    }
    let base = start_test_server_config_ui(
        control_state_named(source_fixture(), "runtime-a"),
        workspace.clone(),
    );
    let mut answer = ureq::get(&format!(
        "{base}/api/config-ui/io/config?runtime_id=runtime-b"
    ))
    .call()
    .expect("read runtime-b's io.toml");
    let read: Value =
        serde_json::from_str(&answer.body_mut().read_to_string().expect("answer")).expect("JSON");
    let mut drivers = drivers_by_name(&read);
    drivers[0]["params"]["topic_in"] = json!("line2/in-b");
    let mut body = save_drivers(&read, drivers);
    body["runtime_id"] = json!("runtime-b");

    let (status, answer) = save(&base, body);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["runtime_id"], json!("runtime-b"));
    let line_b = std::fs::read_to_string(workspace.join("line-b/io.toml")).expect("line-b");
    assert!(line_b.contains("line2/in-b"), "{line_b}");
    assert_eq!(
        std::fs::read_to_string(workspace.join("line-a/io.toml")).expect("line-a"),
        DRIVE_OUT_OF_SERVICE
    );
    assert!(
        !workspace.join("io.toml").exists(),
        "the workspace got an io.toml"
    );
    let _ = std::fs::remove_dir_all(workspace);
}
