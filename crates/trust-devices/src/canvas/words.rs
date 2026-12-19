//! The words of the canvas's nodes and links, taken from the panel's own rules and projection of
//! the same topology (specification 25 §5.15): one wording, one owner. The webview draws them and
//! words nothing of its own.

use serde::Serialize;
use trust_runtime::fleet_topology::FleetLink;

use super::fleet::{ExternalView, FleetLinkView};
use crate::texts::connections as connection_texts;
use crate::texts::devices::status_and_detail;
use crate::texts::forms::{GHOST_DETAIL, GHOST_NAME};
use crate::texts::graph as texts;
use crate::topology::{Endpoint, Host};
use crate::view::devices::{self, Graph};
use crate::view::types::{Inspector, Row};
use crate::view::{address, connections, health};

/// The rows of every section of a panel inspector, in order.
pub(super) fn rows_of(inspector: &Inspector) -> Vec<Row> {
    inspector
        .sections
        .iter()
        .flat_map(|section| section.rows.iter().cloned())
        .collect()
}

/// The supporting detail of a computer: its host name and its operating system and architecture,
/// joined by ` · `; without them, `local computer` for this computer, else its first address
/// that is not a loopback address, else its heading.
pub(super) fn host_detail(host: &Host, heading: &str) -> String {
    let os = host.os.trim();
    let arch = host.arch.trim();
    let system = if os.is_empty() && arch.is_empty() {
        String::new()
    } else {
        format!("{os}/{arch}")
    };
    let parts: Vec<&str> = [host.hostname.trim(), system.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    if !parts.is_empty() {
        return parts.join(" · ");
    }
    if heading == texts::THIS_COMPUTER {
        return "local computer".to_owned();
    }
    address::remote_address(host).unwrap_or_else(|| heading.to_owned())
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
        state_pill: card.and_then(|card| card.status.clone()),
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
        protocol_name: panel.protocol_label,
        proven: panel.proven,
        tone: panel.tone,
        state_pill: panel.status,
        role: link.role.clone().unwrap_or_default(),
        status: link.status.clone(),
        detail: link.detail.clone(),
        secure: link.secure,
        hover_text: panel.hover_text.unwrap_or_default(),
        arrow: panel.arrow,
    }
}

/// The words of a connection's state.
pub(super) struct EndpointState {
    /// Whether it is a draft that nothing has applied yet (§5.13).
    pub(super) draft: bool,
    /// The word of its status pill: `DRAFT` for a draft, else its health's product word.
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
    let StateWords {
        draft,
        word,
        hover_text,
    } = state_words(
        &endpoint.protocol,
        endpoint.role.as_deref().unwrap_or_default(),
        &endpoint.health,
        &endpoint.detail,
    );
    let (role_word, role_caption) = connections::role_words(endpoint);
    EndpointState {
        draft,
        word,
        hover_text,
        role_word: if draft {
            connection_texts::DRAFT.to_owned()
        } else {
            role_word
        },
        role_caption,
        hover: connections::hover_summary(endpoint),
    }
}

/// The words of a connection's state that its health and role decide.
struct StateWords {
    /// Whether it is a draft that nothing has applied yet (§5.13).
    draft: bool,
    /// The word of its status pill: `DRAFT` for a draft, else its health's product word.
    word: String,
    /// Its health's product word and its detail, joined as a hover shows them.
    hover_text: String,
}

/// The words of the state of a connection of `protocol`, with the runtime's `role` on it, its
/// `health` and its `detail`, as the panel words them (§5.13).
fn state_words(protocol: &str, role: &str, health: &str, detail: &str) -> StateWords {
    let draft = health::draft_like(protocol, role, health);
    let health = texts::health_word(health);
    StateWords {
        draft,
        word: if draft {
            connection_texts::DRAFT.to_owned()
        } else {
            health.clone()
        },
        hover_text: status_and_detail(&health, detail),
    }
}

/// The connection that the add flow places on a runtime before Apply, which the canvas draws at
/// the drop: its name, the runtime's role on it, its health and detail, and the words of a draft
/// (specification 25 §5.13).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDraftView {
    /// `New device`.
    pub name: String,
    /// `draft`.
    pub role: String,
    /// `pending`: nothing has applied it.
    pub health: String,
    /// `Draft: configure and Apply`.
    pub detail: String,
    /// Whether it is a draft: always, as its role says.
    pub draft: bool,
    /// Its mark, `DRAFT`.
    pub state_word: String,
    /// Its state and detail on hover, `Pending — Draft: configure and Apply`.
    pub hover_text: String,
    /// Its band's role word, `DRAFT`.
    pub role_word: String,
    /// Its role word as its inspector's kind writes it, `Draft`.
    pub role_caption: String,
    /// The facts its hover card shows: its role, state and detail; the protocol is the drop's.
    pub hover: Vec<Row>,
}

/// The add flow's draft connection, named as the panel's ghost tile and worded as every draft is
/// (§5.13).
pub(super) fn add_draft() -> AddDraftView {
    const ROLE: &str = "draft";
    const HEALTH: &str = "pending";
    let state = state_words("", ROLE, HEALTH, GHOST_DETAIL);
    let (role_word, role_caption, hover) = connections::draft_words(ROLE, HEALTH, GHOST_DETAIL);
    AddDraftView {
        name: GHOST_NAME.to_owned(),
        role: ROLE.to_owned(),
        health: HEALTH.to_owned(),
        detail: GHOST_DETAIL.to_owned(),
        draft: state.draft,
        state_word: state.word,
        hover_text: state.hover_text,
        role_word,
        role_caption,
        hover,
    }
}
