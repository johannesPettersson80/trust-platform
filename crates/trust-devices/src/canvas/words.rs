//! The words of the canvas's nodes and links, taken from the panel's own rules and projection of
//! the same topology (specification 25 §5.15): one wording, one owner. The webview draws them and
//! words nothing of its own.

use trust_runtime::fleet_topology::FleetLink;

use super::fleet::{ExternalView, FleetLinkView};
use crate::texts::connections as connection_texts;
use crate::texts::devices::status_and_detail;
use crate::texts::graph as texts;
use crate::topology::Endpoint;
use crate::view::devices::{self, Graph};
use crate::view::types::{Inspector, Row};
use crate::view::{connections, health};

/// The rows of every section of a panel inspector, in order.
pub(super) fn rows_of(inspector: &Inspector) -> Vec<Row> {
    inspector
        .sections
        .iter()
        .flat_map(|section| section.rows.iter().cloned())
        .collect()
}

/// The node of the shared or external system `id`, named `name`: its label, what it presents and
/// its inspector rows, as the panel's card of the system words them (§5.13).
pub(super) fn external_view(graph: &Graph, id: &str, name: &str, kind: &str) -> ExternalView {
    let card = graph.devices.iter().find(|device| device.id.0 == id);
    ExternalView {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: kind.to_owned(),
        label: card.map_or_else(|| name.to_owned(), |card| card.name.clone()),
        presents: card.map(|card| card.presents.clone()).unwrap_or_default(),
        kind_label: card.map_or_else(
            || crate::texts::devices::EXTERNAL_SYSTEM.to_owned(),
            |card| card.inspector.kind.clone(),
        ),
        summary: card
            .map(|card| rows_of(&card.inspector))
            .unwrap_or_default(),
        hover: card.map(|card| card.hover.rows.clone()).unwrap_or_default(),
    }
}

/// A link with its status's word and its status and detail on hover, as the panel words them
/// (§5.5).
pub(super) fn link_view(link: &FleetLink) -> FleetLinkView {
    let panel = devices::link(link);
    FleetLinkView {
        id: link.id.clone().unwrap_or_default(),
        from: link.from.clone(),
        to: link.to.clone(),
        protocol: link.protocol.clone(),
        role: link.role.clone().unwrap_or_default(),
        status: link.status.clone(),
        detail: link.detail.clone(),
        secure: link.secure,
        status_word: panel.status.map(|status| status.word).unwrap_or_default(),
        hover_text: panel.hover_text.unwrap_or_default(),
        arrow: panel.arrow,
    }
}

/// The words of a connection's state.
pub(super) struct EndpointState {
    /// Whether it is a draft that nothing has applied yet (§5.3).
    pub(super) draft: bool,
    /// The word of its band: `DRAFT` for a draft, else its health's product word.
    pub(super) word: String,
    /// Its health's product word and its detail, as a link to it shows them on hover.
    pub(super) hover_text: String,
    /// The role word of its band, `DRAFT` for a draft (§5.13).
    pub(super) role_word: String,
    /// Its role word as its inspector's kind writes it, such as `Pub/Sub`.
    pub(super) role_caption: String,
    /// The facts its hover card shows: its protocol, role and state, its connector's rows and its
    /// detail.
    pub(super) hover: Vec<Row>,
}

/// The words of `endpoint`'s state, as the panel words them.
pub(super) fn endpoint_state(endpoint: &Endpoint) -> EndpointState {
    let draft = health::draft_like(
        &endpoint.protocol,
        endpoint.role.as_deref().unwrap_or_default(),
        &endpoint.health,
    );
    let health = texts::health_word(&endpoint.health);
    let (role_word, role_caption) = connections::role_words(endpoint);
    let draft_word = || connection_texts::DRAFT.to_owned();
    EndpointState {
        draft,
        word: if draft { draft_word() } else { health.clone() },
        hover_text: status_and_detail(&health, &endpoint.detail),
        role_word: if draft { draft_word() } else { role_word },
        role_caption,
        hover: connections::hover_summary(endpoint),
    }
}
