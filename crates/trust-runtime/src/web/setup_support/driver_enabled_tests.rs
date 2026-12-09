//! A save of the I/O configuration keeps each driver's `enabled`, and a read gives it
//! (specification 11, I/O configuration routes). Until checklist G529 (8 December 2026) a read gave
//! no `enabled` and every save wrote each driver enabled, so a save from Hardware or Settings
//! started a driver that the user had disabled, as Devices & Connections' Disable leaves one.

use super::*;

/// A save of `drivers`, as Settings and Hardware send one.
fn save_of(drivers: Vec<IoDriverConfigRequest>) -> IoConfigRequest {
    IoConfigRequest {
        driver: None,
        params: None,
        drivers: Some(drivers),
        safe_state: None,
        use_system_io: None,
    }
}

/// A driver of a save, named `name`, that names `enabled` as given.
fn sent(name: &str, enabled: Option<bool>) -> IoDriverConfigRequest {
    IoDriverConfigRequest {
        name: name.to_string(),
        params: Some(json!({})),
        enabled,
    }
}

/// A stored driver named `name`, as a read gives it.
fn stored(name: &str, enabled: bool) -> IoDriverConfigResponse {
    IoDriverConfigResponse {
        name: name.to_string(),
        params: json!({}),
        enabled: Some(enabled),
    }
}

/// The `enabled` of each driver that `save` writes over the stored drivers `kept`.
fn written(save: &IoConfigRequest, kept: &[IoDriverConfigResponse]) -> Vec<bool> {
    driver_configs_from_payload(save, kept)
        .expect("drivers")
        .iter()
        .map(|driver| driver.enabled)
        .collect()
}

/// A save whose drivers name no `enabled`, as Hardware's canvas sends one, keeps each stored
/// driver's flag, in the stored order and in another: the disabled Modbus/TCP driver stays
/// disabled. Wrong behaviour caught: every driver written enabled (until G529), and drivers paired
/// by position, which enables the disabled driver once a save sends the drivers in another order.
#[test]
fn a_driver_that_names_no_enabled_keeps_its_stored_drivers_flag() {
    let kept = [stored("mqtt", true), stored("modbus-tcp", false)];
    let same_order = save_of(vec![sent("mqtt", None), sent("modbus-tcp", None)]);
    assert_eq!(written(&same_order, &kept), [true, false]);
    let other_order = save_of(vec![sent("modbus-tcp", None), sent("mqtt", None)]);
    assert_eq!(written(&other_order, &kept), [false, true]);
}

/// A driver that names `enabled` is written as it names it, whatever its stored driver is: the
/// stored disabled driver enabled, and a new driver disabled. Wrong behaviour caught: the flag that
/// the save names ignored.
#[test]
fn a_driver_that_names_enabled_is_written_as_it_names_it() {
    let kept = [stored("modbus-tcp", false)];
    let save = save_of(vec![
        sent("modbus-tcp", Some(true)),
        sent("mqtt", Some(false)),
    ]);
    assert_eq!(written(&save, &kept), [true, false]);
}

/// Drivers of one name pair in order, the first with the first, and a driver that has no stored
/// driver is new and enabled. Names pair as the driver registry reads them, without surrounding
/// spaces and in any letter case. Wrong behaviour caught: the second Modbus/TCP device taking the
/// first one's flag, a new device written disabled, and a stored ` Modbus-TCP` that does not pair
/// with the lower-cased `modbus-tcp` that Hardware sends.
#[test]
fn drivers_of_one_name_pair_in_order_and_a_new_driver_is_enabled() {
    let kept = [stored("modbus-tcp", true), stored(" Modbus-TCP", false)];
    let save = save_of(vec![
        sent("modbus-tcp", None),
        sent("modbus-tcp ", None),
        sent("modbus-tcp", None),
    ]);
    assert_eq!(written(&save, &kept), [true, false, true]);
}

/// A driver that a save names by another name of its stored driver is that driver, as the driver
/// registry reads names: a stored disabled `mqtt-tcp` stays disabled when the form sends `mqtt`, as
/// do a stored `modbus_tcp` sent as `modbus-tcp` and a stored `ecat` sent as ` EtherCAT`. Two
/// drivers of the registry stay two: a stored disabled `loopback` does not pair with `simulated`.
/// Wrong behaviour caught: an alias read as a new driver, which writes a disabled driver enabled
/// (the review of checklists G527 and G529).
#[test]
fn a_driver_named_by_an_alias_keeps_its_stored_drivers_flag() {
    let kept = [stored("mqtt-tcp", false), stored("modbus_tcp", false)];
    let save = save_of(vec![sent("mqtt", None), sent("modbus-tcp", None)]);
    assert_eq!(written(&save, &kept), [false, false]);
    let save = save_of(vec![sent(" EtherCAT", None)]);
    assert_eq!(written(&save, &[stored("ecat", false)]), [false]);
    let save = save_of(vec![sent("simulated", None)]);
    assert_eq!(written(&save, &[stored("loopback", false)]), [true]);
}

/// A save in the single-driver form (`driver` and `params`) keeps the flag of its stored driver of
/// that name, and a driver of another name is new and enabled. Wrong behaviour caught: the form
/// written enabled over a disabled driver.
#[test]
fn the_single_driver_form_keeps_its_stored_drivers_flag() {
    let save = IoConfigRequest {
        driver: Some("modbus-tcp".to_string()),
        params: Some(json!({})),
        drivers: None,
        safe_state: None,
        use_system_io: None,
    };
    assert_eq!(written(&save, &[stored("modbus-tcp", false)]), [false]);
    assert_eq!(written(&save, &[stored("mqtt", false)]), [true]);
}

/// A disabled driver is written as an `[[io.drivers]]` entry with `enabled = false`, also where it
/// is the project's only driver, and the runtime and a read give it as disabled; a project of one
/// enabled driver keeps the `driver` and `params` form. Wrong behaviour caught: the flag dropped
/// where the driver is written (the `driver` form cannot hold it), and a read without `enabled`.
#[test]
fn a_disabled_driver_is_written_with_enabled_false_and_read_back_disabled() {
    let modbus = |enabled| IoDriverConfig {
        name: "modbus-tcp".into(),
        params: toml::from_str("address = \"192.168.10.5:502\"\nunit_id = 3\n").expect("params"),
        enabled,
    };
    let text = render_io_toml(&[modbus(false)], Vec::new());
    let file: toml::Value = toml::from_str(&text).expect("TOML");
    let entry = file["io"].get("drivers").and_then(|drivers| drivers.get(0));
    assert_eq!(
        entry
            .and_then(|entry| entry.get("enabled"))
            .and_then(toml::Value::as_bool),
        Some(false),
        "the disabled driver is an [[io.drivers]] entry with enabled = false: {text}"
    );
    let config =
        crate::config::io_config_from_text(&text).expect("an io.toml that the runtime reads");
    assert_eq!(config.drivers.len(), 1);
    assert!(!config.drivers[0].enabled, "{text}");
    assert_eq!(config.drivers[0].params, modbus(false).params);
    let read = io_config_to_response(config, "project", false);
    assert_eq!(read.drivers[0].enabled, Some(false));

    let text = render_io_toml(&[modbus(true)], Vec::new());
    let file: toml::Value = toml::from_str(&text).expect("TOML");
    assert_eq!(file["io"]["driver"].as_str(), Some("modbus-tcp"), "{text}");
    assert!(file["io"].get("drivers").is_none(), "{text}");
    let config =
        crate::config::io_config_from_text(&text).expect("an io.toml that the runtime reads");
    assert_eq!(
        io_config_to_response(config, "project", false).drivers[0].enabled,
        Some(true)
    );
}

/// A project whose Modbus/TCP device is out of service, saved as Hardware's canvas saves it, by
/// name and parameters: the file keeps the driver disabled, and the driver, whose 0 ms timeout its
/// rules refuse, is not checked, as the runtime does not start it. Wrong behaviour caught: the
/// save writing the driver enabled (until G529), and the save refused for a driver that the
/// runtime does not start.
#[test]
fn a_save_keeps_a_disabled_driver_disabled_in_the_file() {
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-web-setup-{}-disabled-driver",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("create project");
    let path = root.join("io.toml");
    std::fs::write(
        &path,
        "[[io.drivers]]\nname = \"loopback\"\nparams = {}\n\n[[io.drivers]]\nname = \"modbus-tcp\"\nenabled = false\nparams = { address = \"192.168.10.5:502\", timeout_ms = 0 }\n",
    )
    .expect("write io.toml");
    let save = save_of(vec![
        IoDriverConfigRequest {
            name: "loopback".to_string(),
            params: Some(json!({})),
            enabled: None,
        },
        IoDriverConfigRequest {
            name: "modbus-tcp".to_string(),
            params: Some(json!({"address": "192.168.10.5:502", "timeout_ms": 0})),
            enabled: None,
        },
    ]);
    save_io_config(&Some(root.clone()), &save).expect("the save of a disabled driver");
    let drivers = IoConfig::load(&path).expect("io.toml").drivers;
    let flags = drivers
        .iter()
        .map(|driver| (driver.name.as_str(), driver.enabled))
        .collect::<Vec<_>>();
    assert_eq!(flags, [("loopback", true), ("modbus-tcp", false)]);
    let _ = std::fs::remove_dir_all(&root);
}
