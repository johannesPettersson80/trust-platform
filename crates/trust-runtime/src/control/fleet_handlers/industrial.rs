//! Siemens S7 and EtherNet/IP client endpoints (specification 11 §6.8.1a).
//! Both views use the same link name. Only a reading from the running program can establish it.

use super::{endpoint_id, FleetEndpoint};
use crate::runtime::{LinkReading, LinkState};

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

pub(super) fn configured(
    runtime: &str,
    protocol: &str,
    name: &str,
    host: &str,
    port: u16,
) -> Result<FleetEndpoint, String> {
    let address = format!("{host}:{port}");
    if !destination(&address) {
        return Err(format!("invalid {protocol} destination"));
    }
    Ok(endpoint(
        runtime,
        protocol,
        name,
        Some(&address),
        "configured_policy",
        &format!("{address}. Configured in {protocol}.toml. Runtime is not running."),
        "config",
    ))
}

pub(super) fn live(
    runtime: &str,
    readings: &[(Option<String>, LinkReading)],
) -> Vec<FleetEndpoint> {
    readings
        .iter()
        .filter_map(|(address, reading)| {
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
            let address = address.as_deref().filter(|value| destination(value));
            let detail = address.map_or("", |address| reading.detail.as_deref().unwrap_or(address));
            Some(endpoint(
                runtime, protocol, name, address, health, detail, "self",
            ))
        })
        .collect()
}

fn endpoint(
    runtime: &str,
    protocol: &str,
    name: &str,
    address: Option<&str>,
    health: &str,
    detail: &str,
    source: &str,
) -> FleetEndpoint {
    let link = format!("{protocol}:{name}");
    FleetEndpoint {
        id: endpoint_id(runtime, &link),
        kind: "client".to_owned(),
        protocol: protocol.to_owned(),
        name: name.to_owned(),
        address: address.map(str::to_owned),
        role: Some("client".to_owned()),
        health: health.to_owned(),
        detail: detail.to_owned(),
        live: None,
        params: Some(serde_json::json!({"link":link})),
        children: Vec::new(),
        owned: false,
        supports_test: false,
        source: Some(source.to_owned()),
    }
}
