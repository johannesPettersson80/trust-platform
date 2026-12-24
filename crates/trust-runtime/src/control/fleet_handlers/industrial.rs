//! Siemens S7 and EtherNet/IP client endpoints (specification 11 §6.8.1a).
//! Both views use the same link name and give the same settings. Only a reading from the running
//! program can establish the link.

use serde_json::{json, Value};

use super::{endpoint_id, FleetEndpoint};
use crate::enip::parse_enip_toml;
use crate::runtime::{ClientLink, LinkState};
use crate::s7::parse_s7_toml;

/// An industrial destination is a host and TCP port, never a URL or a login.
fn destination(address: &str) -> bool {
    address.rsplit_once(':').is_some_and(|(host, port)| {
        !host.is_empty()
            && host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
            && port.parse::<u16>().is_ok_and(|port| port != 0)
    })
}

/// The settings that the runtime uses of the connection `entry` of the client's file; `None` for
/// one that it refuses.
pub(super) fn settings(protocol: &str, entry: &toml::Table) -> Option<Value> {
    let alone = toml::Table::from_iter([(
        "connections".to_owned(),
        toml::Value::Array(vec![toml::Value::Table(entry.clone())]),
    )])
    .to_string();
    if protocol == "s7" {
        Some(parse_s7_toml(&alone).ok()?.connections.first()?.settings())
    } else {
        Some(
            parse_enip_toml(&alone)
                .ok()?
                .connections
                .first()?
                .settings(),
        )
    }
}

pub(super) fn configured(
    runtime: &str,
    protocol: &str,
    name: &str,
    host: Option<&str>,
    port: u16,
    settings: Option<Value>,
) -> FleetEndpoint {
    // The panel shows an address, so a host that hides a login gives none.
    let address = host
        .map(|host| format!("{host}:{port}"))
        .filter(|address| destination(address));
    let detail = format!("Configured in {protocol}.toml. Runtime is not running.");
    endpoint(
        runtime,
        protocol,
        name,
        address.as_deref(),
        settings,
        Told {
            health: "configured_policy",
            detail: address
                .as_deref()
                .map_or_else(|| detail.clone(), |address| format!("{address}. {detail}")),
            source: "config",
        },
    )
}

pub(super) fn live(runtime: &str, links: &[ClientLink]) -> Vec<FleetEndpoint> {
    links
        .iter()
        .filter_map(|link| {
            let reading = &link.reading;
            let (protocol, name) = reading.name.split_once(':')?;
            let health = match reading.state {
                LinkState::Unknown => "unknown",
                LinkState::Connecting => "connecting",
                LinkState::Connected => "connected",
                LinkState::Degraded => "degraded",
                LinkState::Failed => "error",
                LinkState::Disabled => "disabled",
            };
            // A message block has no destination before its first message. A malformed host can
            // also occur in a block's input. Omit it from both the address and the link detail.
            let address = link.address.as_deref().filter(|value| destination(value));
            let detail = address.map_or("", |address| reading.detail.as_deref().unwrap_or(address));
            let told = Told {
                health,
                detail: detail.to_owned(),
                source: "self",
            };
            let settings = link.settings.clone();
            let mut endpoint = endpoint(runtime, protocol, name, address, settings, told);
            endpoint.live = said(link, address.is_some());
            Some(endpoint)
        })
        .collect()
}

/// What the running program says of a link: the variables with their values, and its latest error
/// with the cause and what to check, as a socket block's link gives them. The text of an error names
/// the host, so it is left out where the address is not `shown`.
fn said(link: &ClientLink, shown: bool) -> Option<Value> {
    let mut live = if link.points.is_empty() {
        json!({})
    } else {
        live_points(link)
    };
    if let (true, Some(error), Some((cause, check))) = (shown, &link.reading.error, link.cause) {
        live["last_error"] = json!(error);
        live["cause"] = json!(cause);
        live["check"] = json!(check);
    }
    live.as_object()
        .is_some_and(|live| !live.is_empty())
        .then_some(live)
}

/// The variables of a connection with their values, as the other clients report theirs.
fn live_points(link: &ClientLink) -> Value {
    let points: Vec<Value> = link
        .points
        .iter()
        .map(|point| json!({"var": point.name, "value": point.value, "problem": point.problem}))
        .collect();
    json!({"value": {"connections": [{"points": points}]}})
}

/// What a report says of an endpoint, and who says it.
struct Told<'a> {
    health: &'a str,
    detail: String,
    source: &'a str,
}

fn endpoint(
    runtime: &str,
    protocol: &str,
    name: &str,
    address: Option<&str>,
    settings: Option<Value>,
    told: Told<'_>,
) -> FleetEndpoint {
    let link = format!("{protocol}:{name}");
    let mut params = settings.unwrap_or_else(|| json!({}));
    if address.is_none()
        && let Some(params) = params.as_object_mut()
    {
        params.remove("host");
    }
    params["link"] = json!(link);
    FleetEndpoint {
        id: endpoint_id(runtime, &link),
        kind: "client".to_owned(),
        protocol: protocol.to_owned(),
        name: name.to_owned(),
        address: address.map(str::to_owned),
        role: Some("client".to_owned()),
        health: told.health.to_owned(),
        detail: told.detail,
        live: None,
        params: Some(params),
        children: Vec::new(),
        owned: false,
        supports_test: false,
        source: Some(told.source.to_owned()),
    }
}
