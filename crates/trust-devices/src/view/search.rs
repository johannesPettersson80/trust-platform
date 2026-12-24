//! The protocol filter and the search (specification 25 §5.14). Both only change what
//! is drawn: no health, rollup, issue or count of the issues list changes with them.
//!
//! - The filter hides the connections of the protocols it names, the devices on their buses, and the
//!   systems that only hidden connections reach, but never what the user has chosen. It reports what it
//!   hides: the connections, those that need attention, and their errors and warnings.
//! - The search, ignoring case, matches an item whose list cells other than its kind, whose
//!   issues, or, for a connection or a device, whose inspector rows (its settings and signals)
//!   contain it; a connection also matches by its protocol's identifier and by each variable
//!   that it fills, whether its panel lists it or not. What an item holds
//!   matches when the item matches: a runtime when its computer does, a connection when its
//!   runtime does, a device on a bus when its connection does. A computer or a runtime that only its panel
//!   names matches alone, without what it holds. An item is lit when it matches, or
//!   when what it is connected with or the link between them does; a computer or a runtime is lit
//!   when something it holds is. Every item that is not lit is dimmed.

use std::collections::{BTreeMap, BTreeSet};

use super::branches;
use super::connections::signals;
use super::devices::{Graph, Link};
use super::health;
use super::list;
use super::types::{
    Computer, Connection, Device, DeviceKind, FilterLine, FilterProtocol, FilterReport, Issues,
    ItemId, ListCells, Mark, SearchEcho, Section, Severity, Tone,
};
use crate::texts::connections::protocol_name;
use crate::texts::graph::{CAN_BE_ADDED, SEARCH_PLACEHOLDER};
use crate::texts::issues as texts;
use crate::topology::Topology;

fn count_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Applies the protocol filter (`apply_filter`): hides what it names and reports what is hidden
/// (`filter_report`).
pub(crate) fn apply_filter(
    topology: &Topology,
    computers: &mut [Computer],
    graph: &mut Graph,
    issues: &Issues,
    hidden_protocols: &[String],
    chosen: Option<&str>,
) -> FilterReport {
    let hidden: BTreeSet<&str> = hidden_protocols
        .iter()
        .map(|protocol| protocol.trim())
        .filter(|protocol| !protocol.is_empty())
        .collect();
    let healths: BTreeMap<&str, &str> = topology
        .runtimes()
        .flat_map(|runtime| &runtime.endpoints)
        .map(|endpoint| (endpoint.id.as_str(), endpoint.health.as_str()))
        .collect();
    let kept = ways_to(chosen, graph);
    let mut protocols: BTreeMap<String, usize> = BTreeMap::new();
    let mut hidden_items: BTreeSet<ItemId> = BTreeSet::new();
    let mut connection_ids: BTreeSet<ItemId> = BTreeSet::new();
    let mut attention = 0;
    let connections = computers
        .iter_mut()
        .flat_map(|computer| computer.runtimes.iter_mut())
        .flat_map(|runtime| {
            let icon = runtime.icon;
            let connections = runtime.connections.iter_mut();
            connections.map(move |connection| (icon, connection))
        });
    for (runtime, connection) in connections {
        if branches::is_drawn(runtime, connection) {
            *protocols.entry(connection.protocol.clone()).or_default() += 1;
        }
        connection_ids.insert(connection.id.clone());
        connection.hidden =
            hidden.contains(connection.protocol.as_str()) && !kept.contains(connection.id.as_str());
        if connection.hidden {
            hidden_items.insert(connection.id.clone());
            let health = healths
                .get(connection.id.as_str())
                .copied()
                .unwrap_or_default();
            let off = connection.marks.contains(&Mark::Disabled);
            if !off && health::needs_attention(health) {
                attention += 1;
            }
        }
    }
    hide_devices(graph, &mut hidden_items);
    let problems = issues
        .groups
        .iter()
        .filter(|group| {
            group
                .item
                .as_ref()
                .is_some_and(|item| hidden_items.contains(item))
        })
        .flat_map(|group| &group.issues)
        .filter(|issue| issue.severity != Severity::Info)
        .count();
    let hidden_connections = connection_ids
        .iter()
        .filter(|id| hidden_items.contains(*id))
        .count();
    let mut offered: Vec<FilterProtocol> = protocols
        .iter()
        .map(|(id, count)| FilterProtocol {
            label: protocol_name(id),
            count: count_u32(*count),
            hidden: hidden.contains(id.as_str()),
            id: id.clone(),
        })
        .collect();
    offered.sort_by_key(|protocol| protocol.label.to_lowercase());
    FilterReport {
        lines: filter_lines(
            &hidden,
            protocols.is_empty(),
            hidden_connections,
            problems.max(attention),
        ),
        protocols: offered,
    }
}

/// The item `chosen` and what leads to it: the connections of a device, and the bus of a terminal.
fn ways_to(chosen: Option<&str>, graph: &Graph) -> BTreeSet<String> {
    let Some(chosen) = chosen else {
        return BTreeSet::new();
    };
    let links = graph.links.iter().filter_map(|link| match chosen {
        id if id == link.from.as_str() => Some(link.to.as_str()),
        id if id == link.to.as_str() => Some(link.from.as_str()),
        _ => None,
    });
    let buses = graph
        .devices
        .iter()
        .filter(|device| device.kind == DeviceKind::SubDevice && device.id.as_str() == chosen);
    let buses = buses
        .filter_map(|device| device.owner.as_ref())
        .map(ItemId::as_str);
    links
        .chain(buses)
        .chain([chosen])
        .map(str::to_owned)
        .collect()
}

/// Hides the devices on the buses of hidden connections, and the systems that only hidden connections
/// reach; adds what it hides to `hidden_items`.
fn hide_devices(graph: &mut Graph, hidden_items: &mut BTreeSet<ItemId>) {
    for device in &mut graph.devices {
        let owner = device.owner.as_ref();
        if owner.is_some_and(|owner| hidden_items.contains(owner)) {
            device.hidden = true;
            hidden_items.insert(device.id.clone());
        }
    }
    let links = &graph.links;
    let outside = graph.devices.iter_mut();
    for device in outside.filter(|device| device.kind != DeviceKind::SubDevice) {
        let reached_by: Vec<&ItemId> = links
            .iter()
            .filter_map(|link| match &device.id {
                id if *id == link.from => Some(&link.to),
                id if *id == link.to => Some(&link.from),
                _ => None,
            })
            .collect();
        let all_hidden = reached_by.iter().all(|end| hidden_items.contains(*end));
        if !reached_by.is_empty() && all_hidden {
            device.hidden = true;
            hidden_items.insert(device.id.clone());
        }
    }
}

/// The filter panel's lines (specification 25 §5.14): what is hidden and whether any of it needs
/// attention, or that every protocol is shown.
fn filter_lines(
    hidden: &BTreeSet<&str>,
    no_connections: bool,
    connections: usize,
    needing: usize,
) -> Vec<FilterLine> {
    let line = |text: String, tone: Tone| FilterLine { text, tone };
    let mut lines = Vec::new();
    if hidden.is_empty() {
        lines.push(line(texts::NOTHING_HIDDEN.to_owned(), Tone::Neutral));
    } else {
        lines.push(line(texts::connections_hidden(connections), Tone::Neutral));
        lines.push(if needing > 0 {
            line(texts::hidden_need_attention(needing), Tone::Warning)
        } else {
            line(texts::NO_HIDDEN_PROBLEMS.to_owned(), Tone::Muted)
        });
    }
    if no_connections {
        lines.push(line(texts::NO_CONNECTIONS.to_owned(), Tone::Muted));
    }
    lines
}

/// The issue texts of each item.
fn issue_texts(issues: &Issues) -> BTreeMap<&ItemId, Vec<&str>> {
    let mut texts: BTreeMap<&ItemId, Vec<&str>> = BTreeMap::new();
    for group in &issues.groups {
        if let Some(item) = &group.item {
            texts
                .entry(item)
                .or_default()
                .extend(group.issues.iter().map(|issue| issue.text.as_str()));
        }
    }
    texts
}

/// What the search looks in.
struct Needle<'a> {
    text: String,
    issues: BTreeMap<&'a ItemId, Vec<&'a str>>,
}

impl Needle<'_> {
    fn found(&self, text: &str) -> bool {
        text.to_lowercase().contains(&self.text)
    }

    /// Whether the item's list cells other than its kind or its issues hold the search.
    fn in_item(&self, id: &ItemId, cells: &ListCells) -> bool {
        cells
            .cells
            .iter()
            .any(|(column, value)| column != list::KIND && self.found(value))
            || self
                .issues
                .get(id)
                .is_some_and(|texts| texts.iter().any(|text| self.found(text)))
    }

    /// Whether inspector rows hold the search.
    fn in_rows(&self, sections: &[Section]) -> bool {
        sections
            .iter()
            .flat_map(|section| &section.rows)
            .any(|row| self.found(&row.value) || self.found(&row.label))
    }

    fn in_connection(&self, connection: &Connection) -> bool {
        self.in_item(&connection.id, &connection.list)
            || self.found(&connection.inspector.title)
            || self.found(&connection.protocol)
            || self.in_rows(&connection.inspector.sections)
            || signals(connection.params.as_ref()).any(|(name, source)| {
                self.found(name) || source.is_some_and(|source| self.found(source))
            })
    }

    fn in_device(&self, device: &Device) -> bool {
        self.in_item(&device.id, &device.list)
            || self.found(&device.inspector.title)
            || self.in_rows(&device.inspector.sections)
    }
}

/// The items that match, each with what holds it.
fn matched(needle: &Needle<'_>, computers: &[Computer], graph: &Graph) -> BTreeSet<ItemId> {
    let mut matched = BTreeSet::new();
    for computer in computers {
        let computer_matches = needle.in_item(&computer.id, &computer.list);
        if computer_matches || needle.in_rows(&computer.inspector.sections) {
            matched.insert(computer.id.clone());
        }
        for runtime in &computer.runtimes {
            let runtime_matches = computer_matches || needle.in_item(&runtime.id, &runtime.list);
            if runtime_matches || needle.in_rows(&runtime.inspector.sections) {
                matched.insert(runtime.id.clone());
            }
            for connection in &runtime.connections {
                if runtime_matches || needle.in_connection(connection) {
                    matched.insert(connection.id.clone());
                }
            }
        }
    }
    for device in &graph.devices {
        let held = device
            .owner
            .as_ref()
            .is_some_and(|owner| matched.contains(owner));
        if held || needle.in_device(device) {
            matched.insert(device.id.clone());
        }
    }
    matched
}

/// Applies the search (`apply_search`): dims every item that it does not light.
pub(crate) fn apply_search(
    computers: &mut [Computer],
    graph: &mut Graph,
    issues: &Issues,
    query: &str,
) -> SearchEcho {
    let echo = SearchEcho {
        query: query.to_owned(),
        placeholder: SEARCH_PLACEHOLDER.to_owned(),
        hits: Vec::new(),
        add_heading: CAN_BE_ADDED.to_owned(),
        add: Vec::new(),
    };
    let text = query.trim().to_lowercase();
    if text.is_empty() {
        return echo;
    }
    let needle = Needle {
        text,
        issues: issue_texts(issues),
    };
    let mut lit = matched(&needle, computers, graph);
    let reached: Vec<&Link> = graph
        .links
        .iter()
        .filter(|link| {
            lit.contains(&link.from)
                || lit.contains(&link.to)
                || needle.found(&link.protocol)
                || needle.found(&link.detail)
        })
        .collect();
    for link in reached {
        lit.insert(link.from.clone());
        lit.insert(link.to.clone());
    }
    for device in &mut graph.devices {
        device.dimmed = !lit.contains(&device.id);
    }
    for computer in computers.iter_mut() {
        let mut computer_lit = lit.contains(&computer.id);
        for runtime in &mut computer.runtimes {
            let mut runtime_lit = lit.contains(&runtime.id);
            for connection in &mut runtime.connections {
                let connection_lit = lit.contains(&connection.id)
                    || connection
                        .subdevices
                        .iter()
                        .any(|device| lit.contains(device));
                connection.dimmed = !connection_lit;
                runtime_lit |= connection_lit;
            }
            runtime.dimmed = !runtime_lit;
            computer_lit |= runtime_lit;
        }
        computer.dimmed = !computer_lit;
    }
    echo
}
