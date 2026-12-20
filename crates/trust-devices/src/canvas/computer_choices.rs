//! Computer discovery for the canvas and the standalone SSH commands (specification 25 §5.2).
//! Keep the first-seen order while a device is updated, and retire merged devices.

use serde::Deserialize;
use serde_json::{json, Value};

use super::computers::destination;
use crate::actions::runtimes::normalize_endpoint;

#[derive(Debug, Deserialize)]
pub(super) struct Search {
    lines: Vec<String>,
}

pub(super) fn choices(search: &Search) -> Value {
    let items = current(&search.lines)
        .devices
        .iter()
        .filter_map(|device| device.finds().iter().find_map(choice))
        .collect::<Vec<_>>();
    json!({ "items": items })
}

/// The latest device and source records in the CLI's discovery stream.
#[derive(Default)]
pub(super) struct Stream {
    pub(super) devices: Vec<Device>,
    pub(super) sources: Vec<Value>,
}

pub(super) struct Device {
    /// An opaque ID based on first appearance, stable across replacements and merges.
    pub(super) number: usize,
    pub(super) record: Value,
}

impl Device {
    pub(super) fn finds(&self) -> &[Value] {
        self.record["finds"].as_array().map_or(&[], Vec::as_slice)
    }
}

/// A device may have several ports and services. A replacement supersedes all previous finds.
pub(super) fn current(lines: &[String]) -> Stream {
    let mut stream = Stream::default();
    for (number, line) in lines.iter().enumerate() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(id) = event["id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        match event["event"].as_str() {
            Some("source") => {
                if let Some(previous) = stream.sources.iter_mut().find(|row| row["id"] == id) {
                    *previous = event;
                } else {
                    stream.sources.push(event);
                }
            }
            Some("device") => {
                if let Some(previous) = stream.devices.iter_mut().find(|row| row.record["id"] == id)
                {
                    previous.record = event;
                } else {
                    stream.devices.push(Device {
                        number,
                        record: event,
                    });
                }
            }
            Some("merged") => stream.devices.retain(|row| row.record["id"] != id),
            _ => {}
        }
    }
    stream
}

pub(super) fn serial_port(find: &Value) -> Option<(&str, String)> {
    let identity = &find["identity"];
    if find["protocol"] != "serial"
        || identity["bus"] != "usb"
        || !matches!(find.get("simulated"), None | Some(Value::Bool(false)))
    {
        return None;
    }
    let port = find["params"]["port"].as_str()?.trim();
    if port.is_empty()
        || port.chars().any(char::is_control)
        || identity.get("port").is_some_and(|record| record != port)
    {
        return None;
    }
    Some((port, normalize_endpoint(&format!("serial://{port}"))?))
}

/// Only list USB serial inventory, without opening a device, naming a PLC, or passing the
/// USB serial number or discovery ID to the picker (specification 25 §5.2).
pub(super) fn serial_choices(search: &Search) -> Value {
    let stream = current(&search.lines);
    let mut offered = std::collections::BTreeSet::new();
    let mut items = Vec::new();
    for find in stream.devices.iter().flat_map(Device::finds) {
        let Some((port, endpoint)) = serial_port(find) else {
            continue;
        };
        if !offered.insert(port) {
            continue;
        }
        let usb = &find["identity"]["usb"];
        let words = ["manufacturer", "product"]
            .into_iter()
            .filter_map(|key| usb[key].as_str().map(str::trim))
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>();
        let description = if words.is_empty() {
            "USB serial port".to_owned()
        } else {
            words.join(" ")
        };
        items.push(json!({"label":port, "description":description, "endpoint":endpoint}));
    }
    json!({"items":items})
}

pub(super) fn choice(find: &Value) -> Option<Value> {
    if find["protocol"] != "computer" {
        return None;
    }
    let ssh = destination(find["params"]["ssh"].as_str()?)?;
    let identity = &find["identity"];
    let address = identity["address"].as_str();
    let label = identity["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or(address)
        .unwrap_or(&ssh);
    // USB product descriptors can use underscores between model words. Keep DNS
    // names and the address used for sign-in exactly as advertised.
    let label = if identity["via"] == "usb_network" {
        label.replace('_', " ")
    } else {
        label.to_owned()
    };
    let mut item = json!({ "label": label, "ssh": ssh });
    if let Some(address) = address {
        item["description"] = json!(address);
    }
    if let Some(detail) = identity["ssh"].as_str() {
        item["detail"] = json!(detail);
    }
    Some(item)
}

/// A port can be a candidate for the firmware command only when both IDs match a chip
/// supported by that command. The installer confirms the actual chip before writing.
pub(super) fn firmware_choices(search: &Search) -> Value {
    let Some(chip) = crate::view::chips::all()
        .iter()
        .find(|chip| chip.identity.name == "esp32c6")
    else {
        return json!({"items":[]});
    };
    let expected = chip.identity.usb_bootloader;
    let stream = current(&search.lines);
    let mut offered = std::collections::BTreeSet::new();
    let mut items = Vec::new();
    for find in stream.devices.iter().flat_map(Device::finds) {
        let Some((port, _)) = serial_port(find) else {
            continue;
        };
        let usb = &find["identity"]["usb"];
        if usb["vid"].as_u64() == Some(u64::from(expected.vid))
            && usb["pid"].as_u64() == Some(u64::from(expected.pid))
            && offered.insert(port)
        {
            items.push(json!({
                "label":chip.identity.model, "description":port, "chip":chip.identity.name, "port":port
            }));
        }
    }
    json!({"items":items})
}
