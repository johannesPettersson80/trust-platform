//! What a server's summary says (specification 25 §5.4 and §5.8): where it listens, how many
//! clients are connected to it, the globals it exposes, and the clients it allows, as the runtime
//! humanized them.

use std::net::IpAddr;

use serde_json::Value;

use super::fields::{array_of, count_of, non_empty, scalar};
use super::{action, row, Owning};
use crate::panes::forms::{setup, RuntimeSetup};
use crate::texts::connections as texts;
use crate::texts::forms::not_on_a_chip;
use crate::texts::graph;
use crate::texts::settings::stays_there;
use crate::texts::story::{ADD_A_RUNTIME, NOT_IN_THE_SIMULATOR};
use crate::topology::{is_client, Endpoint};
use crate::view::states;
use crate::view::types::{Action, Emphasis, Row};

/// The scheme of an OPC UA endpoint.
const OPC_TCP: &str = "opc.tcp://";

/// The server rows of a connection: where an OPC UA or an ADS server is reached, and how many clients
/// are connected to an ADS server.
pub(super) fn rows(protocol: &str, params: Option<&Value>, live: Option<&Value>) -> Vec<Row> {
    match protocol {
        "opcua" => opcua_server_endpoint(params)
            .map(|endpoint| row(texts::ROW_SERVER_ENDPOINT, endpoint))
            .into_iter()
            .collect(),
        "ads_server" => ads_server_endpoint(params)
            .map(|endpoint| row(texts::ROW_SERVER_ENDPOINT, endpoint))
            .into_iter()
            .chain(connected_clients(live).map(|clients| row(texts::ROW_CLIENTS, clients)))
            .collect(),
        _ => Vec::new(),
    }
}

/// Why a runtime leaves out the connection `endpoint` that its project has, also while it runs (specification
/// 25 §5.9): the simulator runs no server, a chip has no server and none of the clients, and no download
/// brings a server to another computer. A runtime `follows` its project's files where it runs from them.
pub(super) fn left_out(endpoint: &Endpoint, owning: &Owning, follows: bool) -> Option<String> {
    let protocol = endpoint.protocol.trim();
    let server = states::is_not_simulated(protocol);
    if owning.chip && (server || is_client(protocol)) {
        return Some(not_on_a_chip(protocol, &texts::protocol_name(protocol)));
    }
    if !server {
        return None;
    }
    if owning.simulator {
        return Some(NOT_IN_THE_SIMULATOR.to_owned());
    }
    (endpoint.not_there && !follows).then(|| stays_there(&owning.name))
}

/// The step to a runtime that has the part that the runtime `owning` lacks for good.
pub(super) fn another_runtime(owning: &Owning) -> Option<Action> {
    (owning.simulator || owning.chip).then(|| {
        action(
            "add_runtime",
            ADD_A_RUNTIME,
            Emphasis::Secondary,
            setup(RuntimeSetup::Runtime),
        )
    })
}

/// Whether a server is on and lets nobody in: an ADS server answers only the clients that its settings
/// name (specification 25 §5.8).
pub(super) fn lets_nobody_in(protocol: &str, params: Option<&Value>) -> bool {
    let Some(params) = params.filter(|_| protocol == "ads_server") else {
        return false;
    };
    params.get("enabled").and_then(Value::as_bool) == Some(true)
        && params
            .get("clients_summary")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
}

/// The row that says where a connection is reached, with its copy button. A `service` that listens in every
/// network of its computer says so in words: nobody can connect to `0.0.0.0`.
pub(super) fn address_row(address: &str, service: bool) -> Row {
    match port_on_every_address(address).filter(|_| service) {
        Some(port) => row(graph::ROW_ADDRESS, texts::every_address(port, "")),
        None => Row {
            copy: Some(address.to_owned()),
            ..row(graph::ROW_ADDRESS, address)
        },
    }
}

/// The port of `listen` when it names every address of the computer: `0.0.0.0:4840` or `[::]:4840`.
fn port_on_every_address(listen: &str) -> Option<&str> {
    let (host, port) = listen.rsplit_once(':')?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let every = host.parse::<IpAddr>().is_ok_and(|ip| ip.is_unspecified());
    every.then_some(port)
}

fn param(params: Option<&Value>, key: &str) -> String {
    scalar(params.and_then(|params| params.get(key)))
}

/// The URL that an OPC UA server listens at: its listen address with the `opc.tcp://` scheme,
/// and its endpoint path; in words when it listens in every network of its computer.
pub(super) fn opcua_server_endpoint(params: Option<&Value>) -> Option<String> {
    let listen = param(params, "listen");
    let path = param(params, "endpoint_path");
    if listen.is_empty() {
        return non_empty(path);
    }
    if let Some(port) = port_on_every_address(&listen) {
        return Some(texts::every_address(port, &path));
    }
    let base = if listen.contains("://") {
        listen
    } else {
        format!("{OPC_TCP}{listen}")
    };
    if path.is_empty() || path == "/" {
        return Some(base);
    }
    let suffix = if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    };
    if base.ends_with(&suffix) {
        Some(base)
    } else {
        Some(format!("{}{suffix}", base.trim_end_matches('/')))
    }
}

/// Where an ADS server listens: its listen address, AMS Net ID and ADS port.
pub(super) fn ads_server_endpoint(params: Option<&Value>) -> Option<String> {
    let listen = param(params, "listen");
    let net_id = param(params, "ams_net_id");
    let port = param(params, "ads_port");
    let parts: Vec<String> = [
        non_empty(listen),
        non_empty(net_id).map(|net_id| texts::ams_net_id(&net_id)),
        non_empty(port).map(|port| texts::ads_port(&port)),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The object of a server's live evidence, also when it arrives as JSON text.
fn live_value(live: Option<&Value>) -> Option<Value> {
    let value = live?.as_object()?.get("value")?;
    match value {
        Value::Object(_) => Some(value.clone()),
        Value::String(text) if text.trim_start().starts_with('{') => {
            serde_json::from_str::<Value>(text)
                .ok()
                .filter(Value::is_object)
        }
        _ => None,
    }
}

/// How many clients are connected, when the server says so.
fn connected_clients(live: Option<&Value>) -> Option<String> {
    let value = live_value(live)?;
    count_of(value.get("connected_clients")).map(texts::clients_connected)
}

/// What the OPC UA server publishes (specification 25 §5.8): the variables and patterns that it names,
/// and without one every variable, at most `max_nodes` of them.
pub(super) fn published_variables(value: Option<&Value>, max_nodes: &str) -> String {
    let patterns = named_variables(value);
    if patterns.is_empty() {
        texts::every_variable(max_nodes)
    } else {
        texts::listed(&patterns)
    }
}

/// What the ADS server publishes, or takes from others: the globals that it names, or `None`.
pub(super) fn published_globals(value: Option<&Value>) -> String {
    texts::listed(&named_variables(value))
}

/// The variables and patterns of the list `value`. A variable stands as the program calls it, without the
/// `global.` that only the file needs; a pattern says what it matches, so it stands as it is, and the one
/// for all of them in words.
fn named_variables(value: Option<&Value>) -> Vec<String> {
    array_of(value)
        .iter()
        .map(|entry| scalar(Some(entry)))
        .filter(|entry| !entry.is_empty())
        .map(|entry| match entry.strip_prefix("global.") {
            Some("*") => texts::EVERY_GLOBAL.to_owned(),
            Some(name) if !name.contains(['*', '?']) => name.to_owned(),
            _ => entry,
        })
        .collect()
}

/// The clients that the ADS server allows (`ads_server_clients`): the runtime's humanized
/// summary when it reports one, else each client's AMS Net ID with the source it is pinned to.
pub(super) fn ads_server_clients(value: Option<&Value>, params: Option<&Value>) -> String {
    let summary: Vec<String> = array_of(params.and_then(|params| params.get("clients_summary")))
        .iter()
        .map(|client| scalar(Some(client)))
        .filter(|client| !client.is_empty())
        .collect();
    if !summary.is_empty() {
        return summary.join("; ");
    }
    let clients = array_of(value);
    if clients.is_empty() {
        return texts::NONE.to_owned();
    }
    clients
        .iter()
        .enumerate()
        .map(|(index, client)| allowed_client(index, client))
        .filter(|client| !client.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

fn allowed_client(index: usize, client: &Value) -> String {
    let fallback = || texts::numbered(texts::CLIENT_NOUN, index + 1);
    if !client.is_object() {
        return non_empty(scalar(Some(client))).unwrap_or_else(fallback);
    }
    let text = |key: &str| non_empty(scalar(client.get(key)));
    let net_id = text("ams_net_id")
        .or_else(|| text("net_id"))
        .unwrap_or_else(fallback);
    match text("source_ip").or_else(|| text("source_cidr")) {
        Some(source) => texts::client_from(&net_id, &source),
        None if client.get("unpinned").and_then(Value::as_bool) == Some(true) => {
            texts::unpinned_client(&net_id)
        }
        None => net_id,
    }
}
