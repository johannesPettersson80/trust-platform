//! The catalog's protocols: their identities, homes, actions and defaults.

use super::*;

#[test]
fn native_schema_protocols_match_io_driver_contract_names() {
    let protocols = io_protocol_schemas(&[]);

    for protocol in protocols {
        assert_eq!(
            protocol_to_driver(protocol.id),
            Some(protocol.driver),
            "{} must map to its IoDriverConfig name",
            protocol.id
        );
        assert_eq!(protocol.category, "field_device");
        assert_eq!(protocol.config_home, "io.toml");
        assert_eq!(protocol.apply_mode, "file");
        assert!(protocol.supports_multi_instance);
        let mut expected_actions = vec!["add", "edit", "upsert", "remove", "disable"];
        if matches!(protocol.id, "modbus_tcp" | "mqtt" | "ethercat" | "gpio") {
            expected_actions.push("discover");
        }
        if protocol.id == "ethercat" {
            expected_actions.push("browse_symbols");
        }
        if matches!(
            protocol.id,
            "modbus_tcp" | "mqtt" | "simulated" | "loopback"
        ) {
            expected_actions.push("test");
        }
        assert_eq!(protocol.actions, expected_actions);
    }
}

fn field_by_id<'a>(protocol: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    protocol
        .get("fields")
        .and_then(serde_json::Value::as_array)
        .and_then(|fields| {
            fields
                .iter()
                .find(|field| field.get("id").and_then(serde_json::Value::as_str) == Some(id))
        })
        .unwrap_or_else(|| panic!("missing field {id}"))
}

/// The protocols of the static catalog.
fn catalog() -> Vec<serde_json::Value> {
    static_comm_schema_value(None)
        .expect("schema")
        .get("protocols")
        .and_then(serde_json::Value::as_array)
        .expect("protocols")
        .clone()
}

fn by_id<'a>(protocols: &'a [serde_json::Value], id: &str) -> &'a serde_json::Value {
    protocols
        .iter()
        .find(|protocol| text(protocol, "id") == Some(id))
        .unwrap_or_else(|| panic!("missing protocol {id}"))
}

fn text<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(serde_json::Value::as_str)
}

fn holds(protocol: &serde_json::Value, key: &str, word: &str) -> bool {
    protocol
        .get(key)
        .and_then(serde_json::Value::as_array)
        .unwrap_or_else(|| panic!("{key} of {protocol}"))
        .iter()
        .any(|value| value.as_str() == Some(word))
}

#[test]
fn schema_v4_exposes_categories_config_homes_and_ads_protocols_without_profiles() {
    let value = static_comm_schema_value(None).expect("schema");
    assert_eq!(
        value
            .pointer("/schema_version")
            .and_then(serde_json::Value::as_u64),
        Some(4)
    );
    assert!(value.get("family").is_none());
    let protocols = catalog();
    assert!(
        protocols
            .iter()
            .all(|protocol| protocol.get("profiles").is_none()),
        "comm.schema must not expose rejected device archetype profiles: {protocols:?}"
    );
    assert!(
        protocols
            .iter()
            .all(|protocol| text(protocol, "availability") == Some("default")),
        "normal comm.schema protocols must be default-built unless explicitly marked optional_build: {protocols:?}"
    );
    for (id, title, category, config_home) in [
        ("modbus_tcp", None, "field_device", "io.toml"),
        (
            "opcua",
            Some("OPC UA server"),
            "supervisory_service",
            "runtime.toml",
        ),
        (
            "opcua_client",
            Some("OPC UA server"),
            "peer_link",
            "opcua_client.toml",
        ),
        ("ads", None, "peer_link", "ads.toml"),
        ("ads_server", None, "supervisory_service", "runtime.toml"),
    ] {
        let protocol = by_id(&protocols, id);
        assert_eq!(text(protocol, "category"), Some(category), "{id}");
        assert_eq!(text(protocol, "config_home"), Some(config_home), "{id}");
        if let Some(title) = title {
            assert_eq!(text(protocol, "title"), Some(title), "{id}");
        }
    }
    for id in ["modbus_tcp", "opcua", "opcua_client"] {
        assert_eq!(
            text(by_id(&protocols, id), "apply_mode"),
            Some("file"),
            "{id}"
        );
    }
    for category in ["field_device", "supervisory_service"] {
        assert!(holds(by_id(&protocols, "mqtt"), "categories", category));
    }
    assert_eq!(
        by_id(&protocols, "opcua_client")
            .get("supports_test")
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );
}

#[test]
fn schema_names_the_actions_that_each_protocol_has() {
    let protocols = catalog();
    for (id, actions) in [
        ("opcua", &["browse_symbols"][..]),
        ("opcua_client", &["discover", "browse_symbols", "test"]),
        ("ethercat", &["discover", "browse_symbols"]),
        ("gpio", &["discover"]),
        (
            "ads",
            &["discover", "browse_symbols", "doctor", "route_script"],
        ),
        ("ads_server", &["browse_symbols"]),
    ] {
        for action in actions {
            assert!(
                holds(by_id(&protocols, id), "actions", action),
                "missing {id} action {action}"
            );
        }
    }
    assert!(
        !holds(by_id(&protocols, "opcua"), "actions", "discover"),
        "OPC UA server must not advertise client-side discovery"
    );
}

#[test]
fn schema_fields_are_called_by_what_they_set() {
    let protocols = catalog();
    for (id, field, label) in [
        // The patterns match globals and program variables, so the field is no list of globals.
        ("opcua", "expose", "Variables"),
        ("ads_server", "expose", "Variables"),
        ("modbus_tcp", "on_error", "When it fails"),
        ("ads", "worker_tick_interval_ms", "Works every (ms)"),
        ("runtime_cloud", "wan_allow_write", "Allowed WAN writes"),
        ("openot", "path", "File for the collector"),
        ("openot", "capacity", "Size of the file (bytes)"),
        (
            "realtime_t0",
            "require_preempt_rt_kernel",
            "Needs a real-time kernel",
        ),
    ] {
        let field = field_by_id(by_id(&protocols, id), field);
        assert_eq!(text(field, "label"), Some(label), "{id}");
    }
    assert_eq!(
        text(field_by_id(by_id(&protocols, "opcua"), "expose"), "help"),
        Some(
            "Names such as TankLevel or Main.Speed, or a pattern such as Main.*. With none, \
             every variable can be read."
        )
    );
    let interval = field_by_id(by_id(&protocols, "ads"), "worker_tick_interval_ms");
    let help = text(interval, "help").expect("ads update interval help");
    assert!(help.contains("reads, writes and reconnects"));
    assert!(!help.contains("worker tick"));
    let gpio = by_id(&protocols, "gpio");
    for (field, backend) in [("chip", "libgpiod"), ("sysfs_base", "sysfs")] {
        let field = field_by_id(gpio, field);
        assert_eq!(
            field.pointer("/visible_when/field"),
            Some(&"backend".into())
        );
        assert_eq!(field.pointer("/visible_when/equals"), Some(&backend.into()));
    }
}

#[test]
fn schema_defaults_cover_runtime_io_contract_fields() {
    let protocols = io_protocol_schemas(&[]);

    assert_fields(
        &protocols,
        "modbus_tcp",
        &[
            ("address", json!("127.0.0.1:502")),
            ("unit_id", json!(1)),
            ("input_start", json!(0)),
            ("output_start", json!(0)),
            ("timeout_ms", json!(500)),
            ("on_error", json!("fault")),
        ],
    );
    assert_fields(
        &protocols,
        "mqtt",
        &[
            ("broker", json!("127.0.0.1:1883")),
            ("client_id", json!("")),
            ("topic_in", json!("trust/io/in")),
            ("topic_out", json!("trust/io/out")),
            ("password", serde_json::Value::Null),
            ("tls", json!(false)),
            ("allow_insecure_remote", json!(false)),
            ("reconnect_ms", json!(500)),
            ("keep_alive_s", json!(5)),
            ("on_error", json!("fault")),
            ("tls_alpn", json!([])),
        ],
    );
    for protocol in ["simulated", "loopback"] {
        assert_fields(
            &protocols,
            protocol,
            &[
                ("input_count", json!(8)),
                ("output_count", json!(8)),
                ("scan_period_ms", json!(10)),
            ],
        );
    }
}

fn assert_fields(
    protocols: &[CommProtocolSchema],
    protocol_id: &str,
    expected: &[(&str, serde_json::Value)],
) {
    let protocol = protocols
        .iter()
        .find(|protocol| protocol.id == protocol_id)
        .unwrap_or_else(|| panic!("missing protocol {protocol_id}"));
    for (field_id, default) in expected {
        let field = protocol
            .fields
            .iter()
            .find(|field| field.id == *field_id)
            .unwrap_or_else(|| panic!("missing {protocol_id}.{field_id}"));
        assert_eq!(
            &field.default, default,
            "default drift for {protocol_id}.{field_id}"
        );
    }
}
