//! The answers of the search field (specification 25 §5.14): the items that hold the search, the
//! best first, each with where it is and with what matched when that is not its name. An item
//! that is only lit because its runtime matches is no answer.

use super::branches::Between;
use super::connections::signals;
use super::types::{
    AddDialog, AddEntry, Card, Computer, ComputerKind, Connection, Device, Hit, ItemId, Section,
    Symbol,
};
use crate::texts::cards as texts;
use crate::texts::graph::ROW_RUNTIMES;

/// The most answers that the field lists.
const LIMIT: usize = 12;

/// How well an item answers: by its name's beginning, by its name, by its own address, or by something
/// else in it, which can also be the address of another item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    NameStarts,
    Name,
    Address,
    Content,
}

struct Needle(String);

impl Needle {
    fn held_by(&self, text: &str) -> bool {
        text.to_lowercase().contains(&self.0)
    }

    /// Ranks an item, and says what matched when its name does not hold the search.
    fn rank<'a>(
        &self,
        name: &str,
        facts: &[(&'a str, Option<&'a str>)],
        sections: impl IntoIterator<Item = &'a Section>,
    ) -> Option<(Rank, Option<String>)> {
        let lower = name.to_lowercase();
        if lower.starts_with(&self.0) {
            return Some((Rank::NameStarts, None));
        }
        if lower.contains(&self.0) {
            return Some((Rank::Name, None));
        }
        let shown = facts
            .iter()
            .filter_map(|(label, value)| Some((*label, (*value)?)))
            .chain(
                sections
                    .into_iter()
                    .flat_map(|section| &section.rows)
                    // What it leads to answers for itself.
                    .filter(|row| row.link.is_none())
                    .map(|row| (row.label.as_str(), row.value.as_str())),
            )
            .find(|(label, value)| self.held_by(value) || self.held_by(label))?;
        let rank = match shown.0 {
            texts::ADDRESS => Rank::Address,
            _ => Rank::Content,
        };
        Some((rank, Some(texts::fact(shown.0, shown.1))))
    }
}

/// What a connection is found by beside its name.
fn facts(connection: &Connection) -> Vec<(&str, Option<&str>)> {
    let mut facts = vec![
        (texts::PROTOCOL, Some(connection.protocol_name.as_str())),
        (texts::ADDRESS, connection.address.as_deref()),
        (texts::STATE, Some(connection.state.word.as_str())),
        (texts::REASON, connection.detail.as_deref()),
    ];
    facts.extend(signals(connection.params.as_ref()));
    facts
}

/// The most entries of the add window that the field offers.
const OFFERED: usize = 4;

/// What can be added that `query` names, those with the name first.
pub(crate) fn offered(add: &AddDialog, query: &str) -> Vec<AddEntry> {
    let needle = Needle(query.trim().to_lowercase());
    if needle.0.is_empty() {
        return Vec::new();
    }
    let mut entries: Vec<&AddEntry> = std::iter::once(&add.runtimes)
        .chain(&add.groups)
        .flat_map(|group| &group.entries)
        .filter(|entry| entry.action.enabled)
        .filter(|entry| needle.held_by(&entry.title) || needle.held_by(&entry.purpose))
        .collect();
    entries.sort_by_key(|entry| !needle.held_by(&entry.title));
    entries.into_iter().take(OFFERED).cloned().collect()
}

/// The items that answer `query`.
pub(crate) fn find(
    computers: &[Computer],
    devices: &[Device],
    between: &Between,
    query: &str,
) -> Vec<Hit> {
    let needle = Needle(query.trim().to_lowercase());
    if needle.0.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(Rank, Hit)> = Vec::new();
    let mut add = |ranked: Option<(Rank, Option<String>)>, hit: Hit| {
        if let Some((rank, because)) = ranked {
            found.push((rank, Hit { because, ..hit }));
        }
    };
    for computer in computers {
        for runtime in &computer.runtimes {
            let place = computer.heading.as_str();
            add(
                needle.rank(
                    &runtime.name,
                    &[
                        (texts::STATE, Some(runtime.state.word.as_str())),
                        (texts::ADDRESS, runtime.address.as_deref()),
                        (texts::RUNS_ON, Some(place)),
                    ],
                    &runtime.inspector.sections,
                ),
                hit(
                    &runtime.id,
                    &runtime.name,
                    place,
                    Symbol::Runtime { icon: runtime.icon },
                ),
            );
            for connection in runtime.connections.iter().filter(|item| !item.hidden) {
                let name = card(&runtime.branches, &connection.id)
                    .map_or(connection.inspector.title.as_str(), |card| {
                        card.name.as_str()
                    });
                let facts = facts(connection);
                add(
                    needle.rank(name, &facts, &connection.inspector.sections),
                    hit(
                        &connection.id,
                        name,
                        &texts::at(&texts::what(&connection.protocol), &runtime.name),
                        protocol(&connection.protocol),
                    ),
                );
            }
        }
        if computer.runtimes.is_empty() || computer.runtimes.len() > 1 {
            // Its panel names the runtimes on it, and each of them answers for itself.
            let own = computer
                .inspector
                .sections
                .iter()
                .filter(|section| section.heading.as_deref() != Some(ROW_RUNTIMES));
            add(
                needle.rank(&computer.heading, &[], own),
                hit(
                    &computer.id,
                    &computer.heading,
                    texts::COMPUTER,
                    Symbol::Computer {
                        chip: computer.kind == ComputerKind::Chip,
                    },
                ),
            );
        }
    }
    for card in own_cards(computers, between) {
        let Some(device) = devices.iter().find(|device| device.id == card.item) else {
            continue;
        };
        add(
            needle.rank(
                &card.name,
                &[
                    (texts::ADDRESS, card.address.as_deref()),
                    (texts::STATE, Some(card.state.word.as_str())),
                    (texts::REASON, device.detail.as_deref()),
                ],
                &device.inspector.sections,
            ),
            hit(
                &card.item,
                &card.name,
                &texts::chip(&card.protocol),
                card.symbol.clone(),
            ),
        );
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.truncate(LIMIT);
    found.into_iter().map(|(_, hit)| hit).collect()
}

/// The cards of the devices that answer for themselves. One that is its connection's card is that
/// connection's answer.
fn own_cards<'a>(
    computers: &'a [Computer],
    between: &'a Between,
) -> impl Iterator<Item = &'a Card> {
    let shared = between.shared.iter().map(|shared| &shared.branch);
    computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.branches)
        .chain(shared)
        .flat_map(|branch| &branch.cards)
        .filter(|card| card.item != card.connection && !card.hidden)
}

fn card<'a>(branches: &'a [super::types::Branch], item: &ItemId) -> Option<&'a Card> {
    branches
        .iter()
        .flat_map(|branch| &branch.cards)
        .find(|card| card.item == *item)
}

fn protocol(protocol: &str) -> Symbol {
    Symbol::Protocol {
        protocol: protocol.to_owned(),
    }
}

fn hit(item: &ItemId, name: &str, place: &str, symbol: Symbol) -> Hit {
    Hit {
        item: item.clone(),
        name: name.to_owned(),
        place: place.to_owned(),
        symbol,
        because: None,
    }
}
