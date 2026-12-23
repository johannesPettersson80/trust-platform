//! The settings of an item of Devices & Connections (specification 25 §5.9): what the files of its
//! project hold for it, as one tree from the files' own readers, and one save that changes only
//! what the user edited.
//!
//! - `open` answers the settings as they are on disk.
//! - `preview` answers them with the user's changes, and what a reader would refuse. Nothing is
//!   written.
//! - `save` checks every file with its reader, writes all of them or none, and keeps what it
//!   replaced for `Undo`.

mod chip;
mod documents;
mod fields;
mod places;
mod revision;
mod tree;

#[cfg(test)]
mod coverage;
#[cfg(test)]
mod effect_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod value_tests;
#[cfg(test)]
mod wording;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use trust_devices::engine::{DevicesEngine, SCHEMA_VERSION};
use trust_devices::in_use;
use trust_devices::panes::forms::CatalogProtocol;
use trust_devices::request::HostFacts;
use trust_devices::settings::{SettingsOwner, SettingsScope};
use trust_devices::undo::{self, Texts};
use trust_devices::view::types::{Action, Confirm};
use trust_runtime::bundle_builder::device_variables::change_variables;
use trust_runtime::control::{with_declarations, write_project_files};

use documents::{Document, IO};
use places::Section;
use revision::{Moved, Revision};
use tree::Node;

/// One request of the settings.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SettingsRequest {
    /// The panel's session, which knows the item.
    session: String,
    /// The item; absent for the project itself.
    #[serde(default)]
    item: Option<String>,
    mode: Mode,
    /// The texts that the changes were made on, as the last answer named them.
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    changes: Vec<Change>,
    /// Whether the user said yes to the question of the last answer.
    #[serde(default)]
    confirmed: bool,
    /// The folder of the package registry, which the user chose in VS Code's own dialog.
    #[serde(default)]
    registry_root: Option<PathBuf>,
    /// What only VS Code knows: the access token of a chip whose own settings these are.
    #[serde(default)]
    host: HostFacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Open,
    Preview,
    Save,
}

/// One change of one setting.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    /// The file.
    document: String,
    /// The setting's path in it, as the answer named it.
    id: String,
    /// `set`, `add` or `remove`.
    op: String,
    /// The new value, or the name of a new entry.
    #[serde(default)]
    value: Option<String>,
    /// The new value of a credential, under a name of its own so that no trace shows it.
    #[serde(default)]
    secret: Option<String>,
}

// The value of a change can be a credential, whatever the sender calls it.
impl std::fmt::Debug for Change {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {} {}", self.op, self.document, self.id)
    }
}

impl Change {
    fn text(&self) -> &str {
        self.secret
            .as_deref()
            .or(self.value.as_deref())
            .unwrap_or_default()
    }
}

/// Why a change was not taken.
#[derive(Debug, Serialize)]
pub(super) struct Problem {
    /// The file.
    document: String,
    /// The setting, when the reason can mean no other.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// The reason.
    text: String,
}

impl Problem {
    /// Calls the setting by the name that the user sees beside the reason.
    fn name_it(&mut self, sections: &[Section]) {
        let node = self.id.as_ref().and_then(|id| {
            sections
                .iter()
                .filter(|section| section.document == self.document)
                .find_map(|section| Node::find(&section.nodes, id))
        });
        if let Some(node) = node {
            self.text = trust_devices::words::with_name(&self.text, &node.key, &node.label);
        }
    }
}

/// The settings of an item.
#[derive(Serialize)]
struct Answer {
    schema_version: u32,
    /// The item's name.
    title: String,
    /// `project`, `runtime` or `connection`.
    owner: &'static str,
    /// Who uses a saved change, and when.
    effect: String,
    /// The texts that the values are from.
    revision: String,
    sections: Vec<Section>,
    /// The files that could not be read, or the changes that a reader refuses.
    problems: Vec<Problem>,
    /// Whether the changes were written.
    saved: bool,
    /// The changes that were not made, because they would reach something else by now.
    #[serde(skip_serializing_if = "Option::is_none")]
    taken_back: Option<TakenBack>,
    /// The item that these settings are of from now on, when a save gave it another name.
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<String>,
    /// What puts the saved changes into use.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    next: Vec<Action>,
    /// The button that takes the save back.
    #[serde(skip_serializing_if = "Option::is_none")]
    undo: Option<Action>,
    /// Whether the user can choose the folder of the package registry.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    choose_registry: bool,
    /// The question before a save that stops a program or does more than the user sees. Such a save writes
    /// nothing unless it is `confirmed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    asks: Option<Confirm>,
    /// The setting whose new value is the access token of a chip from now on, and the chip's address.
    #[serde(skip_serializing_if = "Option::is_none")]
    new_token: Option<NewToken>,
}

/// Changes that the page drops.
#[derive(Debug, Serialize)]
struct TakenBack {
    /// The documents that they were made in.
    documents: Vec<String>,
    /// What happened, for the user.
    text: String,
}

impl TakenBack {
    fn of(moved: &std::collections::BTreeMap<String, Moved>) -> Self {
        let documents: Vec<String> = moved.keys().cloned().collect();
        let names = documents.join(", ");
        let text = if moved.values().any(|why| *why == Moved::Document) {
            format!(
                "This is another {names} than the one that you edited. Your changes of that one were \
                 taken back."
            )
        } else {
            format!(
                "{names} changed while you were editing, and what you edited has another place in it now. \
                 Your changes were taken back. This is what it says now."
            )
        };
        Self { documents, text }
    }
}

/// The access token that a chip takes from now on. VS Code still has what was typed: no answer holds a
/// credential.
#[derive(Debug, Serialize)]
struct NewToken {
    endpoint: String,
    /// The setting that holds it, as its change names it.
    id: String,
}

/// Answers one request.
pub(crate) fn answer(devices: &DevicesEngine, request: &SettingsRequest) -> Value {
    let answered = devices
        .settings_scope(&request.session, request.item.as_deref())
        .and_then(|scope| match &scope.owner {
            SettingsOwner::Chip { .. } => chip::perform(request, &scope),
            _ => perform(devices, request, &scope),
        });
    match answered {
        Ok(answer) => {
            serde_json::to_value(answer).unwrap_or_else(|error| refused(&error.to_string()))
        }
        Err(message) => refused(&message),
    }
}

fn refused(message: &str) -> Value {
    json!({
        "schema_version": SCHEMA_VERSION,
        "error": { "code": "settings", "message": message },
    })
}

fn perform(
    devices: &DevicesEngine,
    request: &SettingsRequest,
    scope: &SettingsScope,
) -> Result<Answer, String> {
    let project = scope
        .folder
        .canonicalize()
        .map_err(|error| format!("The project folder could not be opened. {error}"))?;
    // A save reads the files again and writes them while nobody else changes them.
    let _alone = (request.mode == Mode::Save).then(undo::alone);
    let (mut documents, mut problems) = open(scope, &project, request.registry_root.as_deref());
    let mut read = revision(&documents);
    let mut saved = false;
    let mut undo = None;
    let mut renamed = None;
    let mut asks = None;
    let change = scope.a_change();
    let mut used = scope.in_use.says(&change, scope.stores(&change));
    if request.mode != Mode::Open {
        let seen = Revision::named(request.revision.as_deref());
        let moved = seen.moved(&read, &request.changes);
        if !moved.is_empty() {
            return Ok(Answer {
                problems,
                taken_back: Some(TakenBack::of(&moved)),
                ..show(scope, &documents, &read)
            });
        }
        // A preview shows the changes on the text of now; a save is of what the user saw.
        if request.mode == Mode::Save && seen != read {
            return Ok(Answer {
                problems: vec![Problem {
                    document: String::new(),
                    id: None,
                    text: CHANGED_MEANWHILE.to_owned(),
                }],
                ..show(scope, &documents, &read)
            });
        }
        read = read.keeping(seen);
        let place = places::place_by_name(scope, &documents);
        // The changes of a file that cannot be read wait until it can; its problem is said already.
        let waits = |change: &Change| {
            problems
                .iter()
                .any(|problem| problem.document == change.document)
        };
        let edited = if request.changes.iter().any(waits) {
            Err(Vec::new())
        } else {
            edit(&mut documents, &request.changes, request.mode == Mode::Save)
        };
        if let Ok(files) = &edited {
            asks = question(&documents, files).filter(|_| !request.confirmed);
        }
        // The program declares the variables that a device's values and a client's points name.
        let edited = edited.map(|files| with_declarations(&project, files));
        let change = change_of(
            scope,
            &documents,
            request,
            edited.as_deref().unwrap_or_default(),
        );
        let secret = request.changes.iter().any(|change| change.secret.is_some());
        let mut stored = scope.stores(&change) && !secret;
        match edited {
            Err(refused) => problems.extend(refused),
            Ok(files) if request.mode == Mode::Save && asks.is_none() => {
                if !documents.iter().all(Document::is_current) {
                    return Err(CHANGED_MEANWHILE.to_owned());
                }
                let before = Texts::read(files.iter().map(|(path, _)| path.clone()));
                write_project_files(&files)
                    .map_err(|reason| format!("The settings were not saved. {reason}"))?;
                undo = before
                    .changed()
                    .map(|step| devices.keep_undo(&request.session, step));
                let (after, found) = open(scope, &project, request.registry_root.as_deref());
                renamed = request
                    .item
                    .as_deref()
                    .zip(place)
                    .and_then(|(item, place)| places::renamed(scope, item, place, &after));
                (documents, problems) = (after, found);
                saved = true;
                stored = stored
                    && request.item.as_deref().is_some_and(|item| {
                        let saved_as = renamed
                            .as_ref()
                            .map_or(item, |(_, renamed)| renamed.as_str());
                        devices.store_in_copy(&request.session, item, saved_as, &request.host)
                    });
            }
            Ok(_) => {}
        }
        used = scope.in_use.says(&change, stored);
    }
    let (effect, next) = used;
    let revision = if saved { revision(&documents) } else { read };
    let (scope, item) = match &renamed {
        Some((scope, item)) => (scope, Some(item.clone())),
        None => (scope, None),
    };
    let shown = show(scope, &documents, &revision);
    // A saved change is on disk now, and nothing waits any more.
    let waiting = if saved {
        &[]
    } else {
        request.changes.as_slice()
    };
    tell_mistakes(&mut problems, &documents, &shown.sections, waiting);
    for problem in &mut problems {
        problem.name_it(&shown.sections);
    }
    Ok(Answer {
        problems,
        saved,
        item,
        undo,
        effect,
        next: next.filter(|_| saved).into_iter().collect(),
        asks,
        ..shown
    })
}

/// What the user's changes are, as far as it decides when they are used (specification 25 §5.9). `files` are
/// what the save writes, with the declarations of the program.
fn change_of(
    scope: &SettingsScope,
    documents: &[Document],
    request: &SettingsRequest,
    files: &[(PathBuf, Option<String>)],
) -> in_use::Change {
    let mut change = scope.a_change();
    if scope.owner == SettingsOwner::Runtime && !request.changes.is_empty() {
        change = in_use::Change::default();
        let sections = places::sections(scope, documents);
        for one in &request.changes {
            if one.document != places::RUNTIME {
                change.add_device();
                continue;
            }
            let path: Vec<String> = serde_json::from_str(&one.id).unwrap_or_default();
            let path: Vec<&str> = path.iter().map(String::as_str).collect();
            let mut own = sections
                .iter()
                .filter(|section| section.document == one.document);
            let section = own.find(|section| Node::find(&section.nodes, &one.id).is_some());
            change.add_setting(&path, section.map_or("", |section| section.title.as_str()));
        }
    }
    change.with_variables(change_variables(files))
}

/// The question before `files`, the new texts of `documents`, are saved: a new value of a device can go to
/// other devices too (specification 25 §5.14).
fn question(documents: &[Document], files: &[(PathBuf, Option<String>)]) -> Option<Confirm> {
    let io = documents.iter().find(|document| document.name == IO)?;
    let (_, text) = files.iter().find(|(path, _)| *path == io.path)?;
    trust_devices::exchange::question(io.stored(), text.as_deref()?)
}

/// The file was written by someone else between two requests.
const CHANGED_MEANWHILE: &str =
    "The file changed while you were editing. This is what it says now. Your changes are still \
     here: check them and save again.";

fn show(scope: &SettingsScope, documents: &[Document], revision: &Revision) -> Answer {
    Answer {
        schema_version: SCHEMA_VERSION,
        title: scope.title.clone(),
        owner: match scope.owner {
            SettingsOwner::Project => "project",
            SettingsOwner::Runtime => "runtime",
            SettingsOwner::Chip { .. } => "chip",
            SettingsOwner::Connection { .. } => "connection",
        },
        effect: scope.in_use.says(&scope.a_change(), false).0,
        revision: revision.text(),
        sections: places::sections(scope, documents),
        problems: Vec::new(),
        saved: false,
        taken_back: None,
        item: None,
        next: Vec::new(),
        undo: None,
        choose_registry: scope.owner == SettingsOwner::Project,
        asks: None,
        new_token: None,
    }
}

/// The form that adds such a connection as `scope` is of.
fn own_form(scope: &SettingsScope) -> Option<&CatalogProtocol> {
    let SettingsOwner::Connection { protocol, .. } = &scope.owner else {
        return None;
    };
    scope.catalog.as_ref()?.protocol(protocol)
}

/// The files of `scope`. One that cannot be read is a problem of its own and hides no other.
fn open(
    scope: &SettingsScope,
    project: &std::path::Path,
    registry: Option<&std::path::Path>,
) -> (Vec<Document>, Vec<Problem>) {
    let mut documents = Vec::new();
    let mut problems = Vec::new();
    for name in places::documents(scope) {
        // Few projects are a registry too, and only the user knows where another one is.
        if name == documents::REGISTRY && registry.is_none() && !project.join(name).exists() {
            continue;
        }
        match Document::open(project, name, registry) {
            Ok(document) => documents.push(document.starting_as(own_form(scope))),
            Err(text) => problems.push(Problem {
                document: name.to_owned(),
                id: None,
                text,
            }),
        }
    }
    (documents, problems)
}

/// Tells the mistake of a file as it stands at its setting in `sections` (specification 25 §5.10). The changes that
/// wait to be saved have made it right when their file has no problem, and a change that is refused itself comes
/// first.
fn tell_mistakes(
    problems: &mut Vec<Problem>,
    documents: &[Document],
    sections: &[Section],
    waiting: &[Change],
) {
    let waiting: Vec<&Change> = waiting.iter().collect();
    for document in documents {
        let own = |problem: &Problem| problem.document == document.name;
        let changed = waiting
            .iter()
            .any(|change| change.document == document.name);
        let told = problems
            .iter()
            .any(|problem| own(problem) && problem.id.is_some());
        if told || (changed && !problems.iter().any(own)) {
            continue;
        }
        let shown = |mistake: &Problem| {
            let mut of_file = sections
                .iter()
                .filter(|section| section.document == document.name);
            let id = mistake.id.as_deref().unwrap_or_default();
            of_file.any(|section| Node::find(&section.nodes, id).is_some())
        };
        if let Some(mistake) = document.mistake(&waiting).filter(shown) {
            problems.retain(|problem| !own(problem));
            problems.push(mistake);
        }
    }
}

/// Identifies the texts that a user's changes were made on.
fn revision(documents: &[Document]) -> Revision {
    let mut revision = Revision::default();
    for document in documents {
        document.identify(&mut revision);
    }
    revision
}

/// Makes `changes` in the documents, to save them (`saving`) or only to show them, and answers the
/// files with their new texts. Every file is checked, so that one save shows every refusal at once.
fn edit(
    documents: &mut [Document],
    changes: &[Change],
    saving: bool,
) -> Result<Vec<(PathBuf, Option<String>)>, Vec<Problem>> {
    let mut files = Vec::new();
    let mut problems = Vec::new();
    if let Some(change) = changes.iter().find(|change| {
        !documents
            .iter()
            .any(|document| document.name == change.document)
    }) {
        return Err(vec![Problem {
            document: change.document.clone(),
            id: None,
            text: "This file is not part of these settings.".to_owned(),
        }]);
    }
    for document in documents {
        let own: Vec<&Change> = changes
            .iter()
            .filter(|change| change.document == document.name)
            .collect();
        if own.is_empty() {
            continue;
        }
        let edited = document
            .apply(&own, saving)
            .and_then(|()| document.edited(&own));
        match edited {
            Ok(Some(text)) => files.push((document.path.clone(), Some(text))),
            Ok(None) => {}
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() {
        Ok(files)
    } else {
        Err(problems)
    }
}
