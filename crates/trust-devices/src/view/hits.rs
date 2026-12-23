//! The answers of the search field (specification 25 §5.5): the items that hold the search, the
//! best first, each with where it is and with what matched when that is not its name. An item
//! that is only lit because its runtime matches is no answer.

use super::branches::Between;
use super::connections::signals;
use super::types::{
    Card, Computer, ComputerKind, Connection, Device, Hit, ItemId, Section, Symbol,
};
use crate::texts::cards as texts;
use crate::texts::graph::ROW_RUNTIMES;

/// The most answers that the field lists.
const LIMIT: usize = 12;

/// How well an item answers: by its name's beginning, by its name, or by something in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    NameStarts,
    Name,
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
                    .map(|row| (row.label.as_str(), row.value.as_str())),
            )
            .find(|(label, value)| self.held_by(value) || self.held_by(label))?;
        Some((Rank::Content, Some(texts::fact(shown.0, shown.1))))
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
            let place = computer.platform.as_deref().unwrap_or(&computer.heading);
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
                    .map_or(connection.name.as_str(), |card| card.name.as_str());
                let facts = facts(connection);
                add(
                    needle.rank(name, &facts, &connection.inspector.sections),
                    hit(
                        &connection.id,
                        name,
                        &texts::at(&connection.protocol_name, &runtime.name),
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
    // A device that is its connection's card is that connection's answer.
    let cards = computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.branches)
        .flat_map(|branch| &branch.cards)
        .chain(between.shared.iter().map(|shared| &shared.card));
    for card in cards.filter(|card| card.item != card.connection && !card.hidden) {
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
                protocol(&card.protocol),
            ),
        );
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.truncate(LIMIT);
    found.into_iter().map(|(_, hit)| hit).collect()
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
