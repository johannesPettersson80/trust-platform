//! The panel and the items of its graph: the toolbar, project bar, summary, issues and filter,
//! the networks, computers, containers, runtimes, connections, devices, links and mesh buses,
//! their inspectors and their rows of the list (specification 25 §5.11 to §5.14).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;
use trust_runtime::fleet_topology::FleetProblem;

use super::{
    Action, AddDialog, Branch, HoverCard, ItemId, Look, Notice, PeerWire, Pill, SearchOptions,
    Section, Service, Severity, SharedCard, Shelf, Tone, Wire,
};

/// The whole panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DevicesView {
    /// The contract's version, `SCHEMA_VERSION`.
    pub schema_version: u32,
    /// When the view was made, in milliseconds since the Unix epoch.
    pub generated_ms: u64,
    /// The toolbar's actions.
    pub toolbar: Toolbar,
    /// The project name and the project list.
    pub project: ProjectBar,
    /// The summary strip.
    pub summary: Summary,
    /// The banner, while one is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner: Option<Banner>,
    /// The issues button and list.
    pub issues: Issues,
    /// The protocol filter.
    pub filter: FilterReport,
    /// The search.
    pub search: SearchEcho,
    /// The bands of computers on one network.
    pub networks: Vec<Network>,
    /// The computers and chips, each with its runtimes.
    pub computers: Vec<Computer>,
    /// The devices and systems at the other end of the connections.
    pub devices: Vec<Device>,
    /// The links.
    pub links: Vec<Link>,
    /// The mesh buses.
    pub mesh: Vec<MeshBus>,
    /// The systems that several runtimes use, each drawn once with a line from every one of them.
    pub shared: Vec<SharedCard>,
    /// The lines between two runtimes of the panel that talk to each other.
    pub peers: Vec<PeerWire>,
    /// What was found and is not on the canvas yet.
    pub shelf: Shelf,
    /// The options of the search, while their pane is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_options: Option<SearchOptions>,
    /// The add dialog.
    pub add: AddDialog,
    /// The list's columns.
    pub list: ListView,
    /// Results of earlier actions, each for its pane (specification 25 §5.13).
    pub notices: Vec<Notice>,
}

/// The toolbar's actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Toolbar {
    /// `+ Add`.
    pub add: Action,
    /// `Search for devices`, which starts one at once.
    pub discover: Action,
    /// The free place after the last computer.
    pub slot: Slot,
    /// The switch that shows the free places.
    pub edit: EditSwitch,
    /// The `Topology`/`List` switch: the word of each view (specification 25 §5.11).
    pub view_switch: ViewSwitch,
}

/// A free place on the canvas (specification 25 §5.2), drawn with a plus. It offers what can be added
/// there and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Slot {
    /// What the plus does there, such as `Add a runtime on Filling line`.
    pub label: String,
    /// The word beside the plus.
    pub word: String,
    /// What can be added there. The only one is done at once; several are a menu.
    pub actions: Vec<Action>,
}

/// The switch that shows and hides the free places of the canvas. Which it is stays the webview's own
/// state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditSwitch {
    /// The word that shows them.
    pub edit: String,
    /// The word that hides them.
    pub done: String,
    /// What the switch does.
    pub help: String,
}

/// The `Topology`/`List` switch (specification 25 §5.11): the word of each view, so the webview
/// decides no label. Which view is shown stays the webview's own state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewSwitch {
    /// `Topology`.
    pub topology: String,
    /// `List`.
    pub list: String,
}

/// The project name and the projects to choose from (specification 25 §5.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectBar {
    /// The chosen project's name.
    pub name: String,
    /// Its folder; empty without a project.
    pub root: String,
    /// The projects of the workspace.
    pub choices: Vec<ProjectChoice>,
}

/// A project of the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectChoice {
    /// Its name.
    pub name: String,
    /// Its folder.
    pub root: String,
    /// Whether it is the one shown.
    pub selected: bool,
}

/// The summary strip (specification 25 §5.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    /// The line, such as `1 computer · 2 runtimes · 3 connections · 2 running`.
    pub text: String,
    /// The computers.
    pub computers: u32,
    /// The runtimes.
    pub runtimes: u32,
    /// The connections.
    pub connections: u32,
    /// The runtimes that run.
    pub running: u32,
    /// The faults.
    pub faults: u32,
    /// The warnings.
    pub warnings: u32,
    /// The faults in words, such as `0 faults`.
    pub faults_text: String,
    /// The warnings in words, such as `1 warning`.
    pub warnings_text: String,
    /// Opens the issues list.
    pub open_issues: Action,
}

/// The banner (specification 25 §5.10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Banner {
    /// Its tone.
    pub tone: Tone,
    /// Its text.
    pub text: String,
    /// Its actions, such as `Retry` and `Open logs`.
    pub actions: Vec<Action>,
}

/// The issues button and the list of every fault and warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issues {
    /// The button.
    pub button: IssuesButton,
    /// The issues, grouped by item.
    pub groups: Vec<IssueGroup>,
}

/// The issues button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssuesButton {
    /// Its text.
    pub text: String,
    /// Its tone.
    pub tone: Tone,
    /// The faults.
    pub faults: u32,
    /// The warnings.
    pub warnings: u32,
}

/// The issues of one item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssueGroup {
    /// The item; absent for an issue of no shown item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemId>,
    /// The item's name.
    pub item_name: String,
    /// Its issues.
    pub issues: Vec<Issue>,
}

/// One fault or warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// Its identity.
    pub id: String,
    /// How severe it is.
    pub severity: Severity,
    /// Its severity's word: `Fault`, `Warning` or `Info` (specification 25 §5.11).
    pub severity_word: String,
    /// Its severity's colour role.
    pub severity_tone: Tone,
    /// The text.
    pub text: String,
    /// Why, or what to check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// `Show`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show: Option<Action>,
    /// The recovery action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery: Option<Action>,
}

/// What the protocol filter hides (specification 25 §5.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilterReport {
    /// The protocols shown in the graph.
    pub protocols: Vec<FilterProtocol>,
    /// The filter panel's lines.
    pub lines: Vec<FilterLine>,
    /// The hidden connections.
    pub hidden_connections: u32,
    /// The hidden connections that need attention.
    pub hidden_attention: u32,
    /// The hidden errors.
    pub hidden_errors: u32,
    /// The hidden warnings.
    pub hidden_warnings: u32,
}

/// A protocol of the filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilterProtocol {
    /// The protocol.
    pub id: String,
    /// Its name.
    pub label: String,
    /// Its connections.
    pub count: u32,
    /// Whether the filter hides it.
    pub hidden: bool,
}

/// A line of the filter panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilterLine {
    /// The text.
    pub text: String,
    /// Its tone.
    pub tone: Tone,
}

/// The search as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchEcho {
    /// The search text.
    pub query: String,
    /// The placeholder.
    pub placeholder: String,
    /// The items that match.
    pub matches: u32,
    /// The answers that the search field lists, the best first.
    pub hits: Vec<Hit>,
}

/// An answer of the search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    /// The item that a click on the answer shows.
    pub item: ItemId,
    /// Its name.
    pub name: String,
    /// Where it is, such as `Modbus TCP on Line controller`.
    pub place: String,
    /// What it is, for its symbol.
    pub symbol: Symbol,
    /// What matched, when it is not the name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub because: Option<String>,
}

/// A band of the computers on one network (decision O29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Network {
    /// Its identity.
    pub id: String,
    /// Its name, such as `Network · 192.168.10.0/24`.
    pub label: String,
    /// The computers in it.
    pub computers: Vec<ItemId>,
}

/// A computer or a chip, drawn as a frame holding its runtimes (specification 25 §5.12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Computer {
    /// Its identity.
    pub id: ItemId,
    /// A computer or a chip.
    pub kind: ComputerKind,
    /// Whether it is the one that the user sits at.
    pub here: bool,
    /// `This computer`, `Computer <IP>`, a configured label, or the chip name and address.
    pub heading: String,
    /// The board, operating system and architecture, or the chip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// The chip's model, such as `ESP32-C6`, for the engine's own sentences.
    #[serde(skip)]
    pub chip: Option<String>,
    /// What stands beside its heading: its address, unless the heading says it, and its platform.
    pub caption: String,
    /// What says where its only runtime runs, under that runtime's name.
    pub short: String,
    /// `Reachable` or `Unreachable`.
    pub reachability: Pill,
    /// How the frame is drawn.
    pub look: Look,
    /// The containers that run its runtimes.
    pub containers: Vec<Container>,
    /// Every runtime on it, side by side.
    pub runtimes: Vec<Runtime>,
    /// Its hover card.
    pub hover: HoverCard,
    /// Its inspector.
    pub inspector: Inspector,
    /// The free place beside its runtimes; none on a chip, which has the runtime that it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<Slot>,
    /// How this computer reaches it; none for this computer, and none while nobody has asked there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<Route>,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
    /// Its row of the list.
    pub list: ListCells,
}

/// How this computer controls another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Route {
    /// What carries the control connection, such as `TLS`.
    pub label: String,
    /// `Connected`, `Reachable`, how many runtimes answer, or why none does.
    pub word: String,
    /// How its line is drawn.
    pub wire: Wire,
}

/// What a frame holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ComputerKind {
    /// A computer.
    Computer,
    /// A chip that runs truST.
    Chip,
}

/// A container on a computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Container {
    /// Its identity.
    pub id: ItemId,
    /// Its name.
    pub name: String,
    /// Its state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Whether it is drawn as a frame: only with more than one runtime; a container of one
    /// runtime is the chip on that runtime's card.
    pub framed: bool,
    /// Its runtimes.
    pub runtimes: Vec<ItemId>,
    /// Its hover card.
    pub hover: HoverCard,
    /// Its inspector.
    pub inspector: Inspector,
}

/// A runtime card (specification 25 §5.12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the contract's JSON"
)]
pub struct Runtime {
    /// Its identity.
    pub id: ItemId,
    /// Its name, followed by where it runs when another runtime of the panel has that name too
    /// (specification 25 §5.1).
    pub name: String,
    /// Its name without that place: the name it reports or was given. Not part of the view's JSON.
    #[serde(skip)]
    pub base_name: String,
    /// Its kind icon.
    pub icon: RuntimeIcon,
    /// Its state.
    pub state: Pill,
    /// Whether its program was started: it runs, is held, or stopped on a fault. A notice about
    /// what the next start changes goes when this becomes true.
    pub started: bool,
    /// The current cycle time, such as `4.2 ms`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<String>,
    /// The host and port of its control address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The control endpoint the panel reaches it through, which its actions use; absent when it
    /// has none (specification 25 §5.14). It is not part of the view's JSON: a local socket path
    /// is never shown.
    #[serde(skip)]
    pub control_endpoint: Option<String>,
    /// Whether it answered `status` this round, so that an action on it reaches it over its
    /// control endpoint (specification 25 §5.13). Not part of the view's JSON.
    #[serde(skip)]
    pub answers: bool,
    /// The project folder on this computer that holds its settings (specification 25 §5.14). Not
    /// part of the view's JSON.
    #[serde(skip)]
    pub folder: Option<PathBuf>,
    /// Whether it runs a copy of that project, as a run target does after a Download. Not part of
    /// the view's JSON.
    #[serde(skip)]
    pub runs_copy: bool,
    /// The mistakes of its project's files that belong to no single device. Not part of the view's
    /// JSON.
    #[serde(skip)]
    pub problems: Vec<FleetProblem>,
    /// Whether its program still runs a device that its files do not hold any more.
    #[serde(skip)]
    pub restart_to_apply: bool,
    /// Whether it is the selected run target.
    pub run_target: bool,
    /// How the card is drawn.
    pub look: Look,
    /// What stands under its name on the card whatever is around it: that the simulator needs no
    /// hardware. The place of any other runtime is said by its frame or its computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// The container it runs in, when that container holds no other runtime.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_chip: Option<String>,
    /// The hint of a card without connections.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty_hint: Option<EmptyHint>,
    /// Its connections.
    pub connections: Vec<Connection>,
    /// The wiring under its card: one branch for each protocol by which it reaches devices.
    pub branches: Vec<Branch>,
    /// What it offers to others, shown on its card.
    pub services: Vec<Service>,
    /// The one step that comes next, which its card offers itself: the start of its program, the
    /// first download, the token or the address that the panel lacks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Action>,
    /// Its hover card.
    pub hover: HoverCard,
    /// Its inspector.
    pub inspector: Inspector,
    /// Its right-click menu.
    pub context_menu: Vec<Action>,
    /// The free place under its devices.
    pub slot: Slot,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
    /// Its row of the list.
    pub list: ListCells,
}

/// A runtime's kind icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeIcon {
    /// The simulator.
    Simulator,
    /// A runtime on a computer.
    Computer,
    /// The truST firmware of a chip.
    Chip,
}

/// The hint of a runtime card without connections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmptyHint {
    /// `No devices yet`.
    pub title: String,
    /// What to do.
    pub text: String,
}

/// A connection pill on its runtime (specification 25 §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the contract's JSON"
)]
pub struct Connection {
    /// Its identity.
    pub id: ItemId,
    /// Its protocol.
    pub protocol: String,
    /// The protocol's product name.
    pub protocol_name: String,
    /// Its configuration without secrets, which the form that edits it fills its fields from
    /// (specification 25 §5.4). The runtime redacts a secret value. It is not part of the view's
    /// JSON: the form is built in Rust, and the panel shows a connection's settings as rows.
    #[serde(skip)]
    pub params: Option<Value>,
    /// The link of a socket block whose runtime answers: its traffic can be read and its connection
    /// tested step by step. Not part of the view's JSON.
    #[serde(skip)]
    pub link: Option<String>,
    /// The connection's own name.
    pub name: String,
    /// Where it connects to or listens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Its state, as its card and its inspector show it.
    pub state: Pill,
    /// Why it is in that state, when the runtime gives a reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The status dot.
    pub dot: Tone,
    /// Whether the dot pulses.
    pub live: bool,
    /// The role word, such as `CLIENT`.
    pub role_word: String,
    /// `DRAFT` and `Disabled`.
    pub marks: Vec<Mark>,
    /// How the pill is drawn.
    pub look: Look,
    /// Whether a link leaves it.
    pub wire_port: bool,
    /// The devices on its bus.
    pub subdevices: Vec<ItemId>,
    /// Its hover card.
    pub hover: HoverCard,
    /// Its inspector.
    pub inspector: Inspector,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
    /// Its row of the list.
    pub list: ListCells,
}

/// A mark on a connection pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// Not applied yet.
    Draft,
    /// Turned off.
    Disabled,
}

/// A device or system at the other end of a connection (specification 25 §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    /// Its identity.
    pub id: ItemId,
    /// What it is.
    pub kind: DeviceKind,
    /// Its name.
    pub name: String,
    /// What it presents, such as `MQTT broker`.
    pub presents: String,
    /// Its address, when it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Why it is in its state, when the runtime gives a reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Its status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Pill>,
    /// When it was last seen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
    /// Its response time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_time: Option<String>,
    /// The connection or runtime it belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<ItemId>,
    /// Its hover card.
    pub hover: HoverCard,
    /// Its inspector.
    pub inspector: Inspector,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
    /// Its row of the list.
    pub list: ListCells,
}

/// What a device card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    /// A system outside the fleet.
    External,
    /// A system that several runtimes use.
    Shared,
    /// A device on a fieldbus.
    SubDevice,
}

/// A link (specification 25 §5.7 and §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the contract's JSON"
)]
pub struct Link {
    /// Its identity.
    pub id: ItemId,
    /// One end.
    pub from: ItemId,
    /// The other end.
    pub to: ItemId,
    /// Its protocol's name.
    pub protocol_label: String,
    /// Its status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Pill>,
    /// Solid when proven, dashed otherwise.
    pub proven: bool,
    /// Its tone.
    pub tone: Tone,
    /// Where the arrow points.
    pub arrow: ArrowAt,
    /// Whether it shows a lock.
    pub secure: bool,
    /// Its status and detail on hover.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_text: Option<String>,
    /// Whether the search dims it.
    pub dimmed: bool,
    /// Whether the filter hides it.
    pub hidden: bool,
}

/// Where a link's arrow points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrowAt {
    /// At `from`.
    From,
    /// At `to`.
    To,
    /// Nowhere.
    None,
}

/// A mesh bus (specification 25 §5.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeshBus {
    /// Its identity.
    pub id: ItemId,
    /// Its label; only with more than one peer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Whether it is a draft.
    pub draft: bool,
    /// Its drops.
    pub drops: Vec<MeshDrop>,
}

/// A drop of a mesh bus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeshDrop {
    /// The item it reaches.
    pub item: ItemId,
    /// Whether it is proven.
    pub proven: bool,
    /// Its tone.
    pub tone: Tone,
    /// Its status and detail on hover.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_text: Option<String>,
}

/// The inspector of an item: every fact and every action of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inspector {
    /// `Devices & Connections / <kind>`.
    pub breadcrumb: String,
    /// The item's kind.
    pub kind: String,
    /// The item's name.
    pub title: String,
    /// The word of its state with the tone of its dot (specification 25 §5.11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<Pill>,
    /// What the state means here, in one sentence beside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// What is wrong with the item, why, and what helps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    /// The few facts that matter most.
    pub tiles: Vec<Tile>,
    /// The larger buttons.
    pub primary: Vec<Action>,
    /// The smaller buttons.
    pub secondary: Vec<Action>,
    /// The facts.
    pub sections: Vec<Section>,
    /// The form of `Edit settings`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit: Option<String>,
    /// Whether the panel can edit its settings: its project is on this computer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub settings: bool,
    /// Whether the panel lists what its connection carries (specification 49 §8 item 3).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub activity: bool,
}

/// What is wrong with an item (specification 25 §5.12). It names what happened, not a guess:
/// where the evidence gives no cause, the text says what to check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Its colour.
    pub tone: Tone,
    /// What happened.
    pub title: String,
    /// Why, or what to check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// What helps, the most likely first.
    pub fix: Vec<Action>,
}

/// A fact that matters most, with what puts it into proportion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tile {
    /// What it is.
    pub label: String,
    /// Its value.
    pub value: String,
    /// What puts it into proportion.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The note's tone, when it carries one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
}

/// The list's columns (specification 25 §5.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListView {
    /// The columns, in their order.
    pub columns: Vec<Column>,
    /// The rows, in the order of the canvas.
    pub rows: Vec<ListRow>,
}

/// A row of the list: one thing of the canvas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListRow {
    /// The item that a click on it shows.
    pub item: ItemId,
    /// What it is, for its symbol.
    pub symbol: Symbol,
    /// Its state.
    pub state: Pill,
    /// The value of each column it has one for.
    pub cells: BTreeMap<String, String>,
    /// Whether the search does not match it.
    pub dimmed: bool,
}

/// What an item is, for the symbol that stands for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Symbol {
    /// A runtime.
    Runtime {
        /// Its icon.
        icon: RuntimeIcon,
    },
    /// A computer.
    Computer {
        /// Whether it is a chip.
        chip: bool,
    },
    /// What a protocol reaches or offers.
    Protocol {
        /// The protocol.
        protocol: String,
    },
}

/// A column of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Column {
    /// The key of its cells.
    pub id: String,
    /// Its heading.
    pub label: String,
}

/// An item's row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListCells {
    /// The item's kind: `computer`, `chip`, `runtime`, `connection` or `device`.
    pub kind: String,
    /// The text of each column that the item fills, by column key.
    pub cells: BTreeMap<String, String>,
}
