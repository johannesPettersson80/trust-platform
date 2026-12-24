//! Specification 25 §5.9: every setting has a name and one plain sentence that say what it does. The
//! settings come from the readers' schemas, so a setting that a reader gains without them, and words
//! whose setting is gone, fail here.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};
use trust_devices::settings::SettingsOwner;
use trust_devices::words::settings as wording;

use super::super::describe;
use super::coverage::{full, sample};
use super::documents::{self, files, schema, Document};
use super::fields::{self, Field};
use super::places;
use super::tests::Project;
use super::tree::{self, Node};

/// The most characters of a sentence that is read beside a setting at a glance.
const SENTENCE: usize = 120;
/// The most characters of a name that stands on one line of the panel.
const NAME: usize = 34;

/// Everything that is wrong, so that one run names all of it.
#[derive(Default)]
struct Report {
    wrong: BTreeSet<String>,
    /// The rows of the words that some setting has.
    used: BTreeSet<usize>,
}

impl Report {
    /// Looks at `nodes` and what they hold. Their words are those of `of`, after the first `skip` keys
    /// of a path.
    fn look(&mut self, of: &str, skip: usize, nodes: &[Node], rows: &BTreeMap<String, Field>) {
        for node in nodes {
            self.look_at(of, skip, node, nodes, rows);
            self.look(of, skip, &node.nodes, rows);
        }
    }

    fn look_at(
        &mut self,
        of: &str,
        skip: usize,
        node: &Node,
        beside: &[Node],
        rows: &BTreeMap<String, Field>,
    ) {
        let path: Vec<String> = serde_json::from_str(&node.id).unwrap();
        let keys: Vec<&str> = path[skip..]
            .iter()
            .map(String::as_str)
            .filter(|key| *key != "params")
            .collect();
        let at = format!("{of}: {}", keys.join("."));
        let row = wording::find(of, &keys);
        if let Some((index, _)) = row {
            self.used.insert(index);
        }
        // What the user chose or typed names itself: an entry, and a value of a plain list or table.
        let own = node.kind == "entry" || node.label.is_empty() || keys.last() == Some(&"example");
        if !own {
            if !node.has_words() {
                self.wrong.insert(format!("{at} has no words"));
            }
            self.look_at_words(&at, &node.label, &node.help);
            if node.help.is_empty() {
                self.wrong.insert(format!("{at} has no sentence"));
            }
        }
        if let Some((_, row)) = row {
            let values: BTreeSet<&str> = rows
                .get(&node.id)
                .into_iter()
                .flat_map(|field| &field.choices)
                .map(|choice| choice.value.as_str())
                .collect();
            let named: BTreeSet<&str> = row.choices.iter().map(|(value, ..)| *value).collect();
            if values != named {
                self.wrong.insert(format!(
                    "{at} takes {values:?}, and its words name {named:?}"
                ));
            }
        }
        for choice in &node.choices {
            if choice.label.is_empty() || choice.label.contains('_') {
                self.wrong
                    .insert(format!("{at}: `{}` has no name", choice.value));
            }
            if choice.help.chars().count() > SENTENCE {
                self.wrong
                    .insert(format!("{at}: `{}` is explained too long", choice.value));
            }
        }
        if let Some(when) = &node.visible_when {
            let other: Vec<String> = serde_json::from_str(&when.id).unwrap();
            let near = other.len() < path.len() || beside.iter().any(|own| own.id == when.id);
            let field = rows.get(&when.id);
            let possible = field.is_some_and(|field| {
                when.equals.iter().all(|value| match field.kind {
                    "boolean" => matches!(value.as_str(), "true" | "false"),
                    "choice" => field.choices.iter().any(|choice| choice.value == *value),
                    kind => kind == "text",
                })
            });
            if !near || !possible {
                self.wrong.insert(format!(
                    "{at} depends on {} being {:?}, which cannot be",
                    when.id, when.equals
                ));
            }
        }
    }

    fn look_at_words(&mut self, at: &str, label: &str, about: &str) {
        let starts = |text: &str| {
            text.chars()
                .next()
                .is_some_and(|first| !first.is_lowercase())
        };
        if !starts(label) || label.contains(['_', '`', '.']) || label.chars().count() > NAME {
            self.wrong.insert(format!("{at} is called `{label}`"));
        }
        let words_of_a_file = ["`", "Absent", "toml", "[", "  "];
        if !about.is_empty()
            && (about.chars().count() > SENTENCE
                || !about.ends_with('.')
                || words_of_a_file.iter().any(|word| about.contains(word)))
        {
            self.wrong
                .insert(format!("{at} says ({}) `{about}`", about.chars().count()));
        }
    }
}

/// The settings of `owner` in `project`, section by section, with what the reader says of each.
fn open(
    project: &Project,
    owner: SettingsOwner,
) -> Vec<(places::Section, BTreeMap<String, Field>)> {
    let scope = project.scope(owner);
    let folder = project.0.canonicalize().unwrap();
    let documents: Vec<Document> = places::documents(&scope)
        .into_iter()
        .filter(|name| *name != documents::REGISTRY)
        .map(|name| Document::open(&folder, name, None).unwrap())
        .collect();
    let rows = |name: &str| {
        documents
            .iter()
            .filter(|document| document.name == name)
            .flat_map(Document::rows)
            .map(|row| (row.id.clone(), row))
            .collect()
    };
    places::sections(&scope, &documents)
        .into_iter()
        .map(|section| {
            let rows = rows(section.document);
            (section, rows)
        })
        .collect()
}

fn connection(protocol: &str, file: &'static str, table: &[&str]) -> SettingsOwner {
    SettingsOwner::Connection {
        protocol: protocol.to_owned(),
        file,
        table: table.iter().map(|key| (*key).to_owned()).collect(),
    }
}

/// `value` without anything that a file cannot hold.
fn filled(value: &Value) -> Value {
    match value {
        Value::Null => "".into(),
        Value::Object(table) => Value::Object(
            table
                .iter()
                .map(|(key, value)| (key.clone(), filled(value)))
                .collect(),
        ),
        Value::Array(list) => Value::Array(list.iter().map(filled).collect()),
        other => other.clone(),
    }
}

/// Catches a key of a file shown as a name, a setting without an explanation, a value that is shown as
/// the file writes it, and words that belong to nothing any more.
#[test]
fn every_setting_has_a_name_and_a_sentence() {
    let mut report = Report::default();
    let project = Project::new();
    for name in files().filter(|name| *name != documents::REGISTRY) {
        project.write(name, &full(name));
    }
    // The size of the display is two numbers.
    let screen = full("hmi/screen.toml").replace("size = [", "size = [1920, ");
    project.write("hmi/screen.toml", &screen);
    for owner in [SettingsOwner::Runtime, SettingsOwner::Project] {
        for (section, rows) in open(&project, owner) {
            report.look(section.document, 0, &section.nodes, &rows);
        }
    }
    for (file, protocol) in [
        ("ads.toml", "ads"),
        ("opcua_client.toml", "opcua_client"),
        ("s7.toml", "s7"),
        ("enip.toml", "enip"),
    ] {
        let owner = connection(protocol, file, &["connections", "0"]);
        for (section, rows) in open(&project, owner) {
            report.look(protocol, 2, &section.nodes, &rows);
        }
    }
    let io = schema("io.toml").unwrap();
    let names = &io["$defs"]["IoDriverSection"]["properties"]["name"];
    for key in ["name", "driver"] {
        for choice in describe::choices(&io, names) {
            let driver = choice.text.unwrap();
            let settings = fields::driver_schema(&driver).unwrap();
            let params = sample(&settings, &settings, "", &mut BTreeSet::new());
            let values = json!({"io":{"drivers":[{key:driver,"params":params}]}});
            project.write("io.toml", &toml::to_string(&filled(&values)).unwrap());
            let protocol = driver.replace('-', "_");
            let owner = connection(&protocol, "io.toml", &["io", "drivers", "0"]);
            for (section, rows) in open(&project, owner) {
                report.look(&protocol, 3, &section.nodes, &rows);
            }
        }
    }
    let chip = trust_runtime::config::device_settings_schema();
    let values = sample(&chip, &chip, "", &mut BTreeSet::new());
    let scope = project.scope(SettingsOwner::Chip {
        endpoint: String::new(),
        model: String::new(),
        runtime: String::new(),
    });
    let document = Document::of_chip(values);
    let rows = document
        .rows()
        .into_iter()
        .map(|row| (row.id.clone(), row))
        .collect();
    for section in places::sections(&scope, &[document]) {
        report.look("device.toml", 0, &section.nodes, &rows);
    }
    let registry = schema(documents::REGISTRY).unwrap();
    let values = sample(&registry, &registry, "", &mut BTreeSet::new());
    let rows = fields::fields(&registry, &values);
    let subject = tree::Subject {
        of: documents::REGISTRY,
        skip: 0,
        form: None,
        called: &[],
    };
    let nodes = tree::below(&rows, &["registry".to_owned()], subject);
    let rows = rows.into_iter().map(|row| (row.id.clone(), row)).collect();
    report.look(documents::REGISTRY, 0, &nodes, &rows);
    for (index, (of, path, _)) in wording::every().enumerate() {
        if !report.used.contains(&index) {
            report.wrong.insert(format!(
                "{of}: {path} has words, and no setting is so called"
            ));
        }
    }
    let wrong: Vec<String> = report.wrong.into_iter().collect();
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}
