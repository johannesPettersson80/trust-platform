//! The canvas's add picker (specification 25 §5.9): the groups of the catalog that the canvas
//! holds, as the panel's add dialog groups them, so that the canvas and the panel keep one copy of
//! the rule. The canvas draws the simulated plant's group before them (specification 47 §3): a
//! plant is no protocol of the catalog.

use std::sync::OnceLock;

use serde::Serialize;
use serde_json::Value;
use trust_runtime::control::offline_comm_schema_json;

use crate::panes::add;
use crate::panes::forms::Catalog;
use crate::view::types::{AddEntry, AddGroup};

/// A group of the add picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CanvasAddGroup {
    /// Its name.
    pub label: String,
    /// Whether the picker shows it only on request.
    pub advanced: bool,
    /// Its entries, in their order.
    pub entries: Vec<CanvasAddEntry>,
}

/// An entry of the add picker: a protocol, in the words of its picker entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CanvasAddEntry {
    /// The protocol whose form choosing the entry opens.
    pub protocol: String,
    /// Its title.
    pub title: String,
    /// Its badge.
    pub badge: String,
    /// What the protocol is for.
    pub purpose: String,
}

/// The add picker's groups for the `comm.schema` answer `schema`; `None` while the canvas holds no
/// catalog. A catalog that predates the picker's words takes them from the tool's own
/// (specification 25 §5.14).
pub(super) fn groups(schema: Option<&Value>) -> Option<Vec<CanvasAddGroup>> {
    let catalog = Catalog::served_with_words_of(schema?, own_catalog())?;
    Some(
        add::groups(&catalog, None)
            .into_iter()
            .map(CanvasAddGroup::from)
            .collect(),
    )
}

/// The tool's own catalog, which needs no runtime and is read once.
fn own_catalog() -> Option<&'static Catalog> {
    static OWN: OnceLock<Option<Catalog>> = OnceLock::new();
    OWN.get_or_init(|| {
        offline_comm_schema_json(None)
            .ok()
            .as_ref()
            .and_then(Catalog::parse)
    })
    .as_ref()
}

impl From<AddGroup> for CanvasAddGroup {
    fn from(group: AddGroup) -> Self {
        Self {
            label: group.label,
            advanced: group.advanced,
            entries: group
                .entries
                .into_iter()
                .map(CanvasAddEntry::from)
                .collect(),
        }
    }
}

impl From<AddEntry> for CanvasAddEntry {
    fn from(entry: AddEntry) -> Self {
        Self {
            protocol: entry.protocol,
            title: entry.title,
            badge: entry.badge,
            purpose: entry.purpose,
        }
    }
}
