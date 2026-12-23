//! What the canvas draws under and between the runtimes (specification 25 §5.4): the wiring.
//!
//! - A [`Branch`] is one protocol of one runtime: the line down from its card, the protocol's
//!   chip on it, and the devices at its end. A device with a problem comes first, except on a
//!   fieldbus, whose devices keep the order in which they are wired.
//! - A device that one connection reaches is that connection's card, so a click on it opens the
//!   connection's settings. A system that several runtimes use is a [`SharedCard`]: one card with
//!   a line from each of them.
//! - A connection by which others reach the runtime, such as its OPC UA server, is a [`Service`]
//!   on the runtime's own card. Two runtimes of the panel that talk to each other have a
//!   [`PeerWire`] between them.
//! - More than [`FOLD_ABOVE`] devices of one protocol start folded into one card that says how
//!   many are connected and how many have a problem.
//!
//! Every connection and every device of the view is drawn; `tests::branches` proves it for every
//! golden view. The webview only places what this module lists.

use std::collections::{BTreeMap, BTreeSet};

use super::states::is_service;
use super::types::{
    ArrowAt, Branch, Card, Computer, Connection, Device, DeviceKind, ItemId, Link, Mark, MeshBus,
    PeerWire, Pill, Runtime, Service, SharedCard, SharedWire, Tone, Wire,
};
use crate::address::without_scheme;
use crate::texts::cards as texts;

/// A branch with more cards than this starts folded.
pub(crate) const FOLD_ABOVE: usize = 12;

/// What the canvas draws between the runtimes.
#[derive(Debug, Default)]
pub(crate) struct Between {
    /// The systems that several runtimes use.
    pub(crate) shared: Vec<SharedCard>,
    /// The lines between two runtimes of the panel.
    pub(crate) peers: Vec<PeerWire>,
}

/// Where a connection is on the canvas: its runtime, and whether that runtime runs.
struct Place<'a> {
    runtime: &'a Runtime,
    connection: &'a Connection,
}

/// Fills the branches and services of every runtime, and answers what is drawn between them.
pub(crate) fn fill(
    computers: &mut [Computer],
    devices: &[Device],
    links: &[Link],
    mesh: &[MeshBus],
) -> Between {
    let drawn = Drawing::of(computers, devices, links, mesh);
    let between = Between {
        shared: drawn.shared(),
        peers: drawn.peers(),
    };
    let mut wiring: BTreeMap<ItemId, (Vec<Branch>, Vec<Service>)> = computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .map(|runtime| {
            (
                runtime.id.clone(),
                (drawn.branches(runtime), Drawing::services(runtime)),
            )
        })
        .collect();
    for runtime in computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
    {
        if let Some((branches, services)) = wiring.remove(&runtime.id) {
            runtime.branches = branches;
            runtime.services = services;
        }
    }
    between
}

/// The graph, indexed for drawing.
struct Drawing<'a> {
    places: BTreeMap<&'a str, Place<'a>>,
    runtimes: BTreeMap<&'a str, &'a ItemId>,
    devices: BTreeMap<&'a str, &'a Device>,
    /// The far ends of every connection: the device or runtime, with the link that reaches it.
    reached: BTreeMap<&'a str, Vec<(&'a str, Option<&'a Link>)>>,
    /// The connections that reach every device.
    users: BTreeMap<&'a str, Vec<(&'a str, Option<&'a Link>)>>,
}

impl<'a> Drawing<'a> {
    fn of(
        computers: &'a [Computer],
        devices: &'a [Device],
        links: &'a [Link],
        mesh: &'a [MeshBus],
    ) -> Self {
        let mut drawing = Self {
            places: computers
                .iter()
                .flat_map(|computer| &computer.runtimes)
                .flat_map(|runtime| {
                    runtime.connections.iter().map(move |connection| Place {
                        runtime,
                        connection,
                    })
                })
                .map(|place| (place.connection.id.as_str(), place))
                .collect(),
            runtimes: computers
                .iter()
                .flat_map(|computer| &computer.runtimes)
                .map(|runtime| (runtime.id.as_str(), &runtime.id))
                .collect(),
            devices: devices
                .iter()
                .map(|device| (device.id.as_str(), device))
                .collect(),
            reached: BTreeMap::new(),
            users: BTreeMap::new(),
        };
        for link in links {
            let (from, to) = (link.from.as_str(), link.to.as_str());
            for (near, far) in [(from, to), (to, from)] {
                if drawing.places.contains_key(near) {
                    drawing.join(near, far, Some(link));
                }
            }
        }
        for bus in mesh {
            // The mesh reports its members and its outside peers, not which member reached a peer.
            // A peer hangs on the first member, which is the only one unless runtimes of this
            // panel form a mesh among themselves.
            let member = bus
                .drops
                .iter()
                .map(|drop| drop.item.as_str())
                .find(|item| drawing.places.contains_key(item));
            for drop in &bus.drops {
                if let (Some(member), Some(_)) = (member, drawing.devices.get(drop.item.as_str())) {
                    drawing.join(member, drop.item.as_str(), None);
                }
            }
        }
        drawing
    }

    fn join(&mut self, near: &'a str, far: &'a str, link: Option<&'a Link>) {
        self.reached.entry(near).or_default().push((far, link));
        if self.devices.contains_key(far) {
            self.users.entry(far).or_default().push((near, link));
        }
    }

    /// Whether several runtimes use the device, so that it is drawn once, between them.
    fn is_shared(&self, device: &str) -> bool {
        let runtimes: BTreeSet<&str> = self
            .users
            .get(device)
            .into_iter()
            .flatten()
            .filter_map(|(connection, _)| self.places.get(connection))
            .map(|place| place.runtime.id.as_str())
            .collect();
        runtimes.len() > 1
    }

    /// The far ends of a connection that are devices.
    fn devices_of(&self, connection: &Connection) -> Vec<(&'a Device, Option<&'a Link>)> {
        self.reached
            .get(connection.id.as_str())
            .into_iter()
            .flatten()
            .filter_map(|(far, link)| Some((*self.devices.get(far)?, *link)))
            .collect()
    }

    /// Whether the connection of `runtime` ends at another runtime of the panel.
    fn reaches_runtime(&self, runtime: &Runtime, connection: &Connection) -> bool {
        self.reached
            .get(connection.id.as_str())
            .into_iter()
            .flatten()
            .any(|(far, _)| self.runtime_at(far).is_some_and(|id| *id != runtime.id))
    }

    /// The runtime at the end `item` of a link: the runtime itself, or the one with the
    /// connection `item`.
    fn runtime_at(&self, item: &str) -> Option<&'a ItemId> {
        self.places
            .get(item)
            .map(|place| &place.runtime.id)
            .or_else(|| self.runtimes.get(item).copied())
    }

    fn branches(&self, runtime: &'a Runtime) -> Vec<Branch> {
        let mut branches: Vec<Branch> = Vec::new();
        for connection in &runtime.connections {
            let cards = self.cards(runtime, connection);
            if cards.is_empty() {
                continue;
            }
            let chain = !connection.subdevices.is_empty();
            // A fieldbus is its own branch: its devices are wired to its connection only.
            let id = if chain {
                format!("{}#{}", connection.id.as_str(), connection.protocol)
            } else {
                format!("{}#{}", runtime.id.as_str(), connection.protocol)
            };
            if let Some(branch) = branches.iter_mut().find(|branch| branch.id == id) {
                branch.cards.extend(cards);
                branch.connection = None;
            } else {
                branches.push(Branch {
                    id,
                    protocol: connection.protocol.clone(),
                    label: texts::chip(&connection.protocol),
                    connection: Some(connection.id.clone()),
                    wire: wire_of(connection, None),
                    cards,
                    chain,
                    summary: Pill {
                        word: String::new(),
                        tone: Tone::Neutral,
                        live: false,
                    },
                    folded: false,
                });
            }
        }
        for branch in &mut branches {
            if !branch.chain {
                branch.cards.sort_by_key(|card| urgency(card.state.tone));
            }
            branch.summary = summary(&branch.cards);
            branch.folded = branch.cards.len() > FOLD_ABOVE;
            if !branch.chain {
                branch.wire = bundled(&branch.cards);
            }
        }
        branches
    }

    /// The cards at the end of one connection.
    fn cards(&self, runtime: &Runtime, connection: &'a Connection) -> Vec<Card> {
        if !connection.subdevices.is_empty() {
            return connection
                .subdevices
                .iter()
                .filter_map(|id| self.devices.get(id.as_str()))
                .map(|device| device_card(device, connection, None))
                .collect();
        }
        let devices = self.devices_of(connection);
        if devices.is_empty() {
            let service = is_service(&connection.protocol);
            return if service || self.reaches_runtime(runtime, connection) {
                Vec::new()
            } else {
                vec![connection_card(connection, None)]
            };
        }
        let own: Vec<_> = devices
            .into_iter()
            .filter(|(device, _)| !self.is_shared(device.id.as_str()))
            .collect();
        // The one device of a client connection is the connection as the user sees it.
        let client = !is_service(&connection.protocol);
        if let ([(device, link)], true) = (own.as_slice(), client) {
            return vec![connection_card(connection, Some((device, *link)))];
        }
        own.into_iter()
            .map(|(device, link)| device_card(device, connection, link))
            .collect()
    }

    fn services(runtime: &Runtime) -> Vec<Service> {
        runtime
            .connections
            .iter()
            .filter(|connection| is_service(&connection.protocol))
            // That the search finds the runtime goes without saying, until it does not work.
            .filter(|connection| connection.protocol != "discovery" || is_wrong(&connection.state))
            .map(|connection| Service {
                item: connection.id.clone(),
                protocol: connection.protocol.clone(),
                label: texts::service_chip(&connection.protocol),
                name: texts::service(&connection.protocol),
                state: connection.state.clone(),
                marks: connection.marks.clone(),
                dimmed: connection.dimmed,
                hidden: connection.hidden,
            })
            .collect()
    }

    fn shared(&self) -> Vec<SharedCard> {
        self.users
            .iter()
            .filter(|(device, _)| self.is_shared(device))
            .filter_map(|(id, users)| {
                let device = self.devices.get(id)?;
                let wires: Vec<SharedWire> = users
                    .iter()
                    .filter_map(|(connection, link)| {
                        let place = self.places.get(connection)?;
                        Some(SharedWire {
                            runtime: place.runtime.id.clone(),
                            connection: place.connection.id.clone(),
                            protocol: place.connection.protocol.clone(),
                            label: texts::chip(&place.connection.protocol),
                            wire: wire_of(place.connection, *link),
                        })
                    })
                    .collect();
                let first = wires.first()?;
                let connection = self.places.get(first.connection.as_str())?.connection;
                Some(SharedCard {
                    card: device_card(device, connection, None),
                    wires,
                })
            })
            .collect()
    }

    fn peers(&self) -> Vec<PeerWire> {
        let mut peers: Vec<PeerWire> = Vec::new();
        for (near, ends) in &self.reached {
            let Some(place) = self.places.get(near) else {
                continue;
            };
            for (far, link) in ends {
                let (Some(link), Some(to)) = (link, self.runtime_at(far)) else {
                    continue;
                };
                // The line starts at the end that the link starts at, so that its arrow is right.
                let far_end =
                    link.from.as_str() != *near && self.places.contains_key(link.from.as_str());
                if far_end || *to == place.runtime.id || peers.iter().any(|peer| peer.id == link.id)
                {
                    continue;
                }
                peers.push(PeerWire {
                    id: link.id.clone(),
                    from: place.runtime.id.clone(),
                    to: to.clone(),
                    connection: place.connection.id.clone(),
                    protocol: place.connection.protocol.clone(),
                    label: texts::chip(&place.connection.protocol),
                    wire: wire_of(place.connection, Some(link)),
                });
            }
        }
        peers
    }
}

/// The order of the cards: a fault first, then a warning, then the rest as they are configured.
fn urgency(tone: Tone) -> u8 {
    match tone {
        Tone::Error => 0,
        Tone::Warning => 1,
        Tone::Ok | Tone::Neutral | Tone::Muted => 2,
    }
}

fn wire_of(connection: &Connection, link: Option<&Link>) -> Wire {
    let proven = link.map_or_else(
        || {
            matches!(
                connection.state.tone,
                Tone::Ok | Tone::Warning | Tone::Error
            )
        },
        |link| link.proven,
    );
    Wire {
        proven,
        live: proven && connection.state.live,
        tone: connection.state.tone,
        arrow: link.map_or(ArrowAt::None, |link| link.arrow),
        secure: link.is_some_and(|link| link.secure),
    }
}

/// The one line that several cards of a protocol share: as bad as its worst device, live as soon
/// as one device answers.
fn bundled(cards: &[Card]) -> Wire {
    let tone = cards
        .iter()
        .map(|card| card.wire.tone)
        .min_by_key(|tone| urgency(*tone))
        .unwrap_or(Tone::Neutral);
    Wire {
        proven: cards.iter().any(|card| card.wire.proven),
        live: cards.iter().any(|card| card.wire.live),
        tone,
        arrow: cards
            .first()
            .map(|card| card.wire.arrow)
            .filter(|arrow| cards.iter().all(|card| card.wire.arrow == *arrow))
            .unwrap_or(ArrowAt::None),
        secure: !cards.is_empty() && cards.iter().all(|card| card.wire.secure),
    }
}

/// The card of a connection, with what is known of the one device it reaches.
fn connection_card(connection: &Connection, device: Option<(&Device, Option<&Link>)>) -> Card {
    let link = device.and_then(|(_, link)| link);
    Card {
        item: connection.id.clone(),
        connection: connection.id.clone(),
        protocol: connection.protocol.clone(),
        name: texts::card_name(
            &connection.name,
            &connection.protocol,
            connection.address.as_deref(),
        ),
        address: connection
            .address
            .as_deref()
            .or_else(|| device.and_then(|(device, _)| device.address.as_deref()))
            .map(|address| without_scheme(address).to_owned()),
        note: connection
            .inspector
            .problem
            .as_ref()
            .filter(|problem| matches!(problem.tone, Tone::Error | Tone::Warning))
            .map(|problem| problem.title.clone()),
        state: connection.state.clone(),
        marks: connection.marks.clone(),
        wire: wire_of(connection, link),
        dimmed: connection.dimmed && device.is_none_or(|(device, _)| device.dimmed),
        hidden: connection.hidden,
    }
}

/// The card of a device that is an item of its own: on a fieldbus, one of several clients of a
/// server, or a system that several runtimes use.
fn device_card(device: &Device, connection: &Connection, link: Option<&Link>) -> Card {
    let state = device
        .status
        .clone()
        .unwrap_or_else(|| connection.state.clone());
    // A mesh peer is known by its address only.
    let peer = connection.protocol == "mesh" && device.name.contains(':');
    let address = device
        .address
        .clone()
        .or_else(|| peer.then(|| device.name.clone()));
    Card {
        item: device.id.clone(),
        connection: connection.id.clone(),
        protocol: connection.protocol.clone(),
        name: if peer {
            texts::MESH_PEER.to_owned()
        } else {
            texts::card_name(&device.name, &connection.protocol, address.as_deref())
        },
        address: address.or_else(|| {
            (device.kind == DeviceKind::SubDevice && device.presents != device.name)
                .then(|| device.presents.clone())
        }),
        note: texts::note(state.tone, device.detail.as_deref(), &device.name),
        wire: Wire {
            proven: matches!(state.tone, Tone::Ok | Tone::Warning | Tone::Error),
            live: state.live,
            tone: state.tone,
            ..wire_of(connection, link)
        },
        state,
        marks: connection
            .marks
            .iter()
            .copied()
            .filter(|mark| *mark == Mark::Disabled)
            .collect(),
        dimmed: device.dimmed,
        hidden: device.hidden || connection.hidden,
    }
}

/// What the cards of a branch say together, for its heading and for the one card of a folded
/// branch.
fn summary(cards: &[Card]) -> Pill {
    let count = |tones: &[Tone]| {
        cards
            .iter()
            .filter(|card| tones.contains(&card.state.tone))
            .count()
    };
    let (connected, problems) = (count(&[Tone::Ok]), count(&[Tone::Error, Tone::Warning]));
    let mut words = cards.iter().map(|card| card.state.word.as_str());
    let state = words
        .next()
        .filter(|first| words.all(|word| word == *first));
    Pill {
        word: texts::summary(cards.len(), connected, problems, state),
        tone: cards
            .iter()
            .map(|card| card.state.tone)
            .min_by_key(|tone| urgency(*tone))
            .unwrap_or(Tone::Neutral),
        live: problems == 0 && connected > 0,
    }
}

/// Whether a state asks for the user's attention.
fn is_wrong(state: &Pill) -> bool {
    matches!(state.tone, Tone::Warning | Tone::Error)
}
