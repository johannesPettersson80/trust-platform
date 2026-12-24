//! The list (specification 25 §5.14): what the canvas draws as one table, each thing in one row: a
//! device that one connection reaches is that connection's row, as it is its card. The columns are
//! fixed here; each item fills the cells it has, and a cell it has no value for stays empty.

use std::collections::BTreeMap;

use super::branches::Between;
use super::states;
use super::types::{
    Card, Column, Computer, ComputerKind, Device, ListCells, ListRow, ListView, Runtime, Symbol,
};
use crate::texts::cards;
use crate::texts::connections::{self, protocol_name};
use crate::texts::found::SIMULATED;
use crate::texts::graph as texts;

/// The item's kind in words.
pub(crate) const KIND: &str = "kind";
/// Its name.
pub(crate) const NAME: &str = "name";
/// Its state.
pub(crate) const STATE: &str = "state";
/// Its address.
pub(crate) const ADDRESS: &str = "address";
/// Its platform, runtime kind, protocol or what it presents.
pub(crate) const TYPE: &str = "type";
/// The item that holds it: a runtime's computer, a connection's runtime.
pub(crate) const BELONGS_TO: &str = "belongs_to";
/// Its detail.
pub(crate) const DETAIL: &str = "detail";
/// A connection's live values.
pub(crate) const VALUES: &str = "values";
/// When it was last seen.
pub(crate) const LAST_SEEN: &str = "last_seen";
/// Its response time.
pub(crate) const RESPONSE_TIME: &str = "response_time";
/// Its identity: a computer's host name, a runtime's truST version and platform.
pub(crate) const IDENTITY: &str = "identity";

/// The table of what the canvas draws: every runtime, then what it offers and what is connected to
/// it, a computer without a runtime, and at last the systems that several runtimes use.
pub(crate) fn table(computers: &[Computer], devices: &[Device], between: &Between) -> ListView {
    let mut rows = Vec::new();
    for computer in computers.iter().filter(|computer| !computer.hidden) {
        if computer.runtimes.is_empty() {
            rows.push(ListRow {
                item: computer.id.clone(),
                symbol: Symbol::Computer {
                    chip: computer.kind == ComputerKind::Chip,
                },
                state: computer.reachability.clone(),
                cells: computer.list.cells.clone(),
                dimmed: computer.dimmed,
            });
        }
        for runtime in computer.runtimes.iter().filter(|runtime| !runtime.hidden) {
            rows.push(ListRow {
                item: runtime.id.clone(),
                symbol: Symbol::Runtime { icon: runtime.icon },
                state: runtime.state.clone(),
                cells: runtime.list.cells.clone(),
                dimmed: runtime.dimmed,
            });
            rows.extend(own_rows(runtime));
            rows.extend(
                runtime
                    .branches
                    .iter()
                    .flat_map(|branch| branch.cards.iter().map(move |card| (branch, card)))
                    .filter(|(_, card)| !card.hidden)
                    .map(|(branch, card)| {
                        let mut row = card_row(card, Some(runtime), devices);
                        if branch.made_up {
                            let detail = row.cells.entry(DETAIL.to_owned()).or_default();
                            *detail = texts::joined(&[detail.as_str(), SIMULATED]);
                        }
                        row
                    }),
            );
        }
    }
    rows.extend(
        between
            .shared
            .iter()
            .flat_map(|shared| &shared.branch.cards)
            .filter(|card| !card.hidden)
            .map(|card| card_row(card, None, devices)),
    );
    ListView {
        rows,
        ..list_view()
    }
}

/// The rows of what belongs to the runtime itself: its built-in I/O and what others reach it by.
fn own_rows(runtime: &Runtime) -> impl Iterator<Item = ListRow> + '_ {
    runtime
        .built_in
        .iter()
        .chain(&runtime.services)
        .filter(|service| !service.hidden)
        .map(|service| {
            let mut cells = runtime
                .connections
                .iter()
                .find(|connection| connection.id == service.item)
                .map(|connection| connection.list.cells.clone())
                .unwrap_or_default();
            let kind = if states::is_built_in(&service.protocol) {
                cards::BUILT_IN.to_owned()
            } else {
                protocol_name(&service.protocol)
            };
            cells.insert(NAME.to_owned(), service.name.clone());
            cells.insert(TYPE.to_owned(), kind);
            cells.remove(DETAIL);
            ListRow {
                item: service.item.clone(),
                symbol: Symbol::Protocol {
                    protocol: service.protocol.clone(),
                },
                state: service.state.clone(),
                cells,
                dimmed: service.dimmed,
            }
        })
}

/// The row of a device's card: the facts of its item under the name that the card shows.
fn card_row(card: &Card, runtime: Option<&Runtime>, devices: &[Device]) -> ListRow {
    let mut cells = runtime
        .and_then(|runtime| {
            runtime
                .connections
                .iter()
                .find(|connection| connection.id == card.item)
        })
        .map(|connection| connection.list.cells.clone())
        .or_else(|| {
            devices
                .iter()
                .find(|device| device.id == card.item)
                .map(|device| device.list.cells.clone())
        })
        .unwrap_or_default();
    cells.insert(NAME.to_owned(), card.name.clone());
    cells.insert(TYPE.to_owned(), protocol_name(&card.protocol));
    cells.insert(STATE.to_owned(), card.state.word.clone());
    // What every device of a stopped runtime waits for is said once, by the runtime.
    cells.remove(DETAIL);
    // A terminal's card says what it has where another card says its address.
    let (address, has) = match card.position {
        Some(place) => (Some(connections::at_place(place)), card.address.clone()),
        None => (card.address.clone(), None),
    };
    for (column, value) in [
        (ADDRESS, address),
        (DETAIL, card.note.clone().or(has)),
        (BELONGS_TO, runtime.map(|runtime| runtime.name.clone())),
    ] {
        if let Some(value) = value {
            cells.insert(column.to_owned(), value);
        }
    }
    ListRow {
        item: card.item.clone(),
        symbol: card.symbol.clone(),
        state: card.state.clone(),
        cells,
        dimmed: card.dimmed,
    }
}

/// The columns, in their order.
pub(crate) fn list_view() -> ListView {
    let columns = [
        (NAME, texts::COLUMN_NAME),
        (STATE, texts::COLUMN_STATE),
        (ADDRESS, texts::COLUMN_ADDRESS),
        (TYPE, texts::COLUMN_TYPE),
        (BELONGS_TO, texts::COLUMN_BELONGS_TO),
        (DETAIL, texts::COLUMN_DETAIL),
        (VALUES, texts::COLUMN_VALUES),
        (LAST_SEEN, texts::COLUMN_LAST_SEEN),
        (RESPONSE_TIME, texts::COLUMN_RESPONSE_TIME),
        (IDENTITY, texts::COLUMN_IDENTITY),
    ];
    ListView {
        columns: columns
            .into_iter()
            .map(|(id, label)| Column {
                id: id.to_owned(),
                label: label.to_owned(),
            })
            .collect(),
        rows: Vec::new(),
    }
}

/// A row: the item's kind and the cells that have a value.
pub(crate) fn cells<'a>(
    kind: &str,
    values: impl IntoIterator<Item = (&'static str, Option<&'a str>)>,
) -> ListCells {
    ListCells {
        kind: kind.to_owned(),
        cells: values
            .into_iter()
            .filter_map(|(column, value)| {
                value
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(|value| (column.to_owned(), value.to_owned()))
            })
            .collect::<BTreeMap<_, _>>(),
    }
}

/// What a computer's row shows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ComputerCells<'a> {
    /// Whether it is a chip.
    pub(crate) chip: bool,
    /// Its heading.
    pub(crate) name: &'a str,
    /// `Reachable` or `Unreachable`.
    pub(crate) state: &'a str,
    /// Its address.
    pub(crate) address: Option<&'a str>,
    /// Its platform.
    pub(crate) platform: Option<&'a str>,
    /// Its network's name.
    pub(crate) network: Option<&'a str>,
    /// When it was last seen.
    pub(crate) last_seen: Option<&'a str>,
    /// Its host name.
    pub(crate) host_name: Option<&'a str>,
}

/// A computer's row.
pub(crate) fn computer_cells(computer: &ComputerCells<'_>) -> ListCells {
    let (kind, word) = if computer.chip {
        ("chip", texts::KIND_CHIP)
    } else {
        ("computer", texts::KIND_COMPUTER)
    };
    cells(
        kind,
        [
            (KIND, Some(word)),
            (NAME, Some(computer.name)),
            (STATE, Some(computer.state)),
            (ADDRESS, computer.address),
            (TYPE, computer.platform.or(Some(word))),
            (BELONGS_TO, computer.network),
            (LAST_SEEN, computer.last_seen),
            (IDENTITY, computer.host_name),
        ],
    )
}

/// What a runtime's row shows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RuntimeCells<'a> {
    /// Its name.
    pub(crate) name: &'a str,
    /// Its state word.
    pub(crate) state: &'a str,
    /// Its control address.
    pub(crate) address: Option<&'a str>,
    /// The heading of its computer.
    pub(crate) computer: &'a str,
    /// Its detail.
    pub(crate) detail: &'a str,
    /// Its truST version.
    pub(crate) version: Option<&'a str>,
    /// Its platform.
    pub(crate) platform: Option<&'a str>,
}

/// A runtime's row.
pub(crate) fn runtime_cells(runtime: &RuntimeCells<'_>) -> ListCells {
    let identity = texts::joined(&[
        runtime.version.unwrap_or_default(),
        runtime.platform.unwrap_or_default(),
    ]);
    cells(
        "runtime",
        [
            (KIND, Some(texts::KIND_RUNTIME)),
            (NAME, Some(runtime.name)),
            (STATE, Some(runtime.state)),
            (ADDRESS, runtime.address),
            (TYPE, Some(texts::RUNTIME_KIND)),
            (BELONGS_TO, Some(runtime.computer)),
            (DETAIL, Some(runtime.detail)),
            (IDENTITY, Some(identity.as_str())),
        ],
    )
}
