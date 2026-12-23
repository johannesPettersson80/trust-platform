use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::json;

use super::contract::COMM_SCHEMA_VERSION;
use super::{ControlResponse, ControlState};

mod fields;
mod network_ports;
mod picker;
mod starting;

#[cfg(test)]
#[path = "schema/contract_tests.rs"]
mod contract_tests;

pub(super) use starting::starting_params;

/// The largest OpenOT ring, in bytes, that the form and its apply check take: `u32::MAX`, the most
/// that the ring's header records, as its size is a 32-bit number there. `[runtime.openot]
/// capacity` is the ring's size in bytes (`runtime.toml`'s description).
pub(super) const OPENOT_RING_MAX_BYTES: i64 = 4_294_967_295;

use fields::{
    ads_fields, ads_server_fields, analog_fields, can_fields, counter_fields, discovery_fields,
    enip_fields, ethercat_fields, gpio_fields, loopback_fields, mesh_fields, modbus_fields,
    mqtt_fields, opcua_client_fields, opcua_fields, openot_fields, pwm_fields, realtime_fields,
    runtime_cloud_fields, s7_fields, simulated_fields,
};

#[derive(Debug, Serialize)]
struct CommSchemaResponse {
    schema_version: u32,
    protocols: Vec<CommProtocolSchema>,
    /// The add picker's groups (specification 11, an additive part of version 4).
    picker_groups: &'static [picker::PickerGroup],
}

#[derive(Debug, Serialize)]
struct CommProtocolSchema {
    id: &'static str,
    driver: &'static str,
    title: &'static str,
    purpose: &'static str,
    /// The protocol's entry in the add picker; what is a setting of a runtime has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    picker: Option<picker::PickerEntry>,
    availability: &'static str,
    category: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    categories: Vec<&'static str>,
    config_home: &'static str,
    apply_mode: &'static str,
    lifecycle_effect: &'static str,
    supports_test: bool,
    supports_multi_instance: bool,
    actions: Vec<&'static str>,
    fields: Vec<CommFieldSchema>,
    instances: Vec<CommConfiguredInstance>,
}

#[derive(Debug, Serialize)]
struct CommFieldSchema {
    id: &'static str,
    label: &'static str,
    #[serde(rename = "type")]
    field_type: &'static str,
    required: bool,
    advanced: bool,
    /// Whether it counts only for a connection as older projects have it: the form of a new one does not
    /// ask for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    kept: bool,
    secret: bool,
    help: &'static str,
    default: serde_json::Value,
    /// What the field takes, for a field that only the user can fill: a new connection shows it
    /// as an example in an empty field, not the default, which would be saved unseen.
    #[serde(skip_serializing_if = "Option::is_none")]
    example: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    validation: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<Vec<&'static str>>,
    /// What a `string` field that names a port of the computer offers: the ports that it has.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    suggestions: Vec<network_ports::Suggestion>,
    /// The label of each option of an `enum` field.
    #[serde(skip_serializing_if = "Option::is_none")]
    option_labels: Option<BTreeMap<&'static str, &'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visible_when: Option<serde_json::Value>,
    /// The words and the seed of a `json_array` field's list editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    list: Option<picker::ListTexts>,
}

#[derive(Debug, Clone, Serialize)]
struct CommConfiguredInstance {
    id: String,
    driver: String,
    display_name: String,
    enabled: bool,
    params: serde_json::Value,
}

struct IoProtocolSpec {
    id: &'static str,
    driver: &'static str,
    title: &'static str,
    purpose: &'static str,
    supports_test: bool,
    fields: Vec<CommFieldSchema>,
}

pub(super) fn handle_comm_schema(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    match comm_schema_value(params.as_ref(), state.project_root.as_deref()) {
        Ok(value) => ControlResponse::ok(id, value),
        Err(error) => {
            ControlResponse::error(id, format!("Communication schema build failed: {error}"))
        }
    }
}

pub(super) fn static_comm_schema_value(
    params: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    comm_schema_value(params, None)
}

fn comm_schema_value(
    params: Option<&serde_json::Value>,
    project_root: Option<&Path>,
) -> Result<serde_json::Value, String> {
    let filter =
        match params.and_then(|value| value.get("protocol")) {
            Some(value) => Some(value.as_str().map(normalize_protocol).ok_or_else(|| {
                "Communication schema protocol filter must be a string.".to_string()
            })?),
            None => None,
        };
    let instances = project_root.map_or_else(Vec::new, configured_instances_from_root);
    let mut protocols = communication_protocol_schemas(&instances);
    if let Some(filter) = filter {
        protocols.retain(|protocol| protocol.id == filter);
    }
    network_ports::describe(&mut protocols, Path::new("/"));
    serde_json::to_value(CommSchemaResponse {
        schema_version: COMM_SCHEMA_VERSION,
        protocols,
        picker_groups: &picker::PICKER_GROUPS,
    })
    .map_err(|error| format!("Communication schema serialization failed: {error}"))
}

pub(super) fn normalize_protocol(value: &str) -> String {
    value.trim().replace('-', "_").to_ascii_lowercase()
}

pub(in crate::control) fn protocol_to_driver(protocol: &str) -> Option<&'static str> {
    match normalize_protocol(protocol).as_str() {
        "modbus_tcp" => Some("modbus-tcp"),
        "mqtt" => Some("mqtt"),
        "ethercat" => Some("ethercat"),
        "gpio" => Some("gpio"),
        "analog" => Some("analog"),
        "pwm" => Some("pwm"),
        "counter" => Some("counter"),
        "can" => Some("can"),
        "simulated" => Some("simulated"),
        "loopback" => Some("loopback"),
        _ => None,
    }
}

pub(super) fn supports_runtime_file_protocol(protocol: &str) -> bool {
    matches!(
        normalize_protocol(protocol).as_str(),
        "opcua"
            | "opcua_client"
            | "openot"
            | "discovery"
            | "mesh"
            | "realtime_t0"
            | "runtime_cloud"
            | "s7"
            | "enip"
    )
}

pub(super) fn driver_to_protocol(driver: &str) -> Option<&'static str> {
    crate::io::link_protocol(driver)
}

/// The values that the runtime uses where a file does not say them, of the settings that the form of
/// `protocol` shows under `More settings`.
pub(super) fn advanced_defaults(protocol: &str) -> Vec<(&'static str, serde_json::Value)> {
    fields_of(protocol)
        .into_iter()
        .filter(|field| field.advanced)
        .map(|field| (field.id, field.default))
        .collect()
}

/// The fields of the form of `protocol`, in their order.
pub(super) fn field_ids(protocol: &str) -> Vec<&'static str> {
    fields_of(protocol)
        .into_iter()
        .map(|field| field.id)
        .collect()
}

fn fields_of(protocol: &str) -> Vec<CommFieldSchema> {
    communication_protocol_schemas(&[])
        .into_iter()
        .find(|schema| schema.id == protocol)
        .map_or_else(Vec::new, |schema| schema.fields)
}

fn configured_instances_from_root(root: &Path) -> Vec<CommConfiguredInstance> {
    let path = root.join("io.toml");
    let Ok(config) = crate::config::IoConfig::load(&path) else {
        return Vec::new();
    };
    config
        .drivers
        .iter()
        .enumerate()
        .filter_map(|(index, driver)| {
            let protocol = driver_to_protocol(driver.name.as_str())?;
            let mut params = serde_json::to_value(&driver.params).unwrap_or_else(|_| json!({}));
            super::redact_readonly_secrets(&mut params);
            Some(CommConfiguredInstance {
                id: format!("{protocol}:{index}"),
                driver: driver.name.to_string(),
                display_name: instance_display_name(protocol, index, &driver.params),
                enabled: driver.enabled,
                params,
            })
        })
        .collect()
}

fn io_protocol_schemas(instances: &[CommConfiguredInstance]) -> Vec<CommProtocolSchema> {
    vec![
        protocol_schema(
            IoProtocolSpec {
                id: "modbus_tcp",
                driver: "modbus-tcp",
                title: "Modbus TCP",
                purpose: "Read and write the registers of a Modbus TCP device.",
                supports_test: true,
                fields: modbus_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "mqtt",
                driver: "mqtt",
                title: "MQTT broker",
                purpose: "Exchange values with other systems through an MQTT broker.",
                supports_test: true,
                fields: mqtt_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "ethercat",
                driver: "ethercat",
                title: "EtherCAT",
                purpose: "Read and write the terminals and drives on an EtherCAT line.",
                supports_test: false,
                fields: ethercat_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "gpio",
                driver: "gpio",
                title: "Pins",
                purpose: "Use the pins of the runtime's own board as inputs and outputs.",
                supports_test: false,
                fields: gpio_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "analog",
                driver: "analog",
                title: "Analog",
                purpose: "Read and set voltages at the analog lines of the runtime's computer or \
                          chip.",
                supports_test: false,
                fields: analog_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "pwm",
                driver: "pwm",
                title: "PWM",
                purpose: "Set how strongly a lamp, a heater or a motor is driven, by switching \
                          its line fast.",
                supports_test: false,
                fields: pwm_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "counter",
                driver: "counter",
                title: "Counter",
                purpose: "Count pulses that are too fast for a normal input, or follow an encoder.",
                supports_test: false,
                fields: counter_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "can",
                driver: "can",
                title: "CAN",
                purpose: "Receive and send the messages of the devices on a CAN bus.",
                supports_test: false,
                fields: can_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "simulated",
                driver: "simulated",
                title: "Simulated I/O",
                purpose: "Try your program without hardware.",
                supports_test: true,
                fields: simulated_fields(),
            },
            instances,
        ),
        protocol_schema(
            IoProtocolSpec {
                id: "loopback",
                driver: "loopback",
                title: "Loopback I/O",
                purpose: "Copies the outputs back to the inputs, for a quick check of a program.",
                supports_test: true,
                fields: loopback_fields(),
            },
            instances,
        ),
    ]
}

fn communication_protocol_schemas(instances: &[CommConfiguredInstance]) -> Vec<CommProtocolSchema> {
    let mut protocols = Vec::with_capacity(21);
    protocols.extend(io_protocol_schemas(instances));
    protocols.extend([
        runtime_protocol_schema(
            "opcua",
            "OPC UA server",
            "Let SCADA systems, HMIs and historians read variables of this runtime.",
            "supervisory_service",
            opcua_fields(),
        ),
        opcua_client_protocol_schema(),
        runtime_protocol_schema(
            "openot",
            "OpenOT",
            "Publish what happens in this runtime for OpenOT collectors and databases.",
            "supervisory_service",
            openot_fields(),
        ),
        runtime_protocol_schema(
            "discovery",
            "Discovery",
            "Lets the search on other computers find this runtime.",
            "peer_link",
            discovery_fields(),
        ),
        runtime_protocol_schema(
            "mesh",
            "Other truST runtimes",
            "Share variables with them, directly or through a Zenoh router.",
            "peer_link",
            mesh_fields(),
        ),
        runtime_protocol_schema(
            "realtime_t0",
            "Realtime T0",
            "Give the cycle real-time priority on this computer, for work that must never be late.",
            "peer_link",
            realtime_fields(),
        ),
        runtime_protocol_schema(
            "runtime_cloud",
            "Runtime cloud",
            "Decide which writes from other sites this runtime takes, and how it links to them.",
            "peer_link",
            runtime_cloud_fields(),
        ),
        runtime_protocol_schema(
            "ads_server",
            "ADS server",
            "Let a TwinCAT PLC or another ADS client read variables of this runtime.",
            "supervisory_service",
            ads_server_fields(),
        ),
        ads_protocol_schema(),
        plc_protocol_schema(
            "s7",
            "Siemens S7",
            "Read and write values of a Siemens PLC. Nothing changes in its program.",
            "s7.toml",
            s7_fields(),
        ),
        plc_protocol_schema(
            "enip",
            "Rockwell Logix",
            "Read and write the tags of a CompactLogix or ControlLogix, over EtherNet/IP.",
            "enip.toml",
            enip_fields(),
        ),
    ]);
    for protocol in &mut protocols {
        picker::describe(protocol);
    }
    protocols
}

fn protocol_schema(
    spec: IoProtocolSpec,
    instances: &[CommConfiguredInstance],
) -> CommProtocolSchema {
    let categories = if spec.id == "mqtt" {
        vec!["field_device", "supervisory_service"]
    } else {
        vec!["field_device"]
    };
    CommProtocolSchema {
        id: spec.id,
        driver: spec.driver,
        title: spec.title,
        purpose: spec.purpose,
        picker: None,
        availability: "default",
        category: "field_device",
        categories,
        config_home: "io.toml",
        apply_mode: "file",
        lifecycle_effect: "restart_required",
        supports_test: spec.supports_test,
        supports_multi_instance: true,
        actions: io_protocol_actions(spec.id),
        fields: spec.fields,
        instances: instances
            .iter()
            .filter(|instance| driver_to_protocol(instance.driver.as_str()) == Some(spec.id))
            .cloned()
            .collect(),
    }
}

fn io_protocol_actions(protocol: &str) -> Vec<&'static str> {
    let mut actions = vec!["add", "edit", "upsert", "remove", "disable"];
    if matches!(protocol, "modbus_tcp" | "mqtt" | "ethercat" | "gpio") {
        actions.push("discover");
    }
    if protocol == "ethercat" {
        actions.push("browse_symbols");
    }
    if matches!(protocol, "modbus_tcp" | "mqtt" | "simulated" | "loopback") {
        actions.push("test");
    }
    actions
}

fn runtime_protocol_schema(
    id: &'static str,
    title: &'static str,
    purpose: &'static str,
    category: &'static str,
    fields: Vec<CommFieldSchema>,
) -> CommProtocolSchema {
    CommProtocolSchema {
        id,
        driver: "",
        title,
        purpose,
        picker: None,
        availability: "default",
        category,
        categories: vec![category],
        config_home: "runtime.toml",
        apply_mode: "file",
        lifecycle_effect: "restart_required",
        supports_test: false,
        supports_multi_instance: false,
        actions: runtime_protocol_actions(id),
        fields,
        instances: Vec::new(),
    }
}

fn runtime_protocol_actions(protocol: &str) -> Vec<&'static str> {
    let mut actions = vec!["edit", "upsert", "remove", "disable"];
    if protocol == "discovery" {
        actions.push("discover");
    }
    if matches!(protocol, "opcua" | "ads_server") {
        actions.push("browse_symbols");
    }
    actions
}

fn opcua_client_protocol_schema() -> CommProtocolSchema {
    CommProtocolSchema {
        id: "opcua_client",
        driver: "",
        title: "OPC UA server",
        purpose: "Read and write the values of an OPC UA server.",
        picker: None,
        availability: "default",
        category: "peer_link",
        categories: vec!["peer_link"],
        config_home: "opcua_client.toml",
        apply_mode: "file",
        lifecycle_effect: "restart_required",
        supports_test: true,
        supports_multi_instance: true,
        actions: vec![
            "add",
            "edit",
            "upsert",
            "remove",
            "disable",
            "discover",
            "browse_symbols",
            "test",
        ],
        fields: opcua_client_fields(),
        instances: Vec::new(),
    }
}

fn ads_protocol_schema() -> CommProtocolSchema {
    CommProtocolSchema {
        id: "ads",
        driver: "",
        title: "Beckhoff TwinCAT",
        purpose: "Read and write the variables of a TwinCAT PLC.",
        picker: None,
        availability: "default",
        category: "peer_link",
        categories: vec!["peer_link"],
        config_home: "ads.toml",
        apply_mode: "file",
        lifecycle_effect: "restart_required",
        supports_test: false,
        supports_multi_instance: true,
        actions: vec![
            "add",
            "edit",
            "upsert",
            "remove",
            "disable",
            "discover",
            "browse_symbols",
            "doctor",
            "route_script",
        ],
        fields: ads_fields(),
        instances: Vec::new(),
    }
}

/// A client whose form holds one PLC: each is an entry of `connections` in `config_home`.
fn plc_protocol_schema(
    id: &'static str,
    title: &'static str,
    purpose: &'static str,
    config_home: &'static str,
    fields: Vec<CommFieldSchema>,
) -> CommProtocolSchema {
    CommProtocolSchema {
        id,
        driver: "",
        title,
        purpose,
        picker: None,
        availability: "default",
        category: "peer_link",
        categories: vec!["peer_link"],
        config_home,
        apply_mode: "file",
        lifecycle_effect: "restart_required",
        supports_test: false,
        supports_multi_instance: true,
        actions: vec!["add", "edit", "upsert", "remove", "disable"],
        fields,
        instances: Vec::new(),
    }
}

fn instance_display_name(protocol: &str, index: usize, params: &toml::Value) -> String {
    fn protocol_display_name(protocol: &str) -> &str {
        match protocol {
            "modbus_tcp" => "Modbus TCP",
            "mqtt" => "MQTT broker",
            "ethercat" => "EtherCAT",
            "gpio" => "GPIO",
            "analog" => "Analog I/O",
            "pwm" => "PWM outputs",
            "counter" => "Counters",
            "can" => "CAN",
            "simulated" => "Simulated I/O",
            "loopback" => "Loopback I/O",
            _ => protocol,
        }
    }

    let endpoint = params
        .get("address")
        .or_else(|| params.get("broker"))
        .and_then(toml::Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("");
    let display = protocol_display_name(protocol);
    if endpoint.is_empty() {
        if index == 0 {
            display.to_string()
        } else {
            format!("{display} {}", index + 1)
        }
    } else {
        format!("{display} {endpoint}")
    }
}

#[cfg(test)]
#[path = "schema/tests.rs"]
mod tests;
