//! The summary of a connection's settings (specification 25 §5.2, §5.4 and §5.9): one row for
//! each field of the protocol's catalog entry that the protocol's summary shows and that its
//! `visible_when` does not hide, under the label of its form, with choices, lists, points and allowed
//! clients in words. What the form keeps under `More settings` is told only when it is not as usual. A
//! secret field says only whether it is set, and a key that names a secret is left out of every list.

use serde_json::{Map, Value};
use trust_runtime::bundle_builder::io_variables::{bus_channels, modbus_values};
use trust_runtime::io::params_toml;

use super::{row, servers};
use crate::panes::forms::{self, CatalogField, CatalogProtocol};
use crate::texts::connections as texts;
use crate::topology::Endpoint;
use crate::view::states;
use crate::view::types::Row;

/// The fields that the ADS server's summary shows (specification 25 §5.4).
const ADS_SERVER_SUMMARY: [&str; 9] = [
    "listen",
    "ams_net_id",
    "ads_port",
    "insecure_transport",
    "writes_enabled",
    "expose",
    "writable",
    "allow_unpinned_clients",
    "clients",
];

/// The fields that the OPC UA server's summary shows.
const OPCUA_SERVER_SUMMARY: [&str; 7] = [
    "listen",
    "endpoint_path",
    "namespace_uri",
    "expose",
    "security_policy",
    "security_mode",
    "allow_anonymous",
];

/// The words in a key that name a secret.
const SECRET_WORDS: [&str; 3] = ["password", "token", "secret"];

/// The value of a field: the connection's own when its settings have the key, else the
/// catalog's default.
fn value_of<'a>(field: &'a CatalogField, params: Option<&'a Value>) -> Option<&'a Value> {
    params
        .and_then(|params| params.get(&field.id))
        .or(Some(&field.default))
}

/// Whether the program stops when the device fails, as its setting `on_error` says.
pub(super) fn stops_the_program(endpoint: &Endpoint, schema: Option<&CatalogProtocol>) -> bool {
    endpoint.health == "error"
        && schema
            .and_then(|schema| schema.field("on_error"))
            .and_then(|field| value_of(field, endpoint.params.as_ref()))
            .is_some_and(|policy| policy == "fault")
}

/// Whether the summary of `protocol` shows the field `field`: the servers show their allowlists,
/// every other protocol all its fields. A connection that is turned off says so in its state.
pub(super) fn summary_fields(protocol: &str, field: &str) -> bool {
    match protocol {
        _ if field == "enabled" => false,
        "ads_server" => ADS_SERVER_SUMMARY.contains(&field),
        "opcua" => OPCUA_SERVER_SUMMARY.contains(&field),
        _ => true,
    }
}

/// Whether the summary shows the field also while it is as usual, though the form keeps it under `More
/// settings`: how many channels of a bus the program gets (specification 25 §5.4).
fn always_told(protocol: &str, field: &str) -> bool {
    (protocol, field) == ("ethercat", "selected_channels")
}

/// The rows of the settings: each shown field with a value, under the label of its form.
pub(super) fn summary_rows(
    protocol: &str,
    schema: &CatalogProtocol,
    params: Option<&Value>,
) -> Vec<Row> {
    let empty = Map::new();
    let values = params.and_then(Value::as_object).unwrap_or(&empty);
    schema
        .fields
        .iter()
        .filter(|field| {
            let usual = value_of(field, params) == Some(&field.default);
            summary_fields(protocol, &field.id)
                && (always_told(protocol, &field.id) || !(field.advanced && usual))
                && forms::visible(schema, field, values)
        })
        .filter_map(|field| {
            let value = field_value(protocol, schema, field, params);
            if value.is_empty() {
                return None;
            }
            let (label, value) = with_unit(&field.label, value);
            let wide = value.contains('\n');
            Some(Row {
                wide,
                ..row(label, value)
            })
        })
        .collect()
}

/// A number with the unit that its label holds in brackets: `Timeout (ms)` and `500` read `Timeout` and
/// `500 ms`.
fn with_unit(label: &str, value: String) -> (&str, String) {
    let unit = label
        .strip_suffix(')')
        .and_then(|label| label.rsplit_once(" ("));
    match unit {
        Some((name, unit)) if value.parse::<f64>().is_ok() => (name, format!("{value} {unit}")),
        _ => (label, value),
    }
}

/// The summary value of a field of the protocol `schema`: lists, points and allowed clients in
/// words, what the OPC UA server offers with its limit, a secret only as set or not, a switch as `On`
/// or `Off`, a choice by its name, and an empty list as `None`.
fn field_value(
    protocol: &str,
    schema: &CatalogProtocol,
    field: &CatalogField,
    params: Option<&Value>,
) -> String {
    let value = value_of(field, params);
    if field.secret {
        return secret_value(protocol, value);
    }
    match (protocol, field.id.as_str()) {
        (_, "connections") => connection_lines(value),
        ("ads_server", "clients") => servers::ads_server_clients(value, params),
        ("ads_server", "expose" | "writable") => servers::published_globals(value),
        ("opcua", "expose") => {
            let max_nodes = schema
                .field("max_nodes")
                .map(|max_nodes| scalar(value_of(max_nodes, params)))
                .unwrap_or_default();
            servers::published_variables(value, &max_nodes)
        }
        ("modbus_tcp", "input_points") => modbus_values_of(params, 0),
        ("modbus_tcp", "output_points") => modbus_values_of(params, 1),
        ("ethercat", "adapter") if states::is_made_up(protocol, params) => {
            texts::WITHOUT_HARDWARE.to_owned()
        }
        ("ethercat", "modules") => ethercat_terminals(value),
        ("ethercat", "selected_channels") => ethercat_channels(params),
        ("ethercat", "mock_inputs") => {
            let frames = array_of(value);
            if frames.is_empty() {
                texts::NONE.to_owned()
            } else {
                texts::mock_frames(frames.len())
            }
        }
        _ => plain_value(field, value),
    }
}

/// A value of no special field: a list and a table entry by entry, a switch as `On` or `Off`, and a
/// choice by its name.
fn plain_value(field: &CatalogField, value: Option<&Value>) -> String {
    let text = text_of(value);
    match field.field_type.as_str() {
        "json_array" => {
            let entries = array_of(value);
            if entries.iter().any(Value::is_object) {
                texts::one_in_a_line(entries.iter().map(entry_line))
            } else {
                texts::listed(
                    &entries
                        .iter()
                        .map(|entry| scalar(Some(entry)))
                        .collect::<Vec<_>>(),
                )
            }
        }
        "json_object" => {
            let entries = value.and_then(Value::as_object).into_iter().flatten();
            let entries = entries.filter(|(key, _)| !names_secret(key));
            let entries = entries.map(|(from, to)| texts::becomes(from, &scalar(Some(to))));
            texts::listed(&entries.collect::<Vec<_>>())
        }
        "boolean" | "bool" => switch(value).map_or(text, str::to_owned),
        _ => field.option_labels.get(&text).cloned().unwrap_or(text),
    }
}

/// An entry of a list, such as a pin, a line of a card or a message: what it is in the program and what it is on
/// the device, as `%IX0.0: pin 17`. A message of a CAN bus is known by its ID.
fn entry_line(entry: &Value) -> String {
    let text = |key: &str| non_empty(scalar(entry.get(key)));
    let id = || match count_of(entry.get("id")) {
        Some(id) => Some(format!("0x{id:X}")),
        None => text("id"),
    };
    let named = || ["var", "tag", "address", "name"].into_iter().find_map(text);
    let line = text("line").or_else(|| text("pin"));
    let device = line.map(|line| match line.parse::<u32>() {
        Ok(_) => texts::pin(&line),
        Err(_) => line,
    });
    let parts = [id(), named(), device.or_else(|| text("topic"))];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    if parts.is_empty() {
        texts::UNNAMED.to_owned()
    } else {
        parts.join(": ")
    }
}

/// `On` or `Off` for a switch's value.
fn switch(value: Option<&Value>) -> Option<&'static str> {
    let on = match value? {
        Value::Bool(on) => *on,
        Value::String(text) if text.trim().eq_ignore_ascii_case("true") => true,
        Value::String(text) if text.trim().eq_ignore_ascii_case("false") => false,
        _ => return None,
    };
    Some(if on { texts::ON } else { texts::OFF })
}

/// A secret's value: never shown, only whether it is set (specification 25 §5.9). A runtime's report leaves
/// the secret of its mesh out, set or not, so nothing is said of it then.
fn secret_value(protocol: &str, value: Option<&Value>) -> String {
    let shown = match (text_of(value).is_empty(), protocol) {
        (false, _) => texts::SECRET_SET,
        (true, "mesh") => "",
        (true, _) => texts::SECRET_NOT_SET,
    };
    shown.to_owned()
}

/// A value as the form shows it: nothing for a missing or null value, the text of a string, and
/// JSON for anything else, without the keys that name a secret.
pub(super) fn text_of(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => without_secrets(other).to_string(),
    }
}

/// A scalar as text, trimmed: nothing for a missing or null value.
pub(super) fn scalar(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(other) => without_secrets(other).to_string(),
    }
}

/// `text` unless it is empty.
pub(super) fn non_empty(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

/// The items of a list value, also when it is written as JSON text.
pub(super) fn array_of(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::String(text)) if text.trim_start().starts_with('[') => {
            serde_json::from_str(text).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

/// A copy of `value` without the keys that name a secret, at any depth.
fn without_secrets(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .filter(|(key, _)| !names_secret(key))
                .map(|(key, value)| (key.clone(), without_secrets(value)))
                .collect::<Map<String, Value>>(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_secrets).collect()),
        other => other.clone(),
    }
}

fn names_secret(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    SECRET_WORDS.iter().any(|word| key.contains(word))
}

/// A list of connections, one line each: its name, address and ADS identity, then a line for
/// each of its points (specification 25 §5.4).
fn connection_lines(value: Option<&Value>) -> String {
    array_of(value)
        .iter()
        .enumerate()
        .map(|(index, connection)| connection_line(index, connection))
        .collect::<Vec<_>>()
        .join("\n")
}

fn connection_line(index: usize, connection: &Value) -> String {
    let fallback = || texts::numbered(texts::CONNECTION_NOUN, index + 1);
    let Some(entry) = connection.as_object() else {
        return fallback();
    };
    let mut head = vec![non_empty(scalar(entry.get("name"))).unwrap_or_else(fallback)];
    head.extend(
        ["endpoint_url", "host", "address", "broker"]
            .iter()
            .map(|key| scalar(entry.get(*key)))
            .find(|address| !address.is_empty()),
    );
    head.extend(ads_identity(connection));
    let head = head.join(" · ");
    let points: Vec<String> = entry
        .get("points")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|point| point.is_object())
        .map(point_line)
        .filter(|line| !line.is_empty())
        .map(|line| format!("- {line}"))
        .collect();
    if points.is_empty() {
        head
    } else {
        format!("{head}\n{}", points.join("\n"))
    }
}

/// The AMS Net ID and the ADS port of an ADS connection.
fn ads_identity(connection: &Value) -> Vec<String> {
    let text = |key: &str| non_empty(scalar(connection.get(key)));
    let net_id = text("ams_net_id").or_else(|| text("target_net_id"));
    let port = text("ams_port");
    net_id
        .map(|net_id| texts::ams_net_id(&net_id))
        .into_iter()
        .chain(port.map(|port| texts::ads_port(&port)))
        .collect()
}

/// What a point becomes in Structured Text and where it comes from (`point_line`), such as
/// `TankLevel (%IW0) ← ns=2;s=Tank · REAL · read`.
pub(super) fn point_line(point: &Value) -> String {
    let text = |key: &str| scalar(point.get(key));
    let name = ["var", "address", "name"]
        .into_iter()
        .map(text)
        .find(|name| !name.is_empty())
        .unwrap_or_default();
    let address = text("address");
    let source = point_source(point);
    let meta = [
        text("type"),
        non_empty(text("access")).unwrap_or_else(|| text("direction")),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    if name.is_empty() && source.is_empty() {
        return String::new();
    }
    let mut line = if name.is_empty() {
        texts::UNNAMED.to_owned()
    } else {
        name.clone()
    };
    if !address.is_empty() && address != name {
        line = format!("{line} ({address})");
    }
    if !source.is_empty() {
        line = format!("{line} ← {source}");
    }
    if !meta.is_empty() {
        line = format!("{line} · {meta}");
    }
    line
}

/// Where a point comes from: its node, symbol, register, topic, channel, tag or index.
fn point_source(point: &Value) -> String {
    let text = |key: &str| scalar(point.get(key));
    for key in ["node_id", "symbol"] {
        let source = text(key);
        if !source.is_empty() {
            return source;
        }
    }
    if point.get("register").is_some() {
        return texts::register(&text("register"));
    }
    for key in ["topic", "channel", "tag"] {
        let source = text(key);
        if !source.is_empty() {
            return source;
        }
    }
    if point.get("index").is_some() {
        return texts::index(&text("index"));
    }
    String::new()
}

/// What the program reads from a Modbus device (`way` 0) or writes there (1), a line for each value; a device
/// whose file has no list exchanges all of it. Nothing where the settings have a mistake.
fn modbus_values_of(params: Option<&Value>, way: usize) -> String {
    let values = params
        .and_then(params_toml)
        .and_then(|params| modbus_values(&params));
    match values.as_ref().map(|values| &values[way]) {
        None => String::new(),
        Some(None) => texts::EVERYTHING[way].to_owned(),
        Some(Some(values)) if values.is_empty() => texts::NOTHING.to_owned(),
        Some(Some(values)) => texts::values(
            values
                .iter()
                .map(|value| (value.called.as_str(), value.register.as_str())),
        ),
    }
}

/// The terminals of an `EtherCAT` bus in their order, a line for each: its name, its place on the bus,
/// counted from 0, and its channels.
fn ethercat_terminals(value: Option<&Value>) -> String {
    let terminals = array_of(value);
    if terminals.is_empty() {
        return texts::NONE.to_owned();
    }
    let lines = terminals.iter().enumerate().map(|(index, terminal)| {
        let model = non_empty(scalar(terminal.get("model")))
            .unwrap_or_else(|| texts::numbered(texts::TERMINAL_NOUN, index + 1));
        let place = non_empty(scalar(terminal.get("slot"))).unwrap_or_else(|| index.to_string());
        let channels = count_of(terminal.get("channels"));
        let channels = channels.and_then(|channels| usize::try_from(channels).ok());
        texts::terminal(&model, &place, channels)
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// A count, also when it is written as text.
pub(super) fn count_of(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// How many channels of an `EtherCAT` bus the program gets. Nothing where the settings have a mistake.
fn ethercat_channels(params: Option<&Value>) -> String {
    params
        .and_then(params_toml)
        .and_then(|params| bus_channels(&params))
        .map(|(chosen, all)| texts::channels(chosen, all))
        .unwrap_or_default()
}
