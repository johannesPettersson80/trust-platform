//! What the canvas draws under and between the runtimes (specification 25 §5.4): the branches
//! with their cards, the services on a runtime's card, the systems that several runtimes use and
//! the lines between runtimes.

use serde::Serialize;

use super::{ArrowAt, ItemId, Mark, Pill, Tone};

/// One protocol of one runtime: the line from its card, the protocol's chip and the devices at
/// the line's end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Branch {
    /// Its identity, the same at every refresh.
    pub id: String,
    /// The protocol.
    pub protocol: String,
    /// The word on the line's chip.
    pub label: String,
    /// The connection that a click on the line shows; absent when the devices of the branch hang
    /// on several connections, each on its own card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<ItemId>,
    /// How the line from the runtime is drawn.
    pub wire: Wire,
    /// The devices, those with a problem first.
    pub cards: Vec<Card>,
    /// Whether the devices are wired one after the other, as on a fieldbus. Such devices keep
    /// their order.
    pub chain: bool,
    /// What the devices say together, such as `11 connected, 1 problem`.
    pub summary: Pill,
    /// Whether the branch starts folded to one card that shows its summary.
    pub folded: bool,
}

/// The card of a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    /// What a click on the card shows: the connection that reaches the device, or the device
    /// where it is an item of its own.
    pub item: ItemId,
    /// The connection that the card hangs on.
    pub connection: ItemId,
    /// The protocol, which gives the card its symbol and colour.
    pub protocol: String,
    /// The device's name.
    pub name: String,
    /// Its address, or its model on a fieldbus.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Its state.
    pub state: Pill,
    /// The reason, for a device that needs attention.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// `DRAFT` and `Disabled`.
    pub marks: Vec<Mark>,
    /// How the line to the card is drawn.
    pub wire: Wire,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
}

/// How a line is drawn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wire {
    /// Whether the connection is proven: solid, or else dashed.
    pub proven: bool,
    /// Whether data moves on it now.
    pub live: bool,
    /// Its tone.
    pub tone: Tone,
    /// At which end the arrow is.
    pub arrow: ArrowAt,
    /// Whether the connection is encrypted.
    pub secure: bool,
}

/// What a runtime offers to others, such as its OPC UA server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Service {
    /// The connection that a click on it shows.
    pub item: ItemId,
    /// The protocol.
    pub protocol: String,
    /// Its short name on the card, such as `OPC UA`.
    pub label: String,
    /// Its full name, such as `OPC UA server`.
    pub name: String,
    /// Its state.
    pub state: Pill,
    /// `DRAFT` and `Disabled`.
    pub marks: Vec<Mark>,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
}

/// A system that several runtimes use, such as one MQTT broker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedCard {
    /// Its card.
    pub card: Card,
    /// The lines to it, one for each connection that uses it.
    pub wires: Vec<SharedWire>,
}

/// A line from a runtime to a shared system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedWire {
    /// The runtime it starts at.
    pub runtime: ItemId,
    /// The connection that a click on it shows.
    pub connection: ItemId,
    /// The protocol.
    pub protocol: String,
    /// The word on its chip.
    pub label: String,
    /// How it is drawn.
    pub wire: Wire,
}

/// A line between two runtimes of the panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PeerWire {
    /// Its identity.
    pub id: ItemId,
    /// The runtime it starts at.
    pub from: ItemId,
    /// The runtime it ends at.
    pub to: ItemId,
    /// The connection that a click on it shows.
    pub connection: ItemId,
    /// The protocol.
    pub protocol: String,
    /// The word on its chip.
    pub label: String,
    /// How it is drawn.
    pub wire: Wire,
}
