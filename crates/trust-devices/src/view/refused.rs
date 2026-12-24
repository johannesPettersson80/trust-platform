//! What an item says when the runtime would not start with what the project's files hold for it
//! (specification 25 §5.5 and §5.9): which setting is wrong, what follows, and the way to it.

use std::path::Path;

use trust_runtime::fleet_topology::FleetProblem;

use super::types::{Action, Emphasis, HostEffect, ItemId, Op, Problem, Tone, UiOp};
use crate::panes::forms::CatalogProtocol;
use crate::texts::connections;
use crate::texts::story as texts;
use crate::words;

/// The reader's reason with the setting called as its form calls it.
pub(crate) fn reason(refusal: &str, schema: Option<&CatalogProtocol>) -> String {
    let said = words::reason(refusal);
    schema
        .into_iter()
        .flat_map(|schema| &schema.fields)
        .find_map(|field| {
            let key = format!("io.params.{}", field.id);
            words::naming(&said, &key)?;
            Some(words::with_name(&said, &key, &field.label))
        })
        .or_else(|| words::of_entry(&said, |path| Some(schema?.label(path)?.to_owned())))
        .unwrap_or(said)
}

/// The problem of the connection `item`, whose saved settings its runtime refuses.
pub(crate) fn connection(
    reason: String,
    item: &ItemId,
    runtime: &str,
    runs: Option<bool>,
) -> Problem {
    Problem {
        tone: Tone::Error,
        title: reason,
        text: Some(texts::would_not_start(runtime, runs == Some(true))),
        fix: vec![settings(item, None)],
    }
}

/// The problem of the server `item`, whose settings name nobody who may connect.
pub(crate) fn nobody_in(item: &ItemId) -> Problem {
    Problem {
        tone: Tone::Warning,
        title: connections::NOBODY_MAY_CONNECT.to_owned(),
        text: Some(connections::NAME_A_CLIENT.to_owned()),
        fix: vec![settings(item, Some(connections::FIND_CLIENTS))],
    }
}

/// The problem of a runtime with a mistake in a file of its project `folder` that belongs to none of
/// its devices. The way to it comes before the start, which would fail.
pub(crate) fn file(
    FleetProblem {
        file,
        line,
        message,
    }: &FleetProblem,
    item: &ItemId,
    runtime: &str,
    running: bool,
    folder: Option<&Path>,
) -> Problem {
    let missing = is_missing(message);
    let (said, setting) = said(file, message);
    // The settings of a text that cannot be read cannot be shown either.
    let mut fix = if line.is_some() {
        folder.map(|folder| Action {
            id: "open_file".to_owned(),
            label: texts::OPEN_FILE.to_owned(),
            op: Op::Host {
                effect: HostEffect::OpenDocument {
                    path: folder.join(file).display().to_string(),
                    line: *line,
                },
            },
            ..settings(item, None)
        })
    } else {
        Some(settings(item, setting.as_deref()))
    };
    if let Some(fix) = fix.as_mut().filter(|_| !running) {
        fix.emphasis = Emphasis::Primary;
    }
    Problem {
        tone: Tone::Error,
        title: texts::mistake_in(file, *line, missing),
        text: Some(if missing {
            texts::would_not_start(runtime, running)
        } else {
            format!("{said} {}", texts::would_not_start(runtime, running))
        }),
        fix: fix.into_iter().collect(),
    }
}

/// The reader's reason, and the setting of `file` that it names first as `resource.cycle_interval_ms`,
/// which is how the settings know it.
fn said(file: &str, message: &str) -> (String, Option<String>) {
    let said = words::reason(message);
    let path = said.split(' ').next().unwrap_or_default().to_owned();
    match path.rsplit_once('.') {
        Some((table, key)) if !table.is_empty() && !key.is_empty() => {
            let keys: Vec<&str> = path.split('.').collect();
            let name = words::settings::find(file, &keys)
                .map_or_else(|| words::label(key).0, |(_, row)| row.label.to_owned());
            (words::with_name(&said, &path, &name), Some(path))
        }
        _ => (said, None),
    }
}

/// The way to the settings of `item`: to the one with the key `find` of its file, else to all of them.
pub(crate) fn settings(item: &ItemId, find: Option<&str>) -> Action {
    Action {
        id: "settings".to_owned(),
        label: connections::SETTINGS.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui {
            ui: UiOp::Settings {
                item: item.clone(),
                find: find.map(str::to_owned),
            },
        },
    }
}

/// Whether the runtime's report says that a file of its project is not there at all.
pub(crate) fn is_missing(message: &str) -> bool {
    message.trim() == "the file is missing"
}
