//! The words of the add picker and of the setup forms, which the communication catalog carries
//! (specification 11, "Communication schema, capabilities, and Test"; specification 25 §5.4 and
//! §5.9). The tools show these words instead of keeping a copy of them.
//!
//! - `PICKER_GROUPS`: the picker's groups in their canonical order, each with the protocols it
//!   holds, in their order.
//! - `picker_entry`: a protocol's entry in the picker, with the picker's title, badge and
//!   purpose. The protocol's own title and purpose stay the words of its form. What is a setting
//!   of a runtime, such as `discovery`, has none.
//! - `describe`: gives a protocol its entry, its `enum` fields the labels of their options, and
//!   its `json_array` fields the words and the seed of their list editors.
//! - `item_description`: the items of the lists whose items the runtime's configuration parser
//!   reads as numbers or objects, so that adding an item gives one the parser accepts once it is
//!   filled in.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use super::{CommFieldSchema, CommProtocolSchema};

mod items;

use items::{item_description, ItemDescription, ItemField, OneOf};

/// A group of the add picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct PickerGroup {
    /// Its stable identity.
    id: &'static str,
    /// Its name.
    label: &'static str,
    /// The protocols it holds, in their order.
    protocols: &'static [&'static str],
}

/// The add picker's groups, in their canonical order (specification 11, "Communication schema").
/// Each is named after what the user has or wants, not after truST's side of the connection.
pub(super) const PICKER_GROUPS: [PickerGroup; 4] = [
    PickerGroup {
        id: "devices",
        label: "Devices",
        protocols: &[
            "modbus_tcp",
            "ethercat",
            "can",
            "s7",
            "ads",
            "enip",
            "opcua_client",
            "mqtt",
        ],
    },
    PickerGroup {
        id: "built_in",
        label: "Built-in I/O",
        protocols: &["gpio", "analog", "pwm", "counter"],
    },
    PickerGroup {
        id: "without_hardware",
        label: "Without hardware",
        protocols: &["simulated", "loopback"],
    },
    PickerGroup {
        id: "readers",
        label: "Let others read this runtime",
        protocols: &["opcua", "ads_server", "mesh"],
    },
];

/// A protocol's entry in the add picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct PickerEntry {
    /// The entry's title.
    title: &'static str,
    /// Its badge.
    badge: &'static str,
    /// What it is, in one line.
    purpose: &'static str,
}

/// The picker entry of `protocol`. `discovery`, `openot`, `realtime_t0` and `runtime_cloud` have
/// none: they are settings of a runtime, not something that is connected to it.
pub(super) fn picker_entry(protocol: &str) -> Option<PickerEntry> {
    let (title, badge, purpose) = match protocol {
        "modbus_tcp" => (
            "Modbus TCP",
            "MB",
            "Drives, meters, remote I/O and other PLCs.",
        ),
        "ethercat" => (
            "EtherCAT",
            "EC",
            "Drives, terminals and remote I/O on an EtherCAT cable.",
        ),
        "can" => ("CAN", "CAN", "Drives, sensors and vehicles on a CAN bus."),
        "s7" => ("Siemens S7", "S7", "An S7-300, 400, 1200 or 1500."),
        "ads" => ("Beckhoff TwinCAT", "ADS", "The variables of a TwinCAT PLC."),
        "enip" => (
            "Rockwell Logix",
            "EIP",
            "A CompactLogix or ControlLogix, over EtherNet/IP.",
        ),
        "opcua_client" => (
            "OPC UA server",
            "UA",
            "Any machine that offers its values over OPC UA.",
        ),
        "mqtt" => (
            "MQTT broker",
            "MQTT",
            "Values that are sent and received as messages.",
        ),
        "gpio" => ("Pins", "IO", "Switches and lamps on the board's own pins."),
        "analog" => ("Analog", "AN", "Voltages at the board's own lines."),
        "pwm" => (
            "PWM",
            "PWM",
            "Dim, heat or drive a motor by switching fast.",
        ),
        "counter" => ("Counter", "CNT", "Counts pulses, or follows an encoder."),
        "simulated" => (
            "Simulated I/O",
            "SIM",
            "Inputs that change by themselves, to try a program.",
        ),
        "loopback" => (
            "Loopback I/O",
            "LOOP",
            "Copies the outputs back to the inputs, for a quick check.",
        ),
        "opcua" => (
            "SCADA or HMI",
            "UA",
            "It reads this runtime's variables over OPC UA.",
        ),
        "ads_server" => (
            "TwinCAT PLC",
            "ADS",
            "It reads this runtime's variables over ADS.",
        ),
        "mesh" => (
            "Other truST runtimes",
            "MESH",
            "They share variables with this one.",
        ),
        _ => return None,
    };
    Some(PickerEntry {
        title,
        badge,
        purpose,
    })
}

/// The words and the seed of the list editor of a `json_array` field, and of a `json_object` field,
/// whose entries a form shows as a list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct ListTexts {
    /// What one item is called.
    item_noun: String,
    /// Whether an item is known by its place, counted from 0, as a terminal on its cable is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    places: bool,
    /// What shows while the list is empty.
    empty_text: String,
    /// The item that adding appends, whatever the list holds; null when items come only from
    /// Discover or Browse.
    item_template: Value,
    /// The type of each item of a list of numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    item_type: Option<&'static str>,
    /// The properties of each item of a list of objects, in their order.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    item_fields: &'static [ItemField],
    /// The groups of properties of which an item sets exactly one.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    item_one_of: &'static [OneOf],
}

/// The empty text of the connection lists, whose items come from Discover or Browse.
const CONNECTIONS_EMPTY: &str = "No connection yet. Search finds the servers and their tags.";

/// The empty text of the exposed globals.
const EXPOSE_EMPTY: &str =
    "Nobody can read a variable yet. Name those of your program, or a pattern such as global.*.";

/// The empty text of an OPC UA server's patterns: with none, the server publishes every variable,
/// at most `max_nodes` (specification 11, "OPC UA server surface, security, and cold start").
const OPCUA_EXPOSE_EMPTY: &str = "Every variable can be read. Name some to offer only those.";

/// The empty text of the values that a PLC gives the program.
const POINTS_EMPTY: &str = "No variable yet. Add one for each value that your program needs.";

/// Gives `protocol` its picker entry, its `enum` fields the labels of their options, and its
/// lists and tables their list texts.
pub(super) fn describe(protocol: &mut CommProtocolSchema) {
    protocol.picker = picker_entry(protocol.id);
    let protocol_id = protocol.id;
    for field in &mut protocol.fields {
        let id = field.id;
        if let Some(options) = &field.options {
            field.option_labels = Some(
                options
                    .iter()
                    .map(|&option| (option, option_label(id, option)))
                    .collect::<BTreeMap<_, _>>(),
            );
        }
        if matches!(field.field_type, "json_array" | "json_object") {
            let list = list_texts(protocol_id, field, item_description(protocol_id, id));
            field.list = Some(list);
        }
    }
}

/// The label of `option` of the field `field`; an option without a product label reads as its
/// value.
fn option_label(field: &str, option: &'static str) -> &'static str {
    match (field, option) {
        ("on_error", "fault") => "Stop the program",
        ("on_error", "warn") => "Warn and go on",
        // It does the same as `warn`, so both have one name and a form offers the first.
        ("on_error", "ignore") => "Warn and go on",
        ("mode", "static") => "Stay as you set them",
        ("mode", "counter") => "Count up",
        ("mode", "random") => "Change at random",
        ("mode", "mirror") => "In every cycle",
        ("mode", "hold_last") => "From time to time",
        ("security_policy", "basic256sha256") => "Basic256Sha256",
        ("security_policy", "aes128sha256rsaoaep") => "Aes128-Sha256-RsaOaep",
        ("security_policy", "none") => "None",
        ("security_mode", "none") => "Not protected",
        ("security_mode", "sign_and_encrypt") => "Signed and encrypted",
        ("security_mode", "sign") => "Signed",
        ("role", "peer") => "Peer",
        ("role", "client") => "Client",
        ("role", "router") => "Router",
        ("scheduler", "fifo") => "FIFO",
        ("scheduler", "rr") => "Round robin",
        ("scheduler", "other") => "Default",
        ("source", "heartbeat") => "Heartbeat",
        ("source", "st-fb") => "ST producer",
        ("fence_mode", "fenced") => "Fenced",
        ("fence_mode", "unfenced") => "Unfenced",
        ("profile", "dev") => "Development",
        ("profile", "plant") => "Plant",
        ("profile", "wan") => "WAN",
        ("connection_type", "pg") => "Programming device (PG)",
        ("connection_type", "op") => "Operator panel (OP)",
        ("connection_type", "basic") => "Other device (basic)",
        ("backend", "libgpiod") => "The usual one",
        ("backend", "sysfs") => "The one of an old Linux",
        ("bitrate", "10000") => "10 kbit/s",
        ("bitrate", "20000") => "20 kbit/s",
        ("bitrate", "50000") => "50 kbit/s",
        ("bitrate", "100000") => "100 kbit/s",
        ("bitrate", "125000") => "125 kbit/s",
        ("bitrate", "250000") => "250 kbit/s",
        ("bitrate", "500000") => "500 kbit/s",
        ("bitrate", "800000") => "800 kbit/s",
        ("bitrate", "1000000") => "1 Mbit/s",
        _ => option,
    }
}

/// Whether `field` is a list of connections, whose items come only from Discover or Browse.
fn lists_connections(field: &CommFieldSchema) -> bool {
    field.id.to_ascii_lowercase().contains("connections")
}

/// The list texts of `field` of `protocol_id`, whose items `description` describes. A described
/// list starts a new item from its description: an empty string for a number, or every property with
/// what a new item holds, of each group only the first. Any other list copies the first item of its
/// default.
fn list_texts(
    protocol_id: &str,
    field: &CommFieldSchema,
    description: ItemDescription,
) -> ListTexts {
    let connections = lists_connections(field);
    let first_default = field
        .default
        .as_array()
        .and_then(|items| items.first())
        .cloned();
    let item_template = if !description.fields.is_empty() {
        Value::Object(
            description
                .fields
                .iter()
                .filter(|property| description.starts_with(property.id))
                .map(|property| {
                    (
                        property.id.to_owned(),
                        Value::String(property.start.to_owned()),
                    )
                })
                .collect(),
        )
    } else if description.item_type.is_some() {
        Value::String(String::new())
    } else {
        match first_default {
            Some(item) => item,
            None if connections => Value::Null,
            None => Value::String(String::new()),
        }
    };
    let empty_text = if connections {
        CONNECTIONS_EMPTY.to_owned()
    } else if field.id == "expose" && protocol_id == "opcua" {
        OPCUA_EXPOSE_EMPTY.to_owned()
    } else if field.id == "expose" {
        EXPOSE_EMPTY.to_owned()
    } else if field.id == "points" {
        POINTS_EMPTY.to_owned()
    } else if matches!(field.id, "input_points" | "output_points") {
        "Nothing".to_owned()
    } else {
        format!("No {} yet.", item_noun(field))
    };
    ListTexts {
        item_noun: item_noun(field),
        places: field.id == "modules",
        empty_text,
        item_template,
        item_type: description.item_type,
        item_fields: description.fields,
        item_one_of: description.one_of,
    }
}

/// What one item of the list `field` is called.
fn item_noun(field: &CommFieldSchema) -> String {
    let noun = match field.id {
        "connect" => "address",
        "tls_alpn" => "name",
        "points" | "expose" | "publish" | "writable" | "subscribe" => "variable",
        "plugin_versions" => "plugin",
        "input_points" | "output_points" => "value",
        "receive" | "transmit" => "message",
        "clients" => "allowed client",
        "producer_instances" => "ST producer block",
        "wan_allow_write" => "WAN write rule",
        "link_transports" => "link transport",
        "cpu_affinity" => "CPU index",
        "modules" => "terminal",
        "mock_inputs" => "practice input",
        "selected_channels" => "channel",
        _ => return label_noun(field.label),
    };
    noun.to_owned()
}

/// A label as the noun of one item: in the singular, with its acronyms kept in capitals and its
/// other words in lower case, such as `allowed client` for `Allowed clients`.
fn label_noun(label: &str) -> String {
    let phrase = label
        .split_whitespace()
        .map(|word| {
            if is_acronym(word) {
                word.to_owned()
            } else {
                word.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let noun = if let Some(stem) = phrase.strip_suffix("ies") {
        format!("{stem}y")
    } else if let Some(stem) = phrase.strip_suffix('s') {
        stem.to_owned()
    } else {
        phrase
    };
    if noun.is_empty() {
        "item".to_owned()
    } else {
        noun
    }
}

/// A word in capitals and digits with at least one letter, such as `TLS` or `CPU`.
fn is_acronym(word: &str) -> bool {
    word.chars().any(|character| character.is_ascii_uppercase())
        && word
            .chars()
            .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit())
}

#[cfg(test)]
mod tests;
