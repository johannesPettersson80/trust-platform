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
            let label = field.label.split(" (").next().unwrap_or(&field.label);
            Some(words::with_name(&said, &key, label))
        })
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
    let (said, setting) = said(message);
    // The settings of a text that cannot be read cannot be shown either.
    let mut fix = if line.is_some() {
        folder.map(|folder| Action {
            id: "open_file".to_owned(),
            label: texts::open_file(file),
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
        title: texts::mistake_in(file, *line),
        text: Some(format!(
            "{said} {}",
            texts::would_not_start(runtime, running)
        )),
        fix: fix.into_iter().collect(),
    }
}

/// The reader's reason, and the name that the settings give to the one that it names first, as
/// `resource.cycle_interval_ms`.
fn said(message: &str) -> (String, Option<String>) {
    let said = words::reason(message);
    let path = said.split(' ').next().unwrap_or_default();
    match path.rsplit_once('.') {
        Some((table, key)) if !table.is_empty() && !key.is_empty() => {
            let (name, _) = words::label(key);
            (words::with_name(&said, path, &name), Some(name))
        }
        _ => (said, None),
    }
}

/// The way to the settings of `item`, to those that `find` finds.
fn settings(item: &ItemId, find: Option<&str>) -> Action {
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
