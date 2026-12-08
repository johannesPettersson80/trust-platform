//! Specification 11, I/O configuration routes: a save through `POST /api/ide/io/config` keeps each
//! driver's `enabled`, and `GET /api/ide/io/config` gives it. Until checklist G529 (8 December
//! 2026) a read gave no `enabled` and every save wrote each driver enabled, so a save from Settings
//! or Hardware started a driver that the user had disabled at the runtime's next start.

use super::io_config_saves_name_the_revision::{editor, read_io_config, save_io_config};
use super::*;

/// A line whose Modbus/TCP device is out of service: Devices & Connections' Disable left its driver
/// with `enabled = false`. Its 0 ms timeout is one that the driver's rules refuse, which the
/// runtime does not check while it does not start the driver.
const DEVICE_OUT_OF_SERVICE: &str = r#"[[io.drivers]]
name = "mqtt"

[io.drivers.params]
broker = "127.0.0.1:1883"
topic_in = "line2/in"
topic_out = "line2/out"

[[io.drivers]]
name = "modbus-tcp"
enabled = false

[io.drivers.params]
address = "192.168.10.5:502"
unit_id = 3
timeout_ms = 0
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

/// The save of `drivers`, the safe state and the revision that `read` gave.
fn save_body(read: &Value, drivers: Value) -> Value {
    json!({
        "drivers": drivers,
        "safe_state": read["result"]["safe_state"],
        "use_system_io": false,
        "expected_revision": read["result"]["revision"],
    })
}

/// The project of `DEVICE_OUT_OF_SERVICE`, its editor and the read of its I/O configuration.
fn project_with_a_disabled_device(label: &str) -> (std::path::PathBuf, String, String, Value) {
    let project = make_project(label);
    std::fs::write(project.join("io.toml"), DEVICE_OUT_OF_SERVICE).expect("write io.toml");
    let (base, session) = editor(&project);
    let (status, read) = read_io_config(&base, &session);
    assert_eq!(status, 200, "{read}");
    (project, base, session, read)
}

/// Settings saves the configuration as it read it, with the MQTT topic changed: the read gives the
/// Modbus/TCP driver as disabled, and the file keeps it disabled. Wrong behaviour caught: a read
/// without `enabled`, and the save writing the driver enabled (until G529), so that the runtime
/// starts it at its next start.
#[test]
fn a_save_as_read_keeps_a_disabled_driver_disabled() {
    let (project, base, session, read) = project_with_a_disabled_device("io-save-as-read-disabled");
    let mut drivers = read["result"]["drivers"].clone();
    assert_eq!(drivers[0]["enabled"], json!(true), "{read}");
    assert_eq!(drivers[1]["enabled"], json!(false), "{read}");
    drivers[0]["params"]["topic_in"] = json!("line2/in-b");

    let (status, answer) = save_io_config(&base, &session, save_body(&read, drivers));
    assert_eq!(status, 200, "{answer}");
    let path = project.join("io.toml");
    assert_eq!(
        driver_flags(&path),
        [
            ("mqtt".to_string(), true),
            ("modbus-tcp".to_string(), false)
        ]
    );
    let text = std::fs::read_to_string(&path).expect("read io.toml");
    assert!(text.contains("line2/in-b"), "{text}");
    let _ = std::fs::remove_dir_all(project);
}

/// Hardware's canvas saves each driver by its name and parameters, without `enabled`: each driver
/// keeps the flag of its stored driver, so the Modbus/TCP device stays out of service. Wrong
/// behaviour caught: a driver that names no `enabled` written enabled (until G529).
#[test]
fn a_save_without_enabled_keeps_a_disabled_driver_disabled() {
    let (project, base, session, read) = project_with_a_disabled_device("io-save-by-name-disabled");
    let drivers = read["result"]["drivers"]
        .as_array()
        .expect("drivers")
        .iter()
        .map(|driver| json!({"name": driver["name"], "params": driver["params"]}))
        .collect::<Vec<_>>();

    let (status, answer) = save_io_config(&base, &session, save_body(&read, json!(drivers)));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        driver_flags(&project.join("io.toml")),
        [
            ("mqtt".to_string(), true),
            ("modbus-tcp".to_string(), false)
        ]
    );
    let _ = std::fs::remove_dir_all(project);
}
