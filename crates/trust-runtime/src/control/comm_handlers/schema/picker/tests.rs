//! The words of the add picker and of the setup forms in the communication catalog
//! (specification 11, "Communication schema, capabilities, and Test").

use std::collections::BTreeSet;

use serde_json::{json, Value};

use super::super::super::apply::validate_schema_fields_for_contract;
use super::super::{communication_protocol_schemas, static_comm_schema_value};
use super::items::{LINK_TRANSPORTS, S7_TYPES};
use super::{CONNECTIONS_EMPTY, EXPOSE_EMPTY, OPCUA_EXPOSE_EMPTY, PICKER_GROUPS, POINTS_EMPTY};
use crate::config::RuntimeCloudPreferredTransport;

#[test]
fn picker_groups_hold_everything_that_can_be_connected_once() {
    // Specification 11: these four are settings of a runtime, not something that is connected to
    // it. Catches an entry that adds a setting as if it were a device.
    const SETTINGS: [&str; 4] = ["discovery", "openot", "realtime_t0", "runtime_cloud"];
    let protocols = communication_protocol_schemas(&[]);
    let placed: Vec<&str> = PICKER_GROUPS
        .iter()
        .flat_map(|group| group.protocols.iter().copied())
        .collect();
    let unique: BTreeSet<&str> = placed.iter().copied().collect();
    assert_eq!(unique.len(), placed.len(), "each protocol is in one group");
    assert_eq!(
        unique.len() + SETTINGS.len(),
        protocols.len(),
        "every other protocol is placed"
    );
    for protocol in &protocols {
        let placed = unique.contains(protocol.id);
        assert_eq!(
            placed,
            !SETTINGS.contains(&protocol.id),
            "{} placement",
            protocol.id
        );
        assert_eq!(
            protocol.picker.is_some(),
            placed,
            "{} has a picker entry exactly when a group holds it",
            protocol.id
        );
    }
}

#[test]
fn option_labels_and_list_texts_cover_every_enum_and_list_field() {
    for protocol in communication_protocol_schemas(&[]) {
        for field in &protocol.fields {
            let labels = field.option_labels.as_ref();
            match &field.options {
                Some(options) => {
                    let keys: Vec<&str> = labels
                        .map(|labels| labels.keys().copied().collect())
                        .unwrap_or_default();
                    let mut sorted = options.clone();
                    sorted.sort_unstable();
                    assert_eq!(keys, sorted, "{}.{} labels", protocol.id, field.id);
                }
                None => assert_eq!(labels, None, "{}.{} has no options", protocol.id, field.id),
            }
            assert_eq!(
                field.list.is_some(),
                matches!(field.field_type, "json_array" | "json_object"),
                "{}.{} has list texts exactly when it is a list or a table",
                protocol.id,
                field.id
            );
        }
    }
}

/// A list of the catalog: its protocol and field, and its noun, empty text and template.
type List = (&'static str, &'static str, &'static str, String, Value);

/// What a list says that has no entry yet.
fn empty(noun: &str) -> String {
    format!("No {noun} yet.")
}

/// The lists of the I/O drivers.
fn driver_lists() -> Vec<List> {
    vec![
        (
            "modbus_tcp",
            "input_points",
            "value",
            "Nothing".to_owned(),
            json!({ "name": "", "function": "read_holding_registers", "address": "",
                    "data_type": "i16" }),
        ),
        (
            "modbus_tcp",
            "output_points",
            "value",
            "Nothing".to_owned(),
            json!({ "name": "", "function": "write_multiple_registers", "address": "",
                    "data_type": "i16" }),
        ),
        ("mqtt", "tls_alpn", "name", empty("name"), json!("")),
        (
            "ethercat",
            "modules",
            "terminal",
            empty("terminal"),
            json!({ "model": "", "channels": "8" }),
        ),
        (
            "ethercat",
            "mock_inputs",
            "practice input",
            empty("practice input"),
            json!(""),
        ),
        (
            "ethercat",
            "selected_channels",
            "channel",
            empty("channel"),
            json!(""),
        ),
        (
            "gpio",
            "inputs",
            "input",
            empty("input"),
            json!({ "address": "", "line": "", "debounce_ms": "", "invert": "" }),
        ),
        (
            "gpio",
            "outputs",
            "output",
            empty("output"),
            json!({ "address": "", "line": "", "initial": "", "invert": "" }),
        ),
        (
            "analog",
            "inputs",
            "input",
            empty("input"),
            json!({ "address": "", "line": "" }),
        ),
        (
            "analog",
            "outputs",
            "output",
            empty("output"),
            json!({ "address": "", "line": "", "initial": "" }),
        ),
        (
            "pwm",
            "outputs",
            "output",
            empty("output"),
            json!({ "address": "", "line": "", "frequency_hz": "1000", "initial": "" }),
        ),
        (
            "counter",
            "inputs",
            "input",
            empty("input"),
            json!({ "address": "", "line": "", "mode": "pulse", "edge": "", "line_b": "" }),
        ),
        (
            "can",
            "receive",
            "message",
            empty("message"),
            json!({ "id": "", "address": "", "length": "8", "timeout_ms": "", "extended": "" }),
        ),
        (
            "can",
            "transmit",
            "message",
            empty("message"),
            json!({ "id": "", "address": "", "length": "8", "period_ms": "100", "extended": "" }),
        ),
    ]
}

/// The lists of the runtime's services and clients.
fn service_lists() -> Vec<List> {
    vec![
        (
            "opcua",
            "expose",
            "variable",
            OPCUA_EXPOSE_EMPTY.to_owned(),
            json!(""),
        ),
        (
            "opcua_client",
            "connections",
            "connection",
            CONNECTIONS_EMPTY.to_owned(),
            Value::Null,
        ),
        (
            "openot",
            "producer_instances",
            "ST producer block",
            empty("ST producer block"),
            json!(""),
        ),
        (
            "discovery",
            "interfaces",
            "network port",
            empty("network port"),
            json!(""),
        ),
        ("mesh", "connect", "address", empty("address"), json!("")),
        ("mesh", "publish", "variable", empty("variable"), json!("")),
        (
            "mesh",
            "subscribe",
            "variable",
            empty("variable"),
            json!({ "from": "", "to": "" }),
        ),
        (
            "mesh",
            "plugin_versions",
            "plugin",
            empty("plugin"),
            json!({ "plugin": "", "version": "" }),
        ),
        (
            "realtime_t0",
            "cpu_affinity",
            "CPU index",
            empty("CPU index"),
            json!(""),
        ),
        (
            "runtime_cloud",
            "wan_allow_write",
            "WAN write rule",
            empty("WAN write rule"),
            json!({ "action": "", "target": "" }),
        ),
        (
            "runtime_cloud",
            "link_transports",
            "link transport",
            empty("link transport"),
            json!({ "source": "", "target": "", "transport": "" }),
        ),
        (
            "ads_server",
            "expose",
            "variable",
            EXPOSE_EMPTY.to_owned(),
            json!("global.*"),
        ),
        (
            "ads_server",
            "writable",
            "variable",
            empty("variable"),
            json!(""),
        ),
        (
            "ads_server",
            "clients",
            "allowed client",
            empty("allowed client"),
            json!({ "ams_net_id": "", "source_ip": "" }),
        ),
        (
            "ads",
            "connections",
            "connection",
            CONNECTIONS_EMPTY.to_owned(),
            Value::Null,
        ),
        (
            "s7",
            "points",
            "variable",
            POINTS_EMPTY.to_owned(),
            json!({ "var": "", "address": "", "type": "", "access": "read" }),
        ),
        (
            "enip",
            "points",
            "variable",
            POINTS_EMPTY.to_owned(),
            json!({ "var": "", "tag": "", "type": "", "access": "read" }),
        ),
    ]
}

#[test]
fn schema_reply_carries_the_picker_and_form_words() {
    let schema = static_comm_schema_value(None).expect("the static catalog");
    assert_eq!(
        schema["picker_groups"],
        json!([
            { "id": "devices", "label": "Devices",
              "protocols": ["modbus_tcp", "ethercat", "can", "s7", "ads", "enip", "opcua_client",
                            "mqtt"] },
            { "id": "built_in", "label": "Built-in I/O",
              "protocols": ["gpio", "analog", "pwm", "counter"] },
            { "id": "without_hardware", "label": "Without hardware",
              "protocols": ["simulated", "loopback"] },
            { "id": "readers", "label": "Let others read this runtime",
              "protocols": ["opcua", "ads_server", "mesh"] },
        ])
    );
    let protocol = |id: &str| {
        schema["protocols"]
            .as_array()
            .and_then(|protocols| protocols.iter().find(|protocol| protocol["id"] == id))
            .unwrap_or_else(|| panic!("protocol {id}"))
            .clone()
    };
    let field = |protocol_id: &str, field_id: &str| {
        protocol(protocol_id)["fields"]
            .as_array()
            .and_then(|fields| fields.iter().find(|field| field["id"] == field_id))
            .unwrap_or_else(|| panic!("field {protocol_id}.{field_id}"))
            .clone()
    };
    assert_eq!(
        protocol("modbus_tcp")["picker"],
        json!({ "title": "Modbus TCP", "badge": "MB",
                "purpose": "Drives, meters, remote I/O and other PLCs." })
    );
    assert_eq!(
        protocol("modbus_tcp")["purpose"],
        "Read and write the registers of a Modbus TCP device.",
        "the form keeps its own words"
    );
    // Both directions of OPC UA are found by what the user has: a server to read, or a SCADA system
    // that reads. Catches the tile `OPC UA server` for the runtime's own server, which everybody
    // chose who has one.
    assert_eq!(
        protocol("opcua_client")["picker"],
        json!({ "title": "OPC UA server", "badge": "UA",
                "purpose": "Any machine that offers its values over OPC UA." })
    );
    assert_eq!(
        protocol("opcua")["picker"],
        json!({ "title": "SCADA or HMI", "badge": "UA",
                "purpose": "It reads this runtime's variables over OPC UA." })
    );
    for setting in ["discovery", "openot", "realtime_t0", "runtime_cloud"] {
        assert_eq!(protocol(setting).get("picker"), None, "{setting}");
    }
    assert_eq!(
        field("modbus_tcp", "on_error")["option_labels"],
        json!({ "fault": "Stop the program", "warn": "Warn and go on", "ignore": "Warn and go on" })
    );
    assert_eq!(
        field("realtime_t0", "scheduler")["option_labels"],
        json!({ "fifo": "FIFO", "rr": "Round robin", "other": "Default" })
    );
    assert_eq!(
        field("gpio", "backend")["option_labels"],
        json!({ "libgpiod": "The usual one", "sysfs": "The one of an old Linux" })
    );
    assert_eq!(
        field("opcua", "security_mode")["option_labels"],
        json!({ "none": "Not protected", "sign": "Signed",
                "sign_and_encrypt": "Signed and encrypted" })
    );
    assert_eq!(field("modbus_tcp", "address").get("list"), None);
    let mut seen = BTreeSet::new();
    let lists = driver_lists().into_iter().chain(service_lists());
    for (protocol_id, field_id, noun, empty_text, template) in lists {
        let list = &field(protocol_id, field_id)["list"];
        assert_eq!(
            (
                &list["item_noun"],
                &list["empty_text"],
                &list["item_template"]
            ),
            (&json!(noun), &json!(empty_text), &template),
            "{protocol_id}.{field_id}"
        );
        seen.insert((protocol_id, field_id));
    }
    let protocols = communication_protocol_schemas(&[]);
    let catalog_lists: BTreeSet<(&str, &str)> = protocols
        .iter()
        .flat_map(|protocol| {
            protocol
                .fields
                .iter()
                .filter(|field| matches!(field.field_type, "json_array" | "json_object"))
                .map(move |field| (protocol.id, field.id))
        })
        .collect();
    assert_eq!(seen, catalog_lists, "every list of the catalog is pinned");
}

/// The `list` of the field `field_id` of `protocol_id` in the static catalog.
fn list_of(schema: &Value, protocol_id: &str, field_id: &str) -> Value {
    schema["protocols"]
        .as_array()
        .and_then(|protocols| {
            protocols
                .iter()
                .find(|protocol| protocol["id"] == protocol_id)
        })
        .and_then(|protocol| protocol["fields"].as_array())
        .and_then(|fields| fields.iter().find(|field| field["id"] == field_id))
        .map(|field| field["list"].clone())
        .unwrap_or_else(|| panic!("the list {protocol_id}.{field_id}"))
}

#[test]
fn described_list_items_follow_the_runtime_parser() {
    let schema = static_comm_schema_value(None).expect("the static catalog");
    // `RealtimeSection::cpu_affinity` is `Option<Vec<usize>>`.
    let cpus = list_of(&schema, "realtime_t0", "cpu_affinity");
    assert_eq!(cpus["item_type"], "unsigned");
    assert_eq!(cpus.get("item_fields"), None);
    // `AdsServerClientSection` and `parse_ads_server_client_source`.
    let clients = list_of(&schema, "ads_server", "clients");
    assert_eq!(
        clients["item_fields"],
        json!([
            { "id": "ams_net_id", "label": "AMS Net ID", "type": "string", "required": true,
              "help": "Six numbers that TwinCAT shows for the PLC, such as 192.168.0.20.1.1.",
              "example": "192.168.0.20.1.1" },
            { "id": "source_ip", "label": "IP address", "type": "string", "required": false,
              "help": "The address that this PLC must come from.", "example": "192.168.0.20" },
            { "id": "source_cidr", "label": "Network", "type": "string", "required": false,
              "help": "The network that this PLC must come from, such as 192.168.0.0/24.",
              "example": "192.168.0.0/24" },
        ])
    );
    assert_eq!(
        clients["item_one_of"],
        json!([{ "fields": ["source_ip", "source_cidr"], "unless": "allow_unpinned_clients" }])
    );
    // `RuntimeCloudWanAllowRuleSection` and `RuntimeCloudLinkPreferenceRuleSection`.
    assert_eq!(
        list_of(&schema, "runtime_cloud", "wan_allow_write")["item_fields"],
        json!([
            { "id": "action", "label": "Action", "type": "string", "required": true },
            { "id": "target", "label": "Target", "type": "string", "required": true },
        ])
    );
    assert_eq!(
        list_of(&schema, "runtime_cloud", "link_transports")["item_fields"],
        json!([
            { "id": "source", "label": "Source", "type": "string", "required": true },
            { "id": "target", "label": "Target", "type": "string", "required": true },
            { "id": "transport", "label": "Transport", "type": "enum", "required": true,
              "options": LINK_TRANSPORTS },
        ])
    );
    // The transports are the ones the parser reads, each in its own spelling.
    for transport in LINK_TRANSPORTS {
        let parsed = RuntimeCloudPreferredTransport::parse(transport).expect("a transport");
        assert_eq!(parsed.as_str(), transport);
    }
    assert!(RuntimeCloudPreferredTransport::parse("carrier-pigeon").is_err());
    // No other list is described.
    let described: Vec<(&str, &str)> = communication_protocol_schemas(&[])
        .iter()
        .flat_map(|protocol| {
            protocol
                .fields
                .iter()
                .filter(|field| {
                    field.list.as_ref().is_some_and(|list| {
                        list.item_type.is_some() || !list.item_fields.is_empty()
                    })
                })
                .map(move |field| (protocol.id, field.id))
        })
        .collect();
    assert_eq!(
        described,
        [
            ("modbus_tcp", "input_points"),
            ("modbus_tcp", "output_points"),
            ("ethercat", "modules"),
            ("gpio", "inputs"),
            ("gpio", "outputs"),
            ("analog", "inputs"),
            ("analog", "outputs"),
            ("pwm", "outputs"),
            ("counter", "inputs"),
            ("can", "receive"),
            ("can", "transmit"),
            ("mesh", "subscribe"),
            ("mesh", "plugin_versions"),
            ("realtime_t0", "cpu_affinity"),
            ("runtime_cloud", "wan_allow_write"),
            ("runtime_cloud", "link_transports"),
            ("ads_server", "clients"),
            ("s7", "points"),
            ("enip", "points"),
        ]
    );
}

/// A new item with its examples filled in is one that the driver or the client takes. Catches an
/// example that misleads, a property that the reader does not know, one that the form calls optional
/// and the reader needs, and a list that no item can satisfy.
#[test]
fn a_described_item_is_taken_as_its_examples_fill_it_in() {
    let whole = |text: &str| match text.strip_prefix("0x") {
        Some(digits) => i64::from_str_radix(digits, 16).expect("a hexadecimal number"),
        None => text.parse().expect("a number"),
    };
    let schema = static_comm_schema_value(None).expect("the static catalog");
    for (protocol, field) in [
        ("modbus_tcp", "input_points"),
        ("modbus_tcp", "output_points"),
        ("ethercat", "modules"),
        ("gpio", "inputs"),
        ("gpio", "outputs"),
        ("analog", "inputs"),
        ("analog", "outputs"),
        ("pwm", "outputs"),
        ("counter", "inputs"),
        ("can", "receive"),
        ("can", "transmit"),
        ("s7", "points"),
        ("enip", "points"),
    ] {
        let list = list_of(&schema, protocol, field);
        for with_optional in [false, true] {
            let mut item = toml::Table::new();
            for property in list["item_fields"].as_array().expect("its properties") {
                let id = property["id"].as_str().expect("an id");
                // Only an encoder has a second line, and only pulses have an edge.
                if id == "line_b" || property["required"] == false && !with_optional {
                    continue;
                }
                let start = list["item_template"][id].as_str().unwrap_or_default();
                let text = match (start, property["example"].as_str()) {
                    ("", Some(example)) => example,
                    ("", None) if id == "type" => "REAL",
                    ("", None) => property["options"][0].as_str().unwrap_or_default(),
                    (start, _) => start,
                };
                let value = match property["type"].as_str() {
                    Some("number" | "number_or_text") => toml::Value::Integer(whole(text)),
                    Some("boolean") => toml::Value::Boolean(true),
                    _ => toml::Value::String(text.to_owned()),
                };
                item.insert(id.to_owned(), value);
            }
            let items = toml::Value::Array(vec![toml::Value::Table(item.clone())]);
            let refused = if matches!(protocol, "s7" | "enip") {
                let mut plc = toml::Table::new();
                plc.insert("name".into(), "press".into());
                plc.insert("host".into(), "192.0.2.20".into());
                plc.insert("slot".into(), 1.into());
                plc.insert(field.to_owned(), items);
                let file = toml::Table::from_iter([(
                    "connections".to_owned(),
                    toml::Value::Array(vec![plc.into()]),
                )])
                .to_string();
                match protocol {
                    "s7" => crate::config::s7_toml_refusal(&file),
                    _ => crate::config::enip_toml_refusal(&file),
                }
                .map(|refused| refused.message)
            } else {
                let mut params = toml::Table::new();
                if protocol == "modbus_tcp" {
                    params.insert("address".into(), "192.0.2.20:502".into());
                }
                if protocol == "can" {
                    params.insert("line".into(), "can0".into());
                    params.insert("bitrate".into(), 500_000.into());
                }
                if protocol == "ethercat" {
                    params.insert("adapter".into(), "eth0".into());
                }
                params.insert(field.to_owned(), items);
                validate_schema_fields_for_contract(protocol, &params.into())
                    .into_iter()
                    .next()
                    .map(|error| error.message)
            };
            assert_eq!(refused, None, "{protocol}.{field}: {item}");
        }
    }
}

/// What each property of a described item does is said in one sentence, and every choice that does not
/// read as its value has a name (specification 11; owner, 23 December 2026). Catches a field such as
/// `Line` or `Access` that says nothing to the user.
#[test]
fn every_property_of_a_new_device_says_what_it_does() {
    let schema = static_comm_schema_value(None).expect("the static catalog");
    for (protocol, field) in [
        ("modbus_tcp", "input_points"),
        ("modbus_tcp", "output_points"),
        ("ethercat", "modules"),
        ("gpio", "inputs"),
        ("gpio", "outputs"),
        ("analog", "inputs"),
        ("analog", "outputs"),
        ("pwm", "outputs"),
        ("counter", "inputs"),
        ("can", "receive"),
        ("can", "transmit"),
        ("ads_server", "clients"),
        ("s7", "points"),
        ("enip", "points"),
        ("mesh", "subscribe"),
        ("mesh", "plugin_versions"),
    ] {
        for property in list_of(&schema, protocol, field)["item_fields"]
            .as_array()
            .expect("its properties")
        {
            let help = property["help"].as_str().unwrap_or_default();
            assert!(help.ends_with('.'), "{protocol}.{field}: {property}");
        }
    }
    let way = &list_of(&schema, "s7", "points")["item_fields"][3];
    assert_eq!(
        way["option_labels"]["read"], "From the PLC",
        "the way of a value is said from the user's side: {way}"
    );
}

/// A table of names and texts is shown as a list of its entries, each with its two sides in their order:
/// the name, then the text (specification 11). Catches the raw text `{}` that a form had to show for
/// what the mesh takes from other runtimes.
#[test]
fn a_table_of_names_says_what_both_sides_of_an_entry_are() {
    let schema = static_comm_schema_value(None).expect("the static catalog");
    let sides = |field: &str| {
        let list = list_of(&schema, "mesh", field);
        let sides = list["item_fields"].as_array().expect("its sides").clone();
        sides
            .iter()
            .map(|side| {
                assert_eq!(
                    (&side["type"], &side["required"]),
                    (&json!("string"), &json!(true))
                );
                (side["label"].clone(), side["example"].clone())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        sides("subscribe"),
        [
            (json!("Their variable"), json!("PlcB:P1.LampOut")),
            (json!("Variable here"), json!("P1.RemoteLamp")),
        ]
    );
    assert_eq!(
        sides("plugin_versions"),
        [
            (json!("Plugin"), json!("storage_manager")),
            (json!("Version"), json!("1.7.2")),
        ]
    );
}

/// Every type that the form of an S7 point offers is one that the reader knows. Catches a choice
/// that the runtime then refuses.
#[test]
fn the_types_of_an_s7_point_are_those_that_the_client_reads() {
    for ty in S7_TYPES {
        let parsed = trust_s7::point::PointType::parse(ty).expect("a type");
        assert_eq!(parsed.to_string(), ty);
    }
}

/// The OPC UA server form proposes no `expose` pattern, since the server publishes every variable
/// without one, at most `max_nodes` (specification 11, "OPC UA server surface, security, and cold
/// start"), and its help names the patterns that match: a global's name and a program variable's
/// `Instance.Variable`. The ADS server's form keeps `global.*`, which its symbol names start with.
/// Catches the default `global.*` in the OPC UA form, which matches no OPC UA name: a server saved
/// with the form's default published nothing (G353).
#[test]
fn the_opcua_server_form_proposes_no_expose_pattern() {
    let schema = static_comm_schema_value(None).expect("the static catalog");
    let expose = |protocol_id: &str| {
        schema["protocols"]
            .as_array()
            .and_then(|protocols| {
                protocols
                    .iter()
                    .find(|protocol| protocol["id"] == protocol_id)
            })
            .and_then(|protocol| protocol["fields"].as_array())
            .and_then(|fields| fields.iter().find(|field| field["id"] == "expose"))
            .cloned()
            .unwrap_or_else(|| panic!("the field {protocol_id}.expose"))
    };
    let opcua = expose("opcua");
    assert_eq!(opcua["default"], json!([]));
    assert_eq!(
        opcua["help"],
        json!(
            "Names such as TankLevel or Main.Speed, or a pattern such as Main.*. With none, every \
             variable can be read."
        )
    );
    assert_eq!(expose("ads_server")["default"], json!(["global.*"]));
}
