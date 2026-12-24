//! The panes beside the canvas: the add window, the forms and the choice of variables
//! (specification 25 §5.4 and §5.12 to §5.14).

use serde::Serialize;
use serde_json::Value;

use super::{Action, ItemId, Row};

/// The add dialog (specification 25 §5.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddDialog {
    /// Its title.
    pub title: String,
    /// The heading of what the shelf holds.
    pub found_heading: String,
    /// The runtime itself, first; a window that was opened at a runtime leaves it out.
    pub runtimes: AddGroup,
    /// What a runtime uses and who may read it, in their canonical order.
    pub groups: Vec<AddGroup>,
    /// Why there is nothing to add to a runtime.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_state: Option<String>,
    /// The accessible name of the close button.
    pub close_label: String,
}

/// A runtime named in a dialog or a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeRef {
    /// Its identity.
    pub id: ItemId,
    /// Its name.
    pub name: String,
}

/// A runtime a form can be reopened on, with what choosing it does (specification 25 §5.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeChoice {
    /// Its identity.
    pub id: ItemId,
    /// Its name.
    pub name: String,
    /// What choosing it does: `form.open` of the same form on that runtime, with the values typed
    /// so far.
    pub action: Action,
}

/// A group of the add dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddGroup {
    /// Its name.
    pub label: String,
    /// Its entries.
    pub entries: Vec<AddEntry>,
}

/// An entry of the add dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddEntry {
    /// Its protocol.
    pub protocol: String,
    /// Its title.
    pub title: String,
    /// Its badge.
    pub badge: String,
    /// Its purpose.
    pub purpose: String,
    /// What choosing it does.
    pub action: Action,
}

/// A form, which `form.open` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Form {
    /// Its identity, from protocol, runtime and prefill.
    pub id: String,
    /// Its protocol.
    pub protocol: String,
    /// Its title.
    pub title: String,
    /// What it is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// The runtime that `Save` writes to; absent for a form that adds a runtime.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<RuntimeRef>,
    /// Whether it can go to that runtime only, which found the device in its own network.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub runtime_fixed: bool,
    /// The runtimes to choose from, which a new connection can be saved to.
    pub runtime_choices: Vec<RuntimeChoice>,
    /// What does not work on that runtime, and what the user does instead; it stands before the
    /// fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Its sections: the first without a heading, then `More settings`.
    pub sections: Vec<FormSection>,
    /// Its buttons.
    pub buttons: Vec<Action>,
    /// A note, such as that the endpoint is disabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A section of a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormSection {
    /// Its heading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// Whether it stays closed until the user opens it or one of its fields is refused: what
    /// works for nearly everybody as it is.
    pub collapsed: bool,
    /// Its fields.
    pub fields: Vec<FormField>,
}

/// A field of a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormField {
    /// Its identity.
    pub id: String,
    /// Its label.
    pub label: String,
    /// Whether it is required.
    pub required: bool,
    /// The mark a required field carries, from Rust's texts; absent for an optional field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_mark: Option<String>,
    /// What it holds.
    pub kind: FieldKind,
    /// Its value: the current one, the default or the prefill, chosen by Rust.
    pub value: Value,
    /// Its choices; for a text, what it offers beside anything else that the user types.
    pub options: Vec<FieldOption>,
    /// Its help.
    pub help: String,
    /// Why its value was refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// When it is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<VisibleWhen>,
    /// Its list editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<ListEditor>,
    /// The example shown while it is empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Whether the form forgets this field's value after a Save that Rust answers, such as a
    /// username or password typed for one request. Other values stay, so a refused Save keeps them.
    pub forget_after_post: bool,
}

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// Text.
    Text,
    /// A number.
    Number,
    /// On or off.
    Boolean,
    /// One of its options.
    Choice,
    /// A list.
    List,
    /// An object.
    Object,
    /// A secret, never shown.
    Secret,
}

/// A choice of a field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldOption {
    /// Its value.
    pub value: String,
    /// Its label.
    pub label: String,
}

/// A field that is shown only while another field has a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VisibleWhen {
    /// The other field.
    pub field: String,
    /// The value.
    pub equals: String,
}

/// The editor of a list field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListEditor {
    /// The heading of an item, before its number, such as `Peer address` in `Peer address 1`.
    pub item_title: String,
    /// The number of the first item: 0 where it is the item's place.
    pub first_number: u32,
    /// The button that adds one.
    pub add_label: String,
    /// What shows without items.
    pub empty_text: String,
    /// What shows while the connection has no such list at all, where that means something else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub absent_text: Option<String>,
    /// Whether items can be added.
    pub can_add: bool,
    /// What an item holds.
    pub item_kind: FieldKind,
    /// A new item.
    pub item_template: Value,
    /// The properties of the items that are objects, in their order.
    pub properties: Vec<ListProperty>,
}

/// A property that an item has only while another property of the item has one of the values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemRule {
    /// The other property.
    pub field: String,
    /// The values.
    pub equals: Vec<String>,
}

/// A property of the object items of a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListProperty {
    /// Its key in an item.
    pub key: String,
    /// Its label.
    pub label: String,
    /// What it does, in one sentence.
    pub help: String,
    /// What it holds.
    pub kind: FieldKind,
    /// Whether an item needs it.
    pub required: bool,
    /// When an item has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<ItemRule>,
    /// Its choices.
    pub options: Vec<FieldOption>,
    /// An example of what it takes, shown while it is empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// The properties that an item can set instead of this one, of which it sets exactly one,
    /// such as `source_cidr` for `source_ip`.
    pub alternatives: Vec<String>,
}

/// The choice of what the program uses of a device (specification 25 §5.4). What is used starts
/// ticked; the webview keeps what the user changes until `save` or `Close`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrowseView {
    /// Its identity, which the notices of its actions name.
    pub id: String,
    /// What the user chooses here.
    pub title: String,
    /// The device's name.
    pub subtitle: String,
    /// What the pane shows.
    pub kind: BrowseKind,
    /// Whether anything is still being read; the webview asks again until it is not.
    pub loading: bool,
    /// The accessible name of its close button.
    pub close_label: String,
    /// What a tick means.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The search box, while there is something to find.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<SearchBox>,
    /// The device's entries: one part, or one for each port of a `TwinCAT` controller.
    pub parts: Vec<BrowsePart>,
    /// Reads a port that no part shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<PortInput>,
    /// Why the device could not be asked at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBox>,
    /// Reads the device again, once it has answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub again: Option<Action>,
    /// Whether the new entries may be written, where the device has one that can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write: Option<Toggle>,
    /// Saves the choice, once there is something to choose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save: Option<SaveButton>,
}

/// What a browse pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowseKind {
    /// The variables of an OPC UA server.
    Nodes,
    /// The channels of a fieldbus.
    Channels,
    /// The program's own variables, which a server publishes.
    Expose,
    /// The tags of a `TwinCAT` controller.
    AdsTags,
}

/// A part of the choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrowsePart {
    /// Its identity.
    pub id: String,
    /// Its heading, where the device has several parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What stands beside the heading, such as `12 variables`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Its entries.
    pub nodes: Vec<TreeNode>,
    /// What stands in place of the entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty_text: Option<String>,
    /// What the user should know about the entries, such as that there are more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The way to a controller that does not know the computer of the program yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<RouteHelp>,
    /// Why it could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBox>,
}

/// An entry of a device, or a group of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TreeNode {
    /// Its key in the choice.
    pub key: String,
    /// Its name.
    pub name: String,
    /// Its path on the device.
    pub path: String,
    /// Its type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_label: Option<String>,
    /// Whether it can be changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
    /// Whether it can be ticked.
    pub selectable: bool,
    /// The accessible name of its tick box.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub select_label: Option<String>,
    /// Whether the project uses it.
    pub used: bool,
    /// The variable of the program that it fills.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    /// Why it cannot be ticked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What is in the group.
    pub children: Vec<TreeNode>,
    /// Whether the group is open before the user touched it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unfolded: bool,
    /// The node that the next request names in its `open` when the user opens the group, since what
    /// is in it was not read yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    /// What stands in the group instead of its entries: that they are being read, or why not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl TreeNode {
    /// Whether it holds others, or may.
    #[must_use]
    pub fn is_group(&self) -> bool {
        !self.children.is_empty() || self.open.is_some() || self.note.is_some()
    }
}

/// The way to a `TwinCAT` controller that does not know the computer of the program yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RouteHelp {
    /// What is missing.
    pub title: String,
    /// What helps.
    pub text: String,
    /// The two ends of the route: the controller and the computer that runs the program.
    pub ends: Vec<Row>,
    /// The login of the controller's administrator.
    pub fields: Vec<LoginField>,
    /// `Create route`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create: Option<Action>,
    /// The heading of the other way.
    pub by_hand: String,
    /// The files that create the route on the controller itself.
    pub files: Vec<Action>,
}

/// A field of a login that the pane asks for in place. What is typed goes with one action and is
/// kept nowhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoginField {
    /// The value that it fills.
    pub id: String,
    /// Its label.
    pub label: String,
    /// Whether its text stays hidden.
    pub secret: bool,
}

/// A failure in a pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorBox {
    /// What failed.
    pub title: String,
    /// Why, and what helps.
    pub detail: String,
    /// The login that helps, which goes with the first action.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<LoginField>,
    /// What to do about it, the best first.
    pub actions: Vec<Action>,
}

impl ErrorBox {
    /// A failure that the user can only read.
    #[must_use]
    pub fn new(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            fields: Vec::new(),
            actions: Vec::new(),
        }
    }
}

/// The button that saves a choice, and the text beside it that says what it will do: the webview puts
/// the numbers into the text that fits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveButton {
    /// Saves the choice; the webview adds the changed keys as `add` and `remove`, and `writable`.
    pub action: Action,
    /// Why it waits while nothing changed.
    pub unchanged: String,
    /// For one new entry, and for `{count}`.
    pub add: [String; 2],
    /// For one that goes, and for `{count}`.
    pub remove: [String; 2],
    /// For one new entry and `{remove}` that go, and for `{add}` and `{remove}`.
    pub both: [String; 2],
    /// What a save does not change, where the user could take it for that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A switch of a pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Toggle {
    /// Its text.
    pub label: String,
    /// What it applies to.
    pub help: String,
}

/// The search box of a pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchBox {
    /// The text the empty box shows.
    pub placeholder: String,
    /// The text shown when nothing matches.
    pub no_match: String,
    /// How many matches are shown at once.
    pub most: usize,
    /// The text shown when there are more.
    pub more: String,
}

/// The field for a port that the pane does not show yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PortInput {
    /// The heading that opens it.
    pub title: String,
    /// The field's label.
    pub label: String,
    /// Its help.
    pub help: String,
    /// The usual ports with what runs there.
    pub suggestions: Vec<FieldOption>,
    /// Reads the port; the webview adds the typed text as `port`.
    pub read: Action,
}
