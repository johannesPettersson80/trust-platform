//! An ADS or OPC UA client as the user sees it: one connection for each server (specification 25
//! §5.6). A runtime reports its client as one endpoint that lists the servers, where S7 and
//! EtherNet/IP report each one. Every report is read here as one endpoint for each server, with its
//! own settings, state and link, so that each is a device of its own: its panel, its settings and
//! the choice of its variables are about that server alone.
//!
//! A server keeps the place that it has in the client's file: the first has the client's identity
//! and the one at place `n` that identity with `:n`, as the drivers of `io.toml` have
//! (specification 11, "Offline communication operation and fleet-topology truth").

use std::collections::BTreeMap;

use serde_json::{json, Value};
use trust_runtime::fleet_topology::{FleetEndpoint, FleetLink, FleetTopology};
use trust_runtime::io::link_protocol;

use super::REFUSED;

/// The clients that report their servers in one endpoint, by their place in the client's file.
const NUMBERED: [&str; 2] = ["ads", "opcua_client"];

/// Whether the servers of the client `protocol` are known by their places in its file.
pub(super) fn is_numbered(protocol: &str) -> bool {
    NUMBERED.contains(&protocol)
}

/// The clients that report each of their PLCs, by its name.
const NAMED: [&str; 2] = ["s7", "enip"];

/// Whether `protocol` is a client whose servers or PLCs are the connections of one file: they are
/// turned on and off together, and their variables belong to the program.
pub(crate) fn is_client(protocol: &str) -> bool {
    NUMBERED.contains(&protocol) || is_named(protocol)
}

/// Whether `protocol` is that of a device which a program is started with: on an I/O driver, or one of a
/// client.
pub(crate) fn is_device(protocol: &str) -> bool {
    is_client(protocol) || link_protocol(protocol).is_some()
}

/// Whether truST declares the variables of a device of `protocol` in the project of its runtime, so that
/// only that project gets new ones: those of a client, the values of a Modbus device and the channels of an
/// `EtherCAT` bus (specification 11, "Values by name").
pub(crate) fn declares_variables(protocol: &str) -> bool {
    is_client(protocol) || matches!(protocol, "modbus_tcp" | "ethercat")
}

/// Whether the connections of the client `protocol` are known by their names.
pub(crate) fn is_named(protocol: &str) -> bool {
    NAMED.contains(&protocol)
}

/// Whether truST lists the variables that a server of `protocol` has, so that the user chooses
/// them there.
pub(crate) fn lists_variables(protocol: &str) -> bool {
    NUMBERED.contains(&protocol)
}

/// Reads each client in `report` as one endpoint for each of its servers.
pub(super) fn split(report: &mut FleetTopology) {
    let mut links = std::mem::take(&mut report.links);
    for host in &mut report.hosts {
        let runtimes = host.runtimes.iter_mut().chain(
            host.containers
                .iter_mut()
                .flat_map(|container| &mut container.runtimes),
        );
        for runtime in runtimes {
            runtime.endpoints = std::mem::take(&mut runtime.endpoints)
                .into_iter()
                .flat_map(|endpoint| servers(endpoint, &mut links))
                .collect();
            runtime.saved = std::mem::take(&mut runtime.saved)
                .into_iter()
                .flat_map(|endpoint| servers(endpoint, &mut Vec::new()))
                .collect();
        }
    }
    report.links = links;
}

/// The servers of `endpoint`, each an endpoint of its own; `endpoint` itself where it is no client
/// or names no server.
fn servers(endpoint: FleetEndpoint, links: &mut Vec<FleetLink>) -> Vec<FleetEndpoint> {
    if !NUMBERED.contains(&endpoint.protocol.as_str()) {
        return vec![endpoint];
    }
    let listed = |key: &str| {
        endpoint
            .params
            .as_ref()
            .and_then(|params| params.get(key))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    // The places of the entries that the runtime refuses; the others fill the rest in order.
    let mut refused: BTreeMap<usize, Value> = listed("refused_connections")
        .into_iter()
        .filter_map(|entry| Some((usize::try_from(entry["index"].as_u64()?).ok()?, entry)))
        .collect();
    let taken = listed("connections");
    if taken.is_empty() && refused.is_empty() {
        return vec![endpoint];
    }
    let own: Vec<FleetLink> = links
        .extract_if(.., |link| link.from == endpoint.id)
        .collect();
    let mut servers = Vec::new();
    let mut taken = taken.into_iter().enumerate();
    for place in 0.. {
        if let Some(entry) = refused.remove(&place) {
            servers.push(refused_server(&endpoint, place, &entry));
            continue;
        }
        let Some((index, params)) = taken.next() else {
            break;
        };
        let (server, link) = server(&endpoint, place, index, params, &own);
        links.extend(link);
        servers.push(server);
    }
    // A place beyond the listed servers cannot happen in a file that was read; it is not lost.
    servers.extend(
        refused
            .iter()
            .map(|(place, entry)| refused_server(&endpoint, *place, entry)),
    );
    servers
}

/// The identity of the server at `place` of the client `id`.
fn id_at(id: &str, place: usize) -> String {
    if place == 0 {
        id.to_owned()
    } else {
        format!("{id}:{place}")
    }
}

/// The server at `place` with the settings `params`, the `index`th that the runtime takes, and its
/// link among the client's `links`.
fn server(
    client: &FleetEndpoint,
    place: usize,
    index: usize,
    params: Value,
    links: &[FleetLink],
) -> (FleetEndpoint, Option<FleetLink>) {
    let id = id_at(&client.id, place);
    let link = links
        .iter()
        .find(|link| reaches(link, &client.protocol, &params));
    let live = client.live.as_ref().and_then(|live| {
        let own = live["value"]["connections"].get(index)?;
        Some((live, own))
    });
    let said = |key: &str| {
        live.and_then(|(_, own)| own[key].as_str())
            .filter(|text| !text.trim().is_empty())
            .map(str::to_owned)
    };
    let health = if client.health == "disabled" {
        client.health.clone()
    } else {
        said("health")
            .or_else(|| link.map(|link| link.status.clone()))
            .unwrap_or_else(|| client.health.clone())
    };
    let health = match said("state").as_deref() {
        _ if matches!(health.as_str(), "connected" | "disabled") => health,
        Some("connecting") => "connecting".to_owned(),
        // Without a connection every value is old, however the runtime grades that.
        Some("reconnecting" | "stale" | "error" | "faulted") => "error".to_owned(),
        _ => health,
    };
    let detail = if health == "connected" {
        String::new()
    } else {
        said("detail")
            .or_else(|| live.and_then(|(_, own)| point_in_trouble(own)))
            .unwrap_or_else(|| client.detail.clone())
    };
    let endpoint = FleetEndpoint {
        id: id.clone(),
        name: text(&params, "name").unwrap_or_else(|| client.name.clone()),
        address: address(&client.protocol, &params),
        detail,
        live: live.map(|(whole, own)| own_live(whole, own)),
        params: Some(params),
        health,
        ..client.clone()
    };
    let link = link.map(|link| FleetLink {
        id: link.id.as_deref().map(|link| id_at(link, place)),
        from: id,
        status: endpoint.health.clone(),
        ..link.clone()
    });
    (endpoint, link)
}

/// The entry at `place` that the runtime refuses, with the reason.
fn refused_server(client: &FleetEndpoint, place: usize, entry: &Value) -> FleetEndpoint {
    FleetEndpoint {
        id: id_at(&client.id, place),
        name: text(entry, "name").unwrap_or_else(|| client.name.clone()),
        address: text(entry, "address"),
        health: REFUSED.to_owned(),
        detail: text(entry, "reason").unwrap_or_default(),
        live: None,
        params: None,
        ..client.clone()
    }
}

/// Whether `link` is the one to the server with the settings `params`: an ADS link names the
/// controller, which two servers of one controller share, and an OPC UA link the address.
fn reaches(link: &FleetLink, protocol: &str, params: &Value) -> bool {
    if protocol == "ads" {
        text(params, "target_net_id")
            .is_some_and(|net_id| link.to.strip_prefix("external:ads:") == Some(&net_id))
    } else {
        link.detail.is_some() && link.detail == text(params, "endpoint_url")
    }
}

/// Where the server is reached: the address of an ADS controller, else its AMS Net ID.
fn address(protocol: &str, params: &Value) -> Option<String> {
    if protocol == "ads" {
        text(params, "host").or_else(|| text(params, "target_net_id"))
    } else {
        text(params, "endpoint_url")
    }
}

/// The live evidence of one server, in the shape of its client's.
fn own_live(whole: &Value, own: &Value) -> Value {
    let seen = ["last_seen_ms", "last_good_value_ms"]
        .iter()
        .find_map(|key| own[*key].as_u64());
    let mut live = json!({
        "value": { "connections": [own] },
        "last_seen_ms": seen,
    });
    if let Some(time) = whole.get("rtt_ms") {
        live["rtt_ms"] = time.clone();
    }
    live
}

/// What the first variable without a good value reports, for a runtime that reports no reason of
/// the connection itself.
fn point_in_trouble(own: &Value) -> Option<String> {
    own["points"]
        .as_array()?
        .iter()
        .filter(|point| point["state"] != "connected")
        .find_map(|point| text(point, "problem").or_else(|| text(point, "detail")))
}

fn text(value: &Value, key: &str) -> Option<String> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}
