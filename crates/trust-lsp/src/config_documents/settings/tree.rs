//! The settings of a table as the user reads them (specification 25 §5.9): the rows that the reader's
//! schema gives, one inside the other, with the words of the communication catalog where it
//! describes the same setting, and a name for every entry of a list from its own values.

use serde::Serialize;
use trust_devices::panes::forms::{CatalogField, CatalogProtocol};

use super::fields::Field;
use trust_devices::words;

/// One setting, or one that holds others.
#[derive(Debug, Clone, Serialize)]
pub(super) struct Node {
    /// Its path in the file, as a change names it.
    pub(super) id: String,
    /// `text`, `number`, `boolean`, `choice` or `secret`; `list`, `map`, `entry` or `group` for
    /// one that holds others.
    pub(super) kind: &'static str,
    /// Its name.
    pub(super) label: String,
    /// Its key in the file, for the search and for those who know the file.
    pub(super) key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(super) help: String,
    /// Its value as text; empty for a credential.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(super) value: String,
    /// What applies while the file does not say it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) default: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) unit: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) choices: Vec<Choice>,
    /// Whether the file has it.
    pub(super) present: bool,
    /// Whether it can be taken out of the file, which gives it its default again.
    pub(super) removable: bool,
    /// Whether the file is refused without it.
    pub(super) required: bool,
    /// Whether it is under `More settings`.
    pub(super) advanced: bool,
    /// What an entry or a closed section holds, in a few words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) summary: Option<String>,
    /// What the button of a list says, such as `Add input`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) add: Option<String>,
    /// What a table of names asks for before it adds an entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) names: Option<String>,
    /// The setting beside it that decides whether it means anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) visible_when: Option<VisibleWhen>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) nodes: Vec<Node>,
    #[serde(skip)]
    path: Vec<String>,
}

/// One of the values that a setting can have.
#[derive(Debug, Clone, Serialize)]
pub(super) struct Choice {
    pub(super) value: String,
    pub(super) label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(super) help: String,
}

/// A setting that means something only while another one has one of these values.
#[derive(Debug, Clone, Serialize)]
pub(super) struct VisibleWhen {
    pub(super) id: String,
    pub(super) equals: Vec<String>,
}

impl Node {
    fn of(row: &Field) -> Self {
        let name = row.path.last().map_or("", String::as_str);
        let (mut label, unit) = words::label(name);
        if !row.named.is_empty() {
            label.clone_from(&row.named);
        }
        let holds = matches!(row.kind, "list" | "map");
        Self {
            id: row.id.clone(),
            kind: row.kind,
            label,
            key: row.key.clone(),
            help: words::plain(&row.help),
            value: row.value.clone(),
            default: row.default.clone(),
            unit,
            choices: row
                .choices
                .iter()
                .map(|choice| Choice {
                    value: choice.value.clone(),
                    label: words::choice(&choice.value),
                    help: words::plain(&choice.help),
                })
                .collect(),
            present: row.present,
            removable: row.removable,
            required: row.required,
            advanced: rare(row) || !(row.present || row.required || row.essential),
            summary: None,
            add: holds.then(|| format!("Add {}", words::noun(name))),
            names: (row.kind == "map").then(|| row.placeholder.clone()),
            visible_when: None,
            nodes: Vec::new(),
            path: row.path.clone(),
        }
    }

    /// The setting `id` of `nodes` or of what they hold.
    pub(super) fn find<'a>(nodes: &'a [Self], id: &str) -> Option<&'a Self> {
        nodes.iter().find_map(|node| {
            if node.id == id {
                Some(node)
            } else {
                Self::find(&node.nodes, id)
            }
        })
    }

    fn group(path: &[String]) -> Self {
        let name = path.last().map_or("", String::as_str);
        Self {
            id: serde_json::Value::from(path.to_vec()).to_string(),
            kind: "group",
            label: words::label(name).0,
            key: path.join("."),
            help: String::new(),
            value: String::new(),
            default: None,
            unit: None,
            choices: Vec::new(),
            present: false,
            removable: false,
            required: false,
            advanced: true,
            summary: None,
            add: None,
            names: None,
            visible_when: None,
            nodes: Vec::new(),
            path: path.to_vec(),
        }
    }

    fn holds_others(&self) -> bool {
        matches!(self.kind, "list" | "map" | "entry" | "group")
    }

    /// Whether a switch is on: as the file says, else by its default.
    fn is_on(&self) -> bool {
        let value = if self.present {
            Some(self.value.as_str())
        } else {
            self.default.as_deref()
        };
        value == Some("true")
    }

    /// Its value with the unit and the words of a choice; `None` while nothing is set.
    fn shown(&self) -> Option<String> {
        if self.kind == "secret" || self.value.trim().is_empty() {
            return None;
        }
        let value = self
            .choices
            .iter()
            .find(|choice| choice.value == self.value)
            .map_or_else(|| self.value.clone(), |choice| choice.label.clone());
        Some(match self.unit {
            Some(unit) => format!("{value} {unit}"),
            None => value,
        })
    }
}

/// What a file says although hardly anybody changes it: the version of its form, how the program is
/// run, and the driver of a device that has its settings already.
fn rare(row: &Field) -> bool {
    row.selects_driver()
        || matches!(
            row.key.as_str(),
            "bundle.version" | "runtime.execution_backend"
        )
}

/// The settings below `table` of a file whose rows are `rows`. `words` are the catalog's for the
/// protocol of the table.
pub(super) fn below(
    rows: &[Field],
    table: &[String],
    words: Option<&CatalogProtocol>,
) -> Vec<Node> {
    // A table that is itself a setting, such as the list of safe outputs, shows as that setting.
    let own = rows
        .iter()
        .any(|row| row.path == table && row.kind != "entry");
    let depth = if own { table.len() - 1 } else { table.len() };
    let mut nodes = Vec::new();
    for row in rows {
        if row.path.starts_with(table) && row.path.len() > depth {
            insert(&mut nodes, depth, Node::of(row));
        }
    }
    if let Some(words) = words {
        for node in &mut nodes {
            describe(node, words);
        }
        nodes.sort_by_key(|node| position(node, words));
    } else {
        nodes.sort_by_key(first);
    }
    finish(&mut nodes);
    nodes
}

/// Puts `node` under the table that holds it, `depth` keys below the file. A driver's `params` is
/// a table of the file and nothing that the user has to know.
fn insert(nodes: &mut Vec<Node>, depth: usize, node: Node) {
    if depth + 1 >= node.path.len() {
        nodes.push(node);
        return;
    }
    if node.path[depth] == "params" {
        insert(nodes, depth + 1, node);
        return;
    }
    let above = &node.path[..=depth];
    let at = nodes
        .iter()
        .position(|other| other.path == above)
        .unwrap_or_else(|| {
            nodes.push(Node::group(above));
            nodes.len() - 1
        });
    insert(&mut nodes[at].nodes, depth + 1, node);
}

/// Where the form of the protocol has `node`. What the form does not have comes before it when every
/// user sets it, such as whether the device is used; its lists and what hardly anybody sets come last.
fn position(node: &Node, words: &CatalogProtocol) -> (u8, usize) {
    let key = node.path.last().map_or("", String::as_str);
    match words.fields.iter().position(|field| field.id == key) {
        Some(index) => (1, index),
        None if node.advanced => (3, 0),
        None if node.holds_others() => (2, 0),
        None => (0, 0),
    }
}

/// A wireless network is its name and its password; what else it has comes after them.
fn first(node: &Node) -> u8 {
    match node.path.last().map_or("", String::as_str) {
        "ssid" => 0,
        "password" if node.path.len() > 1 && node.path[node.path.len() - 2] == "wifi" => 1,
        _ => 2,
    }
}

/// Gives `node` the catalog's words when the catalog describes it, and its entries theirs.
fn describe(node: &mut Node, words: &CatalogProtocol) {
    let key = node.path.last().map_or("", String::as_str);
    let Some(field) = words.field(key) else {
        return;
    };
    // The catalog writes a unit into some labels; the unit stands beside the value.
    let named = field.label.split(" (").next().unwrap_or(&field.label);
    node.label = named.to_owned();
    if !field.help.trim().is_empty() {
        node.help = words::plain(&field.help);
    }
    node.advanced = !node.present && field.advanced;
    needed(node, field.required);
    options(node, field);
    if let Some(when) = &field.visible_when {
        let mut path = node.path.clone();
        if let Some(last) = path.last_mut() {
            last.clone_from(&when.field);
        }
        node.visible_when = Some(VisibleWhen {
            id: serde_json::Value::from(path).to_string(),
            equals: vec![when.equals.clone()],
        });
    }
    if let Some(list) = &field.list {
        node.add = Some(format!("Add {}", list.item_noun));
        for entry in &mut node.nodes {
            for part in &mut entry.nodes {
                let key = part.path.last().map_or("", String::as_str);
                if let Some(field) = list.item_fields.iter().find(|field| field.id == key) {
                    part.label.clone_from(&field.label);
                    needed(part, field.required);
                }
            }
        }
    }
}

/// The form asks for a setting that nothing stands in for, so it cannot be taken out either. A
/// setting with a default can: the runtime goes on with that.
fn needed(node: &mut Node, required: bool) {
    if required && node.default.is_none() {
        node.required = true;
        node.removable = false;
    }
}

fn options(node: &mut Node, field: &CatalogField) {
    for choice in &mut node.choices {
        if let Some(label) = field.option_labels.get(&choice.value) {
            choice.label.clone_from(label);
        }
    }
}

/// Names the entries, says what a closed section holds, and keeps something in sight where every
/// setting would be under `More settings`.
fn finish(nodes: &mut Vec<Node>) {
    for node in nodes.iter_mut() {
        finish(&mut node.nodes);
        match node.kind {
            "group" => {
                node.advanced = node.nodes.iter().all(|part| part.advanced);
                node.present = node.nodes.iter().any(|part| part.present);
                node.summary = summary(&node.nodes);
            }
            "entry" => name_entry(node),
            "list" | "map" => {
                for entry in &mut node.nodes {
                    // The entries of a list of plain values are the values.
                    if !entry.holds_others() && node.kind == "list" {
                        entry.label.clear();
                    }
                }
            }
            _ => {}
        }
    }
    if !nodes.is_empty() && nodes.iter().all(|node| node.advanced) {
        for node in nodes {
            node.advanced = false;
        }
    }
}

/// The keys that name an entry, the best first.
const NAMES: [&str; 12] = [
    "name",
    "id",
    "var",
    "variable",
    "symbol",
    "node_id",
    "tag",
    "address",
    "path",
    "target",
    "ams_net_id",
    "at_ms",
];

fn name_entry(node: &mut Node) {
    let index = node.path.last().and_then(|key| key.parse::<usize>().ok());
    let named = NAMES.iter().find_map(|wanted| {
        node.nodes
            .iter()
            .find(|part| part.path.last().is_some_and(|key| key == wanted))
            .and_then(Node::shown)
            .map(|name| (*wanted, name))
    });
    if let Some(index) = index {
        let list = node.path.iter().rev().nth(1).map_or("", String::as_str);
        node.label = match &named {
            Some((_, name)) => name.clone(),
            None => words::sentence(&format!("{} {}", words::noun(list), index + 1)),
        };
    }
    let said = named.map(|(key, _)| key);
    let rest: Vec<String> = node
        .nodes
        .iter()
        .filter(|part| !part.holds_others() && part.kind != "boolean")
        .filter(|part| part.path.last().map(String::as_str) != said || index.is_none())
        .filter_map(Node::shown)
        .take(3)
        .collect();
    node.summary = (!rest.is_empty()).then(|| rest.join(" · "));
}

/// What a section holds, for the line that opens it: whether it is on, then its first values. A
/// section that has nothing but one switch to show says how that stands.
pub(super) fn summary(nodes: &[Node]) -> Option<String> {
    let switches: Vec<&Node> = nodes.iter().filter(|node| node.kind == "boolean").collect();
    let on = switches
        .iter()
        .find(|node| node.path.last().is_some_and(|key| key == "enabled"))
        .map(|node| node.is_on());
    if on == Some(false) {
        return Some("Off".into());
    }
    let mut parts: Vec<String> = on.map(|_| "On".to_owned()).into_iter().collect();
    parts.extend(
        nodes
            .iter()
            .filter(|node| !node.holds_others() && node.kind != "boolean")
            .filter_map(Node::shown)
            .take(2),
    );
    parts.extend(
        nodes
            .iter()
            .filter(|node| matches!(node.kind, "list" | "map") && !node.nodes.is_empty())
            .take(1)
            .map(|node| {
                let noun = words::noun(node.path.last().map_or("", String::as_str));
                match node.nodes.len() {
                    1 => format!("1 {noun}"),
                    many => format!("{many} {}", plural(&noun)),
                }
            }),
    );
    if let ([only], true) = (switches.as_slice(), parts.is_empty()) {
        parts.push(if only.is_on() { "On" } else { "Off" }.to_owned());
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn plural(noun: &str) -> String {
    match noun.strip_suffix('y') {
        Some(stem) if !stem.ends_with(['a', 'e', 'o', 'u']) => format!("{stem}ies"),
        _ if noun.ends_with('s') || noun == "equipment" => noun.to_owned(),
        _ => format!("{noun}s"),
    }
}
