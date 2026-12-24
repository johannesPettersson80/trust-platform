//! An edit adds, removes or replaces drivers of `io.toml` in place, a new driver with the values
//! that the communication schema gives a new connection (specification 11, I/O configuration
//! routes; checklist G524b).

use serde_json::json;

use super::*;

/// The drivers of `text` as the runtime reads them: name, parameters and `enabled`.
fn drivers(text: &str) -> Vec<(String, serde_json::Value, bool)> {
    crate::config::io_config_from_text(text)
        .expect("an I/O configuration")
        .drivers
        .iter()
        .map(|driver| {
            let params = serde_json::to_value(&driver.params).expect("parameters as JSON");
            (driver.name.to_string(), params, driver.enabled)
        })
        .collect()
}

/// [`LINE_A`]'s drivers as the runtime reads them.
fn line_a_drivers() -> Vec<(String, serde_json::Value, bool)> {
    drivers(LINE_A)
}

/// Line A's capping station coupler, as [`LINE_A`] writes it, with the comment above it.
const CAPPING_COUPLER: &str = r#"
# The capping station's coupler, out of service
[[io.drivers]]
name = "modbus-tcp"
enabled = false
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2
"#;

/// Specification 11, I/O configuration routes: an add writes a driver of the name after the last
/// one, enabled, with the communication schema's values for a new Modbus/TCP connection, the
/// empty expected identity left out as a save leaves it out, and every other line stays: the
/// second coupler of the name, the loopback bench, the comments and the safe state. The answer
/// names the new driver's place, 3. Catches the canvas's former whole save, which merged a second
/// driver of one name into the first, an add that takes the palette's values instead of the
/// schema's, and an answer that names another place.
#[test]
fn an_add_writes_the_driver_with_the_schemas_values_after_the_last() {
    let project = Project::new(Some(LINE_A));
    let edited = project
        .edit(json!({ "add": { "name": "modbus-tcp" } }))
        .expect("add");

    let written = project.io_toml();
    let new_driver = r#"
[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:502"
unit_id = 1
input_start = 0
output_start = 0
timeout_ms = 500
on_error = "fault"
"#;
    let safe_state = LINE_A
        .find("\n[[io.safe_state]]")
        .expect("Line A's safe state");
    let expected = format!(
        "{}{new_driver}{}",
        &LINE_A[..safe_state],
        &LINE_A[safe_state..]
    );
    assert_eq!(written, expected);
    assert_eq!(edited.driver, Some(3));
    assert_eq!(edited.revision, text_revision(&written));
    assert_eq!(edited.config["drivers"][3]["name"], json!("modbus-tcp"));
}

/// Specification 11, I/O configuration routes: the runtime's own I/O is added once, so an add of
/// the loopback driver that Line A holds writes nothing and names the stored one's place, 2, with
/// the revision and configuration of the text that it read; the simulated driver is another
/// driver, so an add of it under its alias `sim` writes it with the schema's values. Catches an
/// add that writes a second loopback driver on the same addresses, and one that takes `simulated`
/// for `loopback`.
#[test]
fn the_runtimes_own_io_is_added_once() {
    let project = Project::new(Some(LINE_A));
    let edited = project
        .edit(json!({ "add": { "name": "loopback" } }))
        .expect("an add of the stored loopback driver");

    assert_eq!(project.io_toml(), LINE_A);
    assert_eq!(edited.driver, Some(2));
    assert_eq!(edited.revision, text_revision(LINE_A));
    assert_eq!(
        edited.config,
        redacted_io_config(&load_io_config(&project.root()).expect("read"))
    );

    let edited = project
        .edit(json!({ "add": { "name": "sim" } }))
        .expect("an add of a simulated driver");
    let mut expected = line_a_drivers();
    expected.push((
        "simulated".to_owned(),
        json!({ "input_count": 8, "output_count": 8, "scan_period_ms": 10, "mode": "static" }),
        true,
    ));
    assert_eq!(drivers(&project.io_toml()), expected);
    assert_eq!(edited.driver, Some(3));
}

/// Specification 11, I/O configuration routes: a name that the driver registry does not know, such
/// as the OPC UA server that the palette offers, is refused with that reason and writes nothing.
/// Catches an add that writes an `opcua` driver, which every later save would refuse.
#[test]
fn an_add_of_a_name_that_is_no_io_driver_is_refused() {
    let project = Project::new(Some(LINE_A));

    let error = project
        .edit(json!({ "add": { "name": "opcua" } }))
        .expect_err("OPC UA is no I/O driver");
    assert_eq!(
        error.to_string(),
        "invalid config '`opcua` is not an I/O driver: io.toml holds the drivers of the runtime's \
         inputs and outputs, and a server such as OPC UA is set in runtime.toml'"
    );
    assert_eq!(project.io_toml(), LINE_A);
}

/// Every driver that the runtime knows can be added, and what the add writes is a configuration
/// that the runtime reads. Catches a driver that the communication schema forgets, which only a
/// text editor could add then.
#[test]
fn every_driver_of_the_runtime_can_be_added() {
    for name in crate::io::IoDriverRegistry::default_registry().canonical_driver_names() {
        let project = Project::new(Some(LINE_A));
        project
            .edit(json!({ "add": { "name": name } }))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let added = drivers(&project.io_toml());
        assert_eq!(added.last().map(|driver| driver.0.as_str()), Some(&*name));
    }
}

/// Specification 11, I/O configuration routes: a remove takes out the driver at its place, the
/// second of two of one name, with the comment above it, and every other line stays as written.
/// Catches a remove of the first driver of the name, and one that rewrites the file.
#[test]
fn a_remove_takes_out_that_driver_and_every_other_line_stays() {
    let project = Project::new(Some(LINE_A));
    let edited = project
        .edit(json!({ "remove": { "driver": 1, "name": "modbus-tcp" } }))
        .expect("remove");

    assert_eq!(project.io_toml(), LINE_A.replace(CAPPING_COUPLER, ""));
    assert_eq!(edited.driver, None);
}

/// Specification 11, I/O configuration routes: a remove names its driver as a `set` does, so one
/// whose place now holds another driver is refused, and nothing is written. Catches a remove that
/// takes out whatever stands at the place, the loopback bench here.
#[test]
fn a_remove_of_a_driver_that_is_not_at_its_place_is_refused() {
    let project = Project::new(Some(LINE_A));
    let error = project
        .edit(json!({ "remove": { "driver": 2, "name": "modbus-tcp" } }))
        .expect_err("driver 2 is the loopback bench");

    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml's driver 2 is `loopback`, not `modbus-tcp`: read the I/O \
         configuration again'"
    );
    assert_eq!(project.io_toml(), LINE_A);
}

/// Specification 11, I/O configuration routes: `io.toml` needs a driver, so the last driver, the
/// plant broker, gives way to the loopback driver without parameters, and its credentials go with
/// it; the file's comment stays. Catches a remove that leaves a file without a driver, which the
/// runtime refuses, and one that restores the removed broker's password.
#[test]
fn the_last_driver_removed_leaves_the_loopback_driver() {
    let project = Project::new(Some(BROKER));
    project
        .edit(json!({ "remove": { "driver": 0, "name": "mqtt" } }))
        .expect("remove");

    let written = project.io_toml();
    assert_eq!(
        drivers(&written),
        [("loopback".to_owned(), json!({}), true)]
    );
    assert!(written.starts_with("# The plant broker\n"), "{written}");
    assert!(!written.contains("s3cret"), "{written}");
}

/// Specification 11, I/O configuration routes: a replace, the canvas's preset, puts one driver with
/// the schema's values for a new GPIO connection in the place of every driver, and the file's
/// heading and the safe state stay. The answer names its place, 0. Catches a replace that keeps
/// one of the old drivers, one that drops the safe state, and one that drops the file's heading
/// with the first driver's comment.
#[test]
fn a_replace_puts_the_presets_driver_in_the_place_of_every_driver() {
    let project = Project::new(Some(LINE_A));
    let edited = project
        .edit(json!({ "replace": { "name": "gpio" } }))
        .expect("replace");

    let written = project.io_toml();
    assert_eq!(
        drivers(&written),
        [(
            "gpio".to_owned(),
            json!({
                "backend": "libgpiod",
                "chip": "/dev/gpiochip0",
                "inputs": [{ "address": "%IX0.0", "line": 17 }],
                "outputs": [{ "address": "%QX0.0", "line": 27 }],
            }),
            true
        )]
    );
    assert!(written.starts_with("# Line A field devices\n"), "{written}");
    assert!(!written.contains("filling station"), "{written}");
    assert!(
        written.ends_with("[[io.safe_state]]\naddress = \"%QX0.0\"\nvalue = \"FALSE\"\n"),
        "{written}"
    );
    assert_eq!(edited.driver, Some(0));
}

/// Specification 11, I/O configuration routes: without an `io.toml`, an add starts from the
/// configuration that the route's read gives; the standalone IDE's read lists no driver, so the
/// add writes its driver alone, at place 0. Catches an add that writes an empty driver list beside
/// it, which the runtime refuses, and one that writes nothing.
#[test]
fn without_an_io_toml_an_add_writes_its_driver_alone() {
    let project = Project::new(None);
    let edited = project
        .edit_reading(json!({ "add": { "name": "mqtt" } }), || {
            Ok(IoConfigResponse {
                driver: "loopback".to_string(),
                params: json!({}),
                drivers: Vec::new(),
                safe_state: Vec::new(),
                supported_drivers: Vec::new(),
                source: "default".to_string(),
                use_system_io: false,
            })
        })
        .expect("add");

    let written = drivers(&project.io_toml());
    let names: Vec<&str> = written.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, ["mqtt"]);
    assert_eq!(written[0].1["broker"], json!("127.0.0.1:1883"));
    assert_eq!(
        written[0].1.get("client_id"),
        None,
        "a new broker's empty client identifier is left out, as a save leaves out a form's; \
         `client_id = \"\"` would ask the broker for one"
    );
    assert_eq!(edited.driver, Some(0));
}

/// Line B's bench before two brokers, each with its own credentials.
const BENCH_AND_BROKERS: &str = r#"# Line B

[[io.drivers]]
name = "loopback"

# The packing broker
[[io.drivers]]
name = "mqtt"
[io.drivers.params]
broker = "127.0.0.1:1885"
username = "packing"
password = "packing-secret" # rotated monthly

# The palletizer's broker
[[io.drivers]]
name = "mqtt"
[io.drivers.params]
broker = "127.0.0.1:1886"
username = "palletizer"
password = "palletizer-secret"
"#;

/// Line B's bench, as [`BENCH_AND_BROKERS`] writes it.
const BENCH: &str = "[[io.drivers]]\nname = \"loopback\"\n\n";

/// Line B's packing broker, as [`BENCH_AND_BROKERS`] writes it, with the comment above it.
const PACKING_BROKER: &str = r#"
# The packing broker
[[io.drivers]]
name = "mqtt"
[io.drivers.params]
broker = "127.0.0.1:1885"
username = "packing"
password = "packing-secret" # rotated monthly
"#;

/// Specification 11, I/O configuration routes: a remove moves each later driver to the place
/// before, and each keeps its own credentials as written, the file's heading staying at its top.
/// Catches a remove that restores a moved driver's secrets from the driver that stood at its new
/// place, which refuses the edit ('stored I/O credentials require unchanged authentication
/// context') or writes another broker's password.
#[test]
fn a_remove_keeps_each_moved_drivers_own_credentials() {
    for (place, name, removed) in [(0, "loopback", BENCH), (1, "mqtt", PACKING_BROKER)] {
        let project = Project::new(Some(BENCH_AND_BROKERS));
        project
            .edit(json!({ "remove": { "driver": place, "name": name } }))
            .unwrap_or_else(|error| panic!("remove driver {place}: {error}"));

        assert_eq!(
            project.io_toml(),
            BENCH_AND_BROKERS.replace(removed, ""),
            "driver {place} removed"
        );
    }
}

/// Specification 11, I/O configuration routes, and specification 32 §3: a broker whose stored
/// `client_id = ""` asks the broker for an identifier keeps it when a remove moves it to another
/// place. Catches a remove that applies a form's rule to the moved driver as if it replaced the
/// driver that stood at its new place, which leaves out the empty identifier.
#[test]
fn a_moved_broker_keeps_its_empty_client_identifier() {
    let stored = r#"# Line C

[[io.drivers]]
name = "loopback"

# The packing broker, named by the broker
[[io.drivers]]
name = "mqtt"
[io.drivers.params]
broker = "127.0.0.1:1887"
client_id = ""
"#;
    let project = Project::new(Some(stored));
    project
        .edit(json!({ "remove": { "driver": 0, "name": "loopback" } }))
        .expect("remove");

    assert_eq!(project.io_toml(), stored.replace(BENCH, ""));
}

/// Specification 11, I/O configuration routes: an add to a file of the `driver` and `params` form
/// makes its broker the first `[[io.drivers]]` entry, with its credentials and their comment as
/// written. Catches an add that looks for the broker's secrets in the form that the file no longer
/// has, which refuses the edit.
#[test]
fn an_add_to_a_file_of_one_broker_keeps_its_credentials() {
    let project = Project::new(Some(BROKER));
    let edited = project
        .edit(json!({ "add": { "name": "modbus-tcp" } }))
        .expect("add");

    let written = project.io_toml();
    assert_eq!(
        drivers(&written),
        [
            (
                "mqtt".to_owned(),
                json!({
                    "broker": "127.0.0.1:1883",
                    "username": "line-a",
                    "password": "s3cret",
                    "keep_alive_s": 5,
                }),
                true
            ),
            (
                "modbus-tcp".to_owned(),
                json!({
                    "address": "127.0.0.1:502",
                    "unit_id": 1,
                    "input_start": 0,
                    "output_start": 0,
                    "timeout_ms": 500,
                    "on_error": "fault",
                }),
                true
            ),
        ]
    );
    assert!(
        written.contains("password = \"s3cret\" # rotated monthly"),
        "{written}"
    );
    assert_eq!(edited.driver, Some(1));
}
