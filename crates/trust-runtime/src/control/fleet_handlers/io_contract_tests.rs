use serde_json::{json, Value as JsonValue};
use smol_str::SmolStr;

use super::*;
use crate::bundle_builder::io_variables::DevicePlaces;
use crate::io::IoAddress;

fn params(source: &str) -> toml::Value {
    toml::from_str(source).expect("valid test TOML")
}

fn driver_config(name: &str, enabled: bool, params: toml::Value) -> IoDriverConfig {
    IoDriverConfig {
        name: SmolStr::new(name),
        params,
        enabled,
    }
}

fn driver_status(name: &str, health: IoDriverHealth) -> IoDriverStatus {
    IoDriverStatus::new(name, health)
}

fn snapshot_entry(
    name: Option<&str>,
    address: &str,
    value: crate::io::IoSnapshotValue,
) -> IoSnapshotEntry {
    IoSnapshotEntry {
        name: name.map(SmolStr::new),
        address: IoAddress::parse(address).expect("valid I/O address"),
        value_type: None,
        value_type_name: None,
        value,
        source: None,
    }
}

fn endpoint_json(endpoint: &FleetEndpoint) -> JsonValue {
    serde_json::to_value(endpoint).expect("endpoint must serialize")
}

#[test]
fn fleet_io_contract_normalizes_modbus_hyphen_and_underscore_spellings() {
    assert_eq!(protocol_from_driver_name("modbus-tcp"), "modbus_tcp");
    assert_eq!(protocol_from_driver_name("modbus_tcp"), "modbus_tcp");
}

#[test]
fn fleet_io_contract_normalizes_case_whitespace_and_generic_hyphens() {
    assert_eq!(protocol_from_driver_name("  MQTT  "), "mqtt");
    assert_eq!(protocol_from_driver_name("CUSTOM-WIRE"), "custom_wire");
}

#[test]
fn fleet_io_contract_same_driver_name_uses_canonical_protocol() {
    assert!(same_driver_name(" MODBUS_TCP ", "modbus-tcp"));
    assert!(same_driver_name("MQTT", "mqtt"));
    assert!(same_driver_name("mqtt-tcp", "mqtt"));
    assert!(!same_driver_name("mqtt", "modbus-tcp"));
}

#[test]
fn fleet_io_contract_driver_roles_are_protocol_specific() {
    assert_eq!(driver_role("modbus_tcp"), "client");
    assert_eq!(driver_role("mqtt"), "client");
    assert_eq!(driver_role("ethercat"), "master");
    assert_eq!(driver_role("gpio"), "owned_driver");
    assert_eq!(driver_role("custom"), "owned_driver");
}

#[test]
fn fleet_io_contract_driver_address_prefers_nonempty_address() {
    let value = params(
        r#"
address = " 192.0.2.10:502 "
broker = "mqtt.example:1883"
"#,
    );
    assert_eq!(
        driver_endpoint_address(&value),
        Some("192.0.2.10:502".to_string())
    );
}

#[test]
fn fleet_io_contract_driver_address_falls_back_to_broker() {
    let value = params(r#"broker = " mqtt.example:1883 ""#);
    assert_eq!(
        driver_endpoint_address(&value),
        Some("mqtt.example:1883".to_string())
    );
}

#[test]
fn fleet_io_contract_empty_address_does_not_hide_nonempty_broker() {
    let value = params(
        r#"
address = " "
broker = "mqtt.example:1883"
"#,
    );
    assert_eq!(
        driver_endpoint_address(&value),
        Some("mqtt.example:1883".to_string())
    );
}

#[test]
fn fleet_io_contract_driver_address_rejects_empty_or_non_string_values() {
    assert_eq!(driver_endpoint_address(&params(r#"address = "  ""#)), None);
    assert_eq!(driver_endpoint_address(&params("address = 42")), None);
    assert_eq!(driver_endpoint_address(&params("")), None);
}

#[test]
fn fleet_io_contract_display_name_uses_protocol_titles() {
    let empty = params("");
    assert_eq!(driver_display_name("modbus_tcp", 0, &empty), "Modbus TCP");
    assert_eq!(driver_display_name("mqtt", 0, &empty), "MQTT broker");
    assert_eq!(driver_display_name("ethercat", 0, &empty), "EtherCAT");
    assert_eq!(driver_display_name("gpio", 0, &empty), "GPIO");
    assert_eq!(driver_display_name("simulated", 0, &empty), "Simulated I/O");
    assert_eq!(driver_display_name("loopback", 0, &empty), "Loopback I/O");
}

#[test]
fn fleet_io_contract_display_name_appends_one_based_ordinal_after_first() {
    let empty = params("");
    assert_eq!(driver_display_name("mqtt", 1, &empty), "MQTT broker 2");
    assert_eq!(driver_display_name("custom", 4, &empty), "custom 5");
}

/// Specification 11, "Fleet topology": a device without an address is named by what it is, and
/// numbered among its own kind. Catches `can 2` for the only CAN bus of a project, because a Modbus
/// device stands before it in io.toml.
#[test]
fn fleet_io_contract_a_driver_is_numbered_among_its_own_kind() {
    let drivers = [
        "modbus-tcp",
        "can",
        "analog",
        "can",
        "pwm",
        "counter",
        "gpio",
    ]
    .map(|name| driver_config(name, true, params("")));
    let names: Vec<String> = (0..drivers.len())
        .map(|index| {
            endpoint_from_driver_config(
                "runtime",
                &drivers,
                index,
                None,
                None,
                0,
                LIVE_CONFIGURED_DRIVER_DETAILS,
            )
            .name
        })
        .collect();
    assert_eq!(
        names,
        [
            "Modbus TCP",
            "CAN bus",
            "Analog I/O",
            "CAN bus 2",
            "PWM outputs",
            "Counters",
            "GPIO",
        ]
    );
}

#[test]
fn fleet_io_contract_display_name_uses_trimmed_endpoint_address() {
    let value = params(r#"broker = " broker.local:1883 ""#);
    assert_eq!(
        driver_display_name("mqtt", 7, &value),
        "MQTT broker broker.local:1883"
    );
}

#[test]
fn fleet_io_contract_bool_param_accepts_only_boolean_true() {
    assert!(bool_param(&params("enabled = true"), "enabled"));
    assert!(!bool_param(&params("enabled = false"), "enabled"));
    assert!(!bool_param(&params(r#"enabled = "true""#), "enabled"));
    assert!(!bool_param(&params(""), "enabled"));
}

#[test]
fn fleet_io_contract_secret_key_vocabulary_is_case_insensitive() {
    for key in [
        "password",
        "PASSWORD",
        "Auth_Token",
        "token",
        "credential",
        "credentials",
        "secret",
        "Client_Secret",
        "private_key",
        "source_ip",
        "SOURCE_CIDR",
        "allowed_clients",
        "clients",
    ] {
        assert!(is_secret_param_key(key), "{key}");
    }
}

#[test]
fn fleet_io_contract_public_keys_are_not_classified_as_secrets() {
    for key in [
        "host",
        "address",
        "broker",
        "username",
        "certificate",
        "client_id",
    ] {
        assert!(!is_secret_param_key(key), "{key}");
    }
}

#[test]
fn fleet_io_contract_redaction_covers_all_credential_aliases() {
    let value = params(
        r#"
password = "p"
auth_token = "a"
token = "t"
credential = "c"
credentials = "cs"
secret = "s"
client_secret = "client"
private_key = "key"
host = "plc.local"
"#,
    );
    assert_eq!(
        redacted_toml_params(&value),
        json!({
            "password": "<redacted>",
            "auth_token": "<redacted>",
            "token": "<redacted>",
            "credential": "<redacted>",
            "credentials": "<redacted>",
            "secret": "<redacted>",
            "client_secret": "<redacted>",
            "private_key": "<redacted>",
            "host": "plc.local",
        })
    );
}

#[test]
fn fleet_io_contract_redaction_covers_access_control_fields() {
    let value = params(
        r#"
source_ip = "192.0.2.10"
source_cidr = "192.0.2.0/24"
allowed_clients = ["one", "two"]
clients = [{ name = "one" }]
public_name = "server"
"#,
    );
    assert_eq!(
        redacted_toml_params(&value),
        json!({
            "source_ip": "<redacted>",
            "source_cidr": "<redacted>",
            "allowed_clients": "<redacted>",
            "clients": "<redacted>",
            "public_name": "server",
        })
    );
}

#[test]
fn fleet_io_contract_redaction_is_recursive_inside_nested_tables() {
    let value = params(
        r#"
[outer]
host = "plc.local"
password = "deep-password"
[outer.inner]
token = "deep-token"
port = 502
"#,
    );
    assert_eq!(
        redacted_toml_params(&value),
        json!({
            "outer": {
                "host": "plc.local",
                "password": "<redacted>",
                "inner": {
                    "token": "<redacted>",
                    "port": 502,
                }
            }
        })
    );
}

#[test]
fn fleet_io_contract_redaction_is_recursive_inside_array_tables() {
    let value = params(
        r#"
[[connections]]
name = "one"
password = "one-password"

[[connections]]
name = "two"
client_secret = "two-secret"
"#,
    );
    assert_eq!(
        redacted_toml_params(&value),
        json!({
            "connections": [
                {"name": "one", "password": "<redacted>"},
                {"name": "two", "client_secret": "<redacted>"},
            ]
        })
    );
}

#[test]
fn fleet_io_contract_redaction_preserves_non_secret_toml_shapes() {
    let value = params(
        r#"
string = "value"
integer = 42
float = 1.5
boolean = true
datetime = 2026-07-30T12:34:56Z
array = [1, 2, 3]
[table]
value = "nested"
"#,
    );
    assert_eq!(
        redacted_toml_params(&value),
        json!({
            "string": "value",
            "integer": 42,
            "float": 1.5,
            "boolean": true,
            "datetime": "2026-07-30T12:34:56Z",
            "array": [1, 2, 3],
            "table": {"value": "nested"},
        })
    );
}

#[test]
fn fleet_io_contract_driver_health_maps_healthy_state() {
    assert_eq!(
        driver_health(&driver_status("mqtt", IoDriverHealth::Ok)),
        ("connected".to_string(), "Driver is healthy.".to_string())
    );
}

#[test]
fn fleet_io_contract_driver_health_retains_degraded_detail() {
    let (health, detail) = driver_health(&driver_status(
        "mqtt",
        IoDriverHealth::Degraded {
            error: SmolStr::new("slow broker"),
        },
    ));
    assert_eq!(health, "degraded");
    assert!(detail.contains("slow broker"));
}

#[test]
fn fleet_io_contract_driver_health_retains_fault_detail() {
    let (health, detail) = driver_health(&driver_status(
        "mqtt",
        IoDriverHealth::Faulted {
            error: SmolStr::new("broker lost"),
        },
    ));
    assert_eq!(health, "error");
    assert!(detail.contains("broker lost"));
}

/// The running driver of `config`, with the settings that its file holds.
fn running(config: &IoDriverConfig, health: IoDriverHealth) -> IoDriverStatus {
    IoDriverStatus {
        settings: Some(config.settings_number()),
        ..driver_status(config.name.as_str(), health)
    }
}

/// The health words of `saved` while `running` run.
fn healths(saved: &[IoDriverConfig], running: &[IoDriverStatus]) -> Vec<String> {
    io_endpoints("runtime", running, saved, None, 0)
        .into_iter()
        .map(|endpoint| endpoint.health)
        .collect()
}

#[test]
fn fleet_io_contract_health_binding_accepts_protocol_aliases() {
    let saved = [driver_config(
        "modbus-tcp",
        true,
        params(r#"address = "a:502""#),
    )];
    let statuses = [driver_status("MODBUS_TCP", IoDriverHealth::Ok)];
    assert_eq!(healths(&saved, &statuses), ["connected"]);
}

#[test]
fn fleet_io_contract_health_binding_rejects_unrelated_protocol() {
    let saved = [driver_config(
        "modbus-tcp",
        true,
        params(r#"address = "a:502""#),
    )];
    let statuses = [driver_status("mqtt", IoDriverHealth::Ok)];
    assert_eq!(healths(&saved, &statuses), ["configured_policy"]);
}

/// Two devices of one protocol whose settings no runtime reports keep their order.
#[test]
fn fleet_io_contract_health_binding_uses_matching_protocol_ordinal() {
    let saved = [
        driver_config("modbus-tcp", true, params(r#"address = "a:502""#)),
        driver_config("modbus-tcp", true, params(r#"address = "b:502""#)),
    ];
    let degraded = IoDriverHealth::Degraded {
        error: SmolStr::new("first"),
    };
    let faulted = IoDriverHealth::Faulted {
        error: SmolStr::new("second"),
    };
    let statuses = [
        driver_status("mqtt", IoDriverHealth::Ok),
        driver_status("modbus-tcp", degraded),
        driver_status("modbus_tcp", faulted),
    ];
    assert_eq!(healths(&saved, &statuses), ["degraded", "error"]);
}

/// Specification 11, fleet topology: a running driver proves a saved device only while it runs with
/// the saved settings. Catches the green of a device whose address was changed to a dead one while
/// the program runs, and a device that takes the health of another because it now stands at that
/// one's place in the file.
#[test]
fn a_changed_moved_or_removed_device_never_takes_the_health_of_another() {
    let pump = driver_config(
        "modbus-tcp",
        true,
        params(r#"address = "192.168.1.10:502""#),
    );
    let fan = driver_config(
        "modbus-tcp",
        true,
        params(r#"address = "192.168.1.11:502""#),
    );
    let dead = driver_config(
        "modbus-tcp",
        true,
        params(r#"address = "192.168.1.99:502""#),
    );
    let runs = [
        running(&pump, IoDriverHealth::Ok),
        running(
            &fan,
            IoDriverHealth::Faulted {
                error: SmolStr::new("no answer"),
            },
        ),
    ];
    let both = [pump.clone(), fan.clone()];
    assert_eq!(healths(&both, &runs), ["connected", "error"]);
    assert!(!runs_an_unsaved_driver(&runs, &both));

    let changed = [dead, fan.clone()];
    assert_eq!(healths(&changed, &runs), ["configured_policy", "error"]);
    assert!(runs_an_unsaved_driver(&runs, &changed));

    let removed = [fan.clone()];
    assert_eq!(healths(&removed, &runs), ["error"]);
    assert!(runs_an_unsaved_driver(&runs, &removed));

    let turned_off = [
        IoDriverConfig {
            enabled: false,
            ..pump.clone()
        },
        fan.clone(),
    ];
    assert_eq!(healths(&turned_off, &runs), ["disabled", "error"]);
    assert!(runs_an_unsaved_driver(&runs, &turned_off));

    // A device that was added since the start is not used yet, and the others keep theirs.
    let added = [pump.clone(), pump, fan];
    assert_eq!(
        healths(&added, &runs),
        ["connected", "configured_policy", "error"]
    );
    assert!(!runs_an_unsaved_driver(&runs, &added));
}

/// Specification 11, fleet topology: a device that the file turned off says while its program still runs it,
/// with exactly its settings. Catches a pump that seems to be off while its outputs are still switched, and
/// one that was off already at the start and waits for a restart that changes nothing for it.
#[test]
fn a_device_that_was_turned_off_says_whether_its_program_still_runs_it() {
    let at = |address: &str, enabled: bool| {
        driver_config(
            "modbus-tcp",
            enabled,
            params(&format!("address = \"{address}:502\"")),
        )
    };
    let (pump, fan) = (at("192.168.1.10", true), at("192.168.1.11", true));
    let runs = [
        running(&pump, IoDriverHealth::Ok),
        running(&fan, IoDriverHealth::Ok),
    ];
    let in_use = |saved: &[IoDriverConfig]| -> Vec<bool> {
        let endpoints = io_endpoints("line", &runs, saved, None, 0);
        let live = endpoints.into_iter().map(|endpoint| endpoint.live);
        live.map(|live| live == Some(json!({ "in_use": true })))
            .collect()
    };
    // The pump is turned off, and so is a mixer that the program has never run.
    let files = [
        at("192.168.1.10", false),
        fan.clone(),
        at("192.168.1.12", false),
    ];
    assert_eq!(in_use(&files), [true, false, false]);
    // Two entries of one device: the one that is on has the running driver, so the other one has none.
    let twice = [at("192.168.1.10", false), pump, fan];
    assert_eq!(in_use(&twice), [false, false, false]);
}

/// The order of the settings in the file does not matter to what runs. Catches a restart asked for
/// after a mere edit of the layout.
#[test]
fn the_order_of_the_settings_does_not_make_a_changed_device() {
    let one = driver_config(
        "modbus-tcp",
        true,
        params("address = \"a:502\"\nunit_id = 1"),
    );
    let other = driver_config(
        "modbus-tcp",
        true,
        params("unit_id = 1\naddress = \"a:502\""),
    );
    assert_eq!(one.settings_number(), other.settings_number());
}

/// Specification 11, fleet topology, and specification 42 §4 item 6: a driver whose link the program
/// switched off is neither read nor written, whatever it said before, so it shows no values either. Catches
/// a pump that reads as connected while its `Comm.Link` has `Enable` FALSE, and one whose old failure stands
/// there as a fault of now.
#[test]
fn a_driver_that_the_program_switched_off_is_neither_connected_nor_faulted() {
    let faulted = IoDriverHealth::Faulted {
        error: SmolStr::new("refused"),
    };
    for before in [IoDriverHealth::Ok, faulted] {
        let mut status = driver_status("modbus-tcp", before);
        status.switched_off = true;
        assert_eq!(driver_health(&status).0, "switched_off");
        let config = driver_config("modbus-tcp", true, params("address = \"192.0.2.7:502\""));
        let endpoint = endpoint_from_driver_config(
            "runtime",
            std::slice::from_ref(&config),
            0,
            Some(&status),
            Some(&IoSnapshot::default()),
            123,
            LIVE_CONFIGURED_DRIVER_DETAILS,
        );
        assert_eq!(endpoint.health, "switched_off");
        assert!(endpoint.live.is_none(), "nothing is exchanged");
    }
}

/// Specification 11, fleet topology: a driver that has nothing to read or write has not asked its
/// device, so its ok health proves nothing. Catches the green of a new project's Modbus device with
/// a wrong address, whose program has no inputs or outputs yet.
#[test]
fn a_driver_without_anything_to_exchange_is_idle_and_not_connected() {
    let mut status = driver_status("modbus-tcp", IoDriverHealth::Ok);
    status.idle = true;
    assert_eq!(driver_health(&status).0, "idle");
    let lost = IoDriverStatus {
        health: IoDriverHealth::Faulted {
            error: SmolStr::new("refused"),
        },
        ..status.clone()
    };
    assert_eq!(driver_health(&lost).0, "error", "a failure still says so");

    // The program's inputs and outputs are no sign of a device that did not fill them: the panel
    // would show it as seen a moment ago.
    let config = driver_config("modbus-tcp", true, params("address = \"192.0.2.7:502\""));
    let seen = |status: &IoDriverStatus| {
        endpoint_from_driver_config(
            "runtime",
            std::slice::from_ref(&config),
            0,
            Some(status),
            Some(&IoSnapshot::default()),
            123,
            LIVE_CONFIGURED_DRIVER_DETAILS,
        )
        .live
        .is_some()
    };
    let works = driver_status("modbus-tcp", IoDriverHealth::Ok);
    assert_eq!([&works, &status, &lost].map(seen), [true, false, false]);
}

#[test]
fn fleet_io_contract_enabled_config_without_health_is_configured_policy() {
    let config = driver_config("mqtt", true, params(r#"broker = "broker:1883""#));
    let endpoint = endpoint_from_driver_config(
        "runtime",
        std::slice::from_ref(&config),
        0,
        None,
        None,
        0,
        LIVE_CONFIGURED_DRIVER_DETAILS,
    );
    assert_eq!(endpoint.health, "configured_policy");
    assert!(endpoint.detail.contains("no live driver health"));
    assert!(endpoint.owned);
    assert!(endpoint.live.is_none());
}

#[test]
fn fleet_io_contract_disabled_config_is_not_live_or_testable() {
    let config = driver_config("mqtt", false, params(r#"broker = "broker:1883""#));
    let endpoint = endpoint_from_driver_config(
        "runtime",
        std::slice::from_ref(&config),
        0,
        Some(&driver_status("mqtt", IoDriverHealth::Ok)),
        Some(&IoSnapshot::default()),
        123,
        LIVE_CONFIGURED_DRIVER_DETAILS,
    );
    assert_eq!(endpoint.health, "disabled");
    assert!(!endpoint.supports_test);
    assert!(endpoint.live.is_none());
}

#[test]
fn fleet_io_contract_enabled_modbus_alias_is_testable() {
    for name in ["modbus-tcp", "modbus_tcp", "MODBUS-TCP"] {
        let config = driver_config(name, true, params(r#"address = "plc:502""#));
        let endpoint = endpoint_from_driver_config(
            "runtime",
            std::slice::from_ref(&config),
            0,
            None,
            None,
            0,
            LIVE_CONFIGURED_DRIVER_DETAILS,
        );
        assert!(endpoint.supports_test, "{name}");
    }
}

#[test]
fn fleet_io_contract_enabled_mqtt_alias_is_testable() {
    for name in ["mqtt", "MQTT"] {
        let config = driver_config(name, true, params(r#"broker = "broker:1883""#));
        let endpoint = endpoint_from_driver_config(
            "runtime",
            std::slice::from_ref(&config),
            0,
            None,
            None,
            0,
            LIVE_CONFIGURED_DRIVER_DETAILS,
        );
        assert!(endpoint.supports_test, "{name}");
    }
}

#[test]
fn fleet_io_contract_non_testable_driver_does_not_advertise_test() {
    let config = driver_config("ethercat", true, params(""));
    let endpoint = endpoint_from_driver_config(
        "runtime",
        std::slice::from_ref(&config),
        0,
        None,
        None,
        0,
        LIVE_CONFIGURED_DRIVER_DETAILS,
    );
    assert!(!endpoint.supports_test);
}

#[test]
fn fleet_io_contract_configured_endpoint_uses_stable_config_index() {
    let config = driver_config("mqtt", true, params(""));
    let endpoint = endpoint_from_driver_config(
        "runtime",
        &vec![config; 4],
        3,
        None,
        None,
        0,
        LIVE_CONFIGURED_DRIVER_DETAILS,
    );
    assert_eq!(endpoint.id, "endpoint:runtime:mqtt:3");
    assert_eq!(endpoint.protocol, "mqtt");
    assert_eq!(endpoint.role.as_deref(), Some("client"));
}

#[test]
fn fleet_io_contract_configured_endpoint_redacts_params_before_serialization() {
    let config = driver_config(
        "mqtt",
        true,
        params(
            r#"
broker = "broker:1883"
password = "do-not-serialize"
"#,
        ),
    );
    let endpoint = endpoint_from_driver_config(
        "runtime",
        std::slice::from_ref(&config),
        0,
        None,
        None,
        0,
        LIVE_CONFIGURED_DRIVER_DETAILS,
    );
    let payload = endpoint_json(&endpoint).to_string();
    assert!(!payload.contains("do-not-serialize"), "{payload}");
    assert!(payload.contains("<redacted>"), "{payload}");
}

#[test]
fn fleet_io_contract_health_only_endpoint_uses_canonical_protocol_and_role() {
    let endpoint = endpoint_from_driver_health(
        "runtime",
        0,
        &driver_status("MODBUS-TCP", IoDriverHealth::Ok),
        None,
        0,
    );
    assert_eq!(endpoint.protocol, "modbus_tcp");
    assert_eq!(endpoint.role.as_deref(), Some("client"));
    assert_eq!(endpoint.health, "connected");
}

#[test]
fn fleet_io_contract_health_only_protocol_alias_advertises_test() {
    for name in ["modbus-tcp", "modbus_tcp", "MODBUS-TCP", "mqtt", "MQTT"] {
        let endpoint = endpoint_from_driver_health(
            "runtime",
            0,
            &driver_status(name, IoDriverHealth::Ok),
            None,
            0,
        );
        assert!(endpoint.supports_test, "{name}");
    }
}

#[test]
fn fleet_io_contract_disabled_config_does_not_consume_live_health_ordinal() {
    let configs = [
        driver_config("modbus-tcp", false, params("")),
        driver_config("mqtt", true, params("")),
    ];
    let health = [driver_status("mqtt", IoDriverHealth::Ok)];
    let endpoints = io_endpoints("runtime", &health, &configs, None, 0);
    assert_eq!(endpoints.len(), 2);
    assert_eq!(endpoints[0].health, "disabled");
    assert_eq!(endpoints[1].health, "connected");
}

#[test]
fn fleet_io_contract_configured_endpoint_order_is_preserved() {
    let configs = [
        driver_config("mqtt", true, params("")),
        driver_config("modbus-tcp", true, params("")),
        driver_config("gpio", false, params("")),
    ];
    let endpoints = io_endpoints("runtime", &[], &configs, None, 0);
    assert_eq!(
        endpoints
            .iter()
            .map(|endpoint| endpoint.protocol.as_str())
            .collect::<Vec<_>>(),
        ["mqtt", "modbus_tcp", "gpio"]
    );
    assert_eq!(endpoints[0].id, "endpoint:runtime:mqtt");
    assert_eq!(endpoints[1].id, "endpoint:runtime:modbus_tcp:1");
    assert_eq!(endpoints[2].id, "endpoint:runtime:gpio:2");
}

#[test]
fn fleet_io_contract_health_only_order_is_preserved_without_config() {
    let health = [
        driver_status("mqtt", IoDriverHealth::Ok),
        driver_status("modbus-tcp", IoDriverHealth::Ok),
    ];
    let endpoints = io_endpoints("runtime", &health, &[], None, 0);
    assert_eq!(
        endpoints
            .iter()
            .map(|endpoint| endpoint.protocol.as_str())
            .collect::<Vec<_>>(),
        ["mqtt", "modbus_tcp"]
    );
}

/// The places of a driver that exchanges the raw image, and those of a Modbus device with one word at %IW2.
fn places(driver: &str) -> DevicePlaces {
    let word = "address = '192.168.1.50:502'\noutput_points = []\ninput_points = [{ function = 'read_holding_registers', \
        address = 0, data_type = 'u16', image_offset = 2 }]";
    let settings = if driver == "modbus-tcp" { word } else { "" };
    DevicePlaces::of(driver, &params(settings))
}

#[test]
fn fleet_io_contract_snapshot_without_timestamp_has_no_live_evidence() {
    let snapshot = IoSnapshot::default();
    assert_eq!(
        io_snapshot_live(Some(&snapshot), 0, &places("simulated")),
        None
    );
}

#[test]
fn fleet_io_contract_timestamp_without_snapshot_has_no_live_evidence() {
    assert_eq!(io_snapshot_live(None, 42, &places("simulated")), None);
}

/// Specification 11 §6.8.1a: a driver reports the inputs and outputs that it exchanges itself, with the time at which
/// they were taken, and no marker. Catches a Modbus device that reports the input of the bus beside it.
#[test]
fn fleet_io_contract_snapshot_live_reports_the_values_of_its_own_driver() {
    let snapshot = IoSnapshot {
        safe_state: false,
        scan: Some(7),
        forced: Vec::new(),
        inputs: vec![
            snapshot_entry(
                Some("Input0"),
                "%IX0.0",
                crate::io::IoSnapshotValue::Value(crate::value::Value::Bool(true)),
            ),
            snapshot_entry(
                Some("Level"),
                "%IW2",
                crate::io::IoSnapshotValue::Value(crate::value::Value::UInt(1650)),
            ),
        ],
        outputs: vec![snapshot_entry(
            Some("Output0"),
            "%QW2",
            crate::io::IoSnapshotValue::Unresolved,
        )],
        memory: vec![snapshot_entry(
            None,
            "%MD4",
            crate::io::IoSnapshotValue::Error("unavailable".to_string()),
        )],
    };
    let level = json!({
        "direction": "input", "name": "Level", "address": "%IW2", "value": "1650",
    });
    let all = json!([
        { "direction": "input", "name": "Input0", "address": "%IX0.0", "value": "TRUE" },
        level,
        { "direction": "output", "name": "Output0", "address": "%QW2", "value": "unresolved" },
    ]);
    assert_eq!(
        io_snapshot_live(Some(&snapshot), 123, &places("simulated")),
        Some(json!({
            "value": { "inputs": 2, "outputs": 1, "sample": all },
            "last_seen_ms": 123,
        }))
    );
    assert_eq!(
        io_snapshot_live(Some(&snapshot), 123, &places("modbus-tcp")),
        Some(json!({
            "value": { "inputs": 1, "outputs": 0, "sample": [level] },
            "last_seen_ms": 123,
        }))
    );
}

#[test]
fn fleet_io_contract_snapshot_sample_is_capped_at_64_with_the_inputs_first() {
    let entries = |area: &str| -> Vec<_> {
        let entry = |index| {
            snapshot_entry(
                Some(format!("{area}{index}").as_str()),
                format!("%{area}B{index}").as_str(),
                crate::io::IoSnapshotValue::Unresolved,
            )
        };
        (0..40).map(entry).collect()
    };
    let sample = io_snapshot_sample(&entries("I"), &entries("Q"));
    assert_eq!(sample.len(), 64);
    assert!(sample[..40].iter().all(|item| item["direction"] == "input"));
    assert!(sample[40..]
        .iter()
        .all(|item| item["direction"] == "output"));
    assert_eq!(sample[63]["name"], "Q23");
}

/// The fleet reply names each sampled address as the parser reads it (specification 10 §9.2): an
/// unresolved wildcard as `%I*` and a hierarchical address with its whole location path. Catches the
/// sized wildcard `%IX*`, which the parser refuses, and the flat text `%QW3` for `%QW3.4.5`.
#[test]
fn fleet_io_contract_names_each_address_as_the_parser_reads_it() {
    let entry =
        |name, address| snapshot_entry(name, address, crate::io::IoSnapshotValue::Unresolved);
    let sample = io_snapshot_sample(&[entry(None, "%I*")], &[entry(Some("Q"), "%QW3.4.5")]);
    assert_eq!(sample[0]["address"], "%I*");
    assert_eq!(sample[1]["address"], "%QW3.4.5");
}

#[test]
fn fleet_io_contract_format_value_distinguishes_value_error_and_unresolved() {
    let value = snapshot_entry(
        None,
        "%IB0",
        crate::io::IoSnapshotValue::Value(crate::value::Value::USInt(7)),
    );
    let error = snapshot_entry(
        None,
        "%IB0",
        crate::io::IoSnapshotValue::Error("bad read".to_string()),
    );
    let unresolved = snapshot_entry(None, "%IB0", crate::io::IoSnapshotValue::Unresolved);
    assert_eq!(format_io_value(&value), json!("7"));
    assert_eq!(format_io_value(&error), json!({"error": "bad read"}));
    assert_eq!(format_io_value(&unresolved), json!("unresolved"));
}

/// Specification 11 (fleet endpoint parameters) and specification 32 §3: a login that stands in the
/// broker's address, which the driver refuses, is told to nobody. Catches a password on a card.
#[test]
fn a_login_in_an_address_is_shown_nowhere() {
    for (written, shown) in [
        ("mqtt://operator:EXAMPLE@broker:1883", "mqtt://broker:1883"),
        ("operator:EX@MPLE@broker:1883", "broker:1883"),
        ("mqtts://broker.example:8883", "mqtts://broker.example:8883"),
        ("10.0.0.7:1883", "10.0.0.7:1883"),
    ] {
        let value = params(&format!("broker = {written:?}"));
        assert_eq!(driver_endpoint_address(&value).as_deref(), Some(shown));
        assert_eq!(
            driver_display_name("mqtt", 0, &value),
            format!("MQTT broker {shown}")
        );
        assert_eq!(redacted_toml_params(&value)["broker"], shown);
    }
}
