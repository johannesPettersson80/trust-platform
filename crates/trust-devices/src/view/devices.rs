//! The devices and systems at the other end of the connections, and what reaches what
//! (specification 25 §5.7 and §5.13).
//!
//! - A system card shows its name in product words, what it presents (the mirror of truST's role
//!   on the link that reaches it, such as `MQTT broker` or `OPC UA server`), the status of that
//!   link, and the last time seen and the response time that the connection at the link's other
//!   end reports. A device on a fieldbus is a card of its bus, with its own health.
//! - A link only says which items are connected and whether the way is encrypted. How well it works
//!   stands on the card at its end.

use std::collections::{BTreeMap, BTreeSet};

use trust_runtime::fleet_topology::{FleetEndpointChild, FleetLink};
use trust_runtime::io::ethercat_module_kind;

use super::connections::{self, row};
use super::health;
use super::list;
use super::runtimes;
use super::states;
use super::types::{
    Computer, Connection, Device, DeviceKind, Inspector, ItemId, Mark, Pill, Problem, Row, Section,
    Tone,
};
use crate::address::of_locator;
use crate::texts::connections::{protocol_name, ROW_LAST_SEEN, ROW_RESPONSE_TIME};
use crate::texts::devices as texts;
use crate::texts::graph;
use crate::texts::states::NO_CONNECTION;
use crate::texts::story;
use crate::topology::{self, Endpoint, Topology};

/// The devices of one view, and what reaches them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Graph {
    /// The devices and systems.
    pub(crate) devices: Vec<Device>,
    /// The links between connections, runtimes and devices.
    pub(crate) links: Vec<Link>,
}

/// Two items that are connected.
#[derive(Debug, Clone)]
pub(crate) struct Link {
    /// Its identity, the same at every refresh.
    pub(crate) id: ItemId,
    /// The item it was reported to start at.
    pub(crate) from: ItemId,
    /// The item it ends at.
    pub(crate) to: ItemId,
    /// The name of its protocol, which the search finds.
    pub(crate) protocol: String,
    /// What the runtime says of it, which the search finds.
    pub(crate) detail: String,
    /// Whether it is encrypted.
    pub(crate) secure: bool,
}

/// The identity of a device on the bus of the endpoint `endpoint`.
pub(crate) fn subdevice_id(endpoint: &str, child: &str) -> ItemId {
    ItemId(topology::encode(&[
        Some("subdevice"),
        Some(endpoint),
        Some(child),
    ]))
}

/// The devices of the topology and what reaches them, beside `computers`.
pub(crate) fn graph(topology: &Topology, computers: &[Computer], now_ms: u64) -> Graph {
    let endpoints: BTreeMap<&str, &Endpoint> = topology
        .runtimes()
        .flat_map(|runtime| runtime.endpoints.iter())
        .map(|endpoint| (endpoint.id.as_str(), endpoint))
        .collect();
    let connections: Vec<&Connection> = computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.connections)
        .collect();
    let names: BTreeMap<&str, &str> = computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .map(|runtime| (runtime.id.as_str(), runtime.name.as_str()))
        .chain(
            connections
                .iter()
                .map(|connection| (connection.id.as_str(), connection.name.as_str())),
        )
        .collect();
    let systems = Systems {
        links: &topology.links,
        endpoints: &endpoints,
        connections: connections
            .iter()
            .map(|connection| (connection.id.as_str(), *connection))
            .collect(),
        names: &names,
        now_ms,
    };
    let mut devices = systems.cards(topology);
    for connection in &connections {
        if let Some(endpoint) = endpoints.get(connection.id.as_str()) {
            devices.extend(
                endpoint
                    .children
                    .iter()
                    .map(|child| subdevice(child, endpoint, connection)),
            );
        }
    }
    let known: BTreeSet<&str> = names
        .keys()
        .copied()
        .chain(devices.iter().map(|device| device.id.as_str()))
        .collect();
    let links = topology
        .links
        .iter()
        .filter(|link| known.contains(link.from.as_str()) && known.contains(link.to.as_str()))
        .map(link)
        .collect();
    Graph { devices, links }
}

/// A saved project can name the same system as a live connection. Use a
/// proven link for the card and its measurements when available (§5.13).
fn first_link<'a>(links: &'a [FleetLink], id: &str) -> Option<&'a FleetLink> {
    links
        .iter()
        .filter(|link| link.to == id || link.from == id)
        .min_by_key(|link| !health::link_proven(&link.status))
}

/// The node at the other end of a link from `id`.
fn far_end<'a>(link: &'a FleetLink, id: &str) -> &'a str {
    if link.to == id {
        &link.from
    } else {
        &link.to
    }
}

/// The role of the system at the other end of a link: the mirror of truST's own role on it. An
/// MQTT link always reaches a broker.
fn counterpart_role(link: &FleetLink) -> &str {
    if link.protocol == "mqtt" {
        return texts::COUNTERPART_BROKER;
    }
    match link.role.as_deref().unwrap_or_default() {
        "server" => texts::COUNTERPART_CLIENT,
        "client" => texts::COUNTERPART_SERVER,
        "master" => texts::COUNTERPART_SLAVES,
        "advertise" | "" => texts::COUNTERPART_PEER,
        role => role,
    }
}

/// What the system `id` presents (`presents`): a client link names the remote server
/// (`ADS server`, `OPC UA server`), a server link the remote client (`OPC UA client`,
/// `ADS client`), and every other link its protocol's product name and the counterpart's role.
pub(crate) fn presents(id: &str, links: &[FleetLink]) -> String {
    let Some(link) = first_link(links, id) else {
        return texts::PRESENTS_EXTERNAL_SYSTEM.to_owned();
    };
    let role = counterpart_role(link);
    let named = match (link.protocol.as_str(), role) {
        ("mesh", _) => graph::RUNTIME_KIND,
        ("opcua_client", texts::COUNTERPART_SERVER) => texts::OPCUA_SERVER,
        ("opcua", texts::COUNTERPART_CLIENT) => texts::OPCUA_CLIENT,
        ("ads", texts::COUNTERPART_SERVER) => texts::ADS_SERVER,
        ("ads_server", texts::COUNTERPART_CLIENT) => texts::ADS_CLIENT,
        _ => return texts::presents(&protocol_name(&link.protocol), role),
    };
    named.to_owned()
}

/// The name a system is shown with (`device_label`, specification 25 §5.7): a name that is only
/// its protocol's identifier, or what a client or server link presents, reads as the product
/// name, and a name that starts with one, such as `modbus_tcp 127.0.0.1:502`, starts with the
/// product name instead.
pub(crate) fn device_label(id: &str, name: &str, links: &[FleetLink]) -> String {
    let name = name.trim();
    let Some(link) = first_link(links, id) else {
        return if name.is_empty() {
            texts::EXTERNAL_SYSTEM.to_owned()
        } else {
            name.to_owned()
        };
    };
    let protocol = link.protocol.as_str();
    let directional = matches!(protocol, "ads" | "ads_server" | "opcua" | "opcua_client");
    let rendered = if directional {
        presents(id, links)
    } else {
        protocol_name(protocol)
    };
    let lower = name.to_ascii_lowercase();
    let mut prefixes = Vec::new();
    if directional {
        prefixes.push(rendered.to_ascii_lowercase());
    }
    prefixes.push(protocol.to_ascii_lowercase());
    prefixes.push(protocol.replace('_', " ").to_ascii_lowercase());
    for prefix in prefixes {
        if lower == prefix {
            return rendered;
        }
        if lower.starts_with(&format!("{prefix} ")) {
            return format!("{rendered}{}", name.get(prefix.len()..).unwrap_or_default());
        }
    }
    name.to_owned()
}

/// The state of what a link or a bus reaches: what `health` proves, and until it proves anything
/// the state of the connection that reaches it, which knows whether its runtime runs. One that the user
/// has turned off is off, also while the program still reaches it.
fn state_of(health: &str, connection: Option<&Connection>) -> Pill {
    let off = |connection: &Connection| connection.marks.contains(&Mark::Disabled);
    match connection {
        Some(connection) if off(connection) || !health::link_proven(health) => {
            connection.state.clone()
        }
        _ => states::connection(states::Reported {
            protocol: "",
            role: "",
            health,
            runs: None,
            silent: false,
            simulator: false,
            lost: false,
        }),
    }
}

/// A link as the runtime reports it.
fn link(link: &FleetLink) -> Link {
    Link {
        id: ItemId(
            link.id
                .clone()
                .unwrap_or_else(|| format!("link:{}:{}:{}", link.protocol, link.from, link.to)),
        ),
        from: ItemId(link.from.clone()),
        to: ItemId(link.to.clone()),
        protocol: protocol_name(&link.protocol),
        detail: link.detail.clone().unwrap_or_default(),
        secure: link.secure,
    }
}

/// What the card of a shared or external system is drawn from.
struct System<'a> {
    /// Its identity.
    id: &'a str,
    /// Its name as reported.
    name: &'a str,
    /// A shared or an external system.
    kind: DeviceKind,
    /// Its address, for a shared system.
    address: &'a str,
    /// The names of the runtimes that use it, for a shared system.
    used_by: String,
}

/// What the connection at a system's far end reports: when it was last seen and its response
/// time.
struct Seen {
    last_seen: Option<String>,
    response_time: Option<String>,
}

/// What the cards of the shared and external systems read.
struct Systems<'a> {
    links: &'a [FleetLink],
    endpoints: &'a BTreeMap<&'a str, &'a Endpoint>,
    connections: BTreeMap<&'a str, &'a Connection>,
    names: &'a BTreeMap<&'a str, &'a str>,
    now_ms: u64,
}

impl Systems<'_> {
    /// The cards of the shared systems, then of the external systems.
    fn cards(&self, topology: &Topology) -> Vec<Device> {
        let shared = topology.shared.iter().map(|shared| {
            let used_by: Vec<&str> = shared
                .used_by
                .iter()
                .filter_map(|runtime| self.names.get(runtime.as_str()).copied())
                .collect();
            self.card(&System {
                id: &shared.id,
                name: Some(shared.name.trim())
                    .filter(|name| !name.is_empty())
                    .unwrap_or(shared.address.trim()),
                kind: DeviceKind::Shared,
                address: shared.address.trim(),
                used_by: used_by.join(", "),
            })
        });
        let external = topology.external.iter().map(|external| {
            let name = external.name.trim();
            // Another runtime of the mesh is known by its address only.
            let peer = name.contains(':')
                && first_link(self.links, &external.id).is_some_and(|link| link.protocol == "mesh");
            let (name, address) = if peer {
                (graph::RUNTIME_KIND, of_locator(name))
            } else {
                (name, "")
            };
            self.card(&System {
                id: &external.id,
                name,
                kind: DeviceKind::External,
                address,
                used_by: String::new(),
            })
        });
        shared.chain(external).collect()
    }

    /// The card of a shared or external system.
    fn card(&self, system: &System<'_>) -> Device {
        let id = ItemId(system.id.to_owned());
        let name = device_label(system.id, system.name, self.links);
        let presents = presents(system.id, self.links);
        let link = first_link(self.links, system.id);
        let far = link.map(|link| far_end(link, system.id));
        // The mesh runs, and the other runtime has not shown itself.
        let silent = link.is_some_and(|link| {
            link.protocol == "mesh" && link.status.trim().eq_ignore_ascii_case("degraded")
        });
        let status = link.map(|link| {
            let connection = far.and_then(|far| self.connections.get(far).copied());
            if silent {
                Pill {
                    word: NO_CONNECTION.to_owned(),
                    tone: Tone::Warning,
                    live: false,
                }
            } else {
                state_of(&link.status, connection)
            }
        });
        let live = far
            .and_then(|far| self.endpoints.get(far))
            .and_then(|endpoint| endpoint.live.as_ref());
        let seen = Seen {
            last_seen: connections::last_seen(live, self.now_ms),
            response_time: connections::response_time(live),
        };
        let belongs_to = Some(system.used_by.as_str())
            .filter(|names| !names.is_empty())
            .or_else(|| far.and_then(|far| self.names.get(far).copied()));
        let state = status.as_ref().map(|status| status.word.as_str());
        Device {
            list: list::cells(
                "device",
                [
                    (list::KIND, Some(graph::KIND_DEVICE)),
                    (list::NAME, Some(name.as_str())),
                    (list::STATE, state),
                    (list::ADDRESS, Some(system.address)),
                    (list::TYPE, Some(presents.as_str())),
                    (list::BELONGS_TO, belongs_to),
                    (list::DETAIL, link.and_then(|link| link.detail.as_deref())),
                    (list::LAST_SEEN, seen.last_seen.as_deref()),
                    (list::RESPONSE_TIME, seen.response_time.as_deref()),
                ],
            ),
            inspector: Inspector {
                kind: presents.clone(),
                title: name.clone(),
                health: status.clone(),
                about: None,
                problem: None,
                tiles: Vec::new(),
                primary: Vec::new(),
                secondary: Vec::new(),
                sections: vec![Section {
                    heading: None,
                    rows: system_rows(system, &seen),
                }],
                settings: false,
                activity: false,
            },
            kind: system.kind,
            name,
            presents,
            address: Some(system.address.to_owned()).filter(|address| !address.is_empty()),
            // The address of the system is shown already, and says nothing about its state.
            detail: link
                .and_then(|link| link.detail.as_deref())
                .map(runtimes::clean_detail)
                .filter(|detail| !detail.is_empty() && of_locator(detail) != system.address)
                .or_else(|| silent.then(|| texts::PEER_SILENT.to_owned())),
            status,
            owner: None,
            position: None,
            dimmed: false,
            hidden: false,
            id,
        }
    }
}

/// The rows of a status, the last time seen and the response time.
fn seen_rows(status: Option<&Pill>, seen: &Seen) -> Vec<Row> {
    let mut rows: Vec<Row> = status
        .map(|status| Row {
            tone: Some(status.tone),
            ..row(graph::ROW_STATE, status.word.as_str())
        })
        .into_iter()
        .collect();
    rows.extend(
        seen.last_seen
            .as_deref()
            .map(|seen| row(ROW_LAST_SEEN, seen)),
    );
    rows.extend(
        seen.response_time
            .as_deref()
            .map(|time| row(ROW_RESPONSE_TIME, time)),
    );
    rows
}

/// A system's facts in its inspector: its address, the runtimes that use it, and when it was seen. Its
/// state stands above them.
fn system_rows(system: &System<'_>, seen: &Seen) -> Vec<Row> {
    let mut rows = Vec::new();
    for (label, value) in [
        (graph::ROW_ADDRESS, system.address),
        (texts::ROW_USED_BY, system.used_by.as_str()),
    ] {
        if !value.is_empty() {
            rows.push(row(label, value));
        }
    }
    rows.extend(seen_rows(None, seen));
    rows
}

/// The name of a terminal without its `place` on the bus, with which a runtime ends it, such as
/// `EL1008 (slot 1)`: the place stands beside it.
pub(crate) fn without_place<'a>(name: &'a str, place: Option<&str>) -> &'a str {
    let name = name.trim();
    place
        .and_then(|place| name.strip_suffix(&format!("(slot {place})")))
        .map_or(name, str::trim_end)
}

/// A device on the bus of `connection` (specification 25 §5.13): its own name, model, slot,
/// channels and health.
fn subdevice(child: &FleetEndpointChild, endpoint: &Endpoint, connection: &Connection) -> Device {
    let id = subdevice_id(&endpoint.id, &child.id);
    let model = child
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty());
    let place = child.slot.map(|slot| slot.to_string());
    let name = Some(without_place(&child.name, place.as_deref()))
        .filter(|name| !name.is_empty())
        .or(model)
        .unwrap_or(child.id.trim())
        .to_owned();
    let kind = texts::bus_device(&connection.protocol_name);
    let own_name = model.filter(|model| !model.eq_ignore_ascii_case(&name));
    let signals = model
        .and_then(ethercat_module_kind)
        .zip(child.channels)
        .map(|(kind, channels)| texts::terminal(kind, channels));
    let presents = signals
        .clone()
        .map(|(_, signals)| signals)
        .or(own_name.map(str::to_owned))
        .unwrap_or_else(|| kind.clone());
    let health = child.health.trim();
    let status = state_of(health, Some(connection));
    // A runtime reports its bus as one. Then what is wrong with the bus is said here too, in the same words.
    let own = health::link_proven(health);
    let detail = if own { child.detail.trim() } else { "" };
    let said = story::sentence(detail);
    // What is wrong stands above the facts, as on every other panel.
    let problem = if own {
        matches!(status.tone, Tone::Warning | Tone::Error).then(|| Problem {
            tone: status.tone,
            title: said.clone().unwrap_or_else(|| story::NO_REASON.to_owned()),
            text: None,
            fix: Vec::new(),
        })
    } else {
        connection.inspector.problem.clone()
    };
    let facts = [
        own_name.map(|model| (texts::ROW_MODEL, model.to_owned())),
        child.slot.map(|slot| (texts::ROW_PLACE, slot.to_string())),
        signals,
    ];
    let mut rows: Vec<Row> = facts
        .into_iter()
        .flatten()
        .map(|(label, value)| row(label, value))
        .collect();
    if let Some(said) = said.filter(|_| problem.is_none()) {
        rows.push(row(graph::ROW_DETAIL, said));
    }
    // What can be set belongs to the bus.
    rows.push(Row {
        link: Some(connection.id.clone()),
        ..row(texts::ROW_BUS, connection.inspector.title.as_str())
    });
    Device {
        list: list::cells(
            "device",
            [
                (list::KIND, Some(graph::KIND_DEVICE)),
                (list::NAME, Some(name.as_str())),
                (list::STATE, Some(status.word.as_str())),
                (list::TYPE, Some(presents.as_str())),
                (list::BELONGS_TO, Some(connection.inspector.title.as_str())),
                (list::DETAIL, Some(detail)),
                (list::IDENTITY, model.filter(|model| *model != name)),
            ],
        ),
        inspector: Inspector {
            kind,
            title: name.clone(),
            health: Some(status.clone()),
            about: states::is_made_up(&connection.protocol, connection.params.as_ref())
                .then(|| crate::texts::connections::MADE_UP.to_owned()),
            problem,
            tiles: Vec::new(),
            primary: Vec::new(),
            secondary: Vec::new(),
            sections: vec![Section {
                heading: None,
                rows,
            }],
            settings: false,
            activity: false,
        },
        kind: DeviceKind::SubDevice,
        name,
        presents,
        address: None,
        detail: Some(detail.to_owned()).filter(|detail| !detail.is_empty()),
        status: Some(status),
        owner: Some(connection.id.clone()),
        position: child.slot,
        dimmed: false,
        hidden: false,
        id,
    }
}
