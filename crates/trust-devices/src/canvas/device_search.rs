//! Temporary equipment on the canvas from one local discovery stream (§§2, 5.2, 5.14).
//! The search service owns device identity. A card offers only a review step and its
//! explicit destination. No raw device key, USB serial number or login crosses this boundary.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{json, Map, Value};
use trust_runtime::search::SourceId;

use super::ads_tags;
use super::computer_choices::{choice, current, serial_port, Device};
use super::computers::{read, Computer};
use crate::actions::runtimes::normalize_endpoint;
use crate::texts::discover as texts;
use crate::view::{discover_ads, discover_context, discover_names, health};

#[derive(Debug, Deserialize)]
pub(super) struct Search {
    lines: Vec<String>,
    #[serde(default)]
    computers: Vec<Value>,
    #[serde(default)]
    endpoints: Vec<String>,
    #[serde(default)]
    add_options: BTreeMap<String, Value>,
}

pub(super) fn preview(search: &Search) -> Value {
    let stream = current(&search.lines);
    let computers = read(&search.computers);
    let saved: BTreeSet<_> = search
        .endpoints
        .iter()
        .chain(computers.iter().flat_map(|computer| &computer.endpoints))
        .filter_map(|endpoint| normalize_endpoint(endpoint))
        .collect();
    let cards: Vec<_> = stream
        .devices
        .iter()
        .filter_map(|device| card(device, &computers, &saved, &search.add_options))
        .collect();
    let sources: Vec<_> = stream.sources.iter().filter_map(source).collect();
    json!({ "cards":cards, "sources":sources })
}

fn source(row: &Value) -> Option<Value> {
    let id = discover_names::known_source(row["id"].as_str()?)?;
    let count = row["count"].as_u64().and_then(|n| u32::try_from(n).ok());
    let status = match row["state"].as_str()? {
        "searching" => texts::SEARCHING.to_owned(),
        "found" => texts::found(count?),
        "skipped" => format!(
            "skipped · {}",
            text(&row["reason"]).unwrap_or(texts::SKIPPED_WITHOUT_REASON)
        ),
        "timed_out" | "cancelled" => {
            let state = if row["state"] == "timed_out" {
                texts::TIMED_OUT
            } else {
                texts::CANCELLED
            };
            match count {
                Some(n) if n > 0 => format!("{state} · {}", texts::found(n)),
                _ => state.to_owned(),
            }
        }
        _ => return None,
    };
    Some(json!({"label":texts::source_name(id.as_str()),"status":status}))
}

pub(super) fn text(value: &Value) -> Option<&str> {
    let s = value.as_str()?.trim();
    let lower = s.to_ascii_lowercase();
    (!s.is_empty()
        && !s.chars().any(char::is_control)
        && !["@", "password=", "token=", "secret=", "private_key="]
            .into_iter()
            .any(|key| lower.contains(key)))
    .then_some(s)
}

fn protocol(find: &Value) -> Option<SourceId> {
    if !matches!(find.get("simulated"), None | Some(Value::Bool(false))) {
        return None;
    }
    let id = discover_names::known_source(find["protocol"].as_str()?)?;
    if id == SourceId::Serial && serial_port(find).is_none() {
        return None;
    }
    if id == SourceId::Computer && choice(find).is_none() {
        return None;
    }
    if discover_ads::unanswered(id.as_str(), &find["params"]) {
        return None;
    }
    Some(id)
}

fn protocol_label(id: SourceId, find: &Value) -> String {
    match id {
        SourceId::TrustRuntime => "truST runtime".to_owned(),
        // The computer search also reports announcements and USB networks that did
        // not answer an SSH identification request.
        SourceId::Computer
            if find["confidence"] == "confirmed"
                && text(&find["identity"]["ssh"]).is_some_and(|id| id.starts_with("SSH-")) =>
        {
            "SSH".to_owned()
        }
        SourceId::Computer => "Computer".to_owned(),
        SourceId::Serial => "Serial".to_owned(),
        _ => texts::source_name(id.as_str()),
    }
}

pub(super) fn runtime_endpoint(find: &Value) -> Option<String> {
    let raw =
        text(&find["identity"]["control"]).or_else(|| text(&find["params"]["control_endpoint"]))?;
    let endpoint = normalize_endpoint(raw)?;
    (endpoint.starts_with("tcp://") || endpoint.starts_with("tls://")).then_some(endpoint)
}

fn title(finds: &[(SourceId, &Value)]) -> Option<String> {
    // An mDNS announcement can precede the computer's USB network record.
    // The program name must never replace the computer on its own Add host card.
    if let Some(name) = finds.iter().find_map(|(source, find)| {
        if *source != SourceId::Computer {
            return None;
        }
        let identity = &find["identity"];
        let name = text(&identity["name"])?;
        Some(if identity["via"] == "usb_network" {
            name.replace('_', " ")
        } else {
            name.to_owned()
        })
    }) {
        return Some(name);
    }
    for key in [
        "name",
        "computer_name",
        "application_name",
        "model",
        "product",
        "vendor_name",
        "chip_label",
    ] {
        for (_, find) in finds {
            let identity = &find["identity"];
            for record in [identity, &identity["usb"]] {
                let Some(name) = text(&record[key]) else {
                    continue;
                };
                if identity["via"] == "usb_network" {
                    return Some(name.replace('_', " "));
                }
                if matches!(key, "product" | "model")
                    && let Some(maker) = text(&record["manufacturer"])
                    && !name.to_lowercase().contains(&maker.to_lowercase())
                {
                    return Some(format!("{maker} {name}"));
                }
                return Some(name.to_owned());
            }
        }
    }
    None
}

fn transport(finds: &[(SourceId, &Value)]) -> &'static str {
    let has = |source| finds.iter().any(|(id, _)| *id == source);
    let medium = |name| {
        finds.iter().any(|(_, find)| {
            let identity = &find["identity"];
            [&identity["via"], &identity["medium"]]
                .into_iter()
                .filter_map(text)
                .any(|s| s.eq_ignore_ascii_case(name))
        })
    };
    if medium("usb_network") {
        "USB network"
    } else if has(SourceId::Serial) {
        "USB serial"
    } else if has(SourceId::Usb) {
        "USB"
    } else if has(SourceId::Bluetooth) {
        "Bluetooth LE"
    } else if medium("ethernet") {
        "Ethernet"
    } else if medium("wifi") || medium("wi-fi") {
        "Wi-Fi"
    } else {
        "Network"
    }
}

fn evidence(card: &mut Value, device: &Device, finds: &[(SourceId, &Value)]) {
    let mut details = Vec::new();
    let mut seen = device.record["last_seen_ms"].as_u64().unwrap_or_default();
    for (source, find) in finds {
        if let Some(ms) = find["last_seen_ms"].as_u64() {
            seen = seen.max(ms);
        }
        if let (Some(method), Ok(confidence)) = (
            text(&find["source"]),
            serde_json::from_value(find["confidence"].clone()),
        ) {
            let method = texts::discovery_source(method);
            let confidence = health::confidence_word(confidence);
            let name = protocol_label(*source, find);
            push_unique(&mut details, format!("{name} · {method} · {confidence}"));
        }
        for warning in array(&find["warnings"]).iter().filter_map(text) {
            let private = ["runtime_ids", "usb_serials"]
                .into_iter()
                .flat_map(|key| array(&device.record[key]))
                .chain([
                    &find["identity"]["usb"]["serial_number"],
                    &find["identity"]["serial_number"],
                ])
                .filter_map(Value::as_str)
                .any(|id| !id.is_empty() && warning.contains(id));
            if !private {
                push_unique(&mut details, warning.to_owned());
            }
        }
    }
    if !details.is_empty() {
        card["details"] = json!(details);
    }
    if seen > 0 {
        card["seenMs"] = json!(seen);
    }
}

fn computer(
    finds: &[(SourceId, &Value)],
    computers: &[Computer],
    addresses: &mut Vec<String>,
    actions: &mut Vec<Value>,
    notes: &mut Vec<&str>,
) -> bool {
    let targets: Vec<_> = finds.iter().filter_map(|(_, find)| choice(find)).collect();
    let Some(ssh) = targets.iter().find_map(|item| item["ssh"].as_str()) else {
        return false;
    };
    addresses.push(ssh.strip_suffix(":22").unwrap_or(ssh).to_owned());
    if targets
        .iter()
        .any(|target| computers.iter().any(|saved| target["ssh"] == saved.ssh))
    {
        notes.push("Already on canvas");
    } else {
        actions.push(json!({"label":"Add host","kind":"computer","ssh":ssh}));
    }
    true
}

fn card(
    device: &Device,
    computers: &[Computer],
    saved: &BTreeSet<String>,
    options: &BTreeMap<String, Value>,
) -> Option<Value> {
    let finds: Vec<_> = device
        .finds()
        .iter()
        .filter_map(|find| Some((protocol(find)?, find)))
        .collect();
    let (first, find) = finds.first()?;
    let id = format!("device-{}", device.number);
    let label = title(&finds).unwrap_or_else(|| protocol_label(*first, find));
    let mut protocols = Vec::new();
    let mut addresses = Vec::new();
    let mut actions = Vec::new();
    let mut notes = Vec::new();
    let mut services = Vec::new();
    let has_computer = computer(&finds, computers, &mut addresses, &mut actions, &mut notes);
    let via = transport(&finds);
    for (source, find) in &finds {
        let mut description = protocol_label(*source, find);
        if has_computer
            && *source == SourceId::TrustRuntime
            && let Some(name) = text(&find["identity"]["name"])
        {
            description.push(' ');
            description.push_str(name);
        }
        push_unique(&mut protocols, description);
        match source {
            SourceId::Computer | SourceId::Usb | SourceId::Bluetooth => {}
            SourceId::Serial => {
                let (port, endpoint) = serial_port(find)?;
                push_unique(&mut addresses, port.to_owned());
                if !has_computer {
                    connect(&endpoint, saved, &mut actions, &mut notes);
                    if !saved.contains(&endpoint) {
                        push_unique(&mut notes, "USB serial port. Runtime not confirmed.");
                    }
                }
            }
            SourceId::TrustRuntime => {
                if let Some(endpoint) = runtime_endpoint(find) {
                    push_unique(
                        &mut addresses,
                        endpoint
                            .strip_prefix("tcp://")
                            .unwrap_or(&endpoint)
                            .to_owned(),
                    );
                    connect(&endpoint, saved, &mut actions, &mut notes);
                } else {
                    push_unique(&mut notes, "No control address advertised.");
                }
            }
            _ => {
                if let Some(candidate) = service(*source, find, &id, services.len(), &label) {
                    let params = &candidate["params"];
                    if let Some(address) = [
                        "broker",
                        "address",
                        "host",
                        "endpoint_url",
                        "adapter",
                        "chip",
                    ]
                    .iter()
                    .find_map(|key| text(&params[*key]))
                    {
                        push_unique(&mut addresses, address.to_owned());
                    }
                    services.push(candidate);
                }
            }
        }
    }
    if addresses.is_empty() {
        if let Some(address) = device.record["addresses"]
            .as_array()
            .and_then(|rows| rows.iter().find_map(text))
        {
            addresses.push(address.to_owned());
        } else {
            addresses.push("No address reported".to_owned());
        }
    }
    service_actions(&services, options, &mut actions, &mut notes);
    let mut card = json!({"id":id,"label":label,"address":addresses.join(" · "),
        "via":via,"protocols":protocols,"actions":actions});
    if !notes.is_empty() {
        card["note"] = json!(notes.join(" · "));
    }
    evidence(&mut card, device, &finds);
    Some(card)
}

fn push_unique<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn connect(
    endpoint: &str,
    saved: &BTreeSet<String>,
    actions: &mut Vec<Value>,
    notes: &mut Vec<&str>,
) {
    if saved.contains(endpoint) {
        push_unique(notes, "Already on canvas");
    } else {
        push_unique(
            actions,
            json!({"label":"Connect…","kind":"connect","endpoint":endpoint}),
        );
    }
}

/// A preview needs only the public fields that prefill this connection. Never forward a
/// discovery payload verbatim (it can include route tables or third-party metadata).
fn service(source: SourceId, find: &Value, id: &str, index: usize, label: &str) -> Option<Value> {
    let protocol = discover_context::schema_id(source)?;
    let fields: &[&str] = match source {
        SourceId::Ads => &["host", "ams_net_id", "ams_port", "tcp_port"],
        SourceId::ModbusTcp => &["address", "unit_id"],
        SourceId::Mqtt => &["broker", "tls"],
        SourceId::Opcua => &["endpoint_url", "security_mode", "security_policy", "auth"],
        SourceId::Gpio => &["chip", "line", "direction"],
        SourceId::Ethercat => &["adapter", "slot", "input_bytes", "output_bytes"],
        _ => return None,
    };
    let raw = &find["params"];
    if raw["unsupported"] == true || find["identity"]["unsupported"] == true {
        return None;
    }
    let mut params = Map::new();
    for &field in fields {
        let value = &raw[field];
        if field == "auth" && !matches!(value.as_str(), Some("anonymous" | "username")) {
            continue;
        }
        if value.is_boolean() || value.is_number() || text(value).is_some() {
            params.insert(field.to_owned(), value.clone());
        }
    }
    text(params.get(fields[0])?)?;
    if source == SourceId::Ads {
        let ports = discover_ads::responding_ports(raw);
        let port = ads_tags::ads_port(&raw["ams_port"])
            .filter(|port| ports.contains(port))
            .or_else(|| ports.first().copied())?;
        params.insert(
            "name".to_owned(),
            json!(text(&raw["name"]).unwrap_or(label)),
        );
        params.insert("ams_port".to_owned(), json!(port));
        params.insert("responding_ads_ports".to_owned(), json!(ports));
    }
    let method = text(&find["source"]).unwrap_or("scan");
    let confidence = text(&find["confidence"]).unwrap_or("unavailable");
    Some(json!({
        "id":format!("{id}-{index}"),"protocol":protocol,"label":label,
        "params":params,"source":method,"confidence":confidence
    }))
}

fn preview_ads(candidate: &mut Value, routes: &Value) -> bool {
    let Some(params) = candidate["params"].as_object_mut() else {
        return false;
    };
    let matching: Vec<_> = ads_tags::device_connections(routes, params)
        .into_iter()
        .filter_map(|item| ads_tags::preview_route(&Value::Object(item.clone())))
        .collect();
    if matching.is_empty() {
        return false;
    }
    let connections = Value::Array(matching);
    let imported = ads_tags::imported_selections(&connections, params);
    params.insert("imported_ads_symbols".to_owned(), json!(imported));
    params.insert("connections".to_owned(), connections);
    true
}

fn service_actions(
    services: &[Value],
    options: &BTreeMap<String, Value>,
    actions: &mut Vec<Value>,
    notes: &mut Vec<&'static str>,
) {
    for candidate in services {
        let mut reason = "No available runtime offers this connection.";
        let protocol = &candidate["protocol"];
        let before = actions.len();
        for (runtime, options) in options {
            let Some(name) = text(&options["destination"]) else {
                continue;
            };
            if !array(&options["groups"])
                .iter()
                .flat_map(|group| array(&group["entries"]))
                .any(|entry| &entry["protocol"] == protocol)
            {
                continue;
            }
            if let Some(message) = super::add_eligibility::missing_import_project(
                protocol.as_str().unwrap_or_default(),
                options["can_save"] == true,
            ) {
                reason = message;
                continue;
            }
            let mut candidate = candidate.clone();
            let label = if protocol == "ads" {
                let configured = preview_ads(&mut candidate, &options["ads_routes"]);
                let verb = if configured {
                    "Manage ADS tags"
                } else {
                    "Choose ADS tags"
                };
                format!("{verb} for {name}")
            } else if services.len() > 1 {
                format!(
                    "Add {} to {name}",
                    crate::texts::connections::protocol_name(protocol.as_str().unwrap_or_default())
                )
            } else {
                format!("Add to {name}")
            };
            actions.push(
                json!({"label":label,"kind":"service","runtimeId":runtime,"candidate":candidate}),
            );
        }
        if before == actions.len() {
            push_unique(notes, reason);
        }
    }
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
