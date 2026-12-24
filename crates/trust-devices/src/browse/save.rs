//! `browse.save` (specification 25 §5.4 and §11.2): what the user ticked and unticked becomes what
//! the program uses of the device, as one change of the project that one Undo takes back. The
//! choice is read from what the device itself answered, so the panel sends keys and no addresses,
//! types or names.

mod nodes;
mod tags;

pub(crate) use nodes::data_type;

use std::path::Path;

use serde_json::{json, Value};
use trust_runtime::bundle_builder::device_variables::{own_file, without_device};
use trust_runtime::bundle_builder::io_variables::IO_DECLARATIONS;

use super::run::{self, Browsed, BrowsedNode, Resolved};
use super::{twincat, used};
use crate::actions::write::{self, Writes, Written};
use crate::actions::{self, effects, refusal, together};
use crate::address;
use crate::exchange;
use crate::in_use::{Change, InUse};
use crate::request::{ActRequest, BrowseRequest};
use crate::session::{self, KnownConnection, KnownRuntime, Session};
use crate::texts::forms::CANCEL;
use crate::texts::settings::project_elsewhere;
use crate::texts::{browse as texts, connections};
use crate::view::types::{
    ActReply, Action, BrowseKind, Confirm, Emphasis, HostEffect, ItemId, Op, Refresh, Tone,
};

/// What the user chose of one device.
struct Choice<'a> {
    request: &'a ActRequest,
    runtime: &'a KnownRuntime,
    writes: Writes,
    resolved: Resolved,
    /// What each port of the device answered.
    answers: Vec<(u16, Browsed)>,
    /// The keys that the user ticked.
    add: Vec<String>,
    /// The keys that the user unticked.
    remove: Vec<String>,
    /// Whether the program may write the new ones.
    writable: bool,
}

/// What a save did.
#[derive(Default)]
struct Saved {
    /// The device that has the choice now.
    item: Option<ItemId>,
    /// The new entries: the variables of the program, or what they are on the device.
    added: Vec<String>,
    /// The entries that are gone.
    removed: Vec<String>,
    /// The file with the declarations of the new variables, seen from the project's folder.
    declared: Option<String>,
    /// Whether the program has other variables now.
    program: bool,
    /// Whether a run target that runs a copy of the project stored the change too.
    stored: bool,
    /// Why the project could not note the runtime elsewhere that the device is for.
    unnoted: Option<String>,
}

/// Why nothing was saved.
enum Refused {
    /// Nothing would be left of the device, which only makes sense without the device.
    Last,
    /// The choice does more than it says, such as a server without one that gives out every variable, which
    /// the user decides.
    Asked(Box<ActReply>),
    /// A reason in words.
    Because(String),
}

impl From<String> for Refused {
    fn from(reason: String) -> Self {
        Self::Because(reason)
    }
}

/// `browse.save`: writes the choice, closes the pane and shows the device with what changed.
#[must_use]
pub(crate) fn save(session: &Session, request: &ActRequest) -> ActReply {
    let pane = actions::pane(request);
    let choice = match Choice::read(session, request) {
        Ok(choice) => choice,
        Err(message) => return actions::error(&pane, &message),
    };
    let own: Vec<&ItemId> = choice
        .resolved
        .connections
        .iter()
        .map(|known| &known.id)
        .collect();
    let (runtime, protocol) = (choice.runtime, &choice.resolved.protocol);
    let question = together::turns_on_others(request, &pane, runtime, protocol, &own)
        .or_else(|| reads_openly(&choice, &pane));
    if let Some(question) = question {
        return question;
    }
    let folder = runtime.folder.as_deref();
    let before = folder.map(without_device).unwrap_or_default();
    let saved = match choice.resolved.kind {
        BrowseKind::Nodes => nodes::save(session, &choice),
        BrowseKind::AdsTags => tags::save(&choice),
        BrowseKind::Channels => channels(&choice, &pane),
        BrowseKind::Expose => published(&choice, &pane),
    };
    match saved {
        Ok(saved) => done(&choice, &saved, &before),
        Err(Refused::Last) => last(&pane, &choice),
        Err(Refused::Asked(question)) => *question,
        Err(Refused::Because(reason)) => actions::error(&pane, &texts::not_saved(&reason)),
    }
}

impl<'a> Choice<'a> {
    /// What `request` chose, with the device's own answers.
    fn read(session: &'a Session, request: &'a ActRequest) -> Result<Self, String> {
        let body = request
            .op
            .payload
            .get("request")
            .ok_or(texts::NO_SOURCE)?
            .clone();
        let opened: BrowseRequest =
            serde_json::from_value(body).map_err(|error| texts::did_not_decode(&error))?;
        let (mut resolved, _run) =
            run::resolve(session, &opened).map_err(|unresolved| unresolved.error.detail)?;
        // The device is the one that answered, not one that a later request names.
        resolved.params = session
            .browse()
            .target(&resolved)
            .ok_or(texts::WAIT_FOR_RESULTS)?;
        let runtime = resolved
            .runtime
            .as_ref()
            .and_then(|id| session.runtime(id.as_str()))
            .ok_or(texts::NO_SOURCE)?;
        let writes = write::writes(runtime)
            .ok_or_else(|| crate::texts::forms::runtime_did_not_answer(&runtime.name))?;
        let answers = session
            .browse()
            .answers(&resolved)
            .into_iter()
            .filter_map(|(port, answer)| Some((port, answer?.ok()?)))
            .collect();
        let keys = |key: &str| used::texts(&request.values, key);
        let choice = Self {
            request,
            runtime,
            writes,
            resolved,
            answers,
            add: keys("add"),
            remove: keys("remove"),
            writable: request.values.get("writable") == Some(&json!(true)),
        };
        if choice.add.is_empty() && choice.remove.is_empty() {
            return Err(texts::NOTHING_CHANGED.to_owned());
        }
        Ok(choice)
    }

    /// The connection that the project already has to the device.
    fn known(&self) -> Option<&KnownConnection> {
        self.resolved.connections.first()
    }

    /// The new entries as the device answered them, with their port.
    fn leaves(&self) -> Vec<(u16, &BrowsedNode)> {
        let mut leaves = Vec::new();
        for (port, browsed) in &self.answers {
            entries(self.resolved.kind, &browsed.tree, &mut |node| {
                let key = used::key(self.resolved.kind, *port, node);
                if key.is_some_and(|key| self.add.contains(&key)) {
                    leaves.push((*port, node));
                }
            });
        }
        leaves
    }

    /// The project's folder, which holds the program that uses the variables of a client.
    fn program(&self) -> Result<&Path, String> {
        match &self.writes {
            Writes::Project { folder, .. } => Ok(folder),
            Writes::Endpoint(_) => Err(project_elsewhere(&self.runtime.name)),
        }
    }

    /// Changes `params` of the connection that the project has, which must still be as it was shown.
    fn edit(
        &self,
        writes: &Writes,
        connection: &KnownConnection,
        change: impl FnOnce(&mut serde_json::Map<String, Value>),
    ) -> Result<Written, Refused> {
        let mut params = connection.params.clone();
        change(&mut params);
        self.apply(
            writes,
            &json!({
                "protocol": self.resolved.protocol,
                "action": "edit",
                "instance_id": connection.instance_id,
                "expected_params": connection.params,
                "params": params,
            }),
        )
    }

    /// One change of the project's files; a refusal is its reason.
    fn apply(&self, writes: &Writes, change: &Value) -> Result<Written, Refused> {
        let written = write::apply(self.request, writes, change)?;
        let refused: Vec<&str> = written.answer["field_errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|error| error["message"].as_str())
            .collect();
        if !refused.is_empty() {
            return Err(Refused::Because(refused.join(" ")));
        }
        if written.answer["applied"] != true {
            let reason = written.answer["message"].as_str().unwrap_or_default();
            return Err(Refused::Because(reason.to_owned()));
        }
        Ok(written)
    }
}

/// Hands every entry in `nodes` to `each`.
fn entries<'a>(kind: BrowseKind, nodes: &'a [BrowsedNode], each: &mut impl FnMut(&'a BrowsedNode)) {
    for node in nodes {
        if node.is_entry(kind) {
            each(node);
        }
        entries(kind, &node.children, each);
    }
}

/// The list `now` without what was unticked and with what was ticked.
fn changed(now: Vec<String>, choice: &Choice<'_>, added: &[String]) -> Vec<String> {
    let mut list: Vec<String> = now
        .into_iter()
        .filter(|entry| {
            !choice
                .remove
                .iter()
                .any(|gone| used::global_name(gone) == used::global_name(entry))
        })
        .collect();
    for entry in added {
        if !list.contains(entry) {
            list.push(entry.clone());
        }
    }
    list
}

/// The question before the program uses the first variables of a `TwinCAT` controller on another computer,
/// since nothing between the two is encrypted (specification 25 §5.4).
fn reads_openly(choice: &Choice<'_>, pane: &str) -> Option<ActReply> {
    let Resolved { kind, params, .. } = &choice.resolved;
    let is_new = *kind == BrowseKind::AdsTags && choice.known().is_none();
    let host = twincat::text(params, &["host", "ip"]).unwrap_or_default();
    if !is_new || address::is_loopback(host) {
        return None;
    }
    refusal::without_encryption(choice.request, pane, texts::ADS_IS_OPEN)
}

/// The channels of an `EtherCAT` bus.
fn channels(choice: &Choice<'_>, pane: &str) -> Result<Saved, Refused> {
    let connection = choice.known().ok_or_else(|| texts::NO_BUS.to_owned())?;
    let added: Vec<String> = choice
        .leaves()
        .into_iter()
        .map(|(_, node)| node.path.clone())
        .collect();
    let mut selected = changed(
        used::texts(&connection.params, "selected_channels"),
        choice,
        &added,
    );
    selected.sort();
    let mut params = connection.params.clone();
    params.insert("selected_channels".to_owned(), json!(selected));
    let now = Value::Object(connection.params.clone());
    let gains = exchange::gains(&connection.protocol, Some(&now), &Value::Object(params));
    let own = Some(connection.id.as_str());
    let question = together::goes_to_others_too(choice.request, pane, choice.runtime, own, gains);
    if let Some(question) = question {
        return Err(Refused::Asked(Box::new(question)));
    }
    let folder = choice.program()?;
    let written = choice.edit(&choice.writes, connection, |params| {
        params.insert("selected_channels".to_owned(), json!(selected));
    })?;
    let called = |paths: &[String]| {
        let names = paths
            .iter()
            .map(|path| used::channel(&connection.params, path));
        names.collect()
    };
    Ok(Saved {
        item: Some(connection.id.clone()),
        added: called(&added),
        removed: called(&choice.remove),
        declared: Some(own_file(folder, IO_DECLARATIONS)),
        program: written.changes_the_program(),
        stored: written.stored,
        unnoted: written.unnoted,
    })
}

/// The variables of the program that a server publishes.
fn published(choice: &Choice<'_>, pane: &str) -> Result<Saved, Refused> {
    let connection = choice
        .known()
        .ok_or_else(|| texts::NO_SERVER_YET.to_owned())?;
    let added: Vec<String> = choice
        .leaves()
        .into_iter()
        .map(|(_, node)| used::global_name(&node.path).to_owned())
        .collect();
    let given = changed(used::texts(&connection.params, "expose"), choice, &added).len();
    let protocol = &choice.resolved.protocol;
    if let Some(question) = together::publishes_everything(choice.request, pane, protocol, given) {
        return Err(Refused::Asked(Box::new(question)));
    }
    let writes = choice.resolved.protocol == "ads_server";
    let written = choice.edit(&choice.writes, connection, |params| {
        for key in ["expose", "writable"] {
            if key == "writable" && !writes {
                continue;
            }
            let new: &[String] = if key == "expose" || choice.writable {
                &added
            } else {
                &[]
            };
            let list = changed(used::texts(&connection.params, key), choice, new);
            params.insert(key.to_owned(), json!(list));
        }
    })?;
    Ok(Saved {
        item: Some(connection.id.clone()),
        added,
        removed: choice.remove.clone(),
        stored: written.stored,
        unnoted: written.unnoted,
        ..Saved::default()
    })
}

/// What changed, on the device's own panel, with what puts it into use, and which variables the program still
/// uses though nothing fills them any more. Those are the ones that were not among them `before`.
fn done(choice: &Choice<'_>, saved: &Saved, before: &[String]) -> ActReply {
    let runtime = choice.runtime;
    let item = saved.item.as_ref().unwrap_or(&runtime.id);
    let folder = runtime.folder.as_deref();
    let change = Change::of(&choice.resolved.protocol).with_variables(saved.program);
    let (effect, next) = InUse::of(runtime).says(&change, saved.stored);
    let effect = write::with_the_note(effect, saved.unnoted.as_deref());
    let mut left = folder.map(without_device).unwrap_or_default();
    left.retain(|name| !before.contains(name));
    let detail = if left.is_empty() {
        effect
    } else {
        format!("{} {effect}", texts::still_used(&left))
    };
    let mut notice = actions::notice_line(
        Tone::Ok,
        &format!("inspector:{}", item.as_str()),
        texts::saved(choice.resolved.kind, &saved.added, &saved.removed),
        Some(detail),
    );
    notice.actions.extend(next);
    notice.until_start = Some(runtime.id.clone());
    if let (Some(folder), Some(file), false) =
        (folder, saved.declared.as_deref(), saved.added.is_empty())
    {
        notice.actions.push(show_in_program(folder, file));
    }
    actions::reply(
        true,
        Some(notice),
        vec![effects::select(item.clone())],
        true,
        Refresh::Now,
    )
}

/// A device that the program uses nothing of: the project refuses it, so it goes as a whole.
fn last(pane: &str, choice: &Choice<'_>) -> ActReply {
    let name = &choice.resolved.name;
    let mut reply = actions::error(pane, &texts::last_variable(name));
    let removal = choice.known().map(|connection| Action {
        id: "remove".to_owned(),
        label: connections::REMOVE_CONNECTION.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: Some(Confirm {
            text: connections::confirm_remove(name),
            confirm: connections::REMOVE_CONNECTION.to_owned(),
            cancel: CANCEL.to_owned(),
        }),
        op: Op::Rust {
            action: "connection.remove".to_owned(),
            payload: json!({
                "pane": pane,
                "runtime": choice.runtime.id.as_str(),
                "connection": connection.id.as_str(),
                "protocol": choice.resolved.protocol,
                "shown": session::fingerprint(&connection.params),
            }),
        },
    });
    if let Some(notice) = &mut reply.notice {
        notice.actions.extend(removal);
    }
    reply
}

fn show_in_program(folder: &Path, file: &str) -> Action {
    Action {
        id: "open_file".to_owned(),
        label: texts::SHOW_IN_PROGRAM.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Quiet,
        confirm: None,
        op: Op::Host {
            effect: HostEffect::OpenDocument {
                path: folder.join(file).display().to_string(),
                line: None,
            },
        },
    }
}
