//! The fleet topology's socket blocks (specification 11 §6.8.1a, "Program socket blocks";
//! specification 49 §9): each `Comm.TcpClient`, `Comm.TcpServer` and `Comm.UdpSocket` of the
//! program, as the program's scans last showed its link, or as the program's stop left it.

use serde_json::{json, Map, Value};
use trust_runtime_core::sockets::client::{BlockKind, LinkState};

use super::endpoint_id;
use crate::control::{LinkView, TrafficStore};
use crate::fleet_topology::FleetEndpoint;

/// The address of every interface, which a server or a UDP socket whose `LocalHost` is empty
/// receives on.
const EVERY_INTERFACE: &str = "0.0.0.0";

/// The socket blocks of the runtime `runtime_id`, whose links `traffic` keeps.
pub(super) fn socket_link_endpoints(
    runtime_id: &str,
    traffic: &TrafficStore,
) -> Vec<FleetEndpoint> {
    endpoints_of(runtime_id, traffic.link_views())
}

/// The endpoints of the socket blocks whose links `views` show, in the runtime `runtime_id`: one
/// for each, in the order of their links' names.
fn endpoints_of(runtime_id: &str, mut views: Vec<LinkView>) -> Vec<FleetEndpoint> {
    views.sort_by(|one, other| one.link.cmp(&other.link));
    views
        .iter()
        .map(|view| socket_link(runtime_id, view))
        .collect()
}

/// The endpoint of the socket block whose link `view` shows: its health follows the link's state,
/// `stopped` once the program stopped, and its detail is the link's `Detail`, `switched off` while
/// the block is, or `the program stopped`. Its `live` payload is [`live`].
fn socket_link(runtime_id: &str, view: &LinkView) -> FleetEndpoint {
    let (kind, protocol, role) = match view.kind {
        BlockKind::TcpClient => ("client", "tcp", "client"),
        BlockKind::TcpServer => ("service", "tcp_server", "server"),
        BlockKind::UdpSocket => ("peer", "udp", "peer"),
    };
    let (health, detail) = match view.state {
        None => ("stopped", "the program stopped"),
        Some(LinkState::Disabled) => ("disabled", "switched off"),
        Some(LinkState::Connecting) => ("connecting", view.detail.as_str()),
        Some(LinkState::Connected) => ("connected", view.detail.as_str()),
        Some(LinkState::Failed) => ("error", view.detail.as_str()),
    };
    let address = view.target.as_ref().map(|(host, port)| {
        let host = if view.kind != BlockKind::TcpClient && host.is_empty() {
            EVERY_INTERFACE
        } else {
            host.as_str()
        };
        format!("{host}:{port}")
    });
    FleetEndpoint {
        id: endpoint_id(runtime_id, &view.link),
        kind: kind.to_string(),
        protocol: protocol.to_string(),
        name: view.path.to_string(),
        address,
        role: Some(role.to_string()),
        health: health.to_string(),
        detail: detail.to_string(),
        live: Some(live(view)),
        params: Some(json!({ "link": view.link.as_str() })),
        children: Vec::new(),
        owned: false,
        supports_test: false,
        source: Some("self".to_string()),
    }
}

/// The `live` payload of the block whose link `view` shows: the link's counters (specification 49
/// §8 item 7), with `dropped` for a UDP socket and `last_in_us` and `last_out_us` once bytes went
/// that way, and, while the block has a latest error, the error, its cause's name and what to
/// check (§7).
fn live(view: &LinkView) -> Value {
    let counts = &view.counts;
    let mut live = Map::new();
    live.insert("connections".into(), counts.connections.into());
    live.insert("failures".into(), counts.failures.into());
    live.insert("bytes_in".into(), counts.bytes_in.into());
    live.insert("bytes_out".into(), counts.bytes_out.into());
    if view.kind == BlockKind::UdpSocket {
        live.insert("dropped".into(), counts.dropped.into());
    }
    for (name, at) in [
        ("last_in_us", counts.last_in_us),
        ("last_out_us", counts.last_out_us),
    ] {
        if let Some(at) = at {
            live.insert(name.into(), at.into());
        }
    }
    if !view.last_error.is_empty() {
        live.insert("last_error".into(), view.last_error.as_str().into());
        live.insert("cause".into(), view.cause.name().into());
        live.insert("check".into(), view.cause.check().into());
    }
    Value::Object(live)
}

#[cfg(test)]
#[path = "socket_links_tests.rs"]
mod tests;
