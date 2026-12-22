//! The fleet topology's socket blocks (specification 11 §6.8.1a, "Program socket blocks";
//! specification 49 §9): each `Comm.TcpClient`, `Comm.TcpServer` and `Comm.UdpSocket` of the
//! program, and each socket that a CODESYS program created through the SysSocket layer, as the
//! program's scans last showed its link, or as the program's stop left it.

use serde_json::{json, Map, Value};
use trust_runtime_core::sockets::client::{BlockKind, LinkState};
use trust_runtime_core::sockets::history::Counts;

use super::endpoint_id;
use crate::control::{LinkView, TrafficStore};
use crate::fleet_topology::FleetEndpoint;

/// The address of every interface, which a server or a UDP socket whose `LocalHost` is empty
/// receives on.
const EVERY_INTERFACE: &str = "0.0.0.0";
/// The library whose blocks stand for the sockets that a CODESYS program creates (specification 49
/// §14).
const LAYER: &str = "SysSocket";

/// The socket blocks of the runtime `runtime_id`, whose links `traffic` keeps.
pub(super) fn socket_link_endpoints(
    runtime_id: &str,
    traffic: &TrafficStore,
) -> Vec<FleetEndpoint> {
    endpoints_of(runtime_id, traffic.link_views())
}

/// The endpoints of the socket blocks whose links `views` show, in the runtime `runtime_id`, in the
/// order of their links' names: one for each block that the program declares and for each block of
/// the layer that the program has used, and last one for each address on which sockets of the
/// layer listen.
fn endpoints_of(runtime_id: &str, mut views: Vec<LinkView>) -> Vec<FleetEndpoint> {
    views.sort_by(|one, other| one.link.cmp(&other.link));
    let mut endpoints = Vec::new();
    let mut listeners: Vec<Vec<LinkView>> = Vec::new();
    for view in views {
        if !view.of_layer {
            endpoints.push(socket_link(runtime_id, &view));
            continue;
        }
        let Some(address) = address(&view) else {
            continue;
        };
        if view.kind != BlockKind::TcpServer {
            endpoints.push(socket_link(runtime_id, &view));
            continue;
        }
        match listeners
            .iter_mut()
            .find(|blocks| blocks.first().and_then(self::address).as_ref() == Some(&address))
        {
            Some(blocks) => blocks.push(view),
            None => listeners.push(vec![view]),
        }
    }
    endpoints.extend(
        listeners
            .iter()
            .filter_map(|blocks| listener(runtime_id, blocks)),
    );
    endpoints
}

/// Where the block connects, listens or receives, as `<host>:<port>`: none while it is switched
/// off, except for a block of the layer, whose socket the program closed there.
fn address(view: &LinkView) -> Option<String> {
    let (host, port) = view.target.as_ref().or(view
        .last_use
        .as_ref()
        .filter(|_| view.of_layer)
        .map(|last| &last.target))?;
    let host = if view.kind != BlockKind::TcpClient && host.is_empty() {
        EVERY_INTERFACE
    } else {
        host.as_str()
    };
    Some(format!("{host}:{port}"))
}

/// The one endpoint of the layer's `blocks` that listen on one address: the listener takes several,
/// so that clients can wait, and each client that it accepted has one. The endpoint shows the block
/// that tells most, with every client and the counters of all blocks.
fn listener(runtime_id: &str, blocks: &[LinkView]) -> Option<FleetEndpoint> {
    let shown = blocks.iter().min_by_key(|view| match view.state {
        Some(LinkState::Connected) => 0,
        Some(LinkState::Failed) => 1,
        Some(LinkState::Connecting) | None => 2,
        Some(LinkState::Disabled) if closed_after_a_failure(view) => 3,
        Some(LinkState::Disabled) => 4,
    })?;
    let clients: Vec<Value> = blocks.iter().filter_map(client).collect();
    let mut live = live(shown, &sum(blocks));
    if !clients.is_empty() {
        live["clients"] = clients.clone().into();
    }
    let mut endpoint = socket_link(runtime_id, shown);
    endpoint.id = endpoint_id(
        runtime_id,
        &format!("tcp_server:{LAYER}:{}", address(shown)?),
    );
    if clients.len() > 1 {
        endpoint.detail = format!("{} clients", clients.len());
    }
    endpoint.live = Some(live);
    Some(endpoint)
}

/// The counters of `blocks` together.
fn sum(blocks: &[LinkView]) -> Counts {
    blocks.iter().fold(Counts::default(), |all, view| {
        let one = &view.counts;
        Counts {
            connections: all.connections.saturating_add(one.connections),
            failures: all.failures.saturating_add(one.failures),
            dropped: all.dropped.saturating_add(one.dropped),
            bytes_in: all.bytes_in.saturating_add(one.bytes_in),
            bytes_out: all.bytes_out.saturating_add(one.bytes_out),
            last_in_us: all.last_in_us.max(one.last_in_us),
            last_out_us: all.last_out_us.max(one.last_out_us),
        }
    })
}

/// Whether the program closed its socket on the block after an attempt that failed. A CODESYS
/// program does so at once and tries again later: its connection has failed all that time.
fn closed_after_a_failure(view: &LinkView) -> bool {
    view.of_layer && view.last_use.as_ref().is_some_and(|last| last.failed)
}

/// The endpoint of the socket block whose link `view` shows: its health follows the link's state,
/// `stopped` once the program stopped, and its detail is the link's `Detail`, `switched off` while
/// the block is, or `the program stopped`. A block of the layer that is switched off is `closed`,
/// or in `error` when its last attempt failed. Its `live` payload is [`live`].
fn socket_link(runtime_id: &str, view: &LinkView) -> FleetEndpoint {
    let (kind, protocol, role) = match view.kind {
        BlockKind::TcpClient => ("client", "tcp", "client"),
        BlockKind::TcpServer => ("service", "tcp_server", "server"),
        BlockKind::UdpSocket => ("peer", "udp", "peer"),
    };
    let (health, detail) = match view.state {
        None => ("stopped", "the program stopped"),
        Some(LinkState::Disabled) if closed_after_a_failure(view) => {
            ("error", "closed by the program after a failed attempt")
        }
        Some(LinkState::Disabled) if view.of_layer => ("closed", "closed by the program"),
        Some(LinkState::Disabled) => ("disabled", "switched off"),
        Some(LinkState::Connecting) => ("connecting", view.detail.as_str()),
        Some(LinkState::Connected) => ("connected", view.detail.as_str()),
        Some(LinkState::Failed) => ("error", view.detail.as_str()),
    };
    FleetEndpoint {
        id: endpoint_id(runtime_id, &view.link),
        kind: kind.to_string(),
        protocol: protocol.to_string(),
        name: view.path.to_string(),
        address: address(view),
        role: Some(role.to_string()),
        health: health.to_string(),
        detail: detail.to_string(),
        live: Some(live(view, &view.counts)),
        params: Some(if view.of_layer {
            json!({ "link": view.link.as_str(), "library": LAYER })
        } else {
            json!({ "link": view.link.as_str() })
        }),
        children: Vec::new(),
        owned: false,
        supports_test: false,
        source: Some("self".to_string()),
    }
}

/// The client that the server block of `view` serves, with the link of its connection.
fn client(view: &LinkView) -> Option<Value> {
    let (peer, _) = view.open.filter(|_| view.kind == BlockKind::TcpServer)?;
    Some(json!({ "address": peer.to_string(), "link": view.link.as_str() }))
}

/// The `live` payload of the block whose link `view` shows: the counters `counts` of its link
/// (specification 49 §8 item 7), with `dropped` for a UDP socket and `last_in_us` and `last_out_us`
/// once bytes went that way; the `clients` that a server serves; and, while the block has a latest
/// error, the error, its cause's name and what to check (§7).
fn live(view: &LinkView, counts: &Counts) -> Value {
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
    if let Some(client) = client(view) {
        live.insert("clients".into(), vec![client].into());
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
