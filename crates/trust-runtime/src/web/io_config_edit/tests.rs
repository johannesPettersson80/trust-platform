//! An edit of the I/O configuration changes the parameters that it names of one driver in place,
//! and is saved as the I/O configuration routes save (specification 11, I/O configuration routes;
//! checklist G524).

use std::path::PathBuf;

use serde_json::json;

use super::super::{load_io_config, SECRET_MARKER};
use super::*;

/// Line A: two Modbus/TCP couplers of one name, the second out of service, a loopback test bench
/// and a safe state, with comments, as Devices & Connections writes them.
const LINE_A: &str = r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1

# The capping station's coupler, out of service
[[io.drivers]]
name = "modbus-tcp"
enabled = false
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2

# The test bench
[[io.drivers]]
name = "loopback"

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// The plant broker, with credentials.
const BROKER: &str = r#"# The plant broker
[io]
driver = "mqtt"

[io.params]
broker = "127.0.0.1:1883"
username = "line-a"
password = "s3cret" # rotated monthly
keep_alive_s = 5
"#;

/// A project folder of its own, removed when the test ends.
struct Project(std::path::PathBuf);

impl Project {
    fn new(io_toml: Option<&str>) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = trust_test_support::unique_temp_path(&format!(
            "trust-io-edit-{}-{next}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("project folder");
        if let Some(text) = io_toml {
            std::fs::write(path.join("io.toml"), text).expect("io.toml");
        }
        Self(path)
    }

    fn root(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }

    fn io_toml(&self) -> String {
        std::fs::read_to_string(self.0.join("io.toml")).expect("io.toml")
    }

    /// Makes `edit` at the revision of the stored text, as a caller of the Web IDE's route that
    /// read it.
    fn edit(&self, edit: serde_json::Value) -> Result<IoConfigEdited, RuntimeError> {
        self.edit_reading(edit, || load_io_config(&self.root()))
    }

    /// Makes `edit` as [`Project::edit`] does, through a route whose read is `read`.
    fn edit_reading(
        &self,
        edit: serde_json::Value,
        read: impl FnOnce() -> Result<IoConfigResponse, RuntimeError>,
    ) -> Result<IoConfigEdited, RuntimeError> {
        let stored = std::fs::read_to_string(self.0.join("io.toml")).unwrap_or_default();
        let edit: IoConfigEdit = serde_json::from_value(edit).expect("an edit");
        edit_io_config_at_revision(&self.0, &edit, &text_revision(&stored), read)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Catches the whole-file save that the canvas made (checklist G524): it kept one driver of each
/// name, dropped the comments, wrote `loopback` as `simulated` and dropped `enabled = false`; and
/// an edit that changes the first driver of the name instead of the one at its place.
#[test]
fn an_edit_changes_that_parameter_of_that_driver_and_nothing_else() {
    let project = Project::new(Some(LINE_A));
    let edited = project
        .edit(json!({ "set": { "driver": 1, "name": "modbus-tcp", "params": { "unit_id": 5 } } }))
        .expect("edit");

    let written = project.io_toml();
    assert_eq!(written, LINE_A.replace("unit_id = 2", "unit_id = 5"));
    assert_eq!(
        edited.revision,
        text_revision(&written),
        "the revision that it wrote"
    );
}

/// Catches an edit that writes over a change made since its caller read the configuration.
#[test]
fn an_edit_at_a_stale_revision_is_a_conflict_and_writes_nothing() {
    let project = Project::new(Some(LINE_A));
    let edit: IoConfigEdit = serde_json::from_value(
        json!({ "set": { "driver": 0, "name": "modbus-tcp", "params": { "unit_id": 9 } } }),
    )
    .expect("an edit");
    let error = edit_io_config_at_revision(&project.0, &edit, &text_revision("older text"), || {
        load_io_config(&project.root())
    })
    .expect_err("stale");

    assert_eq!(
        error.to_string(),
        RuntimeError::ControlError(format!("conflict: {}", text_revision(LINE_A)).into())
            .to_string()
    );
    assert_eq!(project.io_toml(), LINE_A);
}

/// Catches an edit applied to whichever driver is now at the place, which a stale or wrong place
/// would change, and one that wraps around to another driver.
#[test]
fn an_edit_of_a_driver_not_at_its_place_with_its_name_is_refused() {
    let project = Project::new(Some(LINE_A));
    let error = project
        .edit(json!({ "set": { "driver": 1, "name": "mqtt", "params": { "keep_alive_s": 9 } } }))
        .expect_err("another driver");
    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml's driver 1 is `modbus-tcp`, not `mqtt`: read the I/O configuration again'"
    );
    let error = project
        .edit(json!({ "set": { "driver": 3, "name": "modbus-tcp", "params": { "unit_id": 9 } } }))
        .expect_err("no fourth driver");
    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml has no driver 3: read the I/O configuration again'"
    );
    assert_eq!(project.io_toml(), LINE_A);

    // The driver registry reads the name: without spaces and in any case.
    project
        .edit(json!({ "set": { "driver": 0, "name": " Modbus-TCP ", "params": { "unit_id": 4 } } }))
        .expect("the same driver");
}

/// Catches an edit that writes the marker `<redacted>` over the stored password, one that keeps a
/// stored password for a changed broker, which would send it to that broker, and one that refuses
/// a replacement password with the broker.
#[test]
fn an_edit_keeps_the_stored_password_only_for_its_broker() {
    let project = Project::new(Some(BROKER));
    project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt", "params": { "keep_alive_s": 10 } } }))
        .expect("an edit of the timing");
    assert_eq!(
        project.io_toml(),
        BROKER.replace("keep_alive_s = 5", "keep_alive_s = 10")
    );

    let before = project.io_toml();
    let error = project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt", "params": { "broker": "127.0.0.1:1884" } } }))
        .expect_err("another broker keeps no stored password");
    assert_eq!(
        error.to_string(),
        "invalid config 'stored I/O credentials require unchanged authentication context; enter replacement credentials'"
    );
    assert_eq!(project.io_toml(), before);

    project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt",
            "params": { "broker": "127.0.0.1:1884", "password": "n3w" } } }))
        .expect("another broker with its password");
    assert_eq!(
        project.io_toml(),
        r#"# The plant broker
[io]
driver = "mqtt"

[io.params]
broker = "127.0.0.1:1884"
username = "line-a"
password = "n3w" # rotated monthly
keep_alive_s = 10
"#
    );
}

/// An edit of an `io.toml` written with Windows' line ends keeps them on every line: a `set` that
/// keeps the stored password and adds a parameter, through the redaction and the restoring of the
/// password, then an add, a remove and a replace (specification 11, runtime configuration loading
/// and validation contract). Catches an edit that writes the file's lines with `\n` (checklist
/// G564), which a version control system shows as a change of every line.
#[test]
fn an_edit_of_a_windows_file_keeps_its_line_ends() {
    let project = Project::new(Some(&BROKER.replace('\n', "\r\n")));
    project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt",
            "params": { "keep_alive_s": 10, "topic_in": "line-a/in" } } }))
        .expect("set");
    assert_eq!(
        project.io_toml(),
        "# The plant broker\r\n[io]\r\ndriver = \"mqtt\"\r\n\r\n[io.params]\r\n\
         broker = \"127.0.0.1:1883\"\r\nusername = \"line-a\"\r\n\
         password = \"s3cret\" # rotated monthly\r\nkeep_alive_s = 10\r\ntopic_in = \"line-a/in\"\r\n"
    );
    for edit in [
        json!({ "add": { "name": "loopback" } }),
        json!({ "remove": { "driver": 0, "name": "mqtt" } }),
        json!({ "replace": { "name": "gpio" } }),
    ] {
        project.edit(edit.clone()).expect("edit");
        let written = project.io_toml();
        assert!(
            written.ends_with("\r\n") && !written.replace("\r\n", "").contains('\n'),
            "{edit}: {written:?}"
        );
    }
}

/// Catches an emptied field written as an empty value, which the MQTT rules refuse for a client
/// identifier that a form left empty (specification 11, I/O configuration routes).
#[test]
fn an_emptied_optional_value_is_left_out() {
    let project = Project::new(Some(
        "[io]\ndriver = \"mqtt\"\n\n[io.params]\nbroker = \"127.0.0.1:1883\"\nclient_id = \"line-a\"\n",
    ));
    project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt", "params": { "client_id": "" } } }))
        .expect("edit");
    assert_eq!(
        project.io_toml(),
        "[io]\ndriver = \"mqtt\"\n\n[io.params]\nbroker = \"127.0.0.1:1883\"\n"
    );
}

/// Two Modbus/TCP couplers, the first with its vendor's name, the second written by hand with
/// empty optional values, which the driver reads as none.
const HAND_WRITTEN: &str = r#"# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1
vendor_name = "Acme"

# The capping station's coupler, written by hand
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2
vendor_name = ""
product_code = ""
"#;

/// A `set` leaves out the empty optional values of the driver that it sets, here the first
/// coupler's emptied vendor name, and every other driver stays as written, the second coupler's
/// `vendor_name = ""` and `product_code = ""` among them (specification 11, I/O configuration
/// routes). Catches the set that left out the empty optional values of every driver (checklist
/// G560), which dropped two lines of a driver that the user did not touch.
#[test]
fn a_set_leaves_out_the_empty_optional_values_of_its_own_driver_only() {
    let project = Project::new(Some(HAND_WRITTEN));
    project
        .edit(json!({ "set": {
            "driver": 0,
            "name": "modbus-tcp",
            "params": { "unit_id": 5, "vendor_name": "" },
        } }))
        .expect("edit");
    assert_eq!(
        project.io_toml(),
        r#"# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 5

# The capping station's coupler, written by hand
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2
vendor_name = ""
product_code = ""
"#
    );
}

/// Catches an edit that writes a value that the driver's rules refuse, which the runtime would not
/// start with (specification 11, built-in drivers: Modbus/TCP's `timeout_ms` is at least 1).
#[test]
fn a_value_that_the_drivers_rules_refuse_writes_nothing() {
    let project = Project::new(Some(LINE_A));
    let error = project
        .edit(
            json!({ "set": { "driver": 0, "name": "modbus-tcp", "params": { "timeout_ms": 0 } } }),
        )
        .expect_err("refused");
    assert!(
        error.to_string().contains("modbus-tcp: timeout_ms:"),
        "the refusal names the driver and the key: {error}"
    );
    assert_eq!(project.io_toml(), LINE_A);

    let error = project
        .edit(json!({ "set": { "driver": 0, "name": "modbus-tcp", "params": {} } }))
        .expect_err("no parameter");
    assert_eq!(
        error.to_string(),
        "invalid config 'the edit names no parameter'"
    );
}

/// A read that gives Line A's configuration, as the Web IDE's read of a project without `io.toml`
/// gives the system's.
fn line_a_read() -> Result<IoConfigResponse, RuntimeError> {
    Ok(io_config_to_response(
        crate::config::io_config_from_text(LINE_A).expect("Line A"),
        "system",
        true,
    ))
}

/// Catches an edit of a project without `io.toml` that writes nothing, that starts from another
/// configuration than the one that its route's read gave the caller, or that drops the read's
/// out-of-service coupler or its safe state.
#[test]
fn without_an_io_toml_the_edit_starts_from_the_configuration_that_the_read_gives() {
    let project = Project::new(None);
    let edited = project
        .edit_reading(
            json!({ "set": { "driver": 1, "name": "modbus-tcp", "params": { "unit_id": 5 } } }),
            line_a_read,
        )
        .expect("edit");

    let written = project.io_toml();
    assert_eq!(edited.revision, text_revision(&written));
    let config = crate::config::io_config_from_text(&written).expect("an I/O configuration");
    let drivers: Vec<(String, bool, toml::Value)> = config
        .drivers
        .iter()
        .map(|driver| {
            (
                driver.name.to_string(),
                driver.enabled,
                driver.params.clone(),
            )
        })
        .collect();
    let params = |address: &str, unit_id: i64| {
        toml::Value::Table(toml::map::Map::from_iter([
            (
                "address".to_string(),
                toml::Value::String(address.to_string()),
            ),
            ("unit_id".to_string(), toml::Value::Integer(unit_id)),
        ]))
    };
    assert_eq!(
        drivers,
        vec![
            ("modbus-tcp".to_string(), true, params("10.0.0.2:502", 1)),
            ("modbus-tcp".to_string(), false, params("10.0.0.3:502", 5)),
            (
                "loopback".to_string(),
                true,
                toml::Value::Table(toml::map::Map::new())
            ),
        ]
    );
    assert_eq!(config.safe_state.outputs.len(), 1, "the safe state");
}

/// Catches an edit through the standalone IDE's route of a runtime without `io.toml` that starts
/// from the host's configuration, which that route's read never showed: its read lists no driver.
#[test]
fn without_an_io_toml_a_read_that_lists_no_driver_has_no_driver_to_edit() {
    let project = Project::new(None);
    let error = project
        .edit_reading(
            json!({ "set": { "driver": 0, "name": "loopback", "params": { "scan_ms": 10 } } }),
            || {
                Ok(IoConfigResponse {
                    driver: "loopback".to_string(),
                    params: json!({}),
                    drivers: Vec::new(),
                    safe_state: Vec::new(),
                    supported_drivers: Vec::new(),
                    source: "default".to_string(),
                    use_system_io: false,
                })
            },
        )
        .expect_err("no driver");

    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml has no driver 0: read the I/O configuration again'"
    );
    assert!(!project.0.join("io.toml").exists());
}

/// Catches an answer whose configuration is not what a read of the written text gives: one that
/// still says that the system's configuration is used, after which the canvas's next save of the
/// whole configuration removes the file (checklist G524), or one that shows the stored password.
#[test]
fn an_edit_answers_with_the_configuration_that_a_read_of_its_text_gives() {
    let project = Project::new(None);
    let edited = project
        .edit_reading(
            json!({ "set": { "driver": 0, "name": "modbus-tcp", "params": { "unit_id": 4 } } }),
            line_a_read,
        )
        .expect("edit");
    assert_eq!(
        edited.config,
        redacted_io_config(&load_io_config(&project.root()).expect("read"))
    );
    assert_eq!(edited.config["source"], json!("project"));
    assert_eq!(edited.config["use_system_io"], json!(false));
    assert_eq!(edited.config["drivers"][0]["params"]["unit_id"], json!(4));

    let project = Project::new(Some(BROKER));
    let edited = project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt", "params": { "keep_alive_s": 10 } } }))
        .expect("edit");
    assert_eq!(
        edited.config["drivers"][0]["params"]["password"],
        json!(SECRET_MARKER)
    );
}

/// Two brokers of one line on this host, each with its own credentials.
const TWO_BROKERS: &str = r#"[[io.drivers]]
name = "mqtt"
[io.drivers.params]
broker = "127.0.0.1:1883"
username = "line-a"
password = "first-secret"

[[io.drivers]]
name = "mqtt"
[io.drivers.params]
broker = "127.0.0.1:1884"
username = "line-b"
password = "second-secret"
"#;

/// Catches a kept password restored from the other driver of the name, which would send one
/// broker's password to the other.
#[test]
fn each_driver_keeps_its_own_stored_password() {
    let project = Project::new(Some(TWO_BROKERS));
    project
        .edit(json!({ "set": { "driver": 1, "name": "mqtt", "params": { "keep_alive_s": 9 } } }))
        .expect("edit");
    assert_eq!(
        project.io_toml(),
        TWO_BROKERS.replace(
            "password = \"second-secret\"\n",
            "password = \"second-secret\"\nkeep_alive_s = 9\n"
        )
    );
}

/// The canvas sends every field that its user changed since it read the configuration again with
/// each change, so that a typed password goes with a later change of the user name. Catches an
/// edit of the user name alone that keeps the stored password, which would send it under another
/// user name, and one that refuses the user name with the password that goes with it.
#[test]
fn a_user_name_changes_with_the_password_that_goes_with_it() {
    let project = Project::new(Some(BROKER));
    let error = project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt", "params": { "username": "line-b" } } }))
        .expect_err("the stored password keeps its user name");
    assert_eq!(
        error.to_string(),
        "invalid config 'stored I/O credentials require unchanged authentication context; enter replacement credentials'"
    );
    assert_eq!(project.io_toml(), BROKER);

    project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt", "params": { "password": "n3w" } } }))
        .expect("a new password");
    project
        .edit(json!({ "set": { "driver": 0, "name": "mqtt",
            "params": { "password": "n3w", "username": "line-b" } } }))
        .expect("the user name with its password");
    assert_eq!(
        project.io_toml(),
        BROKER
            .replace("username = \"line-a\"", "username = \"line-b\"")
            .replace("password = \"s3cret\"", "password = \"n3w\"")
    );
}

mod driver_list;
