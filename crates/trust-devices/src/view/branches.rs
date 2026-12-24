//! What the canvas draws under and between the runtimes (specification 25 §5.7): the wiring.
//!
//! - A [`Branch`] is one protocol of one runtime: the line down from its card, the protocol's
//!   word on it, and the devices at its end, in the order of the project; those of a fieldbus in the
//!   order in which they are wired. A fault moves none of them.
//! - A device that one connection reaches is that connection's card, so a click on it opens the
//!   connection's settings. What several runtimes use is [`Shared`]: the devices that the same
//!   runtimes reach over the same protocol stand together, with one line from each runtime.
//! - What belongs to the runtime itself stands on its own card, each as a [`Service`]: the built-in
//!   I/O of its board, and what others reach it by while that is on, such as its OPC UA server. The
//!   runtime's panel lists all of them.
//! - Two runtimes of the panel that talk to each other have a [`PeerWire`] between them.
//! - More than [`FOLD_ABOVE`] devices of one protocol start folded into one card that says how
//!   many are connected and how many have a problem.
//!
//! A line only says that two things are connected, so all lines look alike. How well a device works
//! stands on its card. Every connection and every device of the view is drawn or listed in the panel of
//! its runtime; `tests::branches` proves it for every golden view. The webview only places what this
//! module lists.

use std::collections::{BTreeMap, BTreeSet};

use super::connections::row;
use super::devices::Link;
use super::states::{self, is_built_in, is_service};
use super::types::{
    Branch, Card, Computer, Connection, Device, DeviceKind, ItemId, Mark, PeerWire, Pill, Row,
    Runtime, RuntimeIcon, Section, Service, Shared, SharedWire, Symbol, Tone,
};
use crate::address::without_scheme;
use crate::texts::cards as texts;
use crate::texts::connections::protocol_name;
use crate::texts::found::SIMULATED;
use crate::texts::graph;
use crate::texts::states::{CHECK_SETTINGS, CONNECTING};

/// A branch with more cards than this starts folded.
pub(crate) const FOLD_ABOVE: usize = 12;

/// What the canvas draws between the runtimes.
#[derive(Debug, Default)]
pub(crate) struct Between {
    /// What several runtimes use.
    pub(crate) shared: Vec<Shared>,
    /// The connections of each device that several of them reach, in the order of their runtimes on the
    /// canvas.
    pub(crate) users: BTreeMap<ItemId, Vec<ItemId>>,
    /// The lines between two runtimes of the panel.
    pub(crate) peers: Vec<PeerWire>,
}

/// Where a connection is on the canvas: its runtime, and its place among all connections.
struct Place<'a> {
    runtime: &'a Runtime,
    connection: &'a Connection,
    at: usize,
}

/// Fills the branches and services of every runtime, and answers what is drawn between them.
pub(crate) fn fill(computers: &mut [Computer], devices: &[Device], links: &[Link]) -> Between {
    let drawn = Drawing::of(computers, devices, links);
    let between = Between {
        shared: drawn.shared(),
        users: drawn.users_of_all(),
        peers: drawn.peers(),
    };
    let mut wiring: BTreeMap<ItemId, Vec<Branch>> = computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .map(|runtime| (runtime.id.clone(), drawn.branches(runtime)))
        .collect();
    for runtime in computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
    {
        runtime.branches = wiring.remove(&runtime.id).unwrap_or_default();
        runtime.built_in = built_in(runtime);
        runtime.services = services(runtime);
    }
    let mut between = between;
    tell_units_apart(computers, &mut between.shared);
    between
}

/// Says of the devices behind one address, as a gateway has them, which one each of them is.
fn tell_units_apart(computers: &mut [Computer], shared: &mut [Shared]) {
    let runtimes = || computers.iter().flat_map(|computer| &computer.runtimes);
    let units: BTreeMap<ItemId, u64> = runtimes()
        .flat_map(|runtime| &runtime.connections)
        .filter(|connection| connection.protocol == "modbus_tcp")
        .map(|connection| {
            let unit = connection
                .params
                .as_ref()
                .and_then(|params| params.get("unit_id")?.as_u64());
            (connection.id.clone(), unit.unwrap_or(1))
        })
        .collect();
    let mut cards: Vec<&mut Card> = computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
        .flat_map(|runtime| &mut runtime.branches)
        .chain(shared.iter_mut().map(|shared| &mut shared.branch))
        .flat_map(|branch| &mut branch.cards)
        .filter(|card| units.contains_key(&card.connection))
        .collect();
    let mut behind: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    for card in &cards {
        if let Some(address) = &card.address {
            behind
                .entry(address.clone())
                .or_default()
                .insert(units[&card.connection]);
        }
    }
    for card in &mut cards {
        if let Some(address) = card
            .address
            .as_mut()
            .filter(|address| behind[*address].len() > 1)
        {
            *address = texts::unit_at(address, units[&card.connection]);
        }
    }
}

/// The signals of the board that the runtime runs on, and the ones that it makes up itself.
fn built_in(runtime: &Runtime) -> Vec<Service> {
    let own = || {
        let connections = runtime.connections.iter();
        connections.filter(|connection| is_built_in(&connection.protocol))
    };
    own()
        .map(|connection| {
            let alike = own().filter(|other| other.protocol == connection.protocol);
            let label = if alike.count() == 1 {
                texts::chip(&connection.protocol)
            } else {
                connection.inspector.title.clone()
            };
            on_the_card(connection, label, connection.inspector.title.clone())
        })
        .collect()
}

/// What others reach the runtime by, while the project has it on. That the search finds the runtime goes
/// without saying, until it does not work.
fn services(runtime: &Runtime) -> Vec<Service> {
    runtime
        .connections
        .iter()
        .filter(|connection| is_service(&connection.protocol) && is_drawn(runtime.icon, connection))
        .map(|connection| {
            let name = protocol_name(&connection.protocol);
            on_the_card(connection, name.clone(), name)
        })
        .collect()
}

/// Whether the picture shows a connection of the runtime of this kind. What others would reach the
/// runtime by has no place there while the user has it off, nor where the simulator leaves it out. That
/// the runtime is stopped changes nothing: the user finds there what they added, and the card keeps its
/// height.
pub(crate) fn is_drawn(runtime: RuntimeIcon, connection: &Connection) -> bool {
    !is_service(&connection.protocol)
        || (is_offered(connection)
            && states::is_wanted(&connection.state)
            && !is_left_out(runtime, connection))
}

/// Whether the runtime of this kind leaves the connection out, also while it runs.
fn is_left_out(runtime: RuntimeIcon, connection: &Connection) -> bool {
    runtime == RuntimeIcon::Simulator && states::is_not_simulated(&connection.protocol)
}

fn is_offered(connection: &Connection) -> bool {
    is_service(&connection.protocol)
        && (connection.protocol != "discovery" || is_wrong(&connection.state))
}

fn on_the_card(connection: &Connection, label: String, name: String) -> Service {
    Service {
        item: connection.id.clone(),
        protocol: connection.protocol.clone(),
        label,
        name,
        state: connection.state.clone(),
        marks: connection.marks.clone(),
        dimmed: connection.dimmed,
        hidden: connection.hidden,
    }
}

/// Lists in the panel of every runtime what belongs to the runtime itself, each with its state and the
/// way to it: its built-in I/O, and what others reach it by, also what is off. What the simulator
/// leaves out is listed there only when the project has it on.
pub(crate) fn list_in_panels(computers: &mut [Computer]) {
    let runtimes = computers.iter_mut();
    for runtime in runtimes.flat_map(|computer| &mut computer.runtimes) {
        let line = |connection: &Connection, name: &str| Row {
            tone: Some(connection.state.tone),
            link: Some(connection.id.clone()),
            ..row(name, connection.state.word.as_str())
        };
        let shown = |connection: &&Connection| {
            is_offered(connection)
                && !(is_left_out(runtime.icon, connection)
                    && connection.marks.contains(&Mark::Disabled))
                && !connection.hidden
        };
        let built_in = runtime
            .connections
            .iter()
            .filter(|connection| is_built_in(&connection.protocol) && !connection.hidden)
            .map(|connection| line(connection, &connection.inspector.title));
        let services = runtime
            .connections
            .iter()
            .filter(shown)
            .map(|connection| line(connection, &protocol_name(&connection.protocol)));
        let sections = [
            (texts::BUILT_IN, built_in.collect::<Vec<_>>()),
            (graph::SECTION_SERVICES, services.collect()),
        ];
        let sections = sections.into_iter().filter(|(_, rows)| !rows.is_empty());
        let sections: Vec<Section> = sections
            .map(|(heading, rows)| Section {
                heading: Some(heading.to_owned()),
                rows,
            })
            .collect();
        runtime.inspector.sections.extend(sections);
    }
}

/// The graph, indexed for drawing.
struct Drawing<'a> {
    places: BTreeMap<&'a str, Place<'a>>,
    runtimes: BTreeMap<&'a str, &'a ItemId>,
    devices: BTreeMap<&'a str, &'a Device>,
    /// The far ends of every connection: the device or runtime, with the link that reaches it.
    reached: BTreeMap<&'a str, Vec<(&'a str, &'a Link)>>,
    /// The connections that reach every device.
    users: BTreeMap<&'a str, Vec<(&'a str, &'a Link)>>,
}

impl<'a> Drawing<'a> {
    fn of(computers: &'a [Computer], devices: &'a [Device], links: &'a [Link]) -> Self {
        let mut drawing = Self {
            places: computers
                .iter()
                .flat_map(|computer| &computer.runtimes)
                .flat_map(|runtime| {
                    let connections = runtime.connections.iter();
                    connections.map(move |connection| (runtime, connection))
                })
                .enumerate()
                .map(|(at, (runtime, connection))| Place {
                    runtime,
                    connection,
                    at,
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
                    drawing.join(near, far, link);
                }
            }
        }
        drawing
    }

    fn join(&mut self, near: &'a str, far: &'a str, link: &'a Link) {
        self.reached.entry(near).or_default().push((far, link));
        if self.devices.contains_key(far) {
            self.users.entry(far).or_default().push((near, link));
        }
    }

    /// The connections that reach the device, each with its link, as their runtimes stand on the canvas,
    /// whichever reported first.
    fn users_of(&self, device: &str) -> Vec<(&Place<'a>, &'a Link)> {
        let users = self.users.get(device).into_iter().flatten();
        let mut users: Vec<(&Place<'_>, &Link)> = users
            .filter_map(|(connection, link)| Some((self.places.get(connection)?, *link)))
            .collect();
        users.sort_by_key(|(place, _)| place.at);
        users
    }

    /// Whether several lines lead to the device, from several runtimes or over several protocols, so that
    /// it is drawn once, under them.
    fn is_shared(&self, device: &str) -> bool {
        let users = self.users_of(device);
        let lines = users
            .iter()
            .map(|(place, _)| (&place.runtime.id, texts::chip(&place.connection.protocol)));
        lines.collect::<BTreeSet<_>>().len() > 1
    }

    /// The far ends of a connection that are devices.
    fn devices_of(&self, connection: &Connection) -> Vec<(&'a Device, &'a Link)> {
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
        let outside = runtime.connections.iter();
        for connection in outside.filter(|connection| !is_built_in(&connection.protocol)) {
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
                    connection: Some(connection.id.clone()),
                    made_up: states::is_made_up(&connection.protocol, connection.params.as_ref()),
                    chain,
                    ..branch(id, &connection.protocol, cards)
                });
            }
        }
        branches.iter_mut().for_each(settle);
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
            let users = self.users_of(device.id.as_str());
            return match users.as_slice() {
                // Several connections lead to one card, where the first of them stands.
                [(first, _), _, ..] if first.connection.id == connection.id => {
                    shared_card(device, &users).into_iter().collect()
                }
                [_, _, ..] => Vec::new(),
                _ => vec![connection_card(connection, Some((device, link)))],
            };
        }
        own.into_iter()
            .map(|(device, link)| device_card(device, connection, Some(link)))
            .collect()
    }

    /// The connections of every device that several of them reach.
    fn users_of_all(&self) -> BTreeMap<ItemId, Vec<ItemId>> {
        self.devices
            .values()
            .map(|device| {
                let users = self.users_of(device.id.as_str());
                let connections = users.iter().map(|(place, _)| place.connection.id.clone());
                (device.id.clone(), connections.collect::<Vec<_>>())
            })
            .filter(|(_, connections)| connections.len() > 1)
            .collect()
    }

    fn shared(&self) -> Vec<Shared> {
        let mut found: Vec<Shared> = Vec::new();
        for device in self
            .devices
            .values()
            .filter(|device| self.is_shared(device.id.as_str()))
        {
            let users = self.users_of(device.id.as_str());
            let Some(card) = shared_card(device, &users) else {
                continue;
            };
            let wires = wires(&users);
            // A device that is reached over two protocols stands alone, with both words above it.
            let protocol = card.protocol.clone();
            let label = texts::chip(&protocol);
            let alone = wires.iter().any(|wire| wire.label != label);
            let id = if alone {
                format!("shared#{}", device.id.as_str())
            } else {
                let runtimes = wires.iter().map(|wire| wire.runtime.as_str());
                format!(
                    "shared#{protocol}#{}",
                    runtimes.collect::<Vec<_>>().join("#")
                )
            };
            if let Some(frame) = found.iter_mut().find(|shared| shared.branch.id == id) {
                frame.branch.cards.push(card);
                for (wire, more) in frame.wires.iter_mut().zip(wires) {
                    wire.connections.extend(more.connections);
                    wire.secure &= more.secure;
                }
            } else {
                found.push(Shared {
                    branch: branch(id, &protocol, vec![card]),
                    wires,
                });
            }
        }
        for shared in &mut found {
            settle(&mut shared.branch);
        }
        found
    }

    /// The lines between two runtimes: one for each protocol that they talk to each other.
    fn peers(&self) -> Vec<PeerWire> {
        let mut places: Vec<&Place<'_>> = self.places.values().collect();
        places.sort_by_key(|place| place.at);
        let mut peers: Vec<PeerWire> = Vec::new();
        for Place {
            runtime,
            connection,
            ..
        } in places
        {
            let near = connection.id.as_str();
            for (far, link) in self.reached.get(near).into_iter().flatten() {
                let Some(to) = self.runtime_at(far).filter(|to| **to != runtime.id) else {
                    continue;
                };
                // Both ends of a line can be connections of the panel, and it starts at the first.
                let from = link.from.as_str();
                if from != near && self.places.contains_key(from) {
                    continue;
                }
                let label = texts::chip(&connection.protocol);
                let same = |peer: &&mut PeerWire| {
                    let ends = (&peer.from, &peer.to);
                    peer.label == label && (ends == (&runtime.id, to) || ends == (to, &runtime.id))
                };
                if let Some(peer) = peers.iter_mut().find(same) {
                    peer.secure &= link.secure;
                    peer.connections.push(connection.id.clone());
                    continue;
                }
                peers.push(PeerWire {
                    id: link.id.clone(),
                    from: runtime.id.clone(),
                    to: to.clone(),
                    connection: connection.id.clone(),
                    connections: vec![connection.id.clone()],
                    protocol: connection.protocol.clone(),
                    label,
                    secure: link.secure,
                });
            }
        }
        peers
    }
}

/// A branch with these cards, before [`settle`] sums them up.
fn branch(id: String, protocol: &str, cards: Vec<Card>) -> Branch {
    Branch {
        id,
        protocol: protocol.to_owned(),
        label: texts::chip(protocol),
        connection: None,
        secure: false,
        cards,
        chain: false,
        made_up: false,
        summary: Pill {
            word: String::new(),
            tone: Tone::Neutral,
            live: false,
        },
        folded: false,
    }
}

/// Says what the cards of a branch say together.
fn settle(branch: &mut Branch) {
    branch.summary = summary(&branch.cards);
    if branch.chain && is_wrong(&branch.summary) {
        // The runtime reports its bus as one, so that its state says more than a count of terminals.
        let mut words = branch.cards.iter().map(|card| &card.state.word);
        if let Some(word) = words
            .next()
            .filter(|first| words.all(|word| word == *first))
        {
            branch.summary.word.clone_from(word);
        }
    }
    if branch.made_up && !is_wrong(&branch.summary) {
        SIMULATED.clone_into(&mut branch.summary.word);
    }
    branch.folded = branch.cards.len() > FOLD_ABOVE;
    branch.secure = branch.cards.iter().all(|card| card.secure);
}

/// The lines to a device that `users` have in common: one for each runtime and protocol.
fn wires(users: &[(&Place<'_>, &Link)]) -> Vec<SharedWire> {
    let mut wires: Vec<SharedWire> = Vec::new();
    for (
        Place {
            runtime,
            connection,
            ..
        },
        link,
    ) in users
    {
        let label = texts::chip(&connection.protocol);
        let same = |wire: &&mut SharedWire| wire.runtime == runtime.id && wire.label == label;
        if let Some(wire) = wires.iter_mut().find(same) {
            wire.connections.push(connection.id.clone());
            wire.secure &= link.secure;
        } else {
            wires.push(SharedWire {
                runtime: runtime.id.clone(),
                connections: vec![connection.id.clone()],
                protocol: connection.protocol.clone(),
                label,
                secure: link.secure,
            });
        }
    }
    wires
}

/// How urgent a state is: a fault first, then a warning, then the rest.
fn urgency(tone: Tone) -> u8 {
    match tone {
        Tone::Error => 0,
        Tone::Warning => 1,
        Tone::Ok | Tone::Neutral | Tone::Muted => 2,
    }
}

/// The card of a connection, with what is known of the one device it reaches.
fn connection_card(connection: &Connection, device: Option<(&Device, &Link)>) -> Card {
    Card {
        item: connection.id.clone(),
        connection: connection.id.clone(),
        symbol: Symbol::of_device(&connection.protocol),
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
        // `Check settings` says enough. Which one is wrong, and why, takes a sentence, and the panel
        // has room for it.
        note: connection
            .inspector
            .problem
            .as_ref()
            .filter(|_| connection.state.word != CHECK_SETTINGS)
            .filter(|problem| matches!(problem.tone, Tone::Error | Tone::Warning))
            .map(|problem| problem.title.clone()),
        state: connection.state.clone(),
        marks: connection.marks.clone(),
        secure: device.is_some_and(|(_, link)| link.secure),
        position: None,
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
    let address = device.address.clone();
    Card {
        item: device.id.clone(),
        connection: connection.id.clone(),
        symbol: Symbol::of_device(&connection.protocol),
        protocol: connection.protocol.clone(),
        name: if is_service(&connection.protocol) {
            device.name.clone()
        } else {
            texts::card_name(&device.name, &connection.protocol, address.as_deref())
        },
        address: address.or_else(|| {
            (device.kind == DeviceKind::SubDevice && device.presents != device.name)
                .then(|| device.presents.clone())
        }),
        note: texts::note(state.tone, device.detail.as_deref(), &device.name),
        secure: link.is_some_and(|link| link.secure),
        state,
        marks: connection
            .marks
            .iter()
            .copied()
            .filter(|mark| *mark == Mark::Disabled)
            .collect(),
        position: device.position,
        dimmed: device.dimmed,
        hidden: device.hidden || connection.hidden,
    }
}

/// The card of a system that several connections lead to, in their order: named as the first one names
/// it, with the state that says most. `None` without a user.
fn shared_card(device: &Device, users: &[(&Place<'_>, &Link)]) -> Option<Card> {
    let card = |(place, link): &(&Place<'_>, &Link)| {
        connection_card(place.connection, Some((device, link)))
    };
    let named = users.first()?;
    if is_service(&named.0.connection.protocol) {
        return Some(device_card(device, named.0.connection, Some(named.1)));
    }
    let telling = users
        .iter()
        .min_by_key(|(place, _)| says_most(place.connection))?;
    let first = card(named);
    let dimmed = users.iter().all(|(place, _)| place.connection.dimmed);
    Some(Card {
        item: device.id.clone(),
        name: first.name,
        address: first.address,
        dimmed: device.dimmed && dimmed,
        ..card(telling)
    })
}

/// How much the state of one of several connections to a device says about the device: a fault most, then
/// that a runtime does not reach it yet, and one that is turned off least.
fn says_most(connection: &Connection) -> (bool, u8) {
    let tone = match connection.state.tone {
        Tone::Error => 0,
        Tone::Warning => 1,
        _ if connection.state.word == CONNECTING => 2,
        Tone::Ok => 3,
        Tone::Neutral | Tone::Muted => 4,
    };
    (connection.marks.contains(&Mark::Disabled), tone)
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
