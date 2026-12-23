//! What the project already uses of a device (specification 25 §5.4): the entries that start
//! ticked in the choice, with the variable of the program that each one fills.

use serde_json::{Map, Value};
use trust_runtime::opcua::names_matching;

use super::run::{BrowsedNode, Resolved};
use super::twincat;
use crate::texts::browse as words;
use crate::view::types::BrowseKind;

/// One entry of a device that the project uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Used {
    /// Its key in the choice.
    pub(crate) key: String,
    /// What it is on the device.
    pub(crate) source: String,
    /// The variable of the program that it fills.
    pub(crate) variable: Option<String>,
}

/// The key of a leaf in the choice, or `None` for one that no project can name.
#[must_use]
pub(crate) fn key(kind: BrowseKind, port: u16, node: &BrowsedNode) -> Option<String> {
    match kind {
        BrowseKind::Nodes => node.node_id.clone().filter(|id| !id.is_empty()),
        // A coupler has none.
        BrowseKind::Channels => Some(node.path.clone()).filter(|path| path.contains(".channel")),
        BrowseKind::Expose => Some(global_name(&node.path).to_owned()),
        BrowseKind::AdsTags => Some(tag_key(port, &node.path)),
    }
}

/// The key of a controller's tag. Two ports can have tags of the same path.
fn tag_key(port: u16, path: &str) -> String {
    format!("{port}:{path}")
}

/// The port and the path of a tag's key.
#[must_use]
pub(crate) fn tag_of(key: &str) -> Option<(u16, &str)> {
    let (port, path) = key.split_once(':')?;
    Some((port.parse().ok()?, path))
}

/// The name of a global variable as a server lists it.
#[must_use]
pub(crate) fn global_name(path: &str) -> &str {
    path.strip_prefix("global.").unwrap_or(path)
}

/// Every entry that the project uses of the device that `resolved` names.
#[must_use]
pub(crate) fn of(resolved: &Resolved) -> Vec<Used> {
    resolved
        .connections
        .iter()
        .flat_map(|connection| match resolved.kind {
            BrowseKind::Nodes => points(&connection.params, "node_id", str::to_owned),
            BrowseKind::AdsTags => {
                let port = twincat::port(&connection.params);
                points(&connection.params, "symbol", |path| tag_key(port, path))
            }
            BrowseKind::Channels => texts(&connection.params, "selected_channels")
                .into_iter()
                .map(|path| Used {
                    source: channel(&connection.params, &path),
                    variable: resolved.names.get(&path).cloned(),
                    key: path,
                })
                .collect(),
            BrowseKind::Expose => named(
                texts(&connection.params, "expose")
                    .into_iter()
                    .filter(|name| !is_rule(name))
                    .map(|name| global_name(&name).to_owned())
                    .collect(),
            ),
        })
        .collect()
}

/// The place of the terminal at `path`, such as `1` for `ethercat.slot1` and for its channels.
#[must_use]
pub(crate) fn place(path: &str) -> Option<&str> {
    let place = path.strip_prefix("ethercat.slot")?;
    Some(place.split_once('.').map_or(place, |(place, _)| place))
}

/// What the channel at `path` of the bus with the settings `bus` is called: `Channel 3 of EL1008 at place 1`
/// for `ethercat.slot1.channel2`. A terminal counts its channels from 1, and its path from 0. The path itself
/// for one that names no channel.
#[must_use]
pub(crate) fn channel(bus: &Map<String, Value>, path: &str) -> String {
    let number = path
        .split_once(".channel")
        .and_then(|(_, at)| at.parse::<u32>().ok());
    let (Some(place), Some(at)) = (place(path), number) else {
        return path.to_owned();
    };
    let terminals = bus.get("modules").and_then(Value::as_array);
    let mut terminals = terminals.into_iter().flatten().enumerate();
    let terminal = terminals.find(|(index, terminal)| {
        let slot = terminal
            .get("slot")
            .map_or_else(|| index.to_string(), Value::to_string);
        slot.trim_matches('"') == place
    });
    let model = terminal.and_then(|(_, terminal)| terminal.get("model")?.as_str());
    words::channel(at.saturating_add(1), model, place)
}

/// The rule, such as `Tank*`, that publishes the variable `name` besides the ones that are chosen
/// one by one.
#[must_use]
pub(crate) fn rule_of(resolved: &Resolved, name: &str) -> Option<String> {
    let name = [name.into()];
    resolved
        .connections
        .iter()
        .flat_map(|connection| texts(&connection.params, "expose"))
        .filter(|rule| is_rule(rule))
        .find(|rule| {
            names_matching(&global_name(rule).into(), &name).is_ok_and(|names| !names.is_empty())
        })
}

/// Whether a published name is a rule that can match several variables.
#[must_use]
pub(crate) fn is_rule(name: &str) -> bool {
    name.contains(['*', '?', '['])
}

fn points(params: &Map<String, Value>, source: &str, key: impl Fn(&str) -> String) -> Vec<Used> {
    params
        .get("points")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|point| {
            let named = point.get(source)?.as_str()?.trim();
            Some(Used {
                key: key(named),
                source: named.to_owned(),
                variable: point
                    .get("var")
                    .and_then(Value::as_str)
                    .map(|name| global_name(name).to_owned()),
            })
        })
        .collect()
}

fn named(names: Vec<String>) -> Vec<Used> {
    names
        .into_iter()
        .map(|name| Used {
            key: name.clone(),
            source: name,
            variable: None,
        })
        .collect()
}

/// The texts of the list `key`.
#[must_use]
pub(crate) fn texts(params: &Map<String, Value>, key: &str) -> Vec<String> {
    params
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
