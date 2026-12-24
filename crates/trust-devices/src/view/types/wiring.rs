//! What the canvas draws under and between the runtimes (specification 25 §5.7): the branches
//! with their cards, the services on a runtime's card, what several runtimes use and the lines
//! between runtimes.

use serde::Serialize;

use super::{ItemId, Mark, Pill, Symbol};

/// One protocol of one runtime: the line from its card, the protocol's word on it and the devices
/// at the line's end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the contract's JSON"
)]
pub struct Branch {
    /// Its identity, the same at every refresh.
    pub id: String,
    /// The protocol.
    pub protocol: String,
    /// The word on the line.
    pub label: String,
    /// The connection that a click on the line shows; absent when the devices of the branch hang
    /// on several connections, each on its own card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<ItemId>,
    /// Whether the way to every device of it is encrypted.
    pub secure: bool,
    /// The devices, in the order of the project. A fault moves none of them.
    pub cards: Vec<Card>,
    /// Whether the devices are wired one after the other, as on a fieldbus.
    #[serde(skip)]
    pub chain: bool,
    /// Whether the runtime makes the devices up, to try a program without them. Not part of the view's
    /// JSON: its summary says so.
    #[serde(skip)]
    pub made_up: bool,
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
    /// The protocol.
    pub protocol: String,
    /// What the device is, for its symbol.
    pub symbol: Symbol,
    /// The device's name.
    pub name: String,
    /// Its address, or its model on a fieldbus.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Its place on the fieldbus, counted from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u16>,
    /// Its state.
    pub state: Pill,
    /// The reason, for a device that needs attention.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// `DRAFT` and `Disabled`.
    pub marks: Vec<Mark>,
    /// Whether the way to it is encrypted, which the line's word shows with a lock.
    pub secure: bool,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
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

/// What the same runtimes use over the same protocol, drawn once: one device, such as an MQTT broker,
/// or several in a frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shared {
    /// The device, or the devices of the frame.
    pub branch: Branch,
    /// The lines to it, one for each runtime and protocol.
    pub wires: Vec<SharedWire>,
}

/// The line of one runtime to what it shares with others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedWire {
    /// The runtime it starts at.
    pub runtime: ItemId,
    /// Its connections, one to each device at the end of the line.
    pub connections: Vec<ItemId>,
    /// The protocol.
    pub protocol: String,
    /// The word on it.
    pub label: String,
    /// Whether all of them are encrypted.
    pub secure: bool,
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
    /// Every connection that it stands for, whichever of the two needs it. Not part of the view's JSON.
    #[serde(skip)]
    pub connections: Vec<ItemId>,
    /// The protocol.
    pub protocol: String,
    /// The word on it.
    pub label: String,
    /// Whether it is encrypted.
    pub secure: bool,
}
