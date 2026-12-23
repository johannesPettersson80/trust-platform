//! The settings of a table as the user reads them (specification 25 §5.9): the rows that the reader's
//! schema gives, one inside the other, each with its name and its sentence, which are truST's own
//! words or those of the form that adds such a device, and a name for every entry of a list from its
//! own values.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use trust_devices::panes::forms::CatalogProtocol;
use trust_devices::view::types::{FieldOption, VisibleWhen as FieldCondition};
use trust_devices::words::{self, settings::Row};

use super::fields::Field;

pub(super) mod entries;

/// What a table of settings belongs to, which says where its words are.
#[derive(Clone, Copy)]
pub(super) struct Subject<'a> {
    /// The file, or the protocol of a connection.
    pub(super) of: &'a str,
    /// How many keys of a setting's path come before those that the words name.
    pub(super) skip: usize,
    /// The form that adds such a device or service.
    pub(super) form: Option<&'a CatalogProtocol>,
    /// What the program calls the entries of a list that have no name in the file: the list, the entry's
    /// place in it and the name.
    pub(super) called: &'a [(&'static str, usize, String)],
}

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
    /// What it does, in one sentence.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(super) help: String,
    /// What the documentation of the file says about it, for those who know the file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(super) details: String,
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
    /// What the button of a list says.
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
    /// Its place among the settings beside it.
    #[serde(skip)]
    place: usize,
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
            help: String::new(),
            details: words::plain(&row.help),
            value: row.value.clone(),
            default: row.default.clone(),
            unit,
            choices: row
                .choices
                .iter()
                .map(|choice| Choice {
                    value: choice.value.clone(),
                    label: words::choice(&choice.value),
                    help: String::new(),
                })
                .collect(),
            present: row.present,
            removable: row.removable,
            required: row.required,
            advanced: false,
            summary: None,
            add: holds.then(|| ADD.to_owned()),
            names: (row.kind == "map").then(|| row.placeholder.clone()),
            visible_when: None,
            nodes: Vec::new(),
            place: LAST,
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
            details: String::new(),
            value: String::new(),
            default: None,
            unit: None,
            choices: Vec::new(),
            present: false,
            removable: false,
            required: false,
            advanced: false,
            summary: None,
            add: None,
            names: None,
            visible_when: None,
            nodes: Vec::new(),
            place: LAST,
            path: path.to_vec(),
        }
    }

    /// Whether it got words, from the table or from the form that adds such a device.
    #[cfg(test)]
    pub(super) fn has_words(&self) -> bool {
        self.place != LAST
    }

    /// Whether it is the setting `key` of its table.
    fn is(&self, key: &str) -> bool {
        self.path.last().is_some_and(|own| own == key)
    }

    /// What the file says for the setting `key` that this holds.
    fn value_of(&self, key: &str) -> Option<String> {
        let part = self.nodes.iter().find(|part| part.is(key))?;
        Some(part.value.clone()).filter(|value| !value.is_empty())
    }

    /// The same as the user reads it.
    fn shown_of(&self, key: &str) -> Option<String> {
        self.nodes.iter().find(|part| part.is(key))?.shown()
    }

    pub(super) fn holds_others(&self) -> bool {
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

    /// Its value without a choice's words. A type of the program reads as the program writes it.
    fn as_written(&self) -> String {
        if self.is("type") && self.path.iter().any(|key| key == "points") {
            self.value.to_ascii_uppercase()
        } else {
            self.value.clone()
        }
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
            .map_or_else(|| self.as_written(), |choice| choice.label.clone());
        Some(match self.unit {
            Some(unit) => format!("{value} {unit}"),
            None => value,
        })
    }
}

/// The button of every list.
const ADD: &str = "Add";
/// What stands beside a key that no reader knows.
const NOT_USED: &str = "The file has it, and truST does not know it.";
/// The place of a setting without words.
const LAST: usize = usize::MAX;

/// The settings below `table` of a file whose rows are `rows`, with the words of `subject`.
pub(super) fn below(rows: &[Field], table: &[String], subject: Subject<'_>) -> Vec<Node> {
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
    let words = Words {
        subject,
        form: subject.form.map(|form| (form, table.len())),
        rows: rows.iter().map(|row| (row.id.as_str(), row)).collect(),
    };
    words.say(&mut nodes);
    finish(&mut nodes);
    match subject.of {
        "modbus_tcp" => entries::name_registers(&mut nodes, subject.called),
        "can" => entries::name_messages(&mut nodes),
        "ethercat" => entries::name_terminals(&mut nodes),
        "gpio" => entries::name_pins(&mut nodes),
        _ => {}
    }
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

/// Where the words of a table's settings come from.
struct Words<'a> {
    subject: Subject<'a>,
    /// The form that adds such a device, and how many keys come before those that it names.
    form: Option<(&'a CatalogProtocol, usize)>,
    /// What the reader knows about each setting, by its ID.
    rows: HashMap<&'a str, &'a Field>,
}

impl Words<'_> {
    /// Gives `nodes` and what they hold their words and their order. A switch that turns the whole on
    /// and off comes first.
    fn say(&self, nodes: &mut [Node]) {
        for node in nodes.iter_mut() {
            let keys = known(&node.path, self.subject.skip);
            if let Some((place, row)) = words::settings::find(self.subject.of, &keys) {
                node.place = place;
                row_words(node, row);
            } else if let Some((place, field)) = self
                .form
                .and_then(|(form, skip)| form_field(form, &known(&node.path, skip)))
            {
                node.place = place;
                self.say_as_the_form(node, &field);
            }
            if node.place == LAST && node.details.is_empty() && !node.holds_others() {
                // A misspelled key, or one of another version of truST.
                NOT_USED.clone_into(&mut node.help);
            }
            distinct(node);
            if self.subject.of == "can" && node.is("id") {
                entries::write_as_hexadecimal(node);
            }
            if node.is("enabled") {
                (node.place, node.advanced) = (0, false);
            }
            self.say(&mut node.nodes);
        }
        nodes.sort_by_key(|node| node.place);
    }

    /// Gives `node` the words of the form that adds such a device.
    fn say_as_the_form(&self, node: &mut Node, field: &FormWords<'_>) {
        // The form writes a unit into some labels; here it stands beside the value.
        let named = field.label.split(" (").next().unwrap_or(field.label);
        named.clone_into(&mut node.label);
        field.help.clone_into(&mut node.help);
        node.advanced = field.advanced;
        // The form asks for a setting that nothing stands in for, so it cannot be taken out either. A
        // setting with a default can: the runtime goes on with that.
        if field.required && node.default.is_none() {
            node.required = true;
            node.removable = false;
        }
        for choice in &mut node.choices {
            // The form may write a value in another of its spellings.
            let named = field
                .options
                .iter()
                .find(|(value, _)| self.canonical(&node.id, value) == choice.value);
            if let Some((_, label)) = named {
                choice.label.clone_from(label);
            }
        }
        if node.kind == "text" {
            // What the user can choose beside anything that they type, such as the ports of the computer.
            let offered = field.suggestions.iter().map(|offered| Choice {
                value: offered.value.clone(),
                label: offered.label.clone(),
                help: String::new(),
            });
            node.choices = offered.collect();
        }
        if let Some(when) = field.when {
            let id = beside(&node.path, &when.field);
            node.visible_when = Some(VisibleWhen {
                equals: vec![self.canonical(&id, &when.equals)],
                id,
            });
        }
    }

    /// `value` as the reader spells it for the setting `id`.
    fn canonical(&self, id: &str, value: &str) -> String {
        self.rows
            .get(id)
            .and_then(|row| row.choices.iter().find(|choice| choice.is(value)))
            .map_or(value, |choice| &choice.value)
            .to_owned()
    }
}

/// The keys of `path` that the words name: a driver's `params` is a table of the file and nothing that
/// the user has to know.
fn known(path: &[String], skip: usize) -> Vec<&str> {
    let keys = path.get(skip..).unwrap_or_default();
    let keys = match keys {
        [params, below @ ..] if params == "params" && !below.is_empty() => below,
        keys => keys,
    };
    keys.iter().map(String::as_str).collect()
}

/// What a form says about one setting, whether it is a field of its own or belongs to an entry of a
/// list.
struct FormWords<'a> {
    label: &'a str,
    help: &'a str,
    required: bool,
    advanced: bool,
    options: &'a BTreeMap<String, String>,
    suggestions: &'a [FieldOption],
    when: Option<&'a FieldCondition>,
}

/// What `form` says about the setting at `keys`, and its place in the form.
fn form_field<'a>(form: &'a CatalogProtocol, keys: &[&str]) -> Option<(usize, FormWords<'a>)> {
    let field = |id: &str| {
        let index = form.fields.iter().position(|field| field.id == id)?;
        Some((index + 1, &form.fields[index]))
    };
    match keys {
        [id] => {
            let (place, field) = field(id)?;
            Some((
                place,
                FormWords {
                    label: &field.label,
                    help: &field.help,
                    required: field.required,
                    advanced: field.advanced,
                    options: &field.option_labels,
                    suggestions: &field.suggestions,
                    when: field.visible_when.as_ref(),
                },
            ))
        }
        [list, _, id] => {
            let entry = &field(list)?.1.list.as_ref()?.item_fields;
            let index = entry.iter().position(|part| part.id == *id)?;
            let part = &entry[index];
            Some((
                index + 1,
                FormWords {
                    label: &part.label,
                    help: &part.help,
                    required: part.required,
                    advanced: false,
                    options: &part.option_labels,
                    suggestions: &[],
                    when: None,
                },
            ))
        }
        _ => None,
    }
}

/// Gives `node` truST's own words.
fn row_words(node: &mut Node, row: &Row) {
    row.label.clone_into(&mut node.label);
    row.about.clone_into(&mut node.help);
    node.advanced = row.more;
    for choice in &mut node.choices {
        let known = row
            .choices
            .iter()
            .find(|(value, ..)| *value == choice.value);
        if let Some((_, label, about)) = known {
            (*label).clone_into(&mut choice.label);
            (*about).clone_into(&mut choice.help);
        }
    }
    if let Some((setting, values)) = row.when {
        node.visible_when = Some(VisibleWhen {
            id: beside(&node.path, setting),
            equals: values.iter().map(|value| (*value).to_owned()).collect(),
        });
    }
}

/// The ID of the setting `name` beside the one at `path`; each `^` looks one table higher.
fn beside(path: &[String], name: &str) -> String {
    let key = name.trim_start_matches('^');
    let up = name.len() - key.len() + 1;
    let mut own = path[..path.len().saturating_sub(up)].to_vec();
    own.push(key.to_owned());
    serde_json::Value::from(own).to_string()
}

/// Two values with one name are the same to the user, who gets the first of them, or the one that the
/// file has.
fn distinct(node: &mut Node) {
    let mut offered: Vec<Choice> = Vec::new();
    for choice in std::mem::take(&mut node.choices) {
        match offered.iter_mut().find(|other| other.label == choice.label) {
            Some(same) if choice.value == node.value => *same = choice,
            Some(_) => {}
            None => offered.push(choice),
        }
    }
    node.choices = offered;
}

/// Names the entries, says what a closed section holds, and keeps something in sight where every
/// setting would be under `More settings`.
fn finish(nodes: &mut [Node]) {
    for node in nodes {
        finish(&mut node.nodes);
        match node.kind {
            "group" => {
                node.advanced |= node.nodes.iter().all(|part| part.advanced);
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
        keep_in_sight(&mut node.nodes);
    }
}

/// Shows `nodes`, everything that stands in one place, when all of them would stand behind `More settings`:
/// nothing else would be in sight there.
pub(super) fn keep_in_sight(nodes: &mut [Node]) {
    if nodes.iter().all(|node| node.advanced) {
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
