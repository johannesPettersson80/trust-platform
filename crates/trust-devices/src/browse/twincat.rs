//! A `TwinCAT` controller as a search and a project name it (specification 25 §5.4): each of its
//! ADS ports has tags of its own, and the project holds one connection for each port that the
//! program uses.

use serde_json::{json, Map, Value};

/// The port of a controller's first program.
pub(crate) const DEFAULT_PORT: u16 = 851;

/// The ports of `target` that answered a search, in ascending order.
#[must_use]
pub(crate) fn responding_ports(target: &Map<String, Value>) -> Vec<u16> {
    let mut ports: Vec<u16> = target
        .get("responding_ads_ports")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(port_of)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// The ADS port that `value` names: a whole number from 1 to 65,535.
#[must_use]
pub(crate) fn port_of(value: &Value) -> Option<u16> {
    value
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port >= 1)
}

/// The port of a connection; one that names none uses the default.
#[must_use]
pub(crate) fn port(connection: &Map<String, Value>) -> u16 {
    connection
        .get("ams_port")
        .and_then(port_of)
        .unwrap_or(DEFAULT_PORT)
}

/// Whether `connection` goes to the controller `target`, on any of its ports.
#[must_use]
pub(crate) fn same_device(connection: &Map<String, Value>, target: &Map<String, Value>) -> bool {
    let both = |keys: &[&str]| Some((text(connection, keys)?, text(target, keys)?));
    let net_id = both(&["target_net_id", "ams_net_id"]);
    let host = both(&["host", "ip"]);
    let differs = |pair: &Option<(&str, &str)>| pair.is_some_and(|(one, other)| one != other);
    !differs(&net_id) && !differs(&host) && (net_id.is_some() || host.is_some())
}

/// This side's ADS identity, as the search found it on the way to `port`.
#[must_use]
pub(crate) fn local_identity(target: &Map<String, Value>, port: u16) -> Option<Value> {
    target
        .get("ads_port_browse_results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|item| item.get("port").and_then(port_of) == Some(port))
        .and_then(|item| item.get("routePlan")?.get("local"))
        .filter(|local| local.is_object())
        .cloned()
}

/// The identity of the server at `port` of `target`, as a browse and an import name it.
#[must_use]
pub(crate) fn server(target: &Map<String, Value>, port: u16) -> Map<String, Value> {
    let mut server = Map::new();
    for (key, keys) in [
        ("name", ["name", "name"]),
        ("ip", ["host", "ip"]),
        ("ams_net_id", ["target_net_id", "ams_net_id"]),
        ("tc_version", ["tc_version", "tc_version"]),
    ] {
        if let Some(value) = text(target, &keys) {
            server.insert(key.to_owned(), json!(value));
        }
    }
    server.insert("ams_port".to_owned(), json!(port));
    server
}

/// The name of a new connection to `port` of the controller `name`, which no name in `taken` has.
/// A second port says which one it is.
#[must_use]
pub(crate) fn connection_name(name: &str, port: u16, taken: &[&str]) -> String {
    let free = |name: &str| !taken.iter().any(|other| other.eq_ignore_ascii_case(name));
    let names = [name.to_owned(), format!("{name}_port_{port}")];
    names
        .iter()
        .find(|name| free(name))
        .cloned()
        .unwrap_or_else(|| {
            (2..=taken.len() + 2)
                .map(|number| format!("{name}_port_{port}_{number}"))
                .find(|name| free(name))
                .unwrap_or_else(|| names[1].clone())
        })
}

/// The first of `keys` that `params` fills with a text.
#[must_use]
pub(crate) fn text<'a>(params: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        params
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    })
}
