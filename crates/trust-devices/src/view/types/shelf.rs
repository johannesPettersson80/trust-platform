//! What stands around this computer and is not on the canvas yet, and the options of the search for it
//! (specification 25 §2 and §5.2).

use serde::Serialize;

use super::{Action, Row, Slot, Symbol, Tone};

/// The shelf under the canvas: one card for each thing that was found and that the project does not use.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Shelf {
    /// Whether it is shown.
    pub open: bool,
    /// Its title.
    pub title: String,
    /// What it holds, such as `3 new, 2 on the canvas already`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// How much of the search's time has passed, in percent, while one runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// What was found, in the order in which it was found; what the canvas shows already comes last.
    pub cards: Vec<FoundCard>,
    /// The heading of the finds that the canvas shows already, which stand in one line.
    pub known_heading: String,
    /// What shows after a search that found nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty_text: Option<String>,
    /// Why the search could not run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_text: Option<String>,
    /// `Cancel` or `Search again`, and `Options`.
    pub actions: Vec<Action>,
    /// `Close`, which also puts the cards aside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close: Option<Action>,
    /// What takes one card off the shelf until the next search; the webview remembers which.
    pub put_aside: String,
}

/// One thing that was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundCard {
    /// Its identity in the search.
    pub id: String,
    /// What it is, for its symbol.
    pub symbol: Symbol,
    /// Its name, or what it is when it has none.
    pub title: String,
    /// What it is, when its name does not say it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    /// Its address or its port.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// How it is connected, such as `USB` or `Network`.
    pub via: String,
    /// What the user should know before adding it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// How it was found and what it said, for whoever wants to know.
    pub details: Vec<Row>,
    /// The item of the canvas that it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known: Option<Known>,
    /// What puts it on the canvas: the only action is done at once, several are a menu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add: Option<Slot>,
    /// Why it cannot be added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The other things that can be done with it.
    pub more: Vec<Action>,
}

/// The item of the canvas that a found thing is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Known {
    /// Such as `On the canvas as Boiler house`.
    pub text: String,
    /// `Show`.
    pub show: Action,
}

/// The side panel with the options of the search (specification 25 §2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchOptions {
    /// Its title.
    pub title: String,
    /// The label of its close button.
    pub close_label: String,
    /// The heading of the known address and the subnet.
    pub heading_targets: String,
    /// Their two inputs.
    pub targets: TargetsInput,
    /// The heading of the kinds.
    pub heading_kinds: String,
    /// The kinds to search for, in groups.
    pub groups: Vec<KindGroup>,
    /// The heading of the places to search from.
    pub heading_from: String,
    /// What searching from another place is for.
    pub from_help: String,
    /// The places to search from.
    pub from: Vec<OriginChoice>,
    /// `Search`, or `Cancel` while one runs.
    pub search: Action,
    /// Opens the setting with the ports that `TwinCAT` controllers are asked on.
    pub ports: Action,
    /// The text beside it.
    pub ports_text: String,
    /// Whether the finds that the project ignores are shown.
    pub show_ignored: ShowIgnored,
    /// The heading of the results by kind.
    pub heading_results: String,
    /// How each kind of the last search ended.
    pub results: Vec<SourceRow>,
    /// The request to update truST, when a runtime found something that this version does not know.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_text: Option<String>,
    /// `Compare with project`, or hides the comparison.
    pub compare_with: Action,
    /// The comparison of the last search with the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compare: Option<CompareView>,
    /// Why the project's choices could not be read or kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_text: Option<String>,
}

/// The kinds that are found in one way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KindGroup {
    /// Its label.
    pub label: String,
    /// Its kinds.
    pub kinds: Vec<KindChoice>,
}

/// A kind of thing to search for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KindChoice {
    /// Its ID in a search.
    pub source: String,
    /// Its label.
    pub label: String,
    /// Whether it is ticked.
    pub checked: bool,
    /// Whether it can be ticked.
    pub enabled: bool,
    /// Why it cannot, or what searching for it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The tick, which the project remembers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
}

/// A place to search from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OriginChoice {
    /// Its label.
    pub label: String,
    /// Whether it can be chosen.
    pub enabled: bool,
    /// Why not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Whether it is the chosen one.
    pub selected: bool,
    /// Chooses it.
    pub action: Action,
}

/// The inputs of a known address and a subnet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TargetsInput {
    /// The label of the address.
    pub hosts_label: String,
    /// The label of the subnet.
    pub cidr_label: String,
    /// An example of the address.
    pub hosts_placeholder: String,
    /// An example of the subnet.
    pub cidr_placeholder: String,
}

/// How one kind of the last search ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceRow {
    /// Its label.
    pub label: String,
    /// What became of it, such as `2 found`.
    pub word: String,
    /// The tone of the word.
    pub tone: Tone,
    /// Why it did not run, or why nothing of it is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The switch that shows the ignored finds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShowIgnored {
    /// Its label.
    pub label: String,
    /// Whether it is on.
    pub checked: bool,
    /// Switches it.
    pub action: Action,
}

/// What `Compare with project` shows (specification 11, "Compare with the project").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompareView {
    /// Its heading.
    pub heading: String,
    /// The devices of the project that were not found.
    pub missing: CompareList,
    /// The devices that were found and that the project does not use.
    pub unused: CompareList,
    /// The devices that are not what the project says.
    pub differs: CompareList,
    /// The devices of the project that this search could not compare.
    pub not_compared: CompareList,
}

/// One list of the comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompareList {
    /// Its heading.
    pub heading: String,
    /// Its devices.
    pub rows: Vec<Row>,
    /// What shows without a device.
    pub empty_text: String,
}
