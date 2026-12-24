//! The panel of a device that several connections reach (specification 25 §5.7 and §5.13), of several
//! runtimes or of one. It names them and leads to each, which has its own settings, its own test and its
//! own removal.

use super::branches::Between;
use super::connections::row;
use super::list;
use super::types::{Card, Computer, Connection, Device, Inspector, ItemId, Row, Runtime, Section};
use crate::texts::cards as texts;
use crate::texts::graph;

/// Gives each device that several connections reach the name, the state and the panel of its card.
pub(super) fn describe(devices: &mut [Device], between: &Between, computers: &[Computer]) {
    let runtimes = computers.iter().flat_map(|computer| &computer.runtimes);
    let own = runtimes
        .flat_map(|runtime| &runtime.branches)
        .flat_map(|branch| &branch.cards)
        .filter(|card| between.users.contains_key(&card.item));
    let shared = between
        .shared
        .iter()
        .flat_map(|shared| &shared.branch.cards);
    for card in own.chain(shared) {
        let of_card = |device: &&mut Device| device.id == card.item;
        if let Some(device) = devices.iter_mut().find(of_card) {
            device.name.clone_from(&card.name);
            device.address.clone_from(&card.address);
            let connections = between.users.get(&card.item).map_or(&[][..], Vec::as_slice);
            let users = users(connections, computers);
            let names = names(&users);
            let cells = &mut device.list.cells;
            cells.insert(list::BELONGS_TO.to_owned(), names.join(", "));
            device.inspector = panel(card, &users);
        }
    }
}

/// The runtimes of `connections`, each with its connection, in their order on the canvas.
fn users<'a>(
    connections: &[ItemId],
    computers: &'a [Computer],
) -> Vec<(&'a Runtime, &'a Connection)> {
    let runtimes = || computers.iter().flat_map(|computer| &computer.runtimes);
    connections
        .iter()
        .filter_map(|id| {
            runtimes().find_map(|runtime| {
                let mut own = runtime.connections.iter();
                Some((runtime, own.find(|connection| connection.id == *id)?))
            })
        })
        .collect()
}

/// The name of each runtime, once.
fn names<'a>(users: &[(&'a Runtime, &'a Connection)]) -> Vec<&'a str> {
    let mut names: Vec<&str> = Vec::new();
    for (runtime, _) in users {
        if !names.contains(&runtime.name.as_str()) {
            names.push(&runtime.name);
        }
    }
    names
}

fn panel(card: &Card, users: &[(&Runtime, &Connection)]) -> Inspector {
    let telling = users
        .iter()
        .map(|(_, connection)| connection)
        .find(|connection| connection.id == card.connection);
    let address = card.address.as_deref().map(|address| Row {
        copy: Some(address.to_owned()),
        ..row(graph::ROW_ADDRESS, address)
    });
    Inspector {
        kind: texts::what(&card.protocol),
        title: card.name.clone(),
        health: Some(card.state.clone()),
        about: Some(
            if names(users).len() > 1 {
                texts::EACH_HAS_ITS_SETTINGS
            } else {
                texts::EACH_CONNECTION_HAS_ITS_SETTINGS
            }
            .to_owned(),
        ),
        problem: telling.and_then(|connection| connection.inspector.problem.clone()),
        tiles: Vec::new(),
        primary: Vec::new(),
        secondary: Vec::new(),
        sections: vec![
            Section {
                heading: None,
                rows: address.into_iter().collect(),
            },
            Section {
                heading: Some(
                    if names(users).len() > 1 {
                        texts::USED_BY
                    } else {
                        texts::CONNECTIONS
                    }
                    .to_owned(),
                ),
                rows: used_by(users),
            },
        ],
        settings: false,
        activity: false,
    }
}

/// The runtimes that use the device, each with the state of its connection and the way to it. A runtime
/// with several numbers them; the only one names its connections.
fn used_by(users: &[(&Runtime, &Connection)]) -> Vec<Row> {
    let of_one = names(users).len() == 1;
    users
        .iter()
        .enumerate()
        .map(|(index, (runtime, connection))| {
            let earlier = users[..index]
                .iter()
                .filter(|(other, _)| other.id == runtime.id)
                .count();
            Row {
                tone: Some(connection.state.tone),
                link: Some(connection.id.clone()),
                ..row(
                    &if of_one {
                        texts::numbered(&connection.inspector.title, same_name(users, index))
                    } else {
                        texts::numbered(&runtime.name, earlier + 1)
                    },
                    connection.state.word.as_str(),
                )
            }
        })
        .collect()
}

/// Which of the connections with its name the one at `index` is, counted from 1.
fn same_name(users: &[(&Runtime, &Connection)], index: usize) -> usize {
    let name = &users[index].1.inspector.title;
    let earlier = users[..index].iter();
    earlier
        .filter(|(_, other)| other.inspector.title == *name)
        .count()
        + 1
}
