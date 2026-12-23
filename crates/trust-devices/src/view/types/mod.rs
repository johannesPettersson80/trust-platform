//! The view-model contract between the panel engine and the webview. Rust returns
//! one `DevicesView` per request: every item with its product words, its states, the actions it
//! allows with the reasons for the disabled ones, and its inspector. The webview draws it and
//! sends back the `op` of the action the user chose.
//!
//! The JSON field names are the Rust field names, enums are `snake_case`, and an absent `Option`
//! is omitted. `Op`, `UiOp`, `Pane` and `HostEffect` are tagged by `kind`. `SCHEMA_VERSION`
//! starts at 1: a field may be added, while renaming or removing one raises the version. A fact
//! that only the panel engine's session reads, such as a runtime's control endpoint or a
//! connection's configuration, is `#[serde(skip)]`ped and never reaches the webview.
//!
//! This module holds the vocabulary that every item uses: identities, tones, pills, rows,
//! actions and what they do. `graph` holds the panel and the items of its graph, `shelf` what was
//! found and is not on the canvas yet, and `panes` the panes beside it.

mod graph;
mod panes;
mod shelf;
mod wiring;

use serde::Serialize;
use serde_json::Value;

use crate::request::ChipInstall;

/// The version of this contract.
pub const SCHEMA_VERSION: u32 = 1;

/// The stable, injective, owner-scoped identity of an item (specification 25 §5.6): the scheme
/// `trust-fleet-v1:` and the unpadded base64url form of a JSON array, or a fixed identity of a
/// drawn item such as `runtime:local`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ItemId(pub String);

impl ItemId {
    /// The identity as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The colour role of a status. Every tone comes with a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Running, connected or reachable.
    Ok,
    /// Needs attention.
    Warning,
    /// Failed.
    Error,
    /// Neither good nor bad, such as stopped or not proven yet.
    Neutral,
    /// Drawn quietly, such as a draft.
    Muted,
}

/// How an item is drawn: solid, dashed while not proven, or as a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// Solid.
    Normal,
    /// Dashed and never green: not proven yet (specification 25 §5.3 and §5.5).
    Pending,
    /// Marked `DRAFT`.
    Draft,
}

/// A status word with its tone; `live` draws a pulsing dot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pill {
    /// The word.
    pub word: String,
    /// Its colour role.
    pub tone: Tone,
    /// Whether the dot pulses.
    pub live: bool,
}

/// One line of an inspector section or a hover card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// What the line is about.
    pub label: String,
    /// Its value.
    pub value: String,
    /// The value's tone, when it carries one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    /// Whether the value takes the whole width, such as a list of connections.
    pub wide: bool,
    /// The text that a copy button copies, when the line has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
}

/// A group of rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Section {
    /// The group's heading; the first section has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// The rows.
    pub rows: Vec<Row>,
}

/// What shows while the pointer rests on an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HoverCard {
    /// The item's name.
    pub title: String,
    /// Its facts.
    pub rows: Vec<Row>,
}

/// An action that an item offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Action {
    /// Stable within the item, such as `connect` or `test`.
    pub id: String,
    /// The button's text.
    pub label: String,
    /// Whether it can be chosen.
    pub enabled: bool,
    /// Why it cannot; always present when `enabled` is false (specification 25 §5.1 and §5.4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// How strongly it is drawn.
    pub emphasis: Emphasis,
    /// The confirmation of a two-step action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    /// What choosing it does.
    pub op: Op,
}

/// How strongly an action is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Emphasis {
    /// Filled: an enabled Start or Connect, or the recovery after a failure.
    Primary,
    /// Outlined.
    Secondary,
    /// Outlined in the error role, such as Remove.
    Danger,
    /// Neutral, such as a disabled action.
    Quiet,
}

/// The second step of a two-step action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(
    clippy::struct_field_names,
    reason = "the contract names the confirming button `confirm`"
)]
pub struct Confirm {
    /// What happens.
    pub text: String,
    /// The confirming button.
    pub confirm: String,
    /// The cancelling button.
    pub cancel: String,
}

/// What an action does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Op {
    /// A Rust action, sent unchanged to `trust-lsp.devicesAct`.
    Rust {
        /// The action's name, such as `runtime.connect`.
        action: String,
        /// Its arguments, chosen by Rust.
        payload: Value,
    },
    /// A search, which the host sends to `trust-lsp.devicesSearch` with the panel's session and, for
    /// Search, the typed targets the pane gives (specification 25 §2).
    Search {
        /// The body: the verb, the origin, and the `params` of a start or the `search_id` of a cancel.
        request: Value,
    },
    /// A VS Code call that decides nothing.
    Host {
        /// The call.
        effect: HostEffect,
    },
    /// A change of the webview's own view.
    Ui {
        /// The change.
        ui: UiOp,
    },
    /// An op whose success is followed by another op: the webview performs `first`, and runs `then`
    /// only when the final reply to `first` is `ok`. The view chooses
    /// the follow-up; a failed `first` runs nothing.
    Followed {
        /// The op that is performed first.
        first: Box<Op>,
        /// The op that follows a successful `first`.
        then: Box<Op>,
    },
}

/// A change of the webview's own view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiOp {
    /// Zooms to the item.
    Focus {
        /// The item.
        item: ItemId,
    },
    /// Opens a right-hand pane.
    Open {
        /// The pane.
        pane: Pane,
    },
    /// Closes the inspector.
    CloseInspector,
    /// Reads every runtime again now.
    Refresh,
    /// Shows the item's settings, and the setting `find` in them.
    Settings {
        /// The item.
        item: ItemId,
        /// What to show first.
        #[serde(skip_serializing_if = "Option::is_none")]
        find: Option<String>,
    },
}

/// A right-hand pane. One pane is open at a time (specification 25 §5.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pane {
    /// `+ Add`.
    Add {
        /// The runtime that gets a device; without one the pane offers everything.
        #[serde(skip_serializing_if = "Option::is_none")]
        runtime: Option<ItemId>,
    },
    /// A form, which `form.open` returns.
    Form {
        /// The form's identity.
        form: String,
    },
    /// The options of the search.
    SearchOptions,
    /// The protocol filter.
    Filter,
    /// The issues list.
    Issues,
    /// The setup window of a simulated plant.
    Plant {
        /// The runtime whose program controls it.
        runtime: ItemId,
        /// The plant; without one the window sets up a new one.
        #[serde(skip_serializing_if = "Option::is_none")]
        plant: Option<ItemId>,
    },
    /// A browse pane; `request` is the `trust-lsp.devicesBrowse` body.
    Browse {
        /// The request.
        request: Value,
    },
}

/// The closed list of VS Code calls; the extension runs each exactly as given, in order, and a
/// failed one ends the list and says why (specification 25 §5.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostEffect {
    /// Makes the simulator the run target and starts it.
    StartSimulator,
    /// Stops the simulator.
    StopSimulator,
    /// Stops the simulator and starts it again with the saved project.
    RestartSimulator,
    /// Starts, stops or restarts a runtime that this computer manages, or shows its log, by the
    /// one way that the side panel has as well.
    Managed {
        /// The runtime's name in `fleet.toml`.
        name: String,
        /// What is done.
        action: ManagedAction,
    },
    /// Connects the window to a runtime, which becomes the run target.
    Connect {
        /// Its control endpoint.
        endpoint: String,
        /// Its friendly name.
        label: String,
    },
    /// Ends the window's connection to a runtime, and only that one.
    Disconnect {
        /// Its control endpoint.
        endpoint: String,
    },
    /// Makes a runtime the run target, connects to it where that is needed, and performs a control
    /// of the controller bar with the question that the bar asks.
    Control {
        /// The runtime.
        target: RunTarget,
        /// The bar's control: `download`, `onlineChange` or `debug`.
        control: String,
    },
    /// Installs truST on another computer over SSH.
    InstallComputer {
        /// The computer's address on the canvas.
        computer: String,
        /// Who signs in there, `<user>@<computer>[:<port>]`.
        ssh: String,
        /// The new runtime's name.
        name: String,
    },
    /// Updates truST on another computer over SSH.
    UpdateComputer {
        /// The computer, as SSH takes it.
        ssh: String,
    },
    /// Installs truST on a chip on USB, by the guided command that VS Code has.
    InstallChip {
        /// What the frame of the installation is known by.
        computer: String,
        /// What to install, and what the chip gets with it. The extension has the password that was
        /// typed: no answer of the engine holds a secret.
        chip: ChipInstall,
    },
    /// Takes the frame of an installation that failed off the canvas.
    ForgetInstallation {
        /// What the frame is known by.
        computer: String,
    },
    /// Creates a project.
    NewProject,
    /// Opens the gallery of example projects.
    OpenExample,
    /// Selects the run target.
    SetRunTarget {
        /// The runtime.
        target: RunTarget,
    },
    /// Asks for an endpoint's token and stores it in the secret store.
    PromptToken {
        /// The endpoint.
        endpoint: String,
    },
    /// Stores the token that the user typed in the secret store. The effect names the field, as
    /// the extension still has what was typed: no answer of the engine holds a secret.
    StoreSecret {
        /// The endpoint.
        endpoint: String,
        /// The field of the sent values that holds the token.
        field: String,
    },
    /// Stores an endpoint's friendly name.
    StoreLabel {
        /// The endpoint.
        endpoint: String,
        /// The name.
        label: String,
    },
    /// Writes a setting.
    WriteSetting {
        /// The setting's key.
        key: String,
        /// Its value.
        value: Value,
        /// Where it is written.
        target: SettingTarget,
    },
    /// Opens a simulated plant in Control Studio.
    OpenControlStudio {
        /// The project's identity.
        project_id: String,
        /// The runtime on whose card the plant is.
        runtime_id: ItemId,
        /// The plant's identity in the project.
        plant_id: String,
        /// The state of the file that holds it.
        saved_configuration_revision: String,
        /// The state of the file that its runtime started with.
        #[serde(skip_serializing_if = "Option::is_none")]
        active_configuration_digest: Option<String>,
    },
    /// Opens Live Values.
    OpenLiveValues {
        /// The runtime to connect to first.
        #[serde(skip_serializing_if = "Option::is_none")]
        connect: Option<SessionTarget>,
    },
    /// Opens the runtime settings.
    OpenRuntimeSettings,
    /// Opens the simulator's debug log.
    OpenDebugLog,
    /// Shows lines in an output channel.
    ShowOutput {
        /// The channel.
        channel: String,
        /// The lines.
        lines: Vec<String>,
    },
    /// Opens a file.
    OpenDocument {
        /// The file.
        path: String,
        /// The line to show, counted from 1.
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<usize>,
    },
    /// Asks where to save a file, and writes it there.
    SaveFile {
        /// The title of the dialog.
        title: String,
        /// The name that the dialog suggests.
        name: String,
        /// The bytes of the file.
        base64: String,
    },
    /// Copies text.
    Copy {
        /// The text.
        text: String,
    },
    /// Opens VS Code's settings at a query.
    OpenSettings {
        /// The query.
        query: String,
    },
    /// Raises a notification; only for failures (specification 25 §5.13).
    Notify {
        /// How severe it is.
        severity: Severity,
        /// The text.
        text: String,
    },
    /// Selects an item.
    Select {
        /// The item.
        item: ItemId,
    },
}

/// What is done with a runtime that this computer manages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagedAction {
    /// Starts its process.
    Start,
    /// Stops its process.
    Stop,
    /// Stops its process and starts it again.
    Restart,
    /// Shows its log.
    Logs,
}

/// A run target, as the side panel's Target names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunTarget {
    /// `simulator`, a managed runtime's name, or a control endpoint.
    pub id: String,
    /// Its control endpoint, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Its friendly name.
    pub label: String,
}

/// A session that an effect needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionTarget {
    /// The runtime's control endpoint.
    pub endpoint: String,
    /// Its friendly name.
    pub label: String,
}

/// Where a setting is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingTarget {
    /// The workspace.
    Workspace,
    /// The user's settings.
    Global,
}

/// How severe an issue or a notification is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// A fault.
    Error,
    /// Needs attention.
    Warning,
    /// For information.
    Info,
}

/// The result of an earlier action, shown in the pane that started it (specification 25 §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// The pane.
    pub pane: String,
    /// The result's tone.
    pub tone: Tone,
    /// The result.
    pub text: String,
    /// More about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// What was tried, step by step, for a result that comes of several.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Row>,
    /// The fields that were refused.
    pub field_errors: Vec<FieldError>,
    /// What can be done next.
    pub actions: Vec<Action>,
    /// The runtime whose next start takes the result over, after which it says nothing new.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until_start: Option<ItemId>,
}

/// A refused field of a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    /// The field.
    pub field: String,
    /// Why.
    pub message: String,
}

/// The reply to one `trust-lsp.devicesAct` request: whether the action succeeded,
/// the result it shows and what VS Code runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActReply {
    /// Whether the action succeeded.
    pub ok: bool,
    /// The result, shown in the pane that started the action (specification 25 §5.13).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<Notice>,
    /// What VS Code runs.
    pub effects: Vec<HostEffect>,
    /// Whether the pane that started the action closes.
    pub close_pane: bool,
    /// When the panel gathers again.
    pub refresh: Refresh,
    /// What a slow action reports now; its result arrives in `operations_done`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingAction>,
    /// The form that `form.open` built for the payload, or the form of the connection that a form's
    /// `Apply to running runtime`, Enable or Disable wrote, opened again on what the runtime stored,
    /// which the panel stores and draws (specification 25 §5.9); absent for every
    /// other action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<Form>,
    /// The pane that follows, such as the choice of a server's variables after its address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<Pane>,
}

/// When the panel gathers again after an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refresh {
    /// At once, after an action that changed the panel.
    Now,
    /// Shortly, while a slow action or a transition is pending.
    Soon,
    /// Not because of this reply.
    None,
}

/// What a slow action reports while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingAction {
    /// The operation's identity, such as `op-7`.
    pub operation: String,
    /// The pane that started the action.
    pub pane: String,
    /// The text of the action while it runs, such as `Starting…`.
    pub text: String,
}

/// The finished result of a slow action, delivered once in `operations_done`
/// (specification 25 §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OperationDone {
    /// The operation's identity, as its pending reply named it.
    pub operation: String,
    /// The final result, shown in the pane that started the action; absent when the action reported
    /// none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<Notice>,
    /// What VS Code runs.
    pub effects: Vec<HostEffect>,
    /// Whether the pane that started the action closes, as the reply of an action on time says.
    pub close_pane: bool,
    /// When the panel gathers again, as the reply of an action on time says.
    pub refresh: Refresh,
    /// The form that `form.open` built, or the form of the connection that a form's `Apply to
    /// running runtime`, Enable or Disable wrote, opened again on what the runtime stored, which the
    /// panel stores and draws (specification 25 §5.9); absent for every other action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<Form>,
    /// The pane that follows, such as the choice of a server's variables after its address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<Pane>,
}

pub use graph::{
    ArrowAt, Banner, Column, Computer, ComputerKind, Connection, Container, Device, DeviceKind,
    DevicesView, EditSwitch, EmptyHint, FilterLine, FilterProtocol, FilterReport, Hit, Inspector,
    Issue, IssueGroup, Issues, IssuesButton, Link, ListCells, ListRow, ListView, Mark, MeshBus,
    MeshDrop, Network, Problem, ProjectBar, ProjectChoice, Route, Runtime, RuntimeIcon, SearchEcho,
    Slot, Summary, Symbol, Tile, Toolbar, ViewSwitch,
};
pub use panes::ListProperty;
pub use panes::{
    AddDialog, AddEntry, AddGroup, AdvancedToggle, BrowseKind, BrowsePart, BrowseView, ErrorBox,
    FieldKind, FieldOption, Form, FormField, FormSection, ListEditor, LoginField, PortInput,
    QuickStart, RouteHelp, RuntimeChoice, RuntimeRef, SaveButton, SearchBox, Toggle, TreeNode,
    VisibleWhen,
};
pub use shelf::{
    CompareList, CompareView, FoundCard, KindChoice, KindGroup, Known, OriginChoice, SearchOptions,
    Shelf, ShowIgnored, SourceRow, TargetsInput,
};
pub use wiring::{Branch, Card, PeerWire, Service, SharedCard, SharedWire, Wire};
