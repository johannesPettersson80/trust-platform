//! The words of the add picker and of the setup forms, which the communication catalog carries
//! (specification 11, "Communication schema, capabilities, and Test"; specification 25 §5.4 and
//! §5.9). The tools show these words instead of keeping a copy of them.
//!
//! - `PICKER_GROUPS`: the picker's groups in their canonical order, each with the protocols it
//!   holds, in their order.
//! - `picker_entry`: a protocol's entry in the picker, with the picker's title, badge and
//!   purpose. The protocol's own title and purpose stay the words of its form. `discovery` has
//!   none: the runtime discovery settings are edited from a runtime's `Runtime discovery`
//!   connection, not added as a protocol card.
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
    /// Whether the picker shows it only on request.
    advanced: bool,
    /// The protocols it holds, in their order.
    protocols: &'static [&'static str],
}

/// The add picker's groups, in their canonical order (specification 25 §5.9).
pub(super) const PICKER_GROUPS: [PickerGroup; 5] = [
    PickerGroup {
        id: "devices_io",
        label: "Devices and I/O",
        advanced: false,
        protocols: &[
            "modbus_tcp",
            "ethercat",
            "gpio",
            "analog",
            "pwm",
            "counter",
            "can",
            "simulated",
            "loopback",
        ],
    },
    PickerGroup {
        id: "read_tags",
        label: "Read tags from another PLC or server",
        advanced: false,
        protocols: &["opcua_client", "ads", "s7", "enip"],
    },
    PickerGroup {
        id: "share_values",
        label: "Share truST values",
        advanced: false,
        protocols: &["opcua", "ads_server"],
    },
    PickerGroup {
        id: "messages",
        label: "Send and receive messages",
        advanced: false,
        protocols: &["mqtt"],
    },
    PickerGroup {
        id: "advanced",
        label: "Advanced integrations",
        advanced: true,
        protocols: &["mesh", "openot", "realtime_t0", "runtime_cloud"],
    },
];

/// A protocol's entry in the add picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct PickerEntry {
    /// The entry's title.
    title: &'static str,
    /// Its badge.
    badge: &'static str,
    /// What the protocol is for, in the picker's words.
    purpose: &'static str,
}

/// The picker entry of `protocol`. `discovery` has none, and neither has a protocol that no
/// group holds.
pub(super) fn picker_entry(protocol: &str) -> Option<PickerEntry> {
    let (title, badge, purpose) = match protocol {
        "modbus_tcp" => ("Modbus", "MB", "Drives, meters, remote I/O and other PLCs."),
        "ethercat" => (
            "EtherCAT",
            "EC",
            "Drives, terminals and remote I/O on EtherCAT.",
        ),
        "gpio" => (
            "GPIO",
            "IO",
            "The pins of a Raspberry Pi or another Linux board.",
        ),
        "analog" => (
            "Analog I/O",
            "AN",
            "Voltages at the analog lines of a board.",
        ),
        "pwm" => (
            "PWM outputs",
            "PWM",
            "Dim, heat or drive a motor by switching fast.",
        ),
        "counter" => ("Counters", "CNT", "Count pulses, or follow an encoder."),
        "can" => (
            "CAN",
            "CAN",
            "Messages of drives, sensors and vehicles on a CAN bus.",
        ),
        "simulated" => (
            "Simulated I/O",
            "SIM",
            "Practise and test without hardware.",
        ),
        "loopback" => (
            "Loopback I/O",
            "LOOP",
            "Copies outputs back to inputs, for a quick check.",
        ),
        "opcua_client" => (
            "OPC UA client",
            "UA IN",
            "Read and write tags of another OPC UA server.",
        ),
        "ads" => (
            "ADS client",
            "ADS IN",
            "Read and write tags of a TwinCAT PLC.",
        ),
        "s7" => (
            "Siemens S7",
            "S7",
            "Read and write values of an S7-300, 400, 1200 or 1500.",
        ),
        "enip" => (
            "EtherNet/IP",
            "EIP",
            "Read and write tags of a Rockwell Logix controller.",
        ),
        "opcua" => (
            "OPC UA server",
            "UA OUT",
            "Let SCADA, HMI and historians read this runtime.",
        ),
        "ads_server" => (
            "ADS server",
            "ADS OUT",
            "Let a TwinCAT PLC read this runtime.",
        ),
        "mqtt" => (
            "MQTT broker",
            "MQTT",
            "Send and receive values through an MQTT broker.",
        ),
        "mesh" => ("Mesh", "MESH", "Share variables with other truST runtimes."),
        "openot" => (
            "OpenOT",
            "OT",
            "Publish what happens in this runtime for OpenOT.",
        ),
        "realtime_t0" => (
            "Realtime T0",
            "RT",
            "Give the cycle real-time priority on its computer.",
        ),
        "runtime_cloud" => (
            "Runtime cloud",
            "CLOUD",
            "Decide what other sites may write here.",
        ),
        _ => return None,
    };
    Some(PickerEntry {
        title,
        badge,
        purpose,
    })
}

/// The words and the seed of a `json_array` field's list editor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct ListTexts {
    /// What one item is called.
    item_noun: String,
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
    "Nothing is published yet. Choose variables of your program, or type a pattern such as global.*.";

/// The empty text of an OPC UA server's patterns: with none, the server publishes every variable,
/// at most `max_nodes` (specification 11, "OPC UA server surface, security, and cold start").
const OPCUA_EXPOSE_EMPTY: &str = "Every variable is published. Choose some to publish only those.";

/// The empty text of the values that a PLC gives the program.
const POINTS_EMPTY: &str = "No variable yet. Add one for each value that your program needs.";

/// Gives `protocol` its picker entry, its `enum` fields the labels of their options, and its
/// `json_array` fields their list texts.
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
        if field.field_type == "json_array" {
            let list = list_texts(protocol_id, field, item_description(protocol_id, id));
            field.list = Some(list);
        }
    }
}

/// The label of `option` of the field `field`; an option without a product label reads as its
/// value.
fn option_label(field: &str, option: &'static str) -> &'static str {
    match (field, option) {
        ("on_error", "fault") => "Stop with a fault",
        ("on_error", "warn") => "Go on and warn",
        ("on_error", "ignore") => "Go on",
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
    } else {
        format!("No {} yet.", item_noun(field))
    };
    ListTexts {
        item_noun: item_noun(field),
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
        "connect" => "peer address",
        "points" => "variable",
        "receive" | "transmit" => "message",
        "clients" => "allowed client",
        "producer_instances" => "ST producer block",
        "wan_allow_write" => "WAN write rule",
        "link_transports" => "link transport",
        "cpu_affinity" => "CPU index",
        "expose" => "global",
        "modules" => "module",
        "mock_inputs" => "mock frame",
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
