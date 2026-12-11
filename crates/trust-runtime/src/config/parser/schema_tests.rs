//! The schemas of `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` and
//! `opcua_client.toml` describe every setting that the files accept, for the language server's
//! hover (specification 14 §6.6.12; specification 25 §12.2).

use serde_json::Value;

use trust_runtime_services::io_drivers;

use super::{io_driver_settings_schema, io_toml_schema, runtime_toml_schema};
use crate::ads::ads_toml_schema;
use crate::opcua::opcua_client_toml_schema;
use crate::simulation::simulation_toml_schema;

/// Each property of the schema's root and of each of its definitions, named `table.property`,
/// with its description.
fn properties(schema: &Value) -> Vec<(String, Option<String>)> {
    let mut tables = vec![("root".to_owned(), schema)];
    if let Some(definitions) = schema.get("$defs").and_then(Value::as_object) {
        tables.extend(
            definitions
                .iter()
                .map(|(name, table)| (name.clone(), table)),
        );
    }
    let mut found = Vec::new();
    for (table, schema) in tables {
        let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
            continue;
        };
        for (name, property) in properties {
            let description = property.get("description").and_then(Value::as_str);
            found.push((format!("{table}.{name}"), description.map(str::to_owned)));
        }
    }
    found
}

/// The file's three tables are in the schema, and every setting, in every section down to the
/// runtime HMI's users, has a description. Wrong behaviour caught: a setting added without a
/// description, which would then have no hover text.
#[test]
fn every_setting_has_a_description() {
    let schema = runtime_toml_schema();
    let root: Vec<&str> = schema["properties"]
        .as_object()
        .expect("the file's tables")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(root, ["bundle", "resource", "runtime"]);
    let properties = properties(&schema);
    assert!(
        properties
            .iter()
            .any(|(name, _)| name == "UserSection.role"),
        "the runtime HMI's users: {properties:?}"
    );
    let undescribed: Vec<&str> = properties
        .iter()
        .filter(|(_, description)| {
            description
                .as_deref()
                .is_none_or(|text| text.trim().is_empty())
        })
        .map(|(name, _)| name.as_str())
        .collect();
    assert!(
        undescribed.is_empty(),
        "settings without a description: {undescribed:?}"
    );
}

/// The descriptions are written for the user of the file: none points into truST's own
/// specifications or checklists, which the user does not have. Wrong behaviour caught: an internal
/// reference shown in the editor's hover.
#[test]
fn no_description_points_into_trusts_own_documents() {
    for (name, description) in properties(&runtime_toml_schema()) {
        let text = description.unwrap_or_default().to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!text.contains(internal), "{name} names {internal}: {text}");
        }
    }
}

/// The schema of the section at `path` from the file's root, through each definition and the
/// branch of an optional section that holds the section.
fn section<'s>(root: &'s Value, path: &[&str]) -> &'s Value {
    path.iter().fold(root, |schema, name| {
        resolve(root, &schema["properties"][name])
    })
}

fn resolve<'s>(root: &'s Value, schema: &'s Value) -> &'s Value {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        return resolve(
            root,
            &root["$defs"][reference.trim_start_matches("#/$defs/")],
        );
    }
    let held = schema
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|branches| branches.iter().find(|branch| branch["type"] != "null"));
    match held {
        Some(section) => resolve(root, section),
        None => schema,
    }
}

/// The settings that each persistence backend's table must give, as the `runtime.toml` reference
/// lists them under "Backend tables", are required in the schema, so the hover says so. Wrong
/// behaviour caught: a setting that the runtime refuses to do without, read into an optional field
/// to word its own message, shown as optional.
#[test]
fn each_backends_table_requires_the_keys_that_the_reference_lists() {
    let schema = runtime_toml_schema();
    let remote_sql = ["ca_cert_path", "connection_url_env", "schema", "tls"];
    let backends: [(&str, &[&str]); 6] = [
        ("sqlite", &["path"]),
        ("postgresql", &remote_sql),
        ("timescaledb", &remote_sql),
        (
            "mysql",
            &["ca_cert_path", "connection_url_env", "database", "tls"],
        ),
        ("sqlserver", &remote_sql),
        (
            "influxdb3",
            &[
                "ca_cert_path",
                "database",
                "host_env",
                "max_bytes",
                "spool_path",
                "token_env",
            ],
        ),
    ];
    for (backend, keys) in backends {
        let table = section(&schema, &["runtime", "openot", "persistence", backend]);
        let mut required: Vec<&str> = table["required"]
            .as_array()
            .map(|names| names.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        required.sort_unstable();
        assert_eq!(required, keys, "runtime.openot.persistence.{backend}");
    }
}

/// The keys of the table that `schema` describes, sorted, and those of them that it requires.
fn keys_and_required(schema: &Value) -> (Vec<&str>, Vec<&str>) {
    let mut keys: Vec<&str> = schema["properties"]
        .as_object()
        .map(|properties| properties.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    required.sort_unstable();
    (keys, required)
}

/// `io.toml`'s schema holds the file's one table and the keys that the reference lists for it, for
/// an entry of `[[io.drivers]]` and for an entry of `[[io.safe_state]]`, with `driver`, the other
/// key that the runtime reads an entry's `name` by; each of `[io]`'s forms is optional, so `[io]`
/// requires none of its keys. Wrong behaviour caught: a key that the runtime reads, such as an
/// entry's `driver`, unknown to the hover, or a safe-state entry's `value` shown as optional.
#[test]
fn io_toml_holds_the_keys_that_the_reference_lists() {
    let schema = io_toml_schema();
    let (root, root_required) = keys_and_required(&schema);
    assert_eq!((root, root_required), (vec!["io"], vec!["io"]));
    assert_eq!(
        keys_and_required(section(&schema, &["io"])),
        (vec!["driver", "drivers", "params", "safe_state"], vec![])
    );
    assert_eq!(
        keys_and_required(entry(&schema, "drivers")),
        (vec!["driver", "enabled", "name", "params"], vec!["name"])
    );
    assert_eq!(
        keys_and_required(entry(&schema, "safe_state")),
        (vec!["address", "value"], vec!["address", "value"])
    );
}

/// The schema of an entry of the list `[io] <list>`.
fn entry<'s>(schema: &'s Value, list: &str) -> &'s Value {
    resolve(schema, &section(schema, &["io", list])["items"])
}

/// Every setting of `io.toml` has a description, and none points into truST's own documents.
/// Wrong behaviour caught: an `io.toml` setting without hover text, or one that names a
/// specification that the user does not have.
#[test]
fn every_io_toml_setting_has_a_description_for_the_user() {
    let properties = properties(&io_toml_schema());
    assert!(
        properties.len() >= 11,
        "the file's settings: {properties:?}"
    );
    for (name, description) in properties {
        let text = description.unwrap_or_default();
        assert!(!text.trim().is_empty(), "{name} has no description");
        let lower = text.to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!lower.contains(internal), "{name} names {internal}: {text}");
        }
    }
}

/// A driver's settings are found by each of its names, read as the runtime reads a driver's name:
/// `modbus-tcp`, its other name `modbus_tcp`, and ` MODBUS-TCP ` with spaces and capitals give the
/// Modbus/TCP driver's settings, which describe its `unit_id`; `mqtt`, its other name `mqtt-tcp`,
/// and ` Mqtt ` give the MQTT driver's, which describe its `broker` and not `unit_id`; `gpio` and
/// ` GPIO ` give the gpio driver's, which describe its `backend`; `ethercat`, its other names
/// `ecat` and `ether-cat`, and ` EtherCAT ` give the EtherCAT driver's, which describe its
/// `adapter` and not `backend`; `analog`, `pwm`, `counter` and `can`, also with spaces and
/// capitals, give each of these drivers' own; `loopback`, which takes no settings, `none` and a
/// name of no driver give none. Wrong behaviour caught: an entry named `modbus_tcp`, `mqtt-tcp`
/// or `ecat` whose settings have no hover, or one driver's settings described as those of
/// another.
#[test]
fn a_drivers_settings_are_found_by_each_of_its_names() {
    let modbus = io_driver_settings_schema("modbus-tcp").expect("the Modbus/TCP driver's settings");
    assert!(modbus["properties"]["unit_id"]["description"].is_string());
    assert_eq!(
        io_driver_settings_schema("modbus_tcp"),
        Some(modbus.clone())
    );
    assert_eq!(io_driver_settings_schema(" MODBUS-TCP "), Some(modbus));
    let mqtt = io_driver_settings_schema("mqtt").expect("the MQTT driver's settings");
    assert!(mqtt["properties"]["broker"]["description"].is_string());
    assert!(mqtt["properties"]["unit_id"].is_null());
    assert_eq!(io_driver_settings_schema("mqtt-tcp"), Some(mqtt.clone()));
    assert_eq!(io_driver_settings_schema(" Mqtt "), Some(mqtt));
    let gpio = io_driver_settings_schema("gpio").expect("the gpio driver's settings");
    assert!(gpio["properties"]["backend"]["description"].is_string());
    assert_eq!(io_driver_settings_schema(" GPIO "), Some(gpio));
    let ethercat = io_driver_settings_schema("ethercat").expect("the EtherCAT driver's settings");
    assert!(ethercat["properties"]["adapter"]["description"].is_string());
    assert!(ethercat["properties"]["backend"].is_null());
    for name in ["ecat", "ether-cat", " EtherCAT "] {
        assert_eq!(
            io_driver_settings_schema(name),
            Some(ethercat.clone()),
            "{name}"
        );
    }
    for (name, written, settings) in [
        ("analog", " ANALOG ", io_drivers::analog::settings_schema()),
        ("pwm", " Pwm ", io_drivers::pwm::settings_schema()),
        (
            "counter",
            " COUNTER ",
            io_drivers::counter::settings_schema(),
        ),
        ("can", " CAN ", io_drivers::can::settings_schema()),
    ] {
        assert_eq!(
            io_driver_settings_schema(name),
            Some(settings.clone()),
            "{name}"
        );
        assert_eq!(
            io_driver_settings_schema(written),
            Some(settings),
            "{written}"
        );
    }
    assert_eq!(io_driver_settings_schema("loopback"), None);
    assert_eq!(io_driver_settings_schema("none"), None);
    assert_eq!(io_driver_settings_schema("modbus"), None);
}

/// The schema of an entry of the list at `path` from the file's root.
fn list_entry<'s>(schema: &'s Value, path: &[&str]) -> &'s Value {
    resolve(schema, &section(schema, path)["items"])
}

/// `simulation.toml`'s schema holds the file's tables and the keys that the reference lists for
/// each, and requires only what the runtime refuses to read the file without: a coupling's
/// `source` and `target`, a disturbance's `at_ms`, and a joint's `id`, `kind`, `enable_source` and
/// `feedback_target`. Every table may be left out, and a disturbance without `kind` is a `set`
/// (specification 11 §6.9.4.1). Wrong behaviour caught: a key that the runtime reads unknown to the
/// hover, or a key that the runtime gives a default shown as required.
#[test]
fn simulation_toml_holds_the_keys_that_the_reference_lists() {
    let schema = simulation_toml_schema();
    assert_eq!(
        keys_and_required(&schema),
        (
            vec![
                "couplings",
                "disturbances",
                "physics",
                "plant_events",
                "plants",
                "simulation"
            ],
            vec![]
        )
    );
    assert_eq!(
        keys_and_required(section(&schema, &["simulation"])),
        (
            vec![
                "enabled",
                "max_plant_substeps_per_cycle",
                "plant_step_ms",
                "plant_trace_capacity",
                "seed",
                "time_scale"
            ],
            vec![]
        )
    );
    assert_eq!(
        keys_and_required(list_entry(&schema, &["couplings"])),
        (
            vec![
                "delay_ms",
                "on_false",
                "on_true",
                "source",
                "target",
                "threshold"
            ],
            vec!["source", "target"]
        )
    );
    assert_eq!(
        keys_and_required(list_entry(&schema, &["disturbances"])),
        (
            vec!["at_ms", "kind", "message", "target", "value"],
            vec!["at_ms"]
        )
    );
    assert_eq!(
        keys_and_required(section(&schema, &["physics"])),
        (
            vec![
                "backend",
                "enabled",
                "encoder_counts_per_radian",
                "joints",
                "step_ms"
            ],
            vec![]
        )
    );
    assert_eq!(
        keys_and_required(list_entry(&schema, &["physics", "joints"])),
        (
            vec![
                "enable_source",
                "encoder_counts_per_radian",
                "feedback_target",
                "id",
                "kind",
                "lower_rad",
                "upper_rad",
                "velocity_rad_per_s"
            ],
            vec!["enable_source", "feedback_target", "id", "kind"]
        )
    );
}

/// Specification 46 §3.2, §3.2.1, §3.3 and §3.6: a `[[plants]]` entry holds the keys of the plant
/// table, its parameters, actuators, uncertainties and validity range, and requires `id`, `model`,
/// `command_sources`, `feedback_targets` and the `[plants.parameters]` table; an entry of its
/// `actuator_feedback_targets` holds an optional `address`; a `[[plant_events]]` entry requires
/// `at_ms`, `plant` and `kind`, and its other keys depend on the kind. Wrong behaviour caught: a
/// plant's key unknown to the hover, or one that the runtime refuses to do without shown as
/// optional.
#[test]
fn a_plant_and_a_plant_event_hold_the_keys_that_specification_46_lists() {
    let schema = simulation_toml_schema();
    let plant = list_entry(&schema, &["plants"]);
    assert_eq!(
        keys_and_required(plant),
        (
            vec![
                "actuator",
                "actuator_feedback_targets",
                "actuators",
                "command_sources",
                "description",
                "enabled",
                "feedback_targets",
                "id",
                "initial_input",
                "initial_state",
                "input_offset",
                "input_scale",
                "model",
                "name",
                "output_offset",
                "output_scale",
                "parameters",
                "step_ms",
                "uncertainties",
                "validity"
            ],
            vec![
                "command_sources",
                "feedback_targets",
                "id",
                "model",
                "parameters"
            ]
        )
    );
    let actuator_feedback = &plant["properties"]["actuator_feedback_targets"];
    let entry = resolve(&schema, &resolve(&schema, actuator_feedback)["items"]);
    assert_eq!(keys_and_required(entry), (vec!["address"], vec![]));
    assert_eq!(
        keys_and_required(list_entry(&schema, &["plant_events"])),
        (
            vec!["at_ms", "channel", "kind", "parameter", "plant", "value"],
            vec!["at_ms", "kind", "plant"]
        )
    );
}

/// Specification 46 §3.4 and §3.7: `[plants.actuator]` and each entry of `[[plants.actuators]]`
/// hold the 13 keys of the actuator table, and `[plants.validity]` the 7 of the validity range;
/// none is required, as each has a default or may be left out. Wrong behaviour caught: an actuator
/// or validity key unknown to the hover, the per-command form described apart from the scalar
/// one, or a key shown as required that the runtime does without.
#[test]
fn an_actuator_and_a_validity_range_hold_the_keys_that_specification_46_lists() {
    let schema = simulation_toml_schema();
    let plant = list_entry(&schema, &["plants"]);
    let actuator = resolve(&schema, &plant["properties"]["actuator"]);
    let actuator_keys = vec![
        "characteristic_exponent",
        "deadband",
        "initial_applied",
        "kind",
        "lag_s",
        "maximum",
        "minimum",
        "minimum_off_s",
        "minimum_on_s",
        "rate_down_per_s",
        "rate_up_per_s",
        "slip_jump",
        "stiction_band",
    ];
    assert_eq!(keys_and_required(actuator), (actuator_keys, vec![]));
    let per_command = resolve(&schema, &plant["properties"]["actuators"]);
    assert_eq!(
        resolve(&schema, &per_command["items"]),
        actuator,
        "each entry of [[plants.actuators]] is a [plants.actuator]"
    );
    assert_eq!(
        keys_and_required(resolve(&schema, &plant["properties"]["validity"])),
        (
            vec![
                "input_maximum",
                "input_minimum",
                "out_of_range",
                "output_maximum",
                "output_minimum",
                "state_maximum",
                "state_minimum"
            ],
            vec![]
        )
    );
}

/// Specification 46 §3.5 and §10.1: an entry of `[[plants.uncertainties]]` holds the 8 keys that
/// every uncertainty has and the 19 that its generators take, and requires `id`, `target`, `mode`
/// and `generator`; the others depend on the target, the generator or the dropout policy. Wrong
/// behaviour caught: an uncertainty's key unknown to the hover, or one shown as required that
/// only some generators take.
#[test]
fn an_uncertainty_holds_the_keys_that_specification_46_lists() {
    let schema = simulation_toml_schema();
    let plant = list_entry(&schema, &["plants"]);
    let uncertainty = resolve(&schema, &plant["properties"]["uncertainties"]);
    assert_eq!(
        keys_and_required(resolve(&schema, &uncertainty["items"])),
        (
            vec![
                "amplitude",
                "bias",
                "channel",
                "correlation_time_s",
                "diffusion_per_sqrt_s",
                "dropout_policy",
                "duration_max_s",
                "duration_min_s",
                "duration_s",
                "end_s",
                "frequency_hz",
                "generator",
                "id",
                "maximum",
                "mean",
                "minimum",
                "mode",
                "parameter",
                "phase_rad",
                "quantum",
                "rate_per_s",
                "replacement_value",
                "standard_deviation",
                "start_s",
                "target",
                "value",
                "width"
            ],
            vec!["generator", "id", "mode", "target"]
        )
    );
}

/// Every setting that `simulation.toml`'s schema describes, the 36 of its six tables and the 96 of
/// a plant's entry, its actuator feedback, its parameters, its actuator, its uncertainties, its
/// validity range and a plant event, has a description, and none points into truST's own
/// documents. Wrong behaviour caught: a setting without hover text, or one that names a
/// specification that the user does not have.
#[test]
fn every_simulation_toml_setting_has_a_description_for_the_user() {
    let properties = properties(&simulation_toml_schema());
    assert_eq!(properties.len(), 132, "the file's settings: {properties:?}");
    for (name, description) in properties {
        let text = description.unwrap_or_default();
        assert!(!text.trim().is_empty(), "{name} has no description");
        let lower = text.to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!lower.contains(internal), "{name} names {internal}: {text}");
        }
    }
}

/// `ads.toml` holds the keys that specification 11 ("ADS client configuration and activation")
/// and the file's reference list: a list of connections, each with its route's 8 keys and its
/// points, each point with its 12 keys, and a point's array dimensions. A connection must give
/// its name, target, host and points, a point its variable and type, a dimension both bounds.
/// Wrong behaviour caught: a key that the runtime reads but the hover does not know, or `points`
/// called optional, though the runtime refuses a connection without them.
#[test]
fn ads_toml_holds_the_keys_that_the_reference_lists() {
    let schema = ads_toml_schema();
    assert_eq!(keys_and_required(&schema), (vec!["connections"], vec![]));
    let connection = list_entry(&schema, &["connections"]);
    assert_eq!(
        keys_and_required(connection),
        (
            vec![
                "ams_port",
                "auto_add_route",
                "host",
                "insecure_transport",
                "local_net_id",
                "name",
                "points",
                "target_net_id",
                "transport",
            ],
            vec!["host", "name", "points", "target_net_id"],
        )
    );
    let point = resolve(
        &schema,
        &resolve(&schema, &connection["properties"]["points"])["items"],
    );
    assert_eq!(
        keys_and_required(point),
        (
            vec![
                "access",
                "allow_retain_read",
                "dimensions",
                "index_group",
                "index_offset",
                "mode",
                "notification_mode",
                "size",
                "string_len",
                "symbol",
                "type",
                "var",
            ],
            vec!["type", "var"],
        )
    );
    let dimension = resolve(
        &schema,
        &resolve(&schema, &point["properties"]["dimensions"])["items"],
    );
    assert_eq!(
        keys_and_required(dimension),
        (vec!["lower", "upper"], vec!["lower", "upper"])
    );
}

/// Each of `ads.toml`'s 24 settings, 1 at the root, 9 of a connection, 12 of a point and 2 of a
/// dimension, has a description, and none points into truST's own documents. Wrong behaviour
/// caught: a setting without hover text, or one that names a specification that the user does not
/// have.
#[test]
fn every_ads_toml_setting_has_a_description_for_the_user() {
    let properties = properties(&ads_toml_schema());
    assert_eq!(properties.len(), 24, "the file's settings: {properties:?}");
    for (name, description) in properties {
        let text = description.unwrap_or_default();
        assert!(!text.trim().is_empty(), "{name} has no description");
        let lower = text.to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!lower.contains(internal), "{name} names {internal}: {text}");
        }
    }
}

/// `opcua_client.toml` holds the keys that specification 11 ("OPC UA client configuration,
/// trust, and one-shot operation integrity") and the file's reference list: a list of
/// connections, each with its 10 keys and its points, each point with its 5 keys. The file must
/// give its connections, a connection its name, endpoint and points, and a point its variable,
/// node and type. Wrong behaviour caught: a key that the runtime reads but the hover does not
/// know, or a list called optional, though the runtime refuses a file without connections and a
/// connection without points.
#[test]
fn opcua_client_toml_holds_the_keys_that_the_reference_lists() {
    let schema = opcua_client_toml_schema();
    assert_eq!(
        keys_and_required(&schema),
        (vec!["connections"], vec!["connections"])
    );
    let connection = list_entry(&schema, &["connections"]);
    assert_eq!(
        keys_and_required(connection),
        (
            vec![
                "auth",
                "endpoint_url",
                "name",
                "password",
                "points",
                "poll_interval_ms",
                "security_mode",
                "security_policy",
                "timeout_ms",
                "trust_server_certificate",
                "username",
            ],
            vec!["endpoint_url", "name", "points"],
        )
    );
    let point = resolve(
        &schema,
        &resolve(&schema, &connection["properties"]["points"])["items"],
    );
    assert_eq!(
        keys_and_required(point),
        (
            vec!["access", "node_id", "type", "var", "writable"],
            vec!["node_id", "type", "var"],
        )
    );
}

/// Each of `opcua_client.toml`'s 17 settings, 1 at the root, 11 of a connection and 5 of a
/// point, has a description, and none points into truST's own documents. Wrong behaviour caught:
/// a setting without hover text, or one that names a specification that the user does not have.
#[test]
fn every_opcua_client_toml_setting_has_a_description_for_the_user() {
    let properties = properties(&opcua_client_toml_schema());
    assert_eq!(properties.len(), 17, "the file's settings: {properties:?}");
    for (name, description) in properties {
        let text = description.unwrap_or_default();
        assert!(!text.trim().is_empty(), "{name} has no description");
        let lower = text.to_lowercase();
        for internal in ["specification", "checklist", "§"] {
            assert!(!lower.contains(internal), "{name} names {internal}: {text}");
        }
    }
}
